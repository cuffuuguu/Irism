//! The extra language catalog is immutable and initialized on first use only.
//! Distinguish context-dependent phrases by both original and English variant.
use std::{collections::HashMap, sync::LazyLock};
type Entries = HashMap<String, HashMap<String, [String; 2]>>;
static CATALOG: LazyLock<Entries> = LazyLock::new(|| {
    let mut data = Entries::new();
    for entry in include_str!("../../resources/locales.tsv").lines() {
        let mut fields = entry.split('\t').map(|w| {
            w.replace("\\n", "\n")
                .replace("\\t", "\t")
                .replace("\\\"", "\"")
        });
        if let (Some(z), Some(e), Some(hans), Some(ko)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        {
            data.entry(z).or_default().insert(e, [hans, ko]);
        }
    }
    data
});
pub(super) fn lookup(zh: &str, en: &str, idx: usize) -> Option<&'static str> {
    let entry = CATALOG.get(zh)?.get(en)?;
    (!entry[idx].is_empty()).then_some(&entry[idx])
}
