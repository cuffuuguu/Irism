//! Semantic document edits. Menu strings, platform command numbers, transient
//! gestures, preferences and status messages stay with their respective hosts.
use crate::{
    Blend, Clipboard, Combine, Engine, Kind, Lang, LayerFlag, LayerOrder, Rgb, Rgba, SIDE,
    SampleOptions, Selection, SelectionEdge, Target, Transform, TransformFilter,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// Desktop layer commands may cover a multi-selection. A command from the
/// compact palette refers to one row and must not silently delete a subtree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Selected,
    Active,
}

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Undo,
    Redo,
    Clear,
    Fill(Rgba),
    ClearOutside,
    FillOutside(Rgba),
    ColourLines(Rgb),
    LuminanceToOpacity,
    SelectAll,
    Deselect,
    Reselect,
    InvertSelection,
    SelectCoverage(Combine),
    SelectColour {
        colour: Rgb,
        tolerance: u8,
        source: SampleOptions,
        mode: Combine,
    },
    RestoreSelection,
    Refine(SelectionEdge, usize),
    StrokeSelection(usize, Rgba),
    SelectLayer(usize),
    NewLayer(Lang),
    Duplicate,
    Remove,
    Order(LayerOrder),
    ToggleVisibility,
    ToggleLock,
    ToggleAlphaLock,
    ToggleReference,
    ToggleClipping,
    Opacity(u8),
    Blend(Blend),
    Through,
    Flip(Axis, TransformFilter),
    Transform {
        offset: [f64; 2],
        scale: [f64; 2],
        degrees: f64,
        filter: TransformFilter,
    },
}

impl Command {
    /// Apply to the Studio layer selection. The Studio retains ownership of
    /// mode transitions, its clipboard and the final localized status.
    pub fn apply(self, engine: &mut Engine) -> bool {
        self.execute(engine, Scope::Selected)
    }

    /// Compact inspectors prohibit edits while the mask preview is active.
    pub fn apply_active(self, engine: &mut Engine) -> bool {
        if engine.is_drawing() || engine.quick_mask() {
            return false;
        }
        self.execute(engine, Scope::Active)
    }

    fn execute(self, e: &mut Engine, scope: Scope) -> bool {
        let p = e.doc();
        let row = p.active();
        let layer = p.current();
        let active = scope == Scope::Active;
        match self {
            Self::Undo => e.undo(),
            Self::Redo => e.redo(),
            Self::Clear => e.clear_layer(),
            Self::Fill(rgba) => e.fill(rgba),
            Self::ClearOutside => e.clear_outside(),
            Self::FillOutside(rgba) => e.fill_outside(rgba),
            Self::ColourLines(rgb) => e.line_to_foreground(rgb),
            Self::LuminanceToOpacity => e.luminance_to_opacity(),
            Self::SelectAll => {
                e.select_all();
                true
            }
            Self::Deselect => {
                e.deselect();
                true
            }
            Self::Reselect => e.reselect(),
            // The compact tool also permits selecting the complement of an
            // empty mask. Studio's existing menu only inverts a selection.
            Self::InvertSelection => (active || e.selection().is_some()) && e.invert_selection(),
            Self::SelectCoverage(mode) => e.select_layer_coverage(mode),
            Self::SelectColour {
                colour,
                tolerance,
                source,
                mode,
            } => e.select_color_range_from(colour, tolerance, source, mode),
            Self::RestoreSelection => p
                .saved_selection_id()
                .is_some_and(|id| e.restore_selection(id)),
            Self::Refine(edge, radius) => e.refine_selection(edge, radius),
            Self::StrokeSelection(width, rgba) => e.stroke_selection(width, rgba),
            Self::SelectLayer(i) => e.select(i),
            Self::NewLayer(lang) => {
                let name = lang.text("圖層", "レイヤー", "Layer");
                e.add_layer(&format!("{name} {}", p.page.next))
            }
            Self::Duplicate if active => p.parent_unlocked(row) && e.duplicate(),
            Self::Duplicate => e.duplicate_selected(),
            Self::Remove if active => {
                p.start(row) == row && p.cleanup_block(row).1 == row && e.remove_layer()
            }
            Self::Remove => e.remove_selected_layers(),
            Self::Order(order @ (LayerOrder::Up | LayerOrder::Down)) if active => {
                p.unlocked(row) && e.move_layer(order == LayerOrder::Up)
            }
            Self::Order(order) => e.order_layers(order),
            Self::ToggleVisibility if active => e.toggle(),
            Self::ToggleVisibility => e.set_layer_flag(LayerFlag::Hidden(!layer.hidden)),
            Self::ToggleLock if active => p.parent_unlocked(row) && e.lock(!layer.locked),
            Self::ToggleLock => e.set_layer_flag(LayerFlag::Lock(!layer.locked)),
            Self::ToggleAlphaLock if active => p.unlocked(row) && e.alpha_lock(!layer.alpha_lock),
            Self::ToggleAlphaLock => e.set_layer_flag(LayerFlag::Alpha(!layer.alpha_lock)),
            Self::ToggleReference => {
                let marked = if active {
                    e.is_sample_reference(row)
                } else {
                    e.selected_layers()
                        .iter()
                        .all(|&i| e.is_sample_reference(i))
                };
                e.set_sample_reference(!marked)
            }
            Self::ToggleClipping => {
                (active || e.selected_layers().len() == 1) && e.clipping(!layer.clip)
            }
            Self::Opacity(value) if active => p.unlocked(row) && e.opacity(value),
            Self::Opacity(value) => e.set_layer_flag(LayerFlag::Opacity(value)),
            Self::Blend(mode) if active => {
                let index = super::blend_index(layer.kind, mode, false);
                super::set_layer_blend(e, index)
            }
            Self::Blend(mode) => e.set_layer_flag(LayerFlag::Blend(mode)),
            Self::Through => e.enable_pass_through(),
            Self::Flip(axis, filter) => {
                let scale = match axis {
                    Axis::Horizontal => [-1., 1.],
                    Axis::Vertical => [1., -1.],
                };
                Self::Transform {
                    offset: [0.; 2],
                    scale,
                    degrees: 0.,
                    filter,
                }
                .execute(e, scope)
            }
            Self::Transform {
                offset,
                scale,
                degrees,
                filter,
            } => {
                if active && e.target() != Target::Pixels && !e.independent_mask() {
                    return false;
                }
                if !e.can_transform() {
                    return false;
                }
                let [l, t, r, b] = active_bounds(e);
                let pivot = [(l + r) as f64 * 0.5, (t + b) as f64 * 0.5];
                e.transform_filtered(Transform::around(pivot, offset, scale, degrees), filter)
            }
        }
    }
}

