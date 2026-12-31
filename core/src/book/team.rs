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
