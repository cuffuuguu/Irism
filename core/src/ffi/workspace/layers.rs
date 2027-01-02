//! Editing commands for the compact workspace. The session retains only
//! detached clipboard pixels. Every artwork edit goes through Engine history.
use super::Session;
use crate::workbench::commands::{ClipboardCommand, Command};
use crate::*;

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let e = &s.engine;
    let p = e.doc();
    let layer = p.current();
    match field {
        200 => u32::from(layer.kind == Kind::Group),
        201 => u32::from(layer.parent.is_some()),
        208 => u32::from(layer.position_locked),
        210 => u32::from(layer.mask),
        212 => u32::from(e.target() == Target::Mask),
        213 => u32::from(layer.mask && layer.mask_enabled),
        214 => u32::from(layer.mask && !layer.mask_unlinked),
        220 => u32::from(e.can_reselect()),
        227 => u32::from(p.saved_selection_id().is_some()),
        233 => u32::from(s.workspace.clipboard.is_some()),
        239 => u32::from(layer.role == Role::Guide),
        240 => p.page_index() as u32,
        241 => p.page_count() as u32,
        246 => u32::from(p.settings().dpi),
        _ => 0,
    }
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    if s.workspace.busy()
        || s.contact.active().is_some()
        || s.engine.is_drawing()
        || s.engine.quick_mask()
        || text.len() > 1024
        || text.contains('\0')
    {
        return false;
    }
    let mode = match s.workspace.combine {
        0 => Combine::Replace,
        1 => Combine::Add,
        2 => Combine::Subtract,
        3 => Combine::Intersect,
        _ => return false,
    };
    let rgb = super::rgb(s.wheel.value(0));
    let [r, g, b] = rgb;
    let ink = [r, g, b, 255];
    let e = &mut s.engine;
    let p = e.doc();
    let row = p.active();
    let layer = p.current();
    let editable = p.unlocked(row);
    let name = text.trim();
    let group = if name.is_empty() { "Folder" } else { name };
    match op {
        200 => editable && name != layer.name && e.rename(name),
        201 => editable && e.group_selected(group),
        202 => e.ungroup(),
        203 => e.add_empty_group(group),
        204 => editable && e.move_out(),
        205 => {
            let Some(target) = p.info(arg as usize) else {
                return false;
            };
            editable
                && target.kind == Kind::Group
                && p.unlocked(arg as usize)
                && e.move_into(target.id)
        }
        206 => e.combine_layers(LayerMerge::Down, "Merged"),
        207 => e.combine_layers(LayerMerge::Stamp, "Visible"),
        208 => editable && e.set_layer_flag(LayerFlag::LockPosition(!layer.position_locked)),
        209 => e.add_colour_layer(rgb),
        210 | 211 => e.add_mask(op == 211),
        212 if layer.mask => {
            if e.target() == Target::Mask {
                e.set_target(Target::Pixels)
            } else {
                e.set_target(Target::Mask)
            }
        }
        213 => e.mask_enabled(!layer.mask_enabled),
        214 => e.link_mask(layer.mask_unlinked),
        215 => e.invert_layer_mask(),
        216 => e.select_layer_mask(mode),
        217 | 218 => e.remove_mask(op == 217),
        219 => Command::SelectCoverage(mode).apply_active(e),
        220 => Command::Reselect.apply_active(e),
        221 => Command::Refine(SelectionEdge::Smooth, arg as usize).apply_active(e),
        222 => Command::Refine(SelectionEdge::Border, arg as usize).apply_active(e),
        223 => Command::StrokeSelection(arg as usize, ink).apply_active(e),
        224 => Command::ClearOutside.apply_active(e),
        225 => Command::FillOutside(ink).apply_active(e),
        226 => e.save_selection(if name.is_empty() { "Selection" } else { name }),
        227 => Command::RestoreSelection.apply_active(e),
        228 => {
            e.selection().is_some()
                && matches!(e.target(), Target::Pixels | Target::Mask)
                && Command::Clear.apply_active(e)
        }
        229 => {
            let source = match s.workspace.source {
                0 => SampleSource::Current,
                1 => SampleSource::Visible,
                2 => SampleSource::Reference,
                3 => SampleSource::Selected,
                4 => SampleSource::Folder,
                _ => return false,
            };
            Command::SelectColour {
                colour: rgb,
                tolerance: s.workspace.tolerance,
                source: source.into(),
                mode,
            }
            .apply_active(e)
        }
        230..=232 => {
            let operation = match op {
                230 => ClipboardCommand::Copy,
                231 => ClipboardCommand::CopyMerged,
                _ => ClipboardCommand::Cut,
            };
            let profile = p.rgb_profile.clone();
            if operation.apply_active(e, &mut s.workspace.clipboard) {
                s.workspace.clip_profile = profile;
                true
            } else {
                false
            }
        }
        233 => super::stack::paste(e, s.workspace.clipboard.as_ref(), &s.workspace.clip_profile),
        234 => {
            s.workspace.clip_profile = Default::default();
            ClipboardCommand::Forget.apply_active(e, &mut s.workspace.clipboard)
        }
        235 => Command::ColourLines(rgb).apply_active(e),
        236 => Command::LuminanceToOpacity.apply_active(e),
        237 | 238 => {
            editable
                && e.order_layers(if op == 237 {
                    LayerOrder::Front
                } else {
                    LayerOrder::Back
                })
        }
        239 if editable && !p.is_selection_layer(row) => match layer.role {
            Role::Guide => e.role(Role::Artwork),
            Role::Artwork => e.role(Role::Guide),
            _ => false,
        },
        240..=244 | 247 => {
            // A page switch itself is not an edit. Reserve the next frame before
            // mutating the engine, including deletion of the last page.
            if cfg!(target_os = "android")
                && matches!(op, 241 | 242 | 247)
                && p.page_count() >= super::limits::mobile().pages()
            {
                return false;
            }
            let target = match op {
                240 => arg as usize,
                243 if p.page_count() > 1 => {
                    if p.page_index() + 1 == p.page_count() {
                        p.page_index() - 1
                    } else {
                        p.page_index() + 1
                    }
                }
                _ => p.page_index(),
            };
            let Some(sheet) = p.sheet(target) else {
                return false;
            };
            let size = sheet.width() * sheet.height() * 4;
            if size > 96_000_000 * 4
                || s.view
                    .try_reserve_exact(size.saturating_sub(s.view.len()))
                    .is_err()
            {
                return false;
            }
            let changed = match op {
                240 => e.switch_page(arg as usize),
                241 | 242 => e.add_page(op == 242),
                243 => e.remove_page(),
                244 => e.move_page(arg as usize),
                247 => e.insert_blank_before(),
                _ => false,
            };
            if changed {
                s.view.resize(e.doc().width() * e.doc().height() * 4, 255);
                s.display.clear();
                e.invalidate();
            }
            changed
        }
        245 => name != p.label() && e.rename_page(name),
        246 => u16::try_from(arg).is_ok_and(|dpi| e.dpi(dpi)),
        _ => false,
    }
}
