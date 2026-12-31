//! PSD/PSB interchange. Photoshop-specific data is never silently written over
//! the source. These are delivery copies; editing metadata remains in IRSP.
use crate::*;
use rust_motion_psd::{
    BlendMode as P, ChannelData, ColorMode, Compression, GroupSpec, LayerMask, LayerNode,
    LayerSpec, MaskData, MaskSpec, PixelData, PsdBuilder, PsdFile, Rect, Version,
};
use std::{collections::BTreeSet, io, path::Path, sync::Arc};
mod planes;
mod preserve;

mod type_layer;
pub(crate) use preserve::preserve;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Photoshop {
    Psd,
    Psb,
    Parts,
    PrintPsd,
    PrintPsb,
}
impl Photoshop {
    pub fn ext(self) -> &'static str {
        if matches!(self, Self::Psb | Self::PrintPsb) {
            "psb"
        } else {
            "psd"
        }
    }
    pub fn print(self) -> bool {
        matches!(self, Self::PrintPsd | Self::PrintPsb)
    }
    pub fn command(id: &str) -> Option<Self> {
        Some(match id {
            "out.psd" => Self::Psd,
            "out.psb" => Self::Psb,
            "out.parts" => Self::Parts,
            "out.print.psd" => Self::PrintPsd,
            "out.print.psb" => Self::PrintPsb,
            _ => return None,
        })
    }
}
fn to_blend(b: Blend) -> P {
    use Blend::*;
    match b {
        Normal => P::Normal,
        Multiply => P::Multiply,
        Screen => P::Screen,
        Overlay => P::Overlay,
        Darken => P::Darken,
        Lighten => P::Lighten,
        SoftLight => P::SoftLight,
        HardLight => P::HardLight,
        ColorDodge | GlowDodge => P::ColorDodge,
        ColorBurn => P::ColorBurn,
        Add | AddGlow => P::LinearDodge,
        Subtract => P::Subtract,
        Difference => P::Difference,
        Exclusion => P::Exclusion,
        LinearBurn => P::LinearBurn,
        Hue => P::Hue,
        Saturation => P::Saturation,
        Color => P::Color,
        Luminosity => P::Luminosity,
        HardMix => P::HardMix,
        VividLight => P::VividLight,
        LinearLight => P::LinearLight,
        PinLight => P::PinLight,
        LighterColor => P::LighterColor,
        DarkerColor => P::DarkerColor,
        Divide => P::Divide,
    }
}
fn from_blend(b: P, r: &mut ImportReport, name: &str) -> Blend {
    if b == P::PassThrough {
        return Blend::Normal;
    }
    Blend::ALL
        .into_iter()
        .find(|m| to_blend(*m) == b)
        .unwrap_or_else(|| {
            r.layer_note(name, Warning::Blend);
            Blend::Normal
        })
}
fn allowed(s: &Page, i: usize) -> bool {
    s.chain(i).is_some_and(|v| {
        v.iter()
            .all(|&j| s.layers[j].role == Role::Artwork && s.layers[j].kind != Kind::Scene)
    })
}
fn mask_spec(p: &Page, l: &Layer, available: usize) -> io::Result<Option<MaskSpec>> {
    if !l.info.mask {
        return Ok(None);
    }
    let (rect, data) = planes::raster(p, l, &l.mask, l.mask_default, available)?;
    Ok(Some(MaskSpec {
        rect,
        data,
        default_color: l.mask_default,
        disabled: !l.mask_enabled,
    }))
}
fn append_mask(
    rec: &mut rust_motion_psd::LayerRecord,
    version: Version,
    mask: MaskSpec,
) -> io::Result<()> {
    let flags = if mask.disabled {
        LayerMask::FLAG_DISABLED
    } else {
        0
    };
    let rect = mask.rect;
    let ch = planes::encode_channel(
        -2,
        Compression::Rle,
        &mask.data,
        rect.width() as usize,
        rect.height() as usize,
        version,
    )?;
    rec.mask = MaskData::Mask(LayerMask::new(rect, mask.default_color, flags));
    rec.channels.push(ch);
    Ok(())
}
// Build the folder structure and layer IDs with empty raster placeholders.
// Encoding the actual channels after build() avoids retaining the sum of all
// uncompressed layer rectangles while constructing the merged preview.
fn layer_spec(l: &Layer) -> LayerSpec {
    let mut spec = LayerSpec::new(l.name.clone(), 0, 0, 0, 0, PixelData::Rgba8(Vec::new()));
    spec.opacity = l.opacity;
    spec.blend_mode = to_blend(l.blend);
    spec.clipping = l.clip;
    spec.visible = !l.hidden;
    spec
}

