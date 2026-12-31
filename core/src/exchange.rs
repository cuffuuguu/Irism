//! Explicit source-preserving export. Keep the external path in this session
//! only. Never put it, hidden source records or a file link into an IRSP.
use crate::*;

use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
#[cfg(feature = "clip-interop")]
use std::{
    hash::{BuildHasher, RandomState},
    sync::{Arc, Weak},
};
pub(crate) struct Origin {
    file: PathBuf,
    len: usize,
    crc: u32,
    format: &'static str,
    #[cfg(feature = "clip-interop")]
    clip: Option<Box<ClipCache>>,
}

fn blocked(import: &ImportReport) -> bool {
    if matches!(import.format, "PSD" | "PSB") && import.warnings.contains(&Warning::Cropped) {
        // A re-encoded channel could erase unrepresentable off-canvas pixels.
        // An untouched source can still be copied byte for byte.
        return true;
    }
    import.warnings.iter().any(|w| {
        matches!(
            w,
            Warning::Composite | Warning::Thumbnail | Warning::Precision | Warning::Profile
        )
    })
}

// Only the open engine and its bounded history own the pixels. Arc::make_mut
// either copies or dissociates the weak link before an edit, so upgrading it
// can never return an edited plane in place of the original. No cache is
// serialized or restored from a recovery document.
#[cfg(feature = "clip-interop")]
struct ClipCache {
    key: RandomState,
    fingerprint: u64,
    baseline: Option<ClipBaseline>,
}
#[cfg(feature = "clip-interop")]
struct ClipBaseline {
    header: Snapshot,
    layers: Vec<OriginalLayer>,
    blocked: bool,
}
#[cfg(feature = "clip-interop")]
struct OriginalLayer {
    outside: Weak<Outside>,
    info: LayerInfo,
    tiles: WeakPlane<4>,
    mask: WeakPlane<1>,
    guard: WeakPlane<1>,
    divider: WeakPlane<1>,
    pigment: WeakPlane<4>,
    extra: Weak<Extra>,
}
#[cfg(feature = "clip-interop")]
impl ClipBaseline {
    fn snapshot(&self, now: &Snapshot) -> Option<Snapshot> {
        if self.header.id != now.id || now.page_count() != 1 {
            return None;
        }
        let mut snapshot = self.header.clone();
        snapshot.layers.reserve(self.layers.len());
        for a in &self.layers {
            snapshot.layers.push(Layer {
                vector_outside: false,
                outside: a.outside.upgrade()?,
                info: a.info.clone(),
                tiles: a.tiles.upgrade()?,
                mask: a.mask.upgrade()?,
                guard: a.guard.upgrade()?,
                divider: a.divider.upgrade()?,
                pigment: a.pigment.upgrade()?,
                extra: a.extra.upgrade()?,
            });
        }
        Some(snapshot)
    }
}
impl Origin {
    pub(crate) fn new(path: &Path, data: &[u8], format: &'static str) -> Option<Self> {
        Some(Self {
            file: std::path::absolute(path).ok()?,
            len: data.len(),
            crc: crc32fast::hash(data),
            format,
            // An extra session-only cache key. The original length and CRC
            // checks still run both before and after the export.
            #[cfg(feature = "clip-interop")]
            clip: (format == "CLIP").then(|| {
                let key = RandomState::new();
                Box::new(ClipCache {
                    fingerprint: key.hash_one(data),
                    key,
                    baseline: None,
                })
            }),
        })
    }
    #[cfg(feature = "clip-interop")]
    pub(crate) fn remember_clip(&mut self, engine: &Engine) {
        let Some(cache) = self.clip.as_mut() else {
            return;
        };
        let doc = engine.doc();
        if cache.baseline.is_some()
            || engine.import.format != "CLIP"
            || doc.page_count() != 1
            || !doc.rgb_profile.is_empty()
            || !doc.proof_profile.is_empty()
        {
            return;
        }
        let mut header = doc.clone();
        let layers = std::mem::take(&mut header.page.layers)
            .into_iter()
            .map(|a| OriginalLayer {
                outside: Arc::downgrade(&a.outside),
                info: a.info,
                tiles: a.tiles.downgrade(),
                mask: a.mask.downgrade(),
                guard: a.guard.downgrade(),
                divider: a.divider.downgrade(),
                pigment: a.pigment.downgrade(),
                extra: Arc::downgrade(&a.extra),
            })
            .collect();
        cache.baseline = Some(ClipBaseline {
            header,
            layers,
            blocked: blocked(&engine.import),
        });
    }
    fn baseline(&self, _now: &Snapshot, data: &[u8]) -> io::Result<(Snapshot, bool)> {
        #[cfg(feature = "clip-interop")]
        if let Some(cache) = &self.clip
            && let Some(base) = &cache.baseline
            && let Some(snapshot) = base.snapshot(_now)
        {
            if cache.key.hash_one(data) != cache.fingerprint {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "The original file changed. Reopen it before editing.",
                ));
            }
            return Ok((snapshot, base.blocked));
        }
        let original = decode(self.format, data)?;
        Ok((original.state, blocked(&original.import)))
    }
    fn check_unchanged(&self) -> io::Result<()> {
        let mut file = File::open(&self.file)?.take(self.len as u64 + 1);
        let mut crc = crc32fast::Hasher::new();
        let mut buf = vec![0; 128 * 1024];
        let mut len = 0;
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            crc.update(&buf[..n]);
            len += n;
        }
        self.check(len, crc.finalize())
    }
    fn check(&self, len: usize, crc: u32) -> io::Result<()> {
        if (len, crc) != (self.len, self.crc) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "The original file changed. Reopen it before editing.",
            ));
        }
        Ok(())
    }
    pub(crate) fn read(&self) -> io::Result<Vec<u8>> {
        let mut data = Vec::new();
        File::open(&self.file)?
            .take((self.len + 1) as u64)
            .read_to_end(&mut data)?;
        self.check(data.len(), crc32fast::hash(&data))?;
        Ok(data)
    }
}
pub(crate) fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "Cannot preserve the source structure for these edits.",
    )
}
fn decode(format: &str, data: &[u8]) -> io::Result<Engine> {
    match format {
        #[cfg(feature = "clip-interop")]
        "CLIP" => Engine::decode_clip(data.to_vec()),
        "PSD" | "PSB" => Engine::decode_photoshop(data),
        _ => Err(unsupported()),
    }
}

