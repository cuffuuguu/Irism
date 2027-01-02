//! Multi-layer transfers and non-destructive layer attributes for native hosts.
use super::Session;
use crate::*;
use std::sync::Arc;

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_select_rows(ptr: *mut Session, rows: *const u32, count: usize) -> bool {
    let Some(s) = (unsafe { ptr.as_mut() }) else {
        return false;
    };
    if rows.is_null()
        || count == 0
        || count > s.engine.doc().layer_count()
        || s.workspace.busy()
        || super::editing_figure(s)
        || s.engine.quick_mask()
        || s.contact.active().is_some()
    {
        return false;
    }
    let selected: Vec<_> = unsafe { std::slice::from_raw_parts(rows, count) }
        .iter()
        .map(|x| *x as usize)
        .collect();
    s.engine.select_layer_rows(&selected)
}

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let d = s.engine.doc();
    let style = d.layer_style(d.active()).unwrap_or_default();
    match field {
        1600 => s.engine.selected_layers().len() as u32,
        1601 => d.active() as u32,
        1609 => LAYER_COLORS
            .iter()
            .position(|c| *c == d.current().palette_color)
            .unwrap_or_default() as u32,
        1610 => u32::from(!d.current().hidden),
        1611 => u32::from(d.current().locked),
        1612 => u32::from(d.current().position_locked),
        1613 => u32::from(d.current().alpha_lock),
        1614 => (d.current().opacity as u32 * 100 + 127) / 255,
        1620 => d.can_style(d.active()) as u32,
        1621 => style.tint as u32,
        1622 => super::pack(s.wheel.space.to_display(style.dark)),
        1623 => super::pack(s.wheel.space.to_display(style.light)),
        1624 => style.border as u32,
        1625 => style.width.into(),
        1626 => super::pack(s.wheel.space.to_display(style.edge)),
        1627 => style.enabled() as u32,
        _ => 0,
    }
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    if s.workspace.busy()
        || s.engine.is_drawing()
        || s.engine.quick_mask()
        || s.contact.active().is_some()
    {
        return false;
    }
    let e = &mut s.engine;
    let index = arg as usize;
    let d = e.doc();
    let row = d.active();
    match op {
        1630 if arg >= 0 => {
            let x = index % d.width();
            let y = index / d.width();
            let rows = d.layers_at_pixel(x, y, false);
            if rows.is_empty() {
                return false;
            }
            let next = rows
                .iter()
                .position(|&n| n == row)
                .map_or(0, |k| (k + 1) % rows.len());
            e.select(rows[next])
        }
        1600 => e.select_layer_rows(&[row]),
        1601..=1603 => e.select_layer_modified(index, op != 1602, op != 1601),
        1604 => e.select_layer_rows(&(0..d.layer_count()).rev().collect::<Vec<_>>()),
        1605 => {
            let Some(f) = d.find(d.current().parent.unwrap_or_else(|| d.current().id)) else {
                return false;
            };
            let folder = d.layers[f].id;
            let children: Vec<_> = d
                .layers
                .iter()
                .enumerate()
                .rev()
                .filter_map(|(i, l)| (l.parent == Some(folder)).then_some(i))
                .collect();
            e.select_layer_rows(&children)
        }
        1606 => {
            if cfg!(target_os = "android") {
                // Duplicating a group includes children, even those not explicitly selected.
                let rows = e.selected_layers();
                let limit = super::limits::mobile().layers;
                if d.layer_count().saturating_add(rows.len()) > limit
                    || (rows.iter().any(|&i| d.layers[i].kind == Kind::Group)
                        && d.layer_count() * 2 > limit)
                {
                    return false;
                }
            }
            e.duplicate_selected()
        }
        1607 => e.remove_selected_layers(),
        1608 if index < d.layer_count() => e.drop_selected_layers(row, index),
        1609..=1615 => {
            let flag = match (op, arg) {
                (1609, 0..=8) => LayerFlag::PaletteColor(LAYER_COLORS[index]),
                (1610, 0 | 1) => LayerFlag::Hidden(arg == 0),
                (1611, 0 | 1) => LayerFlag::Lock(arg != 0),
                (1612, 0 | 1) => LayerFlag::LockPosition(arg != 0),
                (1613, 0 | 1) => LayerFlag::Alpha(arg != 0),
                (1614, 0..=100) => LayerFlag::Opacity(((arg * 255 + 50) / 100) as u8),
                (1615, 0..=27) => LayerFlag::Blend(Blend::ALL[index]),
                _ => return false,
            };
            e.update_selected_layers(&[flag], None)
        }
        1616 if !text.trim().is_empty() && text.len() <= 160 => {
            e.update_selected_layers(&[], Some(text.trim()))
        }
        1620..=1627 => {
            let mut style = d.layer_style(row).unwrap_or_default();
            match (op, arg) {
                (1620, _) => {
                    let Some(blue) = LayerStyle::blue(d) else {
                        return false;
                    };
                    style.tint = true;
                    style.dark = blue.dark;
                    style.light = blue.light;
                }
                (1621, 0 | 1) => style.tint = arg != 0,
                (1622 | 1623 | 1626, 0..=0xffffff) => {
                    let Some(color) = s.wheel.space.try_to_working(super::rgb(arg as u32)) else {
                        return false;
                    };
                    match op {
                        1622 => {
                            style.dark = color;
                            style.tint = true;
                        }
                        1623 => {
                            style.light = color;
                            style.tint = true;
                        }
                        _ => {
                            style.edge = color;
                            style.border = true;
                        }
                    }
                }
                (1624, 0 | 1) => style.border = arg != 0,
                (1625, 1..=32) => {
                    style.width = arg as u8;
                    style.border = true;
                }
                (1627, _) => return e.set_layer_style(None),
                _ => return false,
            }
            e.set_layer_style(style.enabled().then_some(style))
        }
        _ => false,
    }
}

// Host invokes this only when the active tab changes. Moving the Arc avoids a
// full-image clone and prevents a cleared clipboard reappearing in an older tab.
// The profile belongs to the copied pixels, even after many tab switches.
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_transfer_clipboard(from: *mut Session, to: *mut Session) -> bool {
    if from.is_null() || to.is_null() || from == to {
        return false;
    }
    let (src, dst) = unsafe { (&mut *from, &mut *to) };
    if src.engine.is_drawing()
        || dst.engine.is_drawing()
        || src.workspace.busy()
        || dst.workspace.busy()
    {
        return false;
    }
    dst.workspace.clipboard = src.workspace.clipboard.take();
    dst.workspace.clip_profile = std::mem::take(&mut src.workspace.clip_profile);
    true
}

pub(super) fn paste(e: &mut Engine, c: Option<&Clipboard>, source: &[u8]) -> bool {
    let Some(c) = c else { return false };
    let d = e.doc();
    if cfg!(target_os = "android") && d.layer_count() >= super::limits::mobile().layers {
        return false;
    }
    if source == d.rgb_profile.as_slice() {
        return e.paste(c);
    }
    let Ok(transform) = Convert::new(source, false, &d.rgb_profile, false, d.settings.intent)
    else {
        return false;
    };
    let mut rgb = Vec::new();
    if rgb.try_reserve_exact(c.rgba.len()).is_err() {
        return false;
    }
    rgb.extend_from_slice(&c.rgba);
    if transform.rgba(&mut rgb).is_err() {
        return false;
    }
    let converted = Clipboard {
        rgba: Arc::new(rgb),
        ..c.clone()
    };
    e.paste(&converted)
}