fn byte_limit(version: Version) -> usize {
    let limit = crate::memory::exchange_limit();
    if version == Version::Psd {
        limit.min(i32::MAX as usize)
    } else {
        limit
    }
}

fn serialize_file(file: &PsdFile) -> io::Result<Vec<u8>> {
    let limit = byte_limit(file.header.version);
    // Measure the dominant payload before allocating the output buffer.
    let mut size = file.image_data.data.len() as u64;
    if let Some(info) = &file.layer_info {
        size = size.saturating_add(info.unpadded_len(file.header.version).map_err(io::Error::other)?);
    }
    for resource in &file.resources {
        size = size.saturating_add(resource.data.len() as u64);
    }
    for block in &file.global_blocks {
        size = size.saturating_add(block.data.len() as u64);
    }
    if size > limit as u64 {
        return Err(too_large());
    }
    let bytes = file.to_bytes().map_err(io::Error::other)?;
    if bytes.len() > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

fn encode_layer(
    p: &Page,
    l: &Layer,
    rec: &mut rust_motion_psd::LayerRecord,
    version: Version,
    available: &mut usize,
) -> io::Result<()> {
    let mut resolved;
    let l = if let Some(vector) = &l.extra.vector
        && vector.extends_beyond(p.w, p.h)
    {
        resolved = l.clone();
        vector
            .rasterize_outer(&mut resolved, p.w, p.h)
            .ok_or_else(too_large)?;
        &resolved
    } else {
        l
    };
    if l.kind == Kind::Group {
        rec.clipping = u8::from(l.clip);
    } else {
        let area = planes::extent(p, l, &l.tiles, 0, Rect::default())?;
        for channel in &mut rec.channels {
            planes::write_channel(channel, version, p, l, &l.tiles, area, 0)?;
        }
        rec.rect = area;
    }
    if let Some(mask) = mask_spec(p, l, byte_limit(version))? {
        append_mask(rec, version, mask)?;
    }
    for ch in &rec.channels {
        *available = available.checked_sub(ch.data.len() + 2).ok_or_else(too_large)?;
    }
    Ok(())
}
fn send_children(
    p: &Page,
    parent: Option<u32>,
    builder: &mut PsdBuilder,
    order: &mut Vec<Option<usize>>,
) -> io::Result<()> {
    let mut previous = true;
    for (i, l) in p
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.parent == parent)
    {
        // Ancestors are checked by the recursive traversal itself.
        let include = l.role == Role::Artwork && l.kind != Kind::Scene;
        if !l.clip {
            previous = include;
        }
        if !previous || !include {
            continue;
        }
        if l.kind == Kind::Group {
            let mut group = GroupSpec::new(l.name.clone());
            group.visible = !l.hidden;
            group.opacity = l.opacity;
            group.blend_mode = if l.pass_through {
                P::PassThrough
            } else {
                to_blend(l.blend)
            };
            builder.begin_group(group);
            order.push(None);
            send_children(p, Some(l.id), builder, order)?;
            builder.end_group().map_err(io::Error::other)?;
        } else {
            builder.push_layer(layer_spec(l));
        }
        order.push(Some(i));
    }
    Ok(())
}
impl Snapshot {
    pub fn psd_preflight(&self, kind: Photoshop) -> ImportReport {
        let mut r = ImportReport {
            format: kind.ext(),
            warnings: vec![],
            affected: vec![],
        };
        if self.page_count() > 1 {
            r.note(Warning::Pages)
        }
        if (kind == Photoshop::Parts || kind.print()) && self.page.has_off_canvas() {
            r.note(Warning::CanvasOnly)
        }
        for (i, layer) in self.layers.iter().enumerate() {
            if matches!(layer.blend, Blend::AddGlow | Blend::GlowDodge)
                && matches!(kind, Photoshop::Psd | Photoshop::Psb)
                && allowed(&self.page, i)
            {
                r.layer_note(&layer.name, Warning::Blend);
            }
            if matches!(
                layer.kind,
                Kind::Paint | Kind::Group | Kind::Scene | Kind::Adjustment
            ) || !allowed(&self.page, i)
            {
                continue;
            }
            if let Some(item) = self.page.lettering(i)
                && matches!(item.object(), ComicObject::Text(_))
            {
                r.note(if type_layer::supported(item, kind) {
                    Warning::PsdText
                } else {
                    Warning::RasterText
                });
            } else {
                r.note(Warning::SpecialLayers);
            }
        }
        if kind == Photoshop::Parts {
            r.note(Warning::Parts)
        }
        if kind.print() {
            r.note(Warning::PrintMerge)
        } else if self.layers.iter().any(|l| l.adjustment.is_some()) {
            r.note(if kind == Photoshop::Parts {
                Warning::ToneOmitted
            } else {
                Warning::ToneBaked
            })
        }
        r
    }
    pub fn photoshop(&self, kind: Photoshop) -> io::Result<Vec<u8>> {
        // The merged buffer and encoded planes coexist even when every
        // layer is sparse. Check before baking effects or allocating either.
        planes::ReadBudget::new(0).check(self.w * self.h, if kind.print() { 10 } else { 8 })?;
        if let Some(copy) = self.cleanup_export() {
            return copy.photoshop(kind);
        }
        if !kind.print() && let Some(copy) = self.layer_style_export()? {
            return copy.photoshop(kind);
        }
        if !kind.print()
            && kind != Photoshop::Parts
            && let Some(copy) = self.bake_adjustments_for_export()
        {
            return copy.photoshop(kind);
        }
        let version = if kind.ext() == "psb" {
            Version::Psb
        } else {
            Version::Psd
        };
        if version == Version::Psd && (self.w > 30000 || self.h > 30000) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "PSD exceeds 30,000 px. Use PSB.",
            ));
        }
        let mut builder = PsdBuilder::new(self.w as u32, self.h as u32)
            .version(version)
            .resolution(self.settings.dpi as f64);
        if kind.print() {
            let mut samples = self.print_pixels()?;
            let n = self.w * self.h;
            samples.try_reserve_exact(n).map_err(|_| too_large())?;
            samples.resize(n * 5, 255);
            for i in (0..n).rev() {
                samples.copy_within(i * 4..i * 4 + 4, i * 5);
                samples[i * 5 + 4] = 255;
            }
            builder = builder
                .color_mode(ColorMode::Cmyk)
                .icc_profile(self.proof_bytes().to_vec());
            builder.composite(PixelData::Cmyka8(samples));
            let file = builder.build().map_err(io::Error::other)?;
            drop(builder);
            return serialize_file(&file);
        }
        let parts;
        let p = if kind == Photoshop::Parts {
            parts = self.parts_page()?;
            &parts
        } else {
            &self.page
        };
        builder = builder.icc_profile(if kind == Photoshop::Parts {
            RgbSpace::Srgb.icc()?
        } else {
            self.profile_bytes()?
        });
        let mut order = vec![];
        send_children(p, None, &mut builder, &mut order)?;
        if order.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "No artwork layers for delivery",
            ));
        }
        builder.composite(PixelData::Rgba8(p.rgba(false)));
        let mut file = builder.build().map_err(io::Error::other)?;
        drop(builder);
        if file.layers().len() != order.len() {
            return Err(invalid_art());
        }
        let mut text_index = 0;
        let mut available = byte_limit(version)
            .checked_sub(file.image_data.data.len())
            .ok_or_else(too_large)?;
        for (rec, index) in file.layers_mut().iter_mut().zip(order) {
            let Some(i) = index else { continue };
            let l = &p.layers[i];
            encode_layer(p, l, rec, version, &mut available)?;
            preserve::write_locks(rec, &l.info)?;
            if let Some(item) = p.lettering(i)
                && type_layer::supported(item, kind)
            {
                rec.blocks.push(type_layer::encode(item, text_index));
                text_index += 1;
            }
        }
        serialize_file(&file)
    }
    pub fn save_psd(&self, path: &Path, kind: Photoshop) -> io::Result<()> {
        atomic(path, &self.photoshop(kind)?, false)
    }
    /// Fold a base and clipped siblings into a single sRGB cutout. Preserve
    /// folder masks on descendants, even when hidden helpers were removed.
    fn parts_page(&self) -> io::Result<Page> {
        let mut out = Page::new(self.w, self.h, 1).unwrap();
        out.layers.clear();
        let mut names = BTreeSet::new();
        let display = self.display_transform(false)?;
        for (i, base) in self.layers.iter().enumerate() {
            if base.clip
                || base.adjustment.is_some()
                || base.kind == Kind::Group
                || !self.visible(i)
                || !allowed(self, i)
            {
                continue;
            }
            let mut group = self.page.clone();
            group.layers = vec![base.clone()];
            for (k, l) in self
                .layers
                .iter()
                .enumerate()
                .skip(i + 1)
                .filter(|(_, l)| l.parent == base.parent)
            {
                if !l.clip {
                    break;
                }
                if allowed(self, k)
                    && self.visible(k)
                    && l.kind != Kind::Group
                    && l.adjustment.is_none()
                {
                    group.layers.push(l.clone())
                }
            }
            for l in &mut group.layers {
                l.parent = None
            }
            let keys: BTreeSet<u32> = base.tiles.keys().copied().collect();
            let mut name = base
                .name
                .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
            let root = name.clone();
            let mut suffix = 1;
            while names.contains(&name) {
                suffix += 1;
                name = format!("{root}_{suffix}")
            }
            let mut layer = out.fresh(&name);
            let parents = self.chain(i).ok_or_else(invalid_art)?;
            for key in keys {
                let mut t = vec![0; BYTES];
                group.compose(key, &mut t, None, View::EXPORT);
                for &idx in &parents[1..] {
                    let folder = &self.layers[idx];
                    let mask = folder.mask.get(&key);
                    for (j, pixel) in t.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let m = if folder.info.mask && folder.mask_enabled {
                            mask.map_or(folder.mask_default, |v| v[j])
                        } else {
                            255
                        };
                        pixel[3] = mul(pixel[3], mul(folder.opacity, m));
                        if pixel[3] == 0 {
                            *pixel = [0; 4]
                        }
                    }
                }
                if let Some(d) = &display {
                    d.paint(&mut t)?
                }
                if t.as_chunks::<4>().0.iter().any(|v| v[3] != 0) {
                    layer.tiles.insert(key, Arc::new(t));
                }
            }
            if layer.tiles.is_empty() {
                continue;
            }
            names.insert(name);
            out.layers.push(layer);
        }
        if out.layers.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "No visible painted parts",
            ));
        }
        Ok(out)
    }
}
fn rect_ok(r: Rect) -> bool {
    r.width() >= 0
        && r.height() >= 0
        && (r.is_empty() || shape_ok(r.width() as usize, r.height() as usize))
}
fn receive_nodes(
    doc: &mut Snapshot,
    file: &PsdFile,
    nodes: &[LayerNode],
    parent: Option<u32>,
    budget: &mut planes::ReadBudget,
    report: &mut ImportReport,
) -> io::Result<()> {
    let dims = [doc.w, doc.h];
    for (sibling, node) in nodes.iter().enumerate() {
        let idx = node.index();
        let rec = &file.layers()[idx];
        // A clipped first sibling has no base in this folder. Showing it
        // against an unrelated layer would misrepresent the source.
        if rec.clipping > 1 || (sibling == 0 && rec.clipping != 0) {
            return Err(invalid_art());
        }
        let src = file.layer(idx).ok_or_else(invalid_art)?;
        let id = doc.next;
        let mut dst = doc.page.fresh(imported_name(&rec.name(), id));
        dst.parent = parent;
        dst.opacity = mul(rec.opacity, rec.fill_opacity());
        dst.hidden = !rec.is_visible();
        preserve::read_locks(rec, &mut dst.info);
        dst.clip = rec.clipping != 0;
        let mode = rec
            .section_divider()
            .and_then(|d| d.blend_mode)
            .unwrap_or(rec.blend_mode);
        dst.pass_through = node.is_group() && mode == P::PassThrough;
        dst.blend = from_blend(mode, report, &dst.name);
        if mode == P::PassThrough
            && (!node.is_group()
                || dst.opacity != 255
                || rec.layer_mask().is_some()
                || dst.clip
                || nodes.get(sibling + 1).is_some_and(|n| file.layers()[n.index()].clipping != 0))
        {
            report.layer_note(&dst.name, Warning::Blend);
        }
        if rec.blocks.iter().any(|b| {
            matches!(
                &b.key,
                b"lfx2"
                    | b"lfxs"
                    | b"lmfx"
                    | b"lrFX"
                    | b"vmsk"
                    | b"vsms"
                    | b"SoLd"
                    | b"SoLE"
                    | b"PlLd"
                    | b"levl"
                    | b"curv"
                    | b"hue2"
                    | b"blwh"
                    | b"vibA"
                    | b"grdm"
                    | b"selc"
                    | b"expA"
                    | b"brit"
                    | b"SoCo"
                    | b"GdFl"
                    | b"PtFl"
                    | b"CgEd"
                    | b"vstk"
                    | b"artb"
            )
        }) {
            report.layer_note(&dst.name, Warning::SpecialLayers)
        }
        if node.is_group() {
            dst.kind = Kind::Group;
            receive_nodes(doc, file, node.children(), Some(id), budget, report)?;
        } else if !rec.rect.is_empty() {
            if !rect_ok(rec.rect) {
                return Err(too_large());
            }
            budget.check(rec.rect.width() as usize * rec.rect.height() as usize, 8)?;
            let image = src.rgba8().map_err(io::Error::other)?;
            dst.tiles = planes::receive(
                doc,
                &mut dst,
                rec.rect,
                &image.data,
                0,
                budget,
                report,
            )?;
        }
        if let Some(block) = rec
            .blocks
            .iter()
            .find(|b| matches!(&b.key, b"TySh" | b"tySh"))
        {
            if !node.is_group()
                && !rec.rect.is_empty()
                && let Some(text) = type_layer::decode(block, dims, rec.rect)
            {
                dst.kind = Kind::Lettering;
                Arc::make_mut(&mut dst.extra).lettering = Some(text);
                report.layer_note(&dst.name, Warning::PsdText);
            } else {
                report.layer_note(&dst.name, Warning::RasterText);
            }
        }
        let has_mask_data = rec.channel(-2).is_some() || rec.channel(-3).is_some();
        if matches!(rec.mask, MaskData::Raw(_)) || rec.layer_mask().is_some() != has_mask_data {
            report.layer_note(&dst.name, Warning::Mask);
        } else if has_mask_data {
            if !rect_ok(rec.channel_rect(-2)) || !rect_ok(rec.channel_rect(-3)) {
                return Err(too_large());
            }
            let real = rec.channel(-3).is_some();
            let rect = rec.channel_rect(if real { -3 } else { -2 });
            budget.check(rect.width() as usize * rect.height() as usize, 5)?;
            if let Some(mask) = src.user_mask() {
                let m = mask.map_err(io::Error::other)?;
                dst.info.mask = true;
                dst.mask_default = m.default_value;
                dst.mask = planes::receive(
                    doc,
                    &mut dst,
                    Rect::from_xywh(m.left, m.top, m.width, m.height),
                    &m.data,
                    m.default_value,
                    budget,
                    report,
                )?;
                // user_mask() prefers the real user mask (-3), whose
                // enable flag may differ from the cached composite mask (-2).
                let mask = rec.layer_mask().ok_or_else(invalid_art)?;
                let flags = if real {
                    mask.real.map_or(mask.flags, |r| r.flags)
                } else {
                    mask.flags
                };
                dst.mask_enabled = flags & LayerMask::FLAG_DISABLED == 0;
                if real || mask.parameters.is_some() || mask.real.is_some()
                    || flags & !LayerMask::FLAG_DISABLED != 0
                {
                    report.layer_note(&dst.name, Warning::Mask)
                }
            }
        }
        doc.layers.push(dst)
    }
    Ok(())
}
fn receive_layers(
    doc: &mut Snapshot,
    file: &PsdFile,
    mut budget: planes::ReadBudget,
    report: &mut ImportReport,
) -> io::Result<()> {
    if file.layers().len() > MAX_LAYERS * 2 {
        return Err(too_large());
    }
    let nodes = file.layer_tree_max_depth(MAX_DEPTH + 1);
    // The library recovers malformed trees by hoisting children or dropping
    // deep descendants. Require a one-to-one mapping before decoding pixels.
    let mut offset = 0;
    let mut indices = Vec::new();
    preserve::original_indices(&nodes, &mut indices, &mut offset)?;
    if offset != file.layers().len() || indices.is_empty() {
        return Err(invalid_art());
    }
    if indices.len() > MAX_LAYERS {
        return Err(too_large());
    }
    doc.layers.clear();
    doc.layers.reserve(indices.len());
    receive_nodes(doc, file, &nodes, None, &mut budget, report)?;
    if !doc.page.valid() {
        return Err(invalid_art());
    }
    Ok(())
}

