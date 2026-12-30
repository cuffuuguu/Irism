use super::*;

/// Valid for one document revision. Duplicate pages share layer IDs, and
/// selecting a different sheet does not itself advance the revision.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StoryEntry {
    document: u128,
    revision: u64,
    page: usize,
    layer: usize,
    id: u32,
}

impl StoryEntry {
    pub fn page(self) -> usize {
        self.page
    }
    pub fn layer(self) -> usize {
        self.layer
    }
    pub fn text(self, doc: &Snapshot) -> Option<&TextBlock> {
        if self.document != doc.id() || self.revision != doc.version() {
            return None;
        }
        let p = doc.sheet(self.page)?;
        if p.info(self.layer)?.id != self.id {
            return None;
        }
        match p.lettering(self.layer)?.object() {
            ComicObject::Text(t) => Some(t),
            _ => None,
        }
    }
}

impl Snapshot {
    /// Book order, then topmost layer first. Keep hidden and locked text
    /// discoverable so readers can locate it without changing visibility.
    pub fn story_entries(&self) -> impl Iterator<Item = StoryEntry> + '_ {
        self.sheets().enumerate().flat_map(move |(page, p)| {
            (0..p.layer_count()).rev().filter_map(move |layer| {
                let ComicObject::Text(_) = p.lettering(layer)?.object() else {
                    return None;
                };
                Some(StoryEntry {
                    document: self.id(),
                    revision: self.version(),
                    page,
                    layer,
                    id: p.info(layer)?.id,
                })
            })
        })
    }
}

impl Engine {
    pub fn focus_story(&mut self, entry: StoryEntry) -> bool {
        entry.text(self.doc()).is_some()
            && (self.doc().page_index() == entry.page || self.switch_page(entry.page))
            && self.select(entry.layer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn story_duplicate_reorder_edit_undo_and_reopen() {
        let mut e = Engine::new(180, 120, 1).unwrap();
        let mut t = TextBlock {
            at: [40., 40.],
            vertical: true,
            content: "同一句".into(),
            ..TextBlock::default()
        };
        let mask = GlyphMask {
            origin: [0, 0],
            size: [2, 2],
            alpha: vec![255; 4],
        };
        assert!(e.put_lettering(None, "T", ComicObject::Text(t.clone()), Some(&mask)));
        assert!(e.add_page(true));
        let stale = e.doc().story_entries().next().unwrap();
        assert!(e.move_page(0));
        assert!(!e.focus_story(stale));
        let rows: Vec<_> = e.doc().story_entries().collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, rows[1].id);
        assert!(e.focus_story(rows[1]));
        assert_eq!(e.doc().page_index(), 1);
        t.content = "只改第二頁".into();
        assert!(e.put_lettering(
            Some(rows[1].id),
            "",
            ComicObject::Text(t.clone()),
            Some(&mask)
        ));
        assert!(!e.focus_story(rows[0]));
        assert!(e.undo());
        assert!(
            e.doc()
                .story_entries()
                .all(|r| r.text(e.doc()).unwrap().content == "同一句")
        );
        assert!(e.redo());
        let path = std::env::temp_dir().join(format!("irism-story-{}.irsp", e.doc().id()));
        e.doc().save(&path).unwrap();
        let loaded = Engine::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let d = loaded.doc();
        let mut rows = d.story_entries();
        assert_eq!(rows.next().unwrap().text(d).unwrap().content, "同一句");
        assert_eq!(rows.next().unwrap().text(d), Some(&t));
        assert!(rows.next().is_none());
    }
}
