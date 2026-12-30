//! Book metadata never modifies the underlying sheets or export numbering.
use crate::*;
mod workflow_kind;
pub use workflow_kind::WorkflowKind;
mod team;
pub use team::{TeamIssue, TeamMerge, TeamPage};
mod spread;
pub use spread::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
mod folio;
pub use folio::{Folio, FolioSettings};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookSettings {
    pub title: String,
    pub first_number: usize,
    pub right_bound: bool,
    pub single_cover: bool,
    #[serde(default, skip_serializing_if = "FolioSettings::is_default")]
    pub folio: FolioSettings,
}
impl Default for BookSettings {
    fn default() -> Self {
        Self {
            title: String::new(),
            first_number: 1,
            right_bound: false,
            single_cover: true,
            folio: FolioSettings::default(),
        }
    }
}
impl BookSettings {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub(crate) fn valid(&self) -> bool {
        (1..=999999).contains(&self.first_number)
            && (1..=999999).contains(&self.folio.start)
            && self.title.chars().count() <= 128
            && !self.title.chars().any(char::is_control)
    }
}
impl Engine {
    pub fn set_book(&mut self, book: BookSettings) -> bool {
        book.valid()
            && self.doc().book != book
            && self.edit(|s| {
                s.book = book;
                true
            })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BookSpread {
    /// Sheet indices in physical left-to-right order, independent of reading order.
    pub slots: [Option<usize>; 2],
    pub first: usize,
    pub previous: Option<usize>,
    pub next: Option<usize>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BookIssue {
    White,
    Size { expected: (usize, usize) },
    DuplicateLabel { original: usize },
    LabelSequence { previous: usize, current: usize },
    MissingLabel,
    UnevenPair { partner: usize },
    Unpaired,
}

impl Snapshot {
    pub fn book(&self) -> &BookSettings {
        &self.book
    }
    pub fn book_number(&self, i: usize) -> Option<usize> {
        (i < self.page_count()).then(|| self.book.first_number + i)
    }
    pub fn book_index(&self, number: usize) -> Option<usize> {
        number
            .checked_sub(self.book.first_number)
            .filter(|&i| i < self.page_count())
    }
    pub fn book_spread(&self, index: usize) -> Option<BookSpread> {
        self.sheet(index)?;
        let offset = usize::from(self.book.single_cover);
        let cover = index < offset;
        let first = if cover {
            0
        } else {
            index - (index - offset) % 2
        };
        let next = if cover { 1 } else { first + 2 };
        let second = (!cover && first + 1 < self.page_count()).then_some(first + 1);
        let mut slots = [Some(first), second];
        if self.book.right_bound {
            slots.reverse();
        }
        Some(BookSpread {
            slots,
            first,
            previous: (first > 0).then(|| first.saturating_sub(2)),
            next: (next < self.page_count()).then_some(next),
        })
    }

    /// Call on a worker. Returning false from progress cancels the check.
    pub fn book_preflight(
        &self,
        mut progress: impl FnMut(usize) -> bool,
    ) -> Option<Vec<(usize, BookIssue)>> {
        let mut issues = Vec::new();
        let mut labels = BTreeMap::new();
        let mut previous_number: Option<usize> = None;
        let mut sizes = BTreeMap::new();
        let start = usize::from(self.book.single_cover);
        for (i, page) in self.sheets().enumerate().skip(start) {
            sizes
                .entry((page.w, page.h))
                .or_insert((0usize, std::cmp::Reverse(i)))
                .0 += 1;
        }
        let usual = sizes.into_iter().max_by_key(|x| x.1).map(|x| x.0);
        let mut tile = vec![0; BYTES];
        for (i, page) in self.sheets().enumerate() {
            if !progress(i) {
                return None;
            }
            let name = page.label().trim();
            let numeric = name.parse::<usize>().ok();
            if let (Some(previous), Some(current)) = (previous_number, numeric)
                && current != previous
                && previous.checked_add(1) != Some(current)
            {
                issues.push((i, BookIssue::LabelSequence { previous, current }));
            }
            previous_number = numeric;
            if name.is_empty() {
                issues.push((i, BookIssue::MissingLabel));
            } else if let Some(&original) = labels.get(name) {
                issues.push((i, BookIssue::DuplicateLabel { original }));
            } else {
                labels.insert(name, i);
            }
            if i >= start {
                if let Some(expected) = usual
                    && expected != (page.w, page.h)
                {
                    issues.push((i, BookIssue::Size { expected }));
                }
                if (i - start).is_multiple_of(2) {
                    match self.sheet(i + 1) {
                        Some(other) if (other.w, other.h) != (page.w, page.h) => {
                            issues.push((i, BookIssue::UnevenPair { partner: i + 1 }))
                        }
                        None => issues.push((i, BookIssue::Unpaired)),
                        _ => {}
                    }
                }
            }
            let keys: BTreeSet<_> = page
                .layers
                .iter()
                .filter(|l| !l.hidden && l.role == Role::Artwork && l.kind != Kind::Scene)
                .flat_map(|l| l.tiles.keys().copied())
                .collect();
            let mut white = true;
            for (j, k) in keys.into_iter().enumerate() {
                if j % 32 == 0 && !progress(i) {
                    return None;
                }
                page.compose(k, &mut tile, Some([255; 3]), View::EXPORT);
                let w = (page.w - k as usize % page.cols() * SIDE).min(SIDE);
                let h = (page.h - k as usize / page.cols() * SIDE).min(SIDE);
                if tile
                    .as_chunks::<{ 4 * SIDE }>()
                    .0
                    .iter()
                    .take(h)
                    .any(|row| row[..4 * w].iter().any(|&v| v != 255))
                {
                    white = false;
                    break;
                }
            }
            if white {
                issues.push((i, BookIssue::White));
            }
        }
        Some(issues)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn book_settings_and_old_defaults_roundtrip() {
        let mut e = Engine::new(7, 4, 1).unwrap();
        assert!(
            Engine::decode(&e.doc().encode())
                .unwrap()
                .doc()
                .book()
                .is_default()
        );
        let book = BookSettings {
            title: "海の章".into(),
            first_number: 101,
            right_bound: true,
            single_cover: false,
            ..Default::default()
        };
        assert!(e.set_book(book.clone()));
        assert_eq!(
            Engine::decode(&e.doc().encode()).unwrap().doc().book(),
            &book
        );
        assert!(!e.set_book(BookSettings {
            first_number: 0,
            ..book.clone()
        }));
        assert!(!e.set_book(BookSettings {
            title: "X".repeat(129),
            ..book
        }));
        assert!(e.undo());
        assert!(e.doc().book().is_default());
    }
    #[test]
    fn book_order_cover_and_single_undo() {
        let mut e = Engine::new(4, 5, 1).unwrap();
        for _ in 0..3 {
            assert!(e.add_page(false));
        }
        assert!(e.set_book(BookSettings {
            first_number: 22,
            right_bound: true,
            ..Default::default()
        }));
        let d = e.doc();
        assert_eq!(d.book_index(21), None);
        assert_eq!(d.book_index(25), Some(3));
        assert_eq!(d.book_number(4), None);
        assert_eq!(d.book_spread(0).unwrap().next, Some(1));
        assert_eq!(d.book_spread(2).unwrap().slots, [Some(2), Some(1)]);
        assert_eq!(d.book_spread(3).unwrap().previous, Some(1));
        assert!(e.set_book(BookSettings {
            single_cover: false,
            ..Default::default()
        }));
        assert_eq!(e.doc().book_spread(3).unwrap().slots, [Some(2), Some(3)]);
        assert!(e.insert_blank_before());
        assert_eq!(e.doc().page_index(), 3);
        assert_eq!(e.doc().sheet(4).unwrap().label(), "4");
        assert!(e.undo());
        assert_eq!(e.doc().label(), "4");
    }
    #[test]
    fn preflight_ignores_masked_content_and_white_pixels() {
        let mut e = Engine::from_rgba(1, 1, &[255; 4]).unwrap();
        assert_eq!(
            e.doc().book_preflight(|_| true).unwrap(),
            vec![(0, BookIssue::White)]
        );
        e = Engine::from_rgba(1, 1, &[0, 0, 0, 255]).unwrap();
        assert!(e.add_mask(true));
        assert_eq!(
            e.doc().book_preflight(|_| true).unwrap(),
            vec![(0, BookIssue::White)]
        );
        assert!(e.mask_enabled(false));
        assert!(e.doc().book_preflight(|_| true).unwrap().is_empty());
    }
    #[test]
    fn book_checks_printed_content_and_pairs() {
        let mut e = Engine::from_rgba(1, 1, &[1, 1, 1, 255]).unwrap();
        assert!(e.add_sized_page(3, 4));
        assert!(e.add_sized_page(3, 5));
        assert!(e.rename_page("2"));
        assert!(e.add_sized_page(3, 4));
        let issues = e.doc().book_preflight(|_| true).unwrap();
        assert!(!issues.iter().any(|x| x.0 == 0));
        assert!(issues.contains(&(1, BookIssue::White)));
        assert!(issues.contains(&(1, BookIssue::UnevenPair { partner: 2 })));
        assert!(issues.contains(&(2, BookIssue::Size { expected: (3, 4) })));
        assert!(issues.contains(&(2, BookIssue::DuplicateLabel { original: 1 })));
        assert!(issues.contains(&(
            3,
            BookIssue::LabelSequence {
                previous: 2,
                current: 4
            }
        )));
        assert!(issues.contains(&(3, BookIssue::Unpaired)));
        assert!(e.doc().book_preflight(|_| false).is_none());
    }
}
