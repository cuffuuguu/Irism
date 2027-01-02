//! Native clients consume the same localized controls and dispatch back to
//! Session. No native handles, platform events or UI callbacks live here.
use super::*;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::OnceLock};
mod controller;
const PANELS: [&str; 4] = [
    include_str!("../../../resources/geometry-panel.json"),
    include_str!("../../../resources/fill-panel.json"),
    include_str!("../../../resources/colour-panel.json"),
    include_str!("../../../resources/rulers-panel.json"),
];
fn catalog(i: usize) -> Vec<u8> {
    let lang = [Lang::Zh, Lang::Ja, Lang::En, Lang::ZhHans, Lang::Ko][i];
    let table: HashMap<&str, &str> = include_str!("../../../resources/lab-ui.tsv")
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let key = columns.next()?;
            Some((key, if i == 0 { key } else { columns.nth(i - 1)? }))
        })
        .collect();
    let localize = |v: &mut Value| {
        if let Some(t) = v.as_str().and_then(|s| table.get(s)) {
            *v = Value::String((*t).into())
        }
    };
    let mut rows = Vec::new();
    for data in PANELS {
        let Ok(mut list) = serde_json::from_str::<Vec<Value>>(data) else {
            return Vec::new();
        };
        for row in &mut list {
            for key in ["group", "title"] {
                localize(&mut row[key]);
            }
            if let Some(options) = row.get_mut("options").and_then(Value::as_array_mut) {
                for opt in options {
                    localize(opt)
                }
            }
            if row["op"] == 1201 {
                row["op"] = 42.into();
            }
            if row["when"] == 1201 {
                row["when"] = 42.into();
            }
            #[cfg(target_os = "android")]
            if matches!(row["op"].as_u64(), Some(1101 | 1102)) {
                row["max"] = limits::mobile().side.into();
            }
        }
        rows.extend(list);
    }
    rows.push(json!({"group":lang.text("圖層","レイヤー","Layers"),"title":lang.text("混合模式","合成モード","Blend mode"),"op":30,"kind":"choice","options":crate::workbench::blend_names(lang)}));
    // Slots, unlike labels, are identical in all translations. Slot zero is
    // reserved for inspector-wide status rather than a control.
    for (index, row) in rows.iter_mut().enumerate() {
        row["slot"] = (index + 1).into();
    }
    serde_json::to_vec(&rows).unwrap_or_default()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_schema(language: u32, out: *mut u8, len: usize) -> usize {
    static DATA: [OnceLock<Vec<u8>>; 5] = [const { OnceLock::new() }; 5];
    let Some(slot) = DATA.get(language as usize) else {
        return 0;
    };
    let bytes = slot.get_or_init(|| catalog(language as usize));
    if out.is_null() {
        return bytes.len();
    }
    if len < bytes.len() {
        return 0;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
        if len > bytes.len() {
            *out.add(bytes.len()) = 0
        }
    }
    bytes.len()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_panel_preview(
    p: *const Session,
    op: u32,
    out: *mut u8,
    length: usize,
    w: u32,
    h: u32,
) -> bool {
    let Some(s) = (unsafe { p.as_ref() }) else {
        return false;
    };
    if !controller::preview_available(s, op)
        || !(96..=768).contains(&w)
        || !(96..=768).contains(&h)
        || out.is_null()
        || length < (w * h * 4) as usize
    {
        return false;
    }
    let pixels = unsafe {
        out.write_bytes(0, (w * h * 4) as usize);
        std::slice::from_raw_parts_mut(out, (w * h * 4) as usize)
    };
    match op {
        1100 => geometry::preview(s, pixels, w as usize, h as usize),
        1400 => colour::preview(s, pixels, w as usize, h as usize),
        _ => false,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_panel_drag(p: *mut Session, op: u32, phase: u32, x: f32, y: f32) -> bool {
    let Some(s) = (unsafe { p.as_mut() }) else {
        return false;
    };
    if !x.is_finite()
        || !y.is_finite()
        || phase > 3
        || s.engine.is_drawing()
        || s.workspace.busy()
        || !controller::preview_available(s, op)
    {
        return false;
    }
    match op {
        1100 => geometry::drag(s, phase, x, y),
        1400 => colour::drag(s, phase, x, y),
        _ => false,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_restore(file: *const c_char, mobile: bool) -> *mut Session {
    unsafe { path(file) }
        .and_then(|f| output::restore(&f, mobile))
        .map_or(std::ptr::null_mut(), wrap)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_photo_set(
    p: *mut Session,
    pts: *const f32,
    len: u32,
    width: u32,
    height: u32,
) -> bool {
    let Some(s) = (unsafe { p.as_mut() }) else {
        return false;
    };
    if editing_figure(s)
        || s.workspace.busy()
        || s.contact.active().is_some()
        || pts.is_null()
        || len != 40
    {
        return false;
    }
    photo::set(
        s,
        unsafe { std::slice::from_raw_parts(pts, 40) },
        width,
        height,
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_photo_decode(file: *const c_char, out: *mut u8, len: usize) -> u32 {
    if out.is_null() || len < 1440 * 1440 * 4 {
        return 0;
    }
    let n = 1440 * 1440 * 4;
    unsafe { path(file) }.map_or(0, |p| {
        photo::decode(&p, unsafe {
            out.write_bytes(0, n);
            std::slice::from_raw_parts_mut(out, n)
        })
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_photo_detect(
    dir: *const c_char,
    rgba: *const u8,
    len: usize,
    w: u32,
    h: u32,
    out: *mut f32,
) -> bool {
    #[cfg(any(target_os = "android", target_os = "linux"))]
    {
        if out.is_null()
            || rgba.is_null()
            || w == 0
            || w > 1440
            || h == 0
            || h > 1440
            || len < (w * h * 4) as usize
        {
            return false;
        }
        let Some(folder) = (unsafe { path(dir) }) else {
            return false;
        };
        let Some(landmarks) = photo::detect(
            &folder,
            unsafe { std::slice::from_raw_parts(rgba, (w * h * 4) as usize) },
            w as usize,
            h as usize,
        ) else {
            return false;
        };
        unsafe { std::ptr::copy_nonoverlapping(landmarks.as_ptr().cast::<f32>(), out, 40) }
        true
    }
    #[cfg(not(any(target_os = "android", target_os = "linux")))]
    {
        let _ = (dir, rgba, len, w, h, out);
        false
    }
}
