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
#[cfg(test)]
mod tests {
    use super::super::*;
    #[test]
    fn five_locales_have_consistent_command_ids_and_persist() {
        let mut s = Studio::new(Engine::new(64, 64, 1).unwrap());
        let mut base = None;
        for (cmd, lang) in [
            ("lang.zh", Lang::Zh),
            ("lang.hans", Lang::ZhHans),
            ("lang.ja", Lang::Ja),
            ("lang.ko", Lang::Ko),
            ("lang.en", Lang::En),
        ] {
            s.action(cmd, "").unwrap();
            assert_eq!(s.lang(), lang);
            let menus = s.menus();
            let keys: Vec<String> = menus
                .iter()
                .flat_map(|g| g.items.iter().map(|i| i.key.clone()))
                .collect();
            if let Some(ref expected) = base {
                assert_eq!(expected, &keys)
            } else {
                base = Some(keys)
            }
            assert_eq!(Preferences::parse(&s.settings_bytes()).unwrap().lang, lang);
            if lang == Lang::Ko || lang == Lang::ZhHans {
                for k in [
                    "file.new",
                    "file.open",
                    "layer.add",
                    "scene.compose",
                    "coach.brush",
                    "cleanup.full",
                    "flat.add",
                    "glaze.add",
                ] {
                    let item = menus
                        .iter()
                        .flat_map(|m| &m.items)
                        .find(|v| v.key == k)
                        .unwrap();
                    let (lo, hi) = if lang == Lang::Ko {
                        ('가', '힣')
                    } else {
                        ('一', '龥')
                    };
                    assert!(
                        item.title.chars().any(|c| (lo..=hi).contains(&c)),
                        "{k}: {}",
                        item.title
                    );
                }
            }
        }
    }
}