/// The clipboard is session-local, never part of the document or its history.
/// Desktop cut has always copied first even if clearing a locked layer fails.
/// Compact clients keep the previous clipboard on failure and cannot remove
/// out-of-canvas pixels which are absent from the copied rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardCommand {
    Copy,
    CopyMerged,
    Cut,
    Paste,
    Forget,
}

impl ClipboardCommand {
    pub fn apply(self, engine: &mut Engine, clipboard: &mut Option<Clipboard>) -> bool {
        self.execute(engine, clipboard, Scope::Selected)
    }

    pub fn apply_active(self, engine: &mut Engine, clipboard: &mut Option<Clipboard>) -> bool {
        if engine.is_drawing() || engine.quick_mask() {
            return false;
        }
        self.execute(engine, clipboard, Scope::Active)
    }

    fn execute(self, e: &mut Engine, clipboard: &mut Option<Clipboard>, scope: Scope) -> bool {
        match self {
            Self::Paste => return clipboard.as_ref().is_some_and(|c| e.paste(c)),
            Self::Forget => return clipboard.take().is_some(),
            _ => {}
        }
        let merged = self == Self::CopyMerged;
        let cut = self == Self::Cut;
        let p = e.doc();
        let row = p.active();
        if scope == Scope::Active {
            if !merged && e.target() != Target::Pixels {
                return false;
            }
            if cut
                && (!p.editable(row)
                    || p.current().alpha_lock
                    || p.current().kind != Kind::Paint
                    || p.layers[row].extra.has_pigment
                    || p.is_selection_layer(row))
            {
                return false;
            }
        }
        let Some(clip) = e.copy(merged) else {
            return false;
        };
        if scope == Scope::Active && cut {
            let area = e
                .selection()
                .cloned()
                .or_else(|| Selection::rect([0, 0, p.width(), p.height()]));
            if area.is_none() || !e.clear_selection(area) {
                return false;
            }
        }
        *clipboard = Some(clip);
        !cut || scope == Scope::Active || Command::Clear.apply(e)
    }
}

/// Core C ABI commands. End and cancel depend on input history and remain in
/// the session adapter. Keep undo/redo semantics for existing non-editor hosts.
pub fn basic(e: &mut Engine, op: u32, arg: usize) -> bool {
    let edit = match op {
        2 => Command::Undo,
        3 => Command::Redo,
        4 => Command::SelectLayer(arg),
        5 => Command::ToggleVisibility,
        6 => Command::Clear,
        _ => return false,
    };
    edit.execute(e, Scope::Active)
}

/// The transform box encloses the selection, an independent mask or ink on
/// the active layers. Read only populated tiles, including linked pigments.
pub fn active_bounds(e: &Engine) -> [usize; 4] {
    if let Some(selection) = e.selection() {
        return selection.bounds();
    }
    if let Some(mask) = e.mask_bounds() {
        return mask;
    }
    let p = e.doc();
    let mut rect = [p.width(), p.height(), 0, 0];
    for row in e.transform_rows() {
        for (&key, tile) in p.layers[row].tint_input().iter() {
            let x = key as usize % p.cols() * SIDE;
            let y = key as usize / p.cols() * SIDE;
            for (i, rgba) in tile.as_chunks::<4>().0.iter().enumerate() {
                if rgba[3] != 0 {
                    rect[0] = rect[0].min(x + i % SIDE);
                    rect[1] = rect[1].min(y + i / SIDE);
                    rect[2] = rect[2].max(x + i % SIDE + 1);
                    rect[3] = rect[3].max(y + i / SIDE + 1);
                }
            }
        }
    }
    if rect[2] == 0 {
        [0, 0, p.width(), p.height()]
    } else {
        rect
    }
}
