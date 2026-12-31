//! Resolve the requested targets once. An unsupported descendant invalidates
//! the operation before any displacement is sampled or preview tile allocated.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiquifyIssue {
    Busy,
    QuickMask,
    Target,
    Hidden(usize),
    Locked(usize),
    PositionLocked(usize),
    AlphaLocked(usize),
    Unsupported(usize),
    MultipleMasks(usize),
    DisabledMask(usize),
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Channel {
    Paint(usize),
    Mask(usize),
}

impl Channel {
    pub(super) fn matches(self, src: &Snapshot, live: &Snapshot) -> bool {
        match self {
            Self::Paint(i) => std::ptr::eq(&*src.layers[i].tiles, &*live.layers[i].tiles),
            Self::Mask(i) => std::ptr::eq(&*src.layers[i].mask, &*live.layers[i].mask),
        }
    }

    pub(super) fn changed(self, src: &Snapshot, preview: &Snapshot) -> bool {
        match self {
            Self::Paint(i) => src.layers[i].tiles != preview.layers[i].tiles,
            Self::Mask(i) => src.layers[i].mask != preview.layers[i].mask,
        }
    }

    pub(super) fn copy(self, preview: &Snapshot, doc: &mut Snapshot) {
        match self {
            Self::Paint(i) => doc.layers[i].tiles = preview.layers[i].tiles.clone(),
            Self::Mask(i) => doc.layers[i].mask = preview.layers[i].mask.clone(),
        }
    }
}

pub(super) struct Targets {
    pub selected: Vec<usize>,
    pub target: Target,
    pub channels: Vec<Channel>,
    pub paints: usize,
    pub masks: usize,
}

impl Targets {
    pub(super) fn resolve(work: &Studio) -> Result<Self, LiquifyIssue> {
        use LiquifyIssue as Issue;
        if work.e.quick_mask() {
            return Err(Issue::QuickMask);
        }
        if work.busy() {
            return Err(Issue::Busy);
        }
        let target = work.e.target();
        if !matches!(target, Target::Pixels | Target::Mask) {
            return Err(Issue::Target);
        }
        let doc = work.doc();
        let selected = work.e.selected_layers();
        // Match Move and Transform. A linked mask thumbnail still targets
        // the artwork. A detached mask can be edited by itself.
        let only_mask = work.e.independent_mask();
        if target == Target::Mask && doc.current().mask_unlinked && !only_mask {
            return Err(Issue::MultipleMasks(doc.active));
        }
        let mut channels = Vec::new();
        let mut paints = 0;
        let mut masks = 0;
        let mut populated = false;
        // Walk from the highest selected row. A selected folder subsumes its
        // descendants, including any explicitly selected children.
        let mut end = doc.layer_count();
        for &row in selected.iter().rev() {
            if row >= end {
                continue;
            }
            // An explicitly targeted folder mask is one channel of its own.
            let first = if only_mask { row } else { doc.start(row) };
            end = first;
            for i in (first..=row).rev() {
                let layer = &doc.layers[i];
                // Report the owning folder when a child inherits a lock.
                let blocker = |blocked: fn(&LayerInfo) -> bool| {
                    doc.chain(i)
                        .and_then(|chain| chain.into_iter().find(|&j| blocked(&doc.layers[j].info)))
                        .unwrap_or(i)
                };
                if !doc.visible(i) {
                    return Err(Issue::Hidden(blocker(|l| l.hidden)));
                }
                if !doc.unlocked(i) {
                    return Err(Issue::Locked(blocker(|l| l.locked)));
                }
                if doc.position_locked(i) {
                    return Err(Issue::PositionLocked(blocker(|l| l.position_locked)));
                }
                if only_mask {
                    if !layer.mask_enabled {
                        return Err(Issue::DisabledMask(i));
                    }
                } else {
                    match layer.kind {
                        Kind::Paint if !layer.extra.selection_layer && !layer.extra.has_pigment => {
                            if layer.alpha_lock {
                                return Err(Issue::AlphaLocked(i));
                            }
                            paints += 1;
                            populated |= !layer.tiles.is_empty();
                            channels.push(Channel::Paint(i));
                        }
                        Kind::Group => {}
                        _ => return Err(Issue::Unsupported(i)),
                    }
                }
                if layer.info.mask && (only_mask || !layer.mask_unlinked) {
                    masks += 1;
                    populated |= !layer.mask.is_empty();
                    channels.push(Channel::Mask(i));
                }
            }
        }
        if !populated {
            return Err(Issue::Empty);
        }
        Ok(Self {
            selected,
            target,
            channels,
            paints,
            masks,
        })
    }
}
