//! Text-only, deterministic vocabulary. No I/O during drawing or app startup.
//! A single pass over the user's words prevents expansion loops.
use std::sync::{OnceLock, RwLock};
mod store;
pub use store::{ImportError, Stats, Store};

static ACTIVE: RwLock<Option<Store>> = RwLock::new(None);
/// Install the application-managed rules directory. Opening it is deferred until lookup.
pub fn activate(store: Option<Store>) {
    *ACTIVE.write().unwrap_or_else(|e| e.into_inner()) = store;
}
const TEXT: &str = concat!(
    include_str!("../resources/irism-rules.tsv"),
    "\n",
    include_str!("../resources/camera-rules.tsv"),
    "\n",
    include_str!("../resources/pose-rules.tsv")
);
const MAX_QUERY: usize = 4096;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub phrase: String,
    pub replacement: String,
    pub start: usize,
    pub end: usize,
    pub priority: i32,
}
#[derive(Clone, Copy)]
struct Rule<'a> {
    domain: &'a str,
    phrase: &'a str,
    out: &'a str,
    require: &'a str,
    exclude: &'a str,
    priority: i32,
}
fn parse(line: &str) -> Option<Rule<'_>> {
    let mut it = line.split('\t').map(str::trim);
    let rule = Rule {
        domain: it.next()?,
        phrase: it.next()?,
        out: it.next()?,
        require: it.next().unwrap_or(""),
        exclude: it.next().unwrap_or(""),
        priority: it.next().unwrap_or("0").parse().ok()?,
    };
    if it.next().is_some()
        || !matches!(rule.domain, "scene" | "brush")
        || rule.phrase.is_empty()
        || rule.out.is_empty()
        || rule.phrase.len() > 192
        || rule.out.len() > 256
        || rule.require.len() > 160
        || rule.exclude.len() > 160
        || line.chars().any(|c| c.is_control() && c != '\t')
        || !(-100..=100).contains(&rule.priority)
    {
        return None;
    }
    Some(rule)
}
fn builtin() -> &'static [Rule<'static>] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| TEXT.lines().filter_map(parse).collect())
}
pub fn builtin_count() -> usize {
    builtin().len()
}
fn consider(text: &str, start: usize, rule: Rule, hits: &mut Vec<Hit>) {
    let end = start + rule.phrase.len();
    if end > text.len()
        || !text.is_char_boundary(end)
        || !text[start..end].eq_ignore_ascii_case(rule.phrase)
    {
        return;
    }
    if rule.phrase.as_bytes()[0].is_ascii_alphanumeric()
        && start > 0
        && text.as_bytes()[start - 1].is_ascii_alphanumeric()
        || rule
            .phrase
            .as_bytes()
            .last()
            .unwrap()
            .is_ascii_alphanumeric()
            && end < text.len()
            && text.as_bytes()[end].is_ascii_alphanumeric()
    {
        return;
    }
    if !rule.require.is_empty() && !text.contains(rule.require)
        || !rule.exclude.is_empty() && text.contains(rule.exclude)
    {
        return;
    }
    hits.push(Hit {
        phrase: text[start..end].into(),
        replacement: rule.out.into(),
        start,
        end,
        priority: rule.priority,
    })
}
fn resolve(mut hits: Vec<Hit>) -> Vec<Hit> {
    hits.sort_by_key(|h| {
        (
            h.start,
            std::cmp::Reverse(h.end),
            std::cmp::Reverse(h.priority),
        )
    });
    let mut end = 0;
    hits.retain(|h| {
        if h.start < end {
            return false;
        }
        end = h.end;
        true
    });
    hits
}
fn builtin_hits(domain: &str, text: &str) -> Vec<Hit> {
    // Search only the candidate bucket for the current initial. The
    // application can add thousands of expressions without rescanning
    // the entire text for each one.
    type Index = std::collections::BTreeMap<char, Vec<Rule<'static>>>;
    static FIRST: OnceLock<Index> = OnceLock::new();
    let index = FIRST.get_or_init(|| {
        let mut entries = Index::new();
        for &rule in builtin() {
            if let Some(first) = rule.phrase.chars().next() {
                entries.entry(first).or_default().push(rule);
            }
        }
        entries
    });
    let mut hits = vec![];
    for (start, ch) in text.char_indices() {
        if let Some(rows) = index.get(&ch) {
            for &rule in rows {
                if rule.domain == domain && text[start..].starts_with(rule.phrase) {
                    consider(text, start, rule, &mut hits);
                }
            }
        }
    }
    hits
}
pub fn lookup(domain: &str, text: &str) -> Vec<Hit> {
    if text.len() > MAX_QUERY || text.contains('\0') {
        return vec![];
    }
    let active = ACTIVE.read().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(store) = active
        && let Ok(hits) = store.lookup(domain, text)
    {
        return hits;
    }
    resolve(builtin_hits(domain, &text.to_ascii_lowercase()))
}
pub fn expand(domain: &str, text: &str) -> String {
    apply_hits(text, lookup(domain, text))
}
fn apply_hits(text: &str, hits: Vec<Hit>) -> String {
    if text.len() > MAX_QUERY {
        return text.to_owned();
    }
    let mut result = String::with_capacity(text.len());
    let mut pos = 0;
    for hit in hits {
        result.push_str(&text[pos..hit.start]);
        result.push_str(&hit.replacement);
        pos = hit.end;
    }
    result.push_str(&text[pos..]);
    if result.len() > MAX_QUERY {
        return text.to_owned();
    }
    result
}
pub fn expand_scene(text: &str) -> String {
    expand("scene", text)
}