impl Engine {
    pub fn decode_photoshop(bytes: &[u8]) -> io::Result<Self> {
        Self::decode_photoshop_with_budget(bytes, planes::ReadBudget::new(bytes.len()))
    }
    fn decode_photoshop_with_budget(bytes: &[u8], budget: planes::ReadBudget) -> io::Result<Self> {
        if bytes.len() < 26 || !bytes.starts_with(b"8BPS") {
            return Err(invalid_art());
        }
        if bytes.len() > crate::memory::exchange_limit() {
            return Err(too_large());
        }
        let w = u32::from_be_bytes(bytes[18..22].try_into().unwrap()) as usize;
        let h = u32::from_be_bytes(bytes[14..18].try_into().unwrap()) as usize;
        if !shape_ok(w, h) {
            return Err(too_large());
        }
        let file = PsdFile::from_bytes(bytes).map_err(io::Error::other)?;
        let mut report = ImportReport {
            format: if file.header.version == Version::Psb {
                "PSB"
            } else {
                "PSD"
            },
            warnings: vec![],
            affected: vec![],
        };
        let mut doc = Snapshot::fresh(Page::new(w, h, 1).ok_or_else(too_large)?);
        if let Some(res) = file.resolution() {
            doc.settings.dpi = ((res.h_res_fixed as f64 / 65536.).round() as u16).clamp(1, 9600)
        }
        if file.header.depth != 8 {
            report.note(Warning::Precision)
        }
        let icc = file.icc_profile().unwrap_or_default();
        if file.header.color_mode == ColorMode::Rgb {
            if file.header.channels > 3 + u16::from(file.merged_has_alpha()) {
                report.note(Warning::PsdChannels);
            }
            import_rgb(&mut doc, icc, &mut report)
        }
        if file.header.color_mode == ColorMode::Cmyk {
            report.note(Warning::Precision);
            if file.header.depth == 8
                && file.header.channels >= 4
                && !icc.is_empty()
                && check_icc(icc, true).is_ok()
            {
                if file.has_real_merged_data() == Some(false) {
                    return Err(invalid_art());
                }
                budget.check_merged(&file)?;
                let raw = file.decode_merged().map_err(io::Error::other)?;
                let n = w * h;
                if raw.len() < n * 4 {
                    return Err(invalid_art());
                }
                let mut ink = vec![0; n * 4];
                for (i, pix) in ink.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    for j in 0..4 {
                        pix[j] = 255 - raw[j * n + i]
                    }
                }
                let rgb = Convert::new(icc, true, &[], false, doc.settings.intent)?.run(&ink)?;
                let mut rgba = opaque(&rgb);
                if raw.len() >= n * 5 && file.merged_has_alpha() {
                    for (p, &a) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(&raw[n * 4..]) {
                        p[3] = a
                    }
                }
                drop(raw);
                drop(ink);
                drop(rgb);
                use_merged(&mut doc, &rgba, budget, &mut report)?;
                doc.proof_profile = Arc::new(icc.to_vec());
                doc.settings.proof_name = "Embedded CMYK".into();
                report.note(Warning::Composite);
                return finish_import(doc, report);
            }
            report.note(Warning::Profile)
        }
        if !file.layers().is_empty()
            && matches!(
                file.header.color_mode,
                ColorMode::Rgb | ColorMode::Grayscale
            )
        {
            let mut layered = report.clone();
            match receive_layers(&mut doc, &file, budget, &mut layered) {
                Ok(()) => return finish_import(doc, layered),
                Err(err) if file.has_real_merged_data() == Some(false) => return Err(err),
                Err(err) if err.kind() == io::ErrorKind::InvalidInput => {
                    report.note(Warning::PsdLayerLimit);
                }
                Err(_) => report.note(Warning::Unsupported),
            }
            doc.page = Page::new(w, h, 1).unwrap();
        }
        if file.has_real_merged_data() == Some(false) {
            return Err(invalid_art());
        }
        budget.check_merged(&file)?;
        let merged = file.composite_rgba8().map_err(io::Error::other)?;
        use_merged(&mut doc, &merged.data, budget, &mut report)?;
        report.note(Warning::Composite);
        finish_import(doc, report)
    }
}

fn use_merged(
    doc: &mut Snapshot,
    bytes: &[u8],
    mut budget: planes::ReadBudget,
    report: &mut ImportReport,
) -> io::Result<()> {
    let mut layer = doc.layers[0].clone();
    let rect = Rect::from_xywh(0, 0, doc.w as u32, doc.h as u32);
    layer.tiles = planes::receive(doc, &mut layer, rect, bytes, 0, &mut budget, report)?;
    doc.layers[0] = layer;
    Ok(())
}
