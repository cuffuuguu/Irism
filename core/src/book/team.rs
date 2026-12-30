//! Three-way page merge for independently edited native copies.
//! The master and both inputs stay immutable, even when the merge fails.
use crate::*;
use std::{
    fs::File,
    io::{self, Write},
    path::Path,
    sync::Arc,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamIssue {
    DifferentMaster,
    OlderCopy,
    PageStructure,
    Settings,
    PageLimit,
    TileLimit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamPage {
    Unchanged,
    A,
    B,
    Identical,
    /// Zero-based index of the additional B page. A keeps the original slot.
    Conflict {
        alternate: usize,
    },
}

#[derive(Debug)]
pub struct TeamMerge {
    merged: Snapshot,
    decisions: Vec<TeamPage>,
}

// Compare the editable content, not just a flattened image or a CRC.
// Selecting a layer or moving the page cursor is not an artwork change.
fn same_page(a: &Page, b: &Page) -> bool {
    a.w == b.w
        && a.h == b.h
        && a.label == b.label
        && a.comps == b.comps
        && a.layers.len() == b.layers.len()
        && a.layers.iter().zip(&b.layers).all(|(l, r)| {
            l.info == r.info
                && l.extra == r.extra
                && l.tiles.iter().eq(r.tiles.iter())
                && l.mask.iter().eq(r.mask.iter())
                && l.guard.iter().eq(r.guard.iter())
                && l.divider.iter().eq(r.divider.iter())
                && l.pigment.iter().eq(r.pigment.iter())
        })
}

// A native page has no persistent ID. Match by position and reject moves
// visible in the original labels rather than misapplying a neighbouring edit.
fn check_branch(base: &Snapshot, branch: &Snapshot) -> Result<(), TeamIssue> {
    if branch.id() != base.id() {
        return Err(TeamIssue::DifferentMaster);
    }
    if branch.version() < base.version() {
        return Err(TeamIssue::OlderCopy);
    }
    if base.page_count() != branch.page_count() {
        return Err(TeamIssue::PageStructure);
    }
    for (source, copy) in base.sheets().zip(branch.sheets()) {
        if copy.label() != source.label() && base.sheets().any(|p| p.label() == copy.label()) {
            return Err(TeamIssue::PageStructure);
        }
    }
    // Reinterpreting pixels under another working profile would silently
    // change colours in the pages taken from the other branch.
    if branch.rgb_profile != base.rgb_profile || branch.proof_profile != base.proof_profile {
        return Err(TeamIssue::Settings);
    }
    Ok(())
}

fn setting<T: PartialEq + Clone>(base: &T, a: &T, b: &T) -> Result<T, TeamIssue> {
    if a == base {
        Ok(b.clone())
    } else if b == base || a == b {
        Ok(a.clone())
    } else {
        Err(TeamIssue::Settings)
    }
}

fn conflict_page(page: &Page, source: char, number: usize) -> Page {
    let mut page = page.clone();
    let prefix = format!("[{source} {number}] ");
    let end = page
        .label
        .floor_char_boundary((1024 - prefix.len()).min(page.label.len()));
    page.label = format!("{prefix}{}", &page.label[..end]);
    page
}

impl TeamMerge {
    /// Results are indexed by the original physical page, never by the
    /// active sheet or the current printed page number.
    pub fn compare(base: &Snapshot, a: &Snapshot, b: &Snapshot) -> Result<Self, TeamIssue> {
        check_branch(base, a)?;
        check_branch(base, b)?;
        let book = setting(&base.book, &a.book, &b.book)?;
        let settings = setting(&base.settings, &a.settings, &b.settings)?;
        let count = base.page_count();
        let mut pages = Vec::with_capacity(count);
        let mut extras = Vec::new();
        let mut decisions = Vec::with_capacity(count);
        for (i, ((master, left), right)) in
            base.sheets().zip(a.sheets()).zip(b.sheets()).enumerate()
        {
            let (page, decision) = match (same_page(master, left), same_page(master, right)) {
                (true, true) => (master.clone(), TeamPage::Unchanged),
                (false, true) => (left.clone(), TeamPage::A),
                (true, false) => (right.clone(), TeamPage::B),
                (false, false) if same_page(left, right) => (left.clone(), TeamPage::Identical),
                (false, false) => {
                    let alternate = count + extras.len();
                    if alternate >= MAX_PAGES {
                        return Err(TeamIssue::PageLimit);
                    }
                    let number = base.book.first_number + i;
                    extras.push(Arc::new(conflict_page(right, 'B', number)));
                    (
                        conflict_page(left, 'A', number),
                        TeamPage::Conflict { alternate },
                    )
                }
            };
            pages.push(Arc::new(page));
            decisions.push(decision);
        }
        pages.extend(extras);
        // A fresh project ID keeps recovery and subsequent saves independent.
        let mut merged = Snapshot::fresh(Arc::unwrap_or_clone(pages.remove(a.page_index())));
        merged.index = a.page_index();
        merged.others = pages;
        merged.book = book;
        merged.workflow = setting(&base.workflow, &a.workflow, &b.workflow)?;
        merged.settings = settings;
        merged.rgb_profile = base.rgb_profile.clone();
        merged.proof_profile = base.proof_profile.clone();
        if merged.total_tiles() > MAX_TILES {
            return Err(TeamIssue::TileLimit);
        }
        Ok(Self { merged, decisions })
    }
    pub fn result(&self) -> &Snapshot {
        &self.merged
    }
    pub fn pages(&self) -> &[TeamPage] {
        &self.decisions
    }

    /// Encode before creating the destination. Exclusive creation protects
    /// the master, both copies and any unrelated existing file, even on races.
    pub fn save_new(&self, path: &Path) -> io::Result<()> {
        let bytes = self.merged.try_encode()?;
        let mut file = File::create_new(path)?;
        let result = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        if result.is_err() {
            let _ = std::fs::remove_file(path);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn master() -> Engine {
        let mut e = Engine::new(8, 12, 2).unwrap();
        assert!(e.add_sized_page(12, 8));
        assert!(e.add_sized_page(16, 16));
        assert!(e.switch_page(0));
        e
    }
    fn branch(e: &Engine) -> Engine {
        Engine::decode(&e.doc().encode()).unwrap()
    }

    #[test]
    fn disjoint_page_edits_survive_and_identical_edits_are_not_duplicated() {
        let original = master();
        let mut a = branch(&original);
        let mut b = branch(&original);
        assert!(a.place_rgba("red", 1, 1, &[250, 10, 10, 255], 1, 2));
        assert!(b.switch_page(1));
        assert!(b.place_rgba("blue", 1, 1, &[0, 0, 230, 255], 3, 4));
        for e in [&mut a, &mut b] {
            assert!(e.switch_page(2));
            assert!(e.rename_page("共同修改"));
        }
        let plan = TeamMerge::compare(original.doc(), a.doc(), b.doc()).unwrap();
        assert_eq!(
            plan.pages(),
            &[TeamPage::A, TeamPage::B, TeamPage::Identical]
        );
        let copy = Engine::decode(&plan.result().encode()).unwrap();
        let merged = copy.doc();
        assert_ne!(merged.id(), original.doc().id());
        assert_eq!(merged.page_count(), 3);
        assert_eq!(merged.page_index(), 2);
        assert_eq!(merged.sheet(0).unwrap().pixel(1, 1, 2), [250, 10, 10, 255]);
        assert_eq!(merged.sheet(1).unwrap().pixel(1, 3, 4), [0, 0, 230, 255]);
        assert_eq!(merged.sheet(2).unwrap().label(), "共同修改");
        assert_eq!(original.doc().sheet(0).unwrap().layer_count(), 2);
    }

    #[test]
    fn conflicts_keep_both_editable_pages_and_save_never_replaces_an_input() {
        let original = master();
        let mut a = branch(&original);
        let mut b = branch(&original);
        for (e, red) in [(&mut a, 12), (&mut b, 201)] {
            assert!(e.switch_page(1));
            assert!(e.place_rgba("ink", 1, 1, &[red, 33, 65, 255], 1, 2));
            assert!(e.add_mask(true));
        }
        let before = [original.doc().encode(), a.doc().encode(), b.doc().encode()];
        let plan = TeamMerge::compare(original.doc(), a.doc(), b.doc()).unwrap();
        assert_eq!(plan.pages()[1], TeamPage::Conflict { alternate: 3 });
        let path = std::env::temp_dir().join(format!("irism-merge-{}.irsp", plan.result().id()));
        plan.save_new(&path).unwrap();
        let saved = Engine::open(&path).unwrap();
        for (index, tag, red) in [(1, "[A 2]", 12), (3, "[B 2]", 201)] {
            let page = saved.doc().sheet(index).unwrap();
            assert!(page.label().starts_with(tag));
            assert_eq!(page.pixel(1, 1, 2), [red, 33, 65, 255]);
            assert_eq!(page.mask_at(1, 1, 2), 0);
        }
        assert_eq!(saved.doc().sheet(2).unwrap().label(), "3");
        let bytes = std::fs::read(&path).unwrap();
        let other = TeamMerge::compare(original.doc(), b.doc(), a.doc()).unwrap();
        assert_eq!(
            other.save_new(&path).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        std::fs::remove_file(path).unwrap();
        assert_eq!(
            before,
            [original.doc().encode(), a.doc().encode(), b.doc().encode()]
        );
    }

    #[test]
    fn view_state_is_ignored_but_hidden_channels_and_visibility_sets_count() {
        let original = master();
        let mut a = branch(&original);
        let mut b = branch(&original);
        assert!(a.select(1));
        assert!(b.switch_page(2));
        let plan = TeamMerge::compare(original.doc(), a.doc(), b.doc()).unwrap();
        assert_eq!(plan.pages(), &[TeamPage::Unchanged; 3]);
        a.save_layer_comp(&[0], "Lettered").unwrap();
        b.save_layer_comp(&[0], "Textless").unwrap();
        let plan = TeamMerge::compare(original.doc(), a.doc(), b.doc()).unwrap();
        assert_eq!(plan.pages()[0], TeamPage::Conflict { alternate: 3 });
        let mut edited = original.doc().page.clone();
        edited.layers[0].guard.set(1, 0, 0, [123], 0);
        assert!(!same_page(original.doc(), &edited));
        let mut edited = original.doc().page.clone();
        edited.layers[0].divider.set(1, 0, 0, [122], 0);
        assert!(!same_page(original.doc(), &edited));
    }

    #[test]
    fn refuses_mismatched_books_structure_settings_and_capacity() {
        let original = master();
        let mut a = branch(&original);
        let mut b = branch(&original);
        let issue = |a: &Engine, b: &Engine| {
            TeamMerge::compare(original.doc(), a.doc(), b.doc()).unwrap_err()
        };
        assert_eq!(issue(&master(), &b), TeamIssue::DifferentMaster);
        assert!(a.move_page(2));
        assert_eq!(issue(&a, &b), TeamIssue::PageStructure);
        assert!(a.undo());
        assert!(a.add_page(false));
        assert_eq!(issue(&a, &b), TeamIssue::PageStructure);
        assert!(a.undo());
        assert!(a.dpi(240));
        assert!(b.dpi(600));
        assert_eq!(issue(&a, &b), TeamIssue::Settings);
        let mut full = Engine::new(1, 1, 1).unwrap();
        for _ in 1..MAX_PAGES {
            assert!(full.add_page(false));
        }
        let mut a = branch(&full);
        let mut b = branch(&full);
        assert!(a.rename("A"));
        assert!(b.rename("B"));
        assert_eq!(
            TeamMerge::compare(full.doc(), a.doc(), b.doc()).unwrap_err(),
            TeamIssue::PageLimit
        );
    }
}
