//! Local SentencePiece Unigram model and its precompiled character map.
use serde::Deserialize;
use std::{collections::HashMap, fs::File, io::Read, path::Path};

const LIMIT: usize = 128;
const SPECIALS: [(&str, usize); 5] = [
    ("<s>", 0),
    ("<pad>", 1),
    ("</s>", 2),
    ("<unk>", 3),
    ("<mask>", 250001),
];

#[derive(Deserialize)]
struct Definition {
    normalizer: Normalizer,
    model: Model,
}
#[derive(Deserialize)]
struct Normalizer {
    r#type: String,
    precompiled_charsmap: String,
}
#[derive(Deserialize)]
struct Model {
    r#type: String,
    unk_id: usize,
    vocab: Vec<(String, f64)>,
}

fn decode(text: &str) -> Option<Vec<u8>> {
    if text.len() > 512 * 1024 || !text.len().is_multiple_of(4) {
        return None;
    }
    let mut acc = 0u32;
    let mut bits = 0;
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let input = text.trim_end_matches('=');
    if text.len() - input.len() > 2 {
        return None;
    }
    for ch in input.bytes() {
        let v = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => 26 + ch - b'a',
            b'0'..=b'9' => 52 + ch - b'0',
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
        }
    }
    (acc & ((1 << bits) - 1) == 0).then_some(bytes)
}

struct CharMap {
    trie: Vec<u32>,
    replacements: Vec<u8>,
}
impl CharMap {
    fn new(text: &str) -> Option<Self> {
        let buf = decode(text)?;
        let n = u32::from_le_bytes(buf.get(..4)?.try_into().ok()?) as usize;
        if n < 4 || !n.is_multiple_of(4) || n > buf.len().saturating_sub(4) {
            return None;
        }
        let trie = buf[4..4 + n]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| u32::from_le_bytes(*v))
            .collect();
        Some(Self {
            trie,
            replacements: buf[4 + n..].to_vec(),
        })
    }
    // The bundled precompiled normalizer folds short UTF-8 clusters and
    // handles clusters of six bytes or more character by character. This
    // preserves decomposed kana and Hangul while still composing e + acute.
    fn apply(&self, mut text: &str) -> Option<String> {
        let offset = |v: u32| ((v >> 10) << ((v & 0x200) >> 6)) as usize;
        let mut output = String::with_capacity(text.len());
        while !text.is_empty() {
            let mut node = offset(self.trie[0]);
            let mut candidate = None;
            for (i, ch) in text.bytes().take(5).enumerate() {
                if ch == 0 {
                    break;
                }
                let Some(&unit) = self.trie.get(node ^ usize::from(ch)) else {
                    break;
                };
                if (unit & 0x800000ff) != u32::from(ch) {
                    break;
                }
                node ^= usize::from(ch) ^ offset(unit);
                if unit & 0x100 != 0 {
                    candidate = Some((i + 1, (*self.trie.get(node)? & 0x7fff_ffff) as usize));
                }
            }
            if let Some((n, start)) = candidate {
                let rest = self.replacements.get(start..)?;
                let end = rest.iter().take(128).position(|&v| v == 0)?;
                output.push_str(std::str::from_utf8(&rest[..end]).ok()?);
                text = text.get(n..)?;
            } else {
                let ch = text.chars().next()?;
                output.push(ch);
                text = &text[ch.len_utf8()..];
            }
            if output.len() > 32 * 1024 {
                return None;
            }
        }
        Some(output)
    }
}

struct Tokenizer {
    map: CharMap,
    entries: HashMap<String, (usize, f64)>,
    unknown_score: f64,
}
impl Tokenizer {
    fn load(path: &Path) -> Option<Self> {
        if !path.symlink_metadata().ok()?.is_file() {
            return None;
        }
        let mut bytes = Vec::new();
        let limit = 12 * 1024 * 1024;
        File::open(path)
            .ok()?
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > limit {
            return None;
        }
        let Definition { normalizer, model } = serde_json::from_slice(&bytes).ok()?;
        if model.r#type != "Unigram"
            || model.unk_id != 3
            || model.vocab.len() != 250002
            || normalizer.r#type != "Precompiled"
        {
            return None;
        }
        for (special, id) in SPECIALS {
            if model.vocab[id].0 != special {
                return None;
            }
        }
        let map = CharMap::new(&normalizer.precompiled_charsmap)?;
        let mut entries = HashMap::with_capacity(model.vocab.len());
        let mut minimum = 0f64;
        for (id, (s, score)) in model.vocab.into_iter().enumerate() {
            if !(1..=48).contains(&s.len()) || !score.is_finite() || score.abs() > 1000. {
                return None;
            }
            minimum = minimum.min(score);
            if entries.insert(s, (id, score)).is_some() {
                return None;
            }
        }
        Some(Self {
            map,
            entries,
            unknown_score: minimum - 10.,
        })
    }
    fn word(&self, text: &str, output: &mut Vec<usize>) -> Option<()> {
        let word = if text.starts_with('▁') {
            text.to_owned()
        } else {
            format!("▁{text}")
        };
        // Dynamic programming over UTF-8 boundaries. A longer piece may have
        // lower likelihood than several short pieces together.
        let mut best = vec![(f64::NEG_INFINITY, 0, 0); word.len() + 1];
        best[0].0 = 0.;
        for (start, ch) in word.char_indices() {
            let end = start + ch.len_utf8();
            let mut has_char = false;
            let score = best[start].0;
            for j in end..=word.len().min(start + 48) {
                let Some(piece) = word.get(start..j) else {
                    continue;
                };
                if let Some(&(id, weight)) = self.entries.get(piece) {
                    has_char |= end == j;
                    if score + weight > best[j].0 {
                        best[j] = (score + weight, start, id);
                    }
                }
            }
            if !has_char && score + self.unknown_score > best[end].0 {
                best[end] = (score + self.unknown_score, start, 3);
            }
        }
        let mut end = word.len();
        let mut ids = Vec::new();
        while end > 0 {
            let (score, start, id) = best[end];
            if !score.is_finite() || start >= end {
                return None;
            }
            if id != 3 || ids.last() != Some(&id) {
                ids.push(id);
            }
            end = start;
        }
        output.extend(
            ids.into_iter()
                .rev()
                .take((LIMIT - 1).saturating_sub(output.len())),
        );
        Some(())
    }
    fn encode(&self, mut text: &str) -> Option<Vec<usize>> {
        let mut ids = vec![0];
        while !text.is_empty() && ids.len() < LIMIT - 1 {
            let special = SPECIALS
                .iter()
                .filter_map(|&(s, id)| text.find(s).map(|i| (i, s, id)))
                .min();
            let stop = special.map_or(text.len(), |v| v.0);
            for word in self.map.apply(&text[..stop])?.split_whitespace() {
                self.word(word, &mut ids)?;
                if ids.len() == LIMIT - 1 {
                    break;
                }
            }
            if let Some((i, s, id)) = special {
                if ids.len() < LIMIT - 1 {
                    ids.push(id);
                }
                text = &text[i + s.len()..];
            } else {
                break;
            }
        }
        ids.push(2);
        Some(ids)
    }
}
pub(super) fn tokenize(dir: &Path, prompts: &[String]) -> Option<Vec<Vec<usize>>> {
    let tokenizer = Tokenizer::load(&dir.join("tokenizer.json"))?;
    prompts.iter().map(|s| tokenizer.encode(s)).collect()
}
