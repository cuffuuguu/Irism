//! Shape-checked, read-only safetensors input. Never load the whole vocabulary.
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Deserialize)]
struct Tensor {
    dtype: String,
    shape: Vec<usize>,
    data_offsets: [u64; 2],
}

pub(super) struct Weights {
    file: File,
    start: u64,
    tensors: BTreeMap<String, Tensor>,
}
impl Weights {
    pub(super) fn open(path: &Path) -> Option<Self> {
        if !path.symlink_metadata().ok()?.is_file() {
            return None;
        }
        let mut file = File::open(path).ok()?;
        let length = file.metadata().ok()?.len();
        let mut size = [0; 8];
        file.read_exact(&mut size).ok()?;
        let n = u64::from_le_bytes(size);
        if !(2..=128 * 1024).contains(&n) || n + 8 > length || length > 512 * 1024 * 1024 {
            return None;
        }
        let mut buf = vec![0; n as usize];
        file.read_exact(&mut buf).ok()?;
        let mut json = serde_json::from_slice::<serde_json::Value>(&buf).ok()?;
        json.as_object_mut()?.remove("__metadata__");
        let tensors: BTreeMap<String, Tensor> = serde_json::from_value(json).ok()?;
        let start = n + 8;
        for t in tensors.values() {
            let [lo, hi] = t.data_offsets;
            if hi > length - start || lo >= hi || !lo.is_multiple_of(4) {
                return None;
            }
        }
        Some(Self {
            file,
            start,
            tensors,
        })
    }
    fn span(&self, key: &str, shape: &[usize]) -> Option<(u64, usize)> {
        let t = self.tensors.get(key)?;
        let [lo, hi] = t.data_offsets;
        // Expected dimensions come from the compiled model definition.
        let count = shape.iter().product::<usize>();
        if t.dtype != "F32" || t.shape != shape || hi - lo != count as u64 * 4 {
            return None;
        }
        Some((self.start + lo, count))
    }
    fn load(&mut self, at: u64, n: usize) -> Option<Vec<f32>> {
        if n > 384 * 1536 {
            return None;
        }
        self.file.seek(SeekFrom::Start(at)).ok()?;
        let mut buf = vec![0; n * 4];
        self.file.read_exact(&mut buf).ok()?;
        let values: Vec<_> = buf
            .as_chunks::<4>()
            .0
            .iter()
            .map(|a| f32::from_le_bytes(*a))
            .collect();
        values.iter().all(|x| x.is_finite()).then_some(values)
    }
    pub(super) fn read(&mut self, key: &str, shape: &[usize]) -> Option<Vec<f32>> {
        let (at, n) = self.span(key, shape)?;
        self.load(at, n)
    }
    pub(super) fn embeddings(&mut self, ids: &[Vec<usize>]) -> Option<Vec<f32>> {
        use super::D;
        let (base, _) = self.span("embeddings.word_embeddings.weight", &[250037, D])?;
        let positions = self.read("embeddings.position_embeddings.weight", &[512, D])?;
        let types = self.read("embeddings.token_type_embeddings.weight", &[2, D])?;
        let mut words = BTreeMap::new();
        let mut out = Vec::with_capacity(ids.len() * ids[0].len() * D);
        for sentence in ids {
            for (i, &token) in sentence.iter().enumerate() {
                if token >= 250037 {
                    return None;
                }
                if let std::collections::btree_map::Entry::Vacant(row) = words.entry(token) {
                    row.insert(self.load(base + (token * D * 4) as u64, D)?);
                }
                let embedding = words.get(&token)?;
                out.extend((0..D).map(|j| embedding[j] + (positions[i * D + j] + types[j])));
            }
        }
        Some(out)
    }
}
