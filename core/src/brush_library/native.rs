//! A portable brush contains rendering settings and pixel planes only.
//! No catalogue IDs, paths, thumbnails, application preferences or CSP
//! migration metadata cross the file boundary.
use super::*;
use flate2::{Compression, bufread::ZlibDecoder, write::ZlibEncoder};
use std::{collections::HashSet, io::Write, path::PathBuf};


const MAGIC: &[u8; 8] = b"IRBR\x01\r\n\x1a";
const SETTINGS_LIMIT: usize = 16 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TipSource {
    /// Use alpha for a transparent layer, infer polarity for opaque art.
    Auto,
    Alpha,
    DarkInk,
    Colour,
}

impl crate::Studio {
    /// Sample only the current raster layer, with selection and its active
    /// layer mask. No system clipboard or persistent path is involved.
    pub fn brush_artwork(&self) -> Result<crate::Clipboard> {
        let doc = self.doc();
        let layer = doc.current();
        if self.busy()
            || self.e.quick_mask()
            || self.e.target() != crate::Target::Pixels
            || layer.kind != crate::Kind::Paint
            || !doc.visible(doc.active())
            || self.e.selected_layers().len() != 1
            || doc.layers[doc.active()].extra.selection_layer
        {
            return Err(BrushIssue::Invalid);
        }
        let [x, y, right, bottom] = self.active_bounds();
        let chain = doc.chain(doc.active()).ok_or(BrushIssue::Invalid)?;
        if chain.iter().any(|&i| doc.layers[i].clip) {
            return Err(BrushIssue::Invalid);
        }
        let (w, h) = (right.saturating_sub(x), bottom.saturating_sub(y));
        Mask::check(w, h)?;
        if right > doc.width() || bottom > doc.height() {
            return Err(BrushIssue::Invalid);
        }
        let mut rgba = Vec::with_capacity(w * h * 4);
        let mut any = false;
        for v in y..bottom {
            for u in x..right {
                let mut pixel = doc.pixel(doc.active(), u, v);
                if let Some(selection) = self.e.selection() {
                    pixel[3] = crate::mul(pixel[3], selection.sample(u, v));
                }
                for &i in &chain {
                    pixel[3] = crate::mul(pixel[3], doc.layers[i].opacity);
                    if doc.layers[i].mask_enabled {
                        pixel[3] = crate::mul(pixel[3], doc.mask_at(i, u, v));
                    }
                }
                if pixel[3] == 0 {
                    pixel = [0; 4];
                } else {
                    any = true;
                }
                rgba.extend(pixel);
            }
        }
        if !any {
            return Err(BrushIssue::MissingTip);
        }
        Ok(crate::Clipboard {
            x: 0,
            y: 0,
            w,
            h,
            rgba: Arc::new(rgba),
        })
    }
}

impl ImportedBrush {
    /// Duplicate the effective brush without inheriting its stock identity.
    /// Import provenance is retained, including the restriction on re-export.
    pub fn duplicate_named(&self, name: &str, edited: Option<&StoredBrush>) -> Result<Self> {
        let mut copy = self.clone();
        if let Some(p) = edited {
            if p.library_id != self.preset.library_id || self.preset.library_id.is_none()
                || p.tool != self.preset.tool || !p.valid() { return Err(BrushIssue::Invalid); }
            copy.preset = p.clone();
        }
        copy.preset.library_id = None;
        copy.preset.name = clean_name(name);
        copy.mapping.stock_slot = None;
        copy.mapping.user_named = true;
        copy.mapping.collection = None;
        copy.mapping.installed_schema = None;
        if !copy.valid() { return Err(BrushIssue::Invalid); }
        Ok(copy)
    }

    pub fn from_tool_settings(name: &str, preset: &StoredBrush) -> Result<Self> {
        if preset.library_id.is_some() || preset.tip_controls.is_some() || !preset.valid() {
            return Err(BrushIssue::Invalid);
        }
        let mut brush = Self::new(name, BrushFormat::Irism);
        brush.mapping.created_here = true;
        brush.preset = preset.clone();
        brush.preset.name = clean_name(name);
        if !brush.valid() {return Err(BrushIssue::Invalid)}
        Ok(brush)
    }

    pub fn is_local_original(&self) -> bool {
        self.format == BrushFormat::Irism && self.mapping.created_here
    }
    /// Preserve sampled stamp colours in the creator without changing the
    /// monochrome thumbnail format used by the library and older releases.
    pub fn original_preview(&self) -> Result<Vec<u8>> {
        if !self.is_local_original() {
            return Err(BrushIssue::Invalid);
        }
        Ok(self.render_preview().0)
    }