// Composition is tile-local provided layer order, masks' defaults, opacity,
// clipping, effects and their auxiliary data did not change. A pen stroke may
// also update its private replay history, which does not affect compositing.
// Never use Engine::dirty here: the UI may already have consumed that damage.
fn local_damage(before: &Snapshot, after: &Snapshot) -> Option<std::collections::BTreeSet<u32>> {
    if before.layers.len() != after.layers.len() || before.settings != after.settings {
        return None;
    }
    let mut damage = std::collections::BTreeSet::new();
    for (a, b) in before.layers.iter().zip(&after.layers) {
        if a.info != b.info {
            return None;
        }
        if a.extra != b.extra {
            if a.kind != Kind::Paint {
                return None;
            }
            let mut same = a.extra.as_ref().clone();
            same.traces.clone_from(&b.extra.traces);
            if &same != b.extra.as_ref() {
                return None;
            }
        }
        a.tiles.diff(&b.tiles, &mut damage);
        a.mask.diff(&b.mask, &mut damage);
        if damage.len() >= after.span() {
            return None;
        }
    }
    Some(damage)
}
fn check_base(before: &Snapshot, after: &Snapshot, format: &str) -> io::Result<bool> {
    if after.layers.iter().any(|l| l.extra.rgb_curves.is_some())
        || before.layers.iter().any(|l| l.extra.rgb_curves.is_some()) {
        return Err(unsupported());
    }
    if after.layers.iter().any(|l| l.extra.layer_style.is_some())
        || after.page_count() != 1
        || (before.w, before.h) != (after.w, after.h)
        || before.settings != after.settings
        || before.rgb_profile != after.rgb_profile
        || before.proof_profile != after.proof_profile
    {
        return Err(unsupported());
    }
    #[cfg(feature = "clip-interop")]
    if format == "CLIP" {
        return crate::clip::stack::check(before, after);
    }
    if !matches!(format, "PSD" | "PSB") {
        return Err(unsupported());
    }
    let mut changed = before.layers.len() != after.layers.len();
    // Inserting a raster between two original records must not associate a
    // later edit with the wrong original layer. PSD IDs here are Irism IDs.
    let mut added = false;
    let mut matched = 0;
    for (index, b) in after.layers.iter().enumerate() {
        let Some(old_index) = before.find(b.id) else {
            added = true;
            let plain = Extra {
                traces: b.extra.traces.clone(),
                ..Extra::default()
            };
            if b.kind != Kind::Paint
                || b.role != Role::Artwork
                || b.adjustment.is_some()
                || b.mask_unlinked
                || b.palette_color.is_some()
                || b.extra.as_ref() != &plain
                || !b.guard.is_empty()
                || !b.divider.is_empty()
                || !b.pigment.is_empty()
            {
                return Err(unsupported());
            }
            continue;
        };
        matched += 1;
        changed |= old_index != index;
        let a = &before.layers[old_index];
        let mut info = a.info.clone();
        info.name.clone_from(&b.name);
        info.blend = b.blend;
        info.pass_through = b.pass_through;
        info.clip = b.clip;
        info.locked = b.locked;
        info.position_locked = b.position_locked;
        info.alpha_lock = b.alpha_lock;
        info.hidden = b.hidden;
        info.opacity = b.opacity;
        let editable_text = matches!(format, "PSD" | "PSB")
            && a.kind == Kind::Lettering
            && b.kind == Kind::Lettering;
        // PSD can append or edit a simple user mask. The writer checks the
        // original channels and mask records before touching either one.
        if b.info.mask {
            info.mask = true;
            info.mask_enabled = b.mask_enabled;
            info.mask_default = b.mask_default;
        }
        if info != b.info
            || (a.mask != b.mask && !b.info.mask)
            || a.pigment != b.pigment
            || (a.extra.lettering != b.extra.lettering && !editable_text)
            || a.guard != b.guard
            || a.divider != b.divider
        {
            return Err(unsupported());
        }
        let pixels_changed = a.tiles != b.tiles || !a.same_outer(b, false);
        if pixels_changed
            && ((!editable_text && b.kind != Kind::Paint) || b.role != Role::Artwork)
        {
            return Err(unsupported());
        }
        changed |= a.info != b.info
            || pixels_changed
            || a.mask != b.mask
            || !a.same_outer(b, true)
            || a.extra.lettering != b.extra.lettering;
    }
    // A replacement can look identical but lose the source layer's ID and objects.
    if added && matched != before.layers.len() {
        return Err(unsupported());
    }
    Ok(changed)
}
/// Compare the export view a tile at a time. Preserve the source application's
/// composite wherever the edit had no visible effect, even if the two engines
/// interpret a special layer differently. No full canvas pair is allocated.
pub(crate) fn for_each_changed_pixel(
    before: &Snapshot,
    after: &Snapshot,
    mut changed: impl FnMut(usize, Rgba, Rgba),
) {
    debug_assert_eq!((before.w, before.h), (after.w, after.h));
    let mut old = vec![0; BYTES];
    let mut new = vec![0; BYTES];
    let cols = after.cols();
    let damage = local_damage(before, after);
    for k in 0..after.span() {
        if damage.as_ref().is_some_and(|d| !d.contains(&(k as u32))) {
            continue;
        }
        before.compose(k as u32, &mut old, None, crate::composite::View::EXPORT);
        after.compose(k as u32, &mut new, None, crate::composite::View::EXPORT);
        if old == new {
            continue;
        }
        let (x, y) = ((k % cols) * SIDE, (k / cols) * SIDE);
        for row in 0..(after.h - y).min(SIDE) {
            let offset = row * SIDE * 4;
            let end = offset + (after.w - x).min(SIDE) * 4;
            let a = old[offset..end].as_chunks::<4>().0;
            let b = new[offset..end].as_chunks::<4>().0;
            for (i, (&a, &b)) in a.iter().zip(b).enumerate() {
                if a != b {
                    changed((y + row) * after.w + x + i, a, b);
                }
            }
        }
    }
}

