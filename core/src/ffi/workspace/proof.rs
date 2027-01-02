//! The preview conversion is a view option. Assignment and conversion of
//! working profiles are document edits, undoable like the Windows commands.
use super::Session;
use crate::*;
use std::{fs::File, io::Read, path::Path};

#[derive(Default)]
pub(super) struct Proof {
    mode: u32,
    transform: Option<DisplayTransform>,
}
fn working(d: &Snapshot) -> u32 {
    if d.rgb_profile.is_empty() || d.settings.profile_name == RgbSpace::Srgb.name() {
        0
    } else if d.settings.profile_name == RgbSpace::P3.name() {
        1
    } else if d.settings.profile_name == RgbSpace::Adobe.name() {
        2
    } else {
        3
    }
}
pub(super) fn info(s: &Session, op: u32) -> u32 {
    let d = s.engine.doc();
    match op {
        1650 => s.workspace.proof.mode,
        1651 => match d.settings.intent {
            Intent::Relative => 0,
            Intent::Perceptual => 1,
            Intent::Saturation => 2,
            Intent::Absolute => 3,
        },
        1652 | 1653 => working(d),
        1654 => u32::from(!d.proof_profile.is_empty()),
        _ => 0,
    }
}
fn read_profile(s: &mut Session, path: &Path, op: u32) -> bool {
    let Ok(reader) = File::open(path) else {
        return false;
    };
    let Ok(meta) = reader.metadata() else {
        return false;
    };
    if !meta.is_file() || !(128..=PROFILE_LIMIT as u64).contains(&meta.len()) {
        return false;
    }
    let mut bytes = Vec::new();
    if reader
        .take(PROFILE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()
        != Some(meta.len() as usize)
    {
        return false;
    }
    let cmyk = op == 1655;
    if check_icc(&bytes, cmyk).is_err() {
        return false;
    }
    let label = path.file_stem().and_then(|v| v.to_str()).unwrap_or("ICC");
    let name = if cfg!(target_os = "android") {
        if cmyk { "Custom CMYK" } else { "Custom RGB" }
    } else {
        label
    };
    if cmyk {
        s.engine.set_proof(name, &bytes)
    } else {
        s.engine.set_rgb(name, &bytes, op == 1656)
    }
    .unwrap_or(false)
}
pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    if s.workspace.busy()
        || s.engine.quick_mask()
        || s.engine.is_drawing()
        || s.contact.active().is_some()
    {
        return false;
    }
    let changed = match (op, arg) {
        (1650, 0..=2) => {
            let transform = if arg == 0 {
                None
            } else {
                let Ok(Some(t)) = s.engine.doc().display_transform(true) else {
                    return false;
                };
                Some(t)
            };
            s.workspace.proof = Proof {
                mode: arg as u32,
                transform,
            };
            s.display.clear();
            s.engine.invalidate();
            return true;
        }
        (1651, 0..=3) => s.engine.set_intent(
            [
                Intent::Relative,
                Intent::Perceptual,
                Intent::Saturation,
                Intent::Absolute,
            ][arg as usize],
        ),
        (1652 | 1653, 0..=2) => s
            .engine
            .working_space(
                [RgbSpace::Srgb, RgbSpace::P3, RgbSpace::Adobe][arg as usize],
                op == 1652,
            )
            .unwrap_or(false),
        (1654, _) => s.engine.set_proof("", &[]).unwrap_or(false),
        (1655..=1657, _) => read_profile(s, Path::new(text), op),
        _ => false,
    };
    if changed {
        resync(s);
    }
    changed
}
pub(in crate::ffi) fn resync(s: &mut Session) {
    let d = s.engine.doc();
    let wheel = !s.wheel.space.matches(d);
    if wheel {
        s.wheel.change_space(d);
    }
    if s.workspace.proof.mode != 0 {
        let t = d.display_transform(true).ok().flatten();
        if t.is_none() {
            s.workspace.proof.mode = 0;
        }
        s.workspace.proof.transform = t;
    }
    if wheel || s.workspace.proof.mode != 0 || !s.display.is_empty() {
        s.display.clear();
        s.engine.invalidate();
    }
}
pub(in crate::ffi) fn disable(s: &mut Session) {
    s.workspace.proof = Proof::default();
    s.engine.invalidate();
}
pub(in crate::ffi) fn active(s: &Session) -> bool {
    s.workspace.proof.mode != 0
}

// Convert the changed strip. The source remains unmodified even when a
// profile rejects an input. Difference mode marks changes over 12 levels
// per channel relative to the ordinary display transform.
pub(in crate::ffi) fn render(s: &mut Session, dirty: Option<[usize; 4]>) -> Option<*const u8> {
    let proof = &s.workspace.proof;
    let transform = proof.transform.as_ref()?;
    let w = s.engine.doc().width();
    let n = s.view.len();
    let range = if s.display.len() != n {
        s.display
            .try_reserve(n.saturating_sub(s.display.len()))
            .ok()?;
        s.display.resize(n, 255);
        0..n
    } else if let Some([_, top, _, bottom]) = dirty {
        (top * w * 4).min(n)..(bottom * w * 4).min(n)
    } else {
        return Some(s.display.as_ptr());
    };
    if range.is_empty() {
        return Some(s.display.as_ptr());
    }
    let original = s.view.get(range.clone())?;
    let output = s.display.get_mut(range)?;
    output.copy_from_slice(original);
    transform.paint(output).ok()?;
    if proof.mode == 2 {
        for (a, b) in original.chunks(16_384).zip(output.chunks_mut(16_384)) {
            let mut normal = a.to_vec();
            if !s.wheel.space.is_srgb() {
                s.wheel.space.paint_display(&mut normal).ok()?;
            }
            for (rgb, proofed) in normal.chunks_exact(4).zip(b.chunks_exact_mut(4)) {
                if (0..3).any(|i| rgb[i].abs_diff(proofed[i]) > 12) {
                    proofed[..3].copy_from_slice(&[255, 49, 146]);
                } else {
                    proofed.copy_from_slice(rgb);
                }
            }
        }
    }
    Some(s.display.as_ptr())
}