    /// Four recolourable tip masks. Shape IDs are shared by the three creation dialogs.
    pub fn from_shape(name: &str, shape: u8, settings: Option<&StoredBrush>) -> Result<Self> {
        if shape > 3 {return Err(BrushIssue::Invalid);}
        const N: usize = 128;
        let mut rgba=vec![0;N*N*4];
        for (i,p) in rgba.chunks_exact_mut(4).enumerate(){
            let x=(i%N) as f32-63.5;
            let y=(i/N) as f32-63.5;
            let distance=match shape{
                0=>x.hypot(y)-62.,
                1=>x.abs().max(y.abs()*2.)-62.,
                2=>(x.abs()-28.).max(0.).hypot(y)-34.,
                _=>(x.abs()-61.).max((y+0.48*x).abs()-21.),
            };
            p[3]=((0.5-distance).clamp(0.,1.)*255.).round() as u8;
        }
        let art=crate::Clipboard{x:0,y:0,w:N,h:N,rgba:std::sync::Arc::new(rgba)};
        Self::from_artwork(name,&art,TipSource::Alpha,settings)
    }

    /// Register pixels explicitly chosen by the artist. Never inherit
    /// material planes or importer metadata from the active tool.
    pub fn from_artwork(
        name: &str,
        image: &crate::Clipboard,
        source: TipSource,
        settings: Option<&StoredBrush>,
    ) -> Result<Self> {
        let (w, h) = (image.w, image.h);
        Mask::check(w, h)?;
        if image.rgba.len() != w * h * 4 {
            return Err(BrushIssue::Invalid);
        }
        let pixels = image.rgba.as_chunks::<4>().0;
        let mask = match source {
            TipSource::Auto => {
                let inferred = Mask::from_rgba(w, h, &image.rgba, Polarity::Auto)?;
                // A one-ink brush must remain recolourable. Keep RGB only
                // for an explicit full-colour stamp.
                Mask::new(w, h, inferred.bytes().to_vec())?
            }
            TipSource::DarkInk => Mask::new(
                w,
                h,
                pixels
                    .iter()
                    .map(|p| {
                        let value = ((54 * u32::from(p[0])
                            + 183 * u32::from(p[1])
                            + 19 * u32::from(p[2])
                            + 128)
                            >> 8) as u8;
                        crate::mul(255 - value, p[3])
                    })
                    .collect(),
            )?,
            TipSource::Alpha | TipSource::Colour => {
                let m = Mask::new(w, h, pixels.iter().map(|p| p[3]).collect())?;
                if source == TipSource::Colour {
                    m.with_inks(
                        pixels
                            .iter()
                            .flat_map(|p| {
                                if p[3] == 0 {
                                    [0; 3]
                                } else {
                                    [p[0], p[1], p[2]]
                                }
                            })
                            .collect(),
                    )?
                } else {
                    m
                }
            }
        };
        if mask.bytes().iter().all(|&v| v == 0) {
            return Err(BrushIssue::MissingTip);
        }
        let mut out = Self::new(name, BrushFormat::Irism);
        out.mapping.created_here = true;
        if let Some(active) = settings {
            if !active.valid() {
                return Err(BrushIssue::Invalid);
            }
            out.preset.tool = active.tool;
            out.preset.size = active.size;
            out.preset.opacity = active.opacity;
            out.preset.dynamics = active.dynamics;
        } else {
            out.preset.size = mask.diameter().min(2048.);
        }
        out.shapes.push(mask);
        if !out.valid() {
            return Err(BrushIssue::Invalid);
        }
        Ok(out)
    }

    /// A local mask can be reused as paper. Only its coverage is needed,
    /// never its original colour samples or the source's database ID.
    pub fn with_local_grain(&self, paper: Option<&Self>, name: &str) -> Result<Self> {
        if !self.is_local_original() || paper.is_some_and(|v| !v.is_local_original()) {
            return Err(BrushIssue::Invalid);
        }
        let mut out = self.clone();
        out.preset.library_id = None;
        out.preset.name = clean_name(name);
        out.grain = if let Some(paper) = paper {
            let tip = paper.shapes.first().ok_or(BrushIssue::MissingTip)?;
            let [w, h] = tip.size();
            Some(Mask::new(w, h, tip.bytes().to_vec())?)
        } else {
            None
        };
        if !out.valid() {
            return Err(BrushIssue::Invalid);
        }
        Ok(out)
    }