// Re-import before writing. In particular, fail if a source layer's smaller
// offscreen silently swallowed part of a new stroke.
fn verify(want: &Snapshot, actual: &Snapshot, _format: &str) -> io::Result<()> {
    if (want.w, want.h, want.layers.len()) != (actual.w, actual.h, actual.layers.len()) {
        return Err(unsupported());
    }
    let remap = |id| {
        want.find(id)
            .map(|i| actual.layers[i].id)
            .ok_or_else(unsupported)
    };
    for (index, (a, b)) in want.layers.iter().zip(&actual.layers).enumerate() {
        let mut info = a.info.clone();
        info.id = b.id;
        info.parent = info.parent.map(remap).transpose()?;
        info.source = info.source.map(remap).transpose()?;
        let text_changed = a.extra.lettering != b.extra.lettering;
        #[cfg(feature = "clip-interop")]
        let text_changed = text_changed
            && !(_format == "CLIP"
                && a.kind == Kind::Lettering
                && b.kind == Kind::Lettering
                && crate::clip::text::same_position(a, b));
        let outer_ink = !a.same_outer(b, false);
        let outer_mask = !a.same_outer(b, true);
        if info != b.info
            || outer_ink
            || outer_mask
            || a.mask != b.mask
            || a.tiles != b.tiles
            || text_changed
            || a.extra.vector != b.extra.vector
            || a.extra.clip_curve_channels != b.extra.clip_curve_channels
            || a.extra.clip_gradient != b.extra.clip_gradient
            || a.extra.spatial_fill != b.extra.spatial_fill
            || a.extra.spatial_stops != b.extra.spatial_stops
            || a.extra.layer_style != b.extra.layer_style
            || a.extra.clip_gradient_map != b.extra.clip_gradient_map
            || a.extra.clip_curve_points != b.extra.clip_curve_points
            || a.extra.rgb_curves != b.extra.rgb_curves
        {
            let field = if info != b.info {
                "layer properties"
            } else if outer_ink {
                "off-canvas pixels"
            } else if outer_mask {
                "off-canvas mask"
            } else if a.mask != b.mask {
                "mask"
            } else if a.tiles != b.tiles {
                "pixels"
            } else if a.extra.vector != b.extra.vector {
                "vector paths"
            } else if a.extra.clip_gradient != b.extra.clip_gradient {
                "gradient"
            } else if a.extra.layer_style != b.extra.layer_style {
                "layer colour or border"
            } else if a.extra.spatial_fill != b.extra.spatial_fill || a.extra.spatial_stops != b.extra.spatial_stops {
                "editable fill or gradient"
            } else if text_changed {
                "text"
            } else {
                "tone curve"
            };
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("Layer {} failed verification ({field})", index + 1),
            ));
        }
    }
    Ok(())
}
impl Engine {
    pub fn source_fingerprint(&self) -> Option<(usize, u32)> {
        self.foreign.as_ref().map(|s| (s.len, s.crc))
    }
    /// Only for a verified local recovery entry bound to the original document.
    /// No imported file or IRSP metadata can create a link on its own.
    pub fn restore_source_link(&mut self, path: &Path, len: usize, crc: u32, format: &str) -> bool {
        if self.foreign.is_some()
            || !path.is_absolute()
            || !(4..=memory::source_limit(format)).contains(&len)
            || !path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case(format))
        {
            return false;
        }
        let format = match format {
            "PSD" => "PSD",
            "PSB" => "PSB",
            #[cfg(feature = "clip-interop")]
            "CLIP" => "CLIP",
            _ => return false,
        };
        self.foreign = Some(Origin {
            file: path.to_path_buf(),
            len,
            crc,
            format,
            #[cfg(feature = "clip-interop")]
            clip: None,
        });
        true
    }
    pub fn source_format(&self) -> Option<&'static str> {
        self.foreign.as_ref().map(|s| s.format)
    }
    pub fn source_path(&self) -> Option<&Path> {
        self.foreign.as_ref().map(|s| s.file.as_path())
    }
    pub fn save_source_copy(&self, path: &Path) -> io::Result<()> {
        let origin = self.foreign.as_ref().ok_or_else(unsupported)?;
        if self.is_drawing()
            || !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case(origin.format))
        {
            return Err(unsupported());
        }
        if path.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let data = origin.read()?;
        let now = self.doc();
        let (before, blocked) = origin.baseline(now, &data)?;
        let changed = check_base(&before, now, origin.format)?;
        let bytes = if !changed {
            data
        } else {
            if blocked {
                return Err(unsupported());
            }
            let result = match origin.format {
                #[cfg(feature = "clip-interop")]
                "CLIP" => crate::clip::preserve(data, &before, now)?,
                "PSD" | "PSB" => crate::photoshop::preserve(data, &before, now)?,
                _ => return Err(unsupported()),
            };
            drop(before);
            if result.len() > memory::source_limit(origin.format) {
                return Err(unsupported());
            }
            if origin.format != "CLIP" {
                let check = decode(origin.format, &result)?;
                verify(now, check.doc(), origin.format)?;
            }
            result
        };
        // Stage privately. CLIP decoding consumes its input, so hand the exact
        // buffer we just wrote to the verifier instead of cloning a large file.
        // Staged removes the incomplete copy on *any* error before commit.
        let (staged, mut out) = crate::delivery::Staged::new(path)?;
        out.write_all(&bytes)?;
        out.flush()?;
        out.get_ref().sync_all()?;
        drop(out);
        #[cfg(feature = "clip-interop")]
        if changed && origin.format == "CLIP" {
            let check = Engine::decode_clip(bytes)?;
            verify(now, check.doc(), origin.format)?;
        } else {
            drop(bytes);
        }
        #[cfg(not(feature = "clip-interop"))]
        drop(bytes);
        // The original might have changed during a lengthy encode and validation.
        origin.check_unchanged()?;
        staged.commit(path)
    }
}
