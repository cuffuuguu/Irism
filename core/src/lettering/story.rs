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