    /// Save or export the effective settings of this exact material.
    /// The new entry has no database identity until it is committed.
    pub fn local_variant(&self, name: &str, edited: Option<&StoredBrush>) -> Result<Self> {
        if !self.is_local_original() {
            return Err(BrushIssue::Invalid);
        }
        let mut out = self.clone();
        out.mapping.stock_slot = None;
        if let Some(p) = edited {
            if !p.valid()
                || self.preset.library_id.is_none()
                || self.preset.library_id != p.library_id
                || p.tool != self.preset.tool
            {
                return Err(BrushIssue::Invalid);
            }
            out.preset = p.clone();
        }
        out.preset.library_id = None;
        out.preset.name = clean_name(name);
        if !out.valid() {
            return Err(BrushIssue::Invalid);
        }
        Ok(out)
    }
}

// Keep the portable schema separate from the editable database record.
// The decoder cannot opt into refresh of installed profiles or confer
// authorship, even if an incoming file claims it was created locally.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    preset: StoredBrush,
    grain: bool,
    secondary: Option<dual::Geometry>,
}

fn put(w: &mut impl Write, data: &[u8]) -> Result<()> {
    w.write_all(data).map_err(|_| BrushIssue::Storage)
}
fn number(w: &mut impl Write, n: usize) -> Result<()> {
    put(w, &(n as u32).to_le_bytes())
}
fn put_mask(w: &mut impl Write, m: &Mask, colour: bool) -> Result<()> {
    let [width, height] = m.size();
    number(w, width)?;
    number(w, height)?;
    let inks = m.inks().filter(|_| colour);
    number(w, inks.map_or(0, <[u8]>::len))?;
    put(w, m.bytes())?;
    if let Some(inks) = inks {
        put(w, inks)?;
    }
    Ok(())
}
fn take(r: &mut impl Read, data: &mut [u8]) -> Result<()> {
    r.read_exact(data).map_err(|_| BrushIssue::Invalid)
}
fn read_number(r: &mut impl Read) -> Result<usize> {
    let mut n = [0; 4];
    take(r, &mut n)?;
    Ok(u32::from_le_bytes(n) as usize)
}
fn read_mask(r: &mut impl Read, left: &mut usize, colour: bool) -> Result<Mask> {
    let (w, h) = (read_number(r)?, read_number(r)?);
    Mask::check(w, h)?;
    let n = read_number(r)?;
    if n != 0 && (!colour || n != w * h * 3) {
        return Err(BrushIssue::Invalid);
    }
    *left = left.checked_sub(w * h + n).ok_or(BrushIssue::TooLarge)?;
    let mut bytes = vec![0; w * h];
    take(r, &mut bytes)?;
    if bytes.iter().all(|&v| v == 0) {
        return Err(BrushIssue::MissingTip);
    }
    let m = Mask::new(w, h, bytes)?;
    if n == 0 {
        return Ok(m);
    }
    let mut inks = vec![0; n];
    take(r, &mut inks)?;
    m.with_inks(inks)
}

pub(super) fn decode(data: &[u8], set: bool) -> Result<BrushPack> {
    let bytes = data.strip_prefix(MAGIC).ok_or(BrushIssue::Invalid)?;
    let (crc, body) = bytes.split_at_checked(4).ok_or(BrushIssue::Invalid)?;
    if crc != crc32fast::hash(body).to_le_bytes() {
        return Err(BrushIssue::Invalid);
    }
    let mut r = ZlibDecoder::new(body);
    let count = read_number(&mut r)?;
    if count == 0 || (!set && count != 1) {
        return Err(BrushIssue::Invalid);
    }
    if count > MAX_PRESETS {
        return Err(BrushIssue::TooLarge);
    }
    let mut left = MAX_BITMAPS;
    let mut pack = BrushPack::default();
    for _ in 0..count {
        let size = read_number(&mut r)?;
        if size > SETTINGS_LIMIT {
            return Err(BrushIssue::TooLarge);
        }
        let mut raw = vec![0; size];
        take(&mut r, &mut raw)?;
        let header: Header = serde_json::from_slice(&raw).map_err(|_| BrushIssue::Invalid)?;
        let p = header.preset;
        if p.library_id.is_some()
            || !p.valid()
            || p.name.is_empty()
            || p.name != clean_name(&p.name)
        {
            return Err(BrushIssue::Invalid);
        }
        let mut b = ImportedBrush::new(&p.name, BrushFormat::IrismImport);
        b.preset = p;
        b.mapping.secondary = header.secondary;
        b.shapes.push(read_mask(&mut r, &mut left, true)?);
        if header.grain {
            b.grain = Some(read_mask(&mut r, &mut left, false)?);
        }
        if b.mapping.secondary.is_some() {
            b.secondary = Some(read_mask(&mut r, &mut left, true)?);
        }
        if !b.valid() {
            return Err(BrushIssue::Invalid);
        }
        pack.push(b)?;
    }
    let mut tail = [0; 1];
    if r.read(&mut tail).map_err(|_| BrushIssue::Invalid)? != 0
        || !r.get_ref().is_empty()
        || pack.brushes.len() != count
    {
        return Err(BrushIssue::Invalid);
    }
    Ok(pack)
}

impl BrushLibrary {
    pub fn add_local_original(&mut self, tip: ImportedBrush) -> Result<i64> {
        if !tip.is_local_original() || !tip.valid() {
            return Err(BrushIssue::Invalid);
        }
        let mut pack = BrushPack::default();
        pack.push(tip)?;
        Ok(self.add_pack(&pack)?[0])
    }

    pub fn encode_originals(&self, ids: &[i64], active: Option<&StoredBrush>) -> Result<Vec<u8>> {
        self.encode_originals_while(ids, active, |_, _| true)?
            .ok_or(BrushIssue::Storage)
    }

    fn encode_originals_while(
        &self,
        ids: &[i64],
        active: Option<&StoredBrush>,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Option<Vec<u8>>> {
        if ids.is_empty() || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
            return Err(BrushIssue::Invalid);
        }
        if ids.len() > MAX_PRESETS {
            return Err(BrushIssue::TooLarge);
        }
        let mut bytes = Vec::from(MAGIC.as_slice());
        bytes.extend([0; 4]);
        let mut w = ZlibEncoder::new(bytes, Compression::fast());
        number(&mut w, ids.len())?;
        let mut left = MAX_BITMAPS;
        for (i, &id) in ids.iter().enumerate() {
            if !progress(i, ids.len()) {
                return Ok(None);
            }
            let source = self.get(id)?;
            let saved = source.local_variant(
                &source.preset.name,
                active.filter(|s| s.library_id == Some(id)),
            )?;
            if saved.shapes.len() != 1
                || !saved.dual_frames.is_empty()
                || saved.dual_grain.is_some()
                || saved.partial
            {
                return Err(BrushIssue::Invalid);
            }
            left = left
                .checked_sub(saved.memory())
                .ok_or(BrushIssue::TooLarge)?;
            let mut preset = saved.preset.clone();
            preset.tip_controls = Some(saved.controls());
            let header = Header {
                preset,
                grain: saved.grain.is_some(),
                secondary: saved.mapping.secondary,
            };
            let data = serde_json::to_vec(&header).map_err(|_| BrushIssue::Storage)?;
            if data.len() > SETTINGS_LIMIT {
                return Err(BrushIssue::TooLarge);
            }
            number(&mut w, data.len())?;
            put(&mut w, &data)?;
            put_mask(&mut w, &saved.shapes[0], true)?;
            if let Some(m) = &saved.grain {
                put_mask(&mut w, m, false)?;
            }
            if let Some(m) = &saved.secondary {
                put_mask(&mut w, m, true)?;
            }
        }
        let mut data = w.finish().map_err(|_| BrushIssue::Storage)?;
        if data.len() > MAX_FILE {
            return Err(BrushIssue::TooLarge);
        }
        let crc = crc32fast::hash(&data[12..]);
        data[8..12].copy_from_slice(&crc.to_le_bytes());
        if !progress(ids.len(), ids.len()) {
            return Ok(None);
        }
        Ok(Some(data))
    }

    /// Publish to a new path only. A name collision receives a suffix.
    pub fn export_originals(
        &self,
        path: &Path,
        ids: &[i64],
        active: Option<&StoredBrush>,
    ) -> Result<PathBuf> {
        self.export_originals_while(path, ids, active, |_, _| true)?
            .ok_or(BrushIssue::Storage)
    }

    pub fn export_originals_while(
        &self,
        path: &Path,
        ids: &[i64],
        active: Option<&StoredBrush>,
        progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Option<PathBuf>> {
        let ext = if ids.len() == 1 {
            "irbrush"
        } else {
            "irbrushset"
        };
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        {
            return Err(BrushIssue::Invalid);
        }
        let Some(bytes) = self.encode_originals_while(ids, active, progress)? else {
            return Ok(None);
        };
        crate::storage::write_new_raster(path, &bytes)
            .map(Some)
            .map_err(|_| BrushIssue::Storage)
    }
}
