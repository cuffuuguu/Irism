//! PSD/PSB interchange. Photoshop-specific data is never silently written over
//! the source. These are delivery copies; editing metadata remains in IRSP.
use crate::*;
use rust_motion_psd::{
    BlendMode as P, ChannelData, ColorMode, Compression, GroupSpec, LayerMask, LayerNode,
    LayerSpec, MaskData, MaskSpec, PixelData, PsdBuilder, PsdFile, Rect, Version,
};
use std::{collections::BTreeSet, io, path::Path, sync::Arc};
mod type_layer;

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
        ColorDodge => P::ColorDodge,
        ColorBurn => P::ColorBurn,
        Add => P::LinearDodge,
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
fn from_blend(b: P, r: &mut ImportReport) -> Blend {
    if b == P::PassThrough {
        return Blend::Normal;
    }
    Blend::ALL
        .into_iter()
        .find(|m| to_blend(*m) == b)
        .unwrap_or_else(|| {
            r.note(Warning::Blend);
            Blend::Normal
        })
}
fn allowed(s: &Page, i: usize) -> bool {
    s.chain(i).is_some_and(|v| {
        v.iter()
            .all(|&j| s.layers[j].role == Role::Artwork && s.layers[j].kind != Kind::Scene)
    })
}
fn bounds<const N: usize>(p: &Page, data: &Plane<N>, default: u8) -> [usize; 4] {
    let (mut left, mut top, mut right, mut bottom) = (p.w, p.h, 0, 0);
    for (&key, t) in data.iter() {
        let x = key as usize % p.cols() * SIDE;
        let y = key as usize / p.cols() * SIDE;
        for sy in 0..(p.h - y).min(SIDE) {
            let row = &t[sy * SIDE * N..(sy * SIDE + (p.w - x).min(SIDE)) * N];
            let chunks = row.as_chunks::<N>().0;
            let ink = |c: &[u8; N]| c[N - 1] != default;
            if let Some(l) = chunks.iter().position(ink) {
                left = left.min(x + l);
                top = top.min(y + sy);
                bottom = bottom.max(y + sy + 1);
                right = right.max(x + chunks.iter().rposition(ink).unwrap() + 1);
            }
        }
    }
    if right == 0 {
        [0, 0, 1, 1]
    } else {
        [left, top, right, bottom]
    }
}
fn crop<const N: usize>(page: &Page, data: &Plane<N>, bounds: [usize; 4], default: u8) -> Vec<u8> {
    let [left, top, right, bottom] = bounds;
    let mut out = vec![default; (right - left) * (bottom - top) * N];
    for y in top..bottom {
        let mut x = left;
        while x < right {
            let (k, i) = at(page.cols(), x, y);
            let n = (right - x).min(SIDE - x % SIDE);
            if let Some(t) = data.get(&k) {
                let d = ((y - top) * (right - left) + x - left) * N;
                out[d..d + n * N].copy_from_slice(&t[i * N..(i + n) * N])
            }
            x += n
        }
    }
    out
}
fn mask_spec(p: &Page, l: &Layer) -> Option<MaskSpec> {
    if !l.info.mask {
        return None;
    }
    let b = bounds(p, &l.mask, l.mask_default);
    let [x, y, u, v] = b;
    Some(MaskSpec {
        rect: Rect {
            left: x as i32,
            top: y as i32,
            right: u as i32,
            bottom: v as i32,
        },
        data: crop(p, &l.mask, b, l.mask_default),
        default_color: l.mask_default,
        disabled: !l.mask_enabled,
    })
}
fn layer_spec(p: &Page, l: &Layer) -> LayerSpec {
    let area = bounds(p, &l.tiles, 0);
    let [x, y, u, v] = area;
    let pixels = crop(p, &l.tiles, area, 0);
    let mut spec = LayerSpec::new(
        l.name.clone(),
        x as i32,
        y as i32,
        (u - x) as u32,
        (v - y) as u32,
        PixelData::Rgba8(pixels),
    );
    spec.opacity = l.opacity;
    spec.blend_mode = to_blend(l.blend);
    spec.clipping = l.clip;
    spec.visible = !l.hidden;
    spec.mask = mask_spec(p, l);
    spec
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
        if !l.clip {
            previous = allowed(p, i)
        }
        if !previous || !allowed(p, i) {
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
            builder.push_layer(layer_spec(p, l));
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
        };
        if self.page_count() > 1 {
            r.note(Warning::Pages)
        }
        for (i, layer) in self.layers.iter().enumerate() {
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
        if let Some(copy) = self.cleanup_export() {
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
            let cmyk = self.print_pixels()?;
            let mut samples = Vec::with_capacity(self.w * self.h * 5);
            for c in cmyk.as_chunks::<4>().0 {
                samples.extend_from_slice(c);
                samples.push(255)
            }
            builder = builder
                .color_mode(ColorMode::Cmyk)
                .icc_profile(self.proof_bytes().to_vec());
            builder.composite(PixelData::Cmyka8(samples));
            return builder.to_bytes().map_err(io::Error::other);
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
        if file.layers().len() != order.len() {
            return Err(invalid_art());
        }
        let mut text_index = 0;
        for (rec, index) in file.layers_mut().iter_mut().zip(order) {
            let Some(i) = index else { continue };
            let l = &p.layers[i];
            rec.flags.set_transparency_protected(l.alpha_lock);
            if let Some(item) = p.lettering(i)
                && type_layer::supported(item, kind)
            {
                rec.blocks.push(type_layer::encode(item, text_index));
                text_index += 1;
            }
            if l.kind == Kind::Group {
                rec.clipping = u8::from(l.clip);
                if let Some(mask) = mask_spec(p, l) {
                    let flags = if mask.disabled {
                        LayerMask::FLAG_DISABLED
                    } else {
                        0
                    };
                    let rect = mask.rect;
                    let ch = ChannelData::encode(
                        -2,
                        Compression::Rle,
                        &mask.data,
                        rect.width() as usize,
                        rect.height() as usize,
                        8,
                        version,
                    )
                    .map_err(io::Error::other)?;
                    rec.mask = MaskData::Mask(LayerMask::new(rect, mask.default_color, flags));
                    rec.channels.push(ch);
                }
            }
        }
        file.to_bytes().map_err(io::Error::other)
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
    report: &mut ImportReport,
) -> io::Result<()> {
    let dims = [doc.w, doc.h];
    for node in nodes {
        let idx = node.index();
        let rec = &file.layers()[idx];
        let src = file.layer(idx).ok_or_else(invalid_art)?;
        let id = doc.next;
        let mut dst = doc.page.fresh(imported_name(&rec.name(), id));
        dst.parent = parent;
        dst.opacity = mul(rec.opacity, rec.fill_opacity());
        dst.hidden = !rec.is_visible();
        dst.alpha_lock = rec.flags.transparency_protected();
        dst.clip = rec.clipping != 0;
        let mode = rec
            .section_divider()
            .and_then(|d| d.blend_mode)
            .unwrap_or(rec.blend_mode);
        dst.pass_through = node.is_group() && mode == P::PassThrough;
        dst.blend = from_blend(mode, report);
        if rec.blocks.iter().any(|b| {
            matches!(
                &b.key,
                b"lfx2"
                    | b"lrFX"
                    | b"vmsk"
                    | b"vsms"
                    | b"SoLd"
                    | b"PlLd"
                    | b"levl"
                    | b"curv"
                    | b"hue2"
                    | b"brit"
                    | b"SoCo"
                    | b"GdFl"
                    | b"PtFl"
                    | b"CgEd"
                    | b"vstk"
                    | b"artb"
            )
        }) {
            report.note(Warning::SpecialLayers)
        }
        if node.is_group() {
            dst.kind = Kind::Group;
            if dst.pass_through && (dst.opacity != 255 || rec.layer_mask().is_some()) {
                report.note(Warning::Blend)
            }
            receive_nodes(doc, file, node.children(), Some(id), report)?;
        } else if !rec.rect.is_empty() {
            if !rect_ok(rec.rect) {
                return Err(too_large());
            }
            if rec.rect.left < 0
                || rec.rect.top < 0
                || rec.rect.bottom > doc.h as i32
                || rec.rect.right > doc.w as i32
            {
                report.note(Warning::Cropped)
            }
            let image = src.rgba8().map_err(io::Error::other)?;
            dst.tiles = paste_plane(
                dims,
                [image.left, image.top],
                [image.width as usize, image.height as usize],
                &image.data,
                0,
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
                report.note(Warning::PsdText);
            } else {
                report.note(Warning::RasterText);
            }
        }
        if rec.layer_mask().is_some() {
            if !rect_ok(rec.channel_rect(-2)) || !rect_ok(rec.channel_rect(-3)) {
                return Err(too_large());
            }
            if let Some(mask) = src.user_mask() {
                let m = mask.map_err(io::Error::other)?;
                dst.mask = paste_plane(
                    dims,
                    [m.left, m.top],
                    [m.width as usize, m.height as usize],
                    &m.data,
                    m.default_value,
                )?;
                dst.info.mask = true;
                dst.mask_default = m.default_value;
                dst.mask_enabled = !rec.layer_mask().is_some_and(|v| v.disabled());
                if rec
                    .layer_mask()
                    .is_some_and(|m| m.parameters.is_some() || m.real.is_some())
                {
                    report.note(Warning::Mask)
                }
            }
        }
        if doc.layer_count() >= MAX_LAYERS || doc.tile_count() + dst.count() > MAX_TILES {
            return Err(too_large());
        }
        doc.layers.push(dst)
    }
    Ok(())
}
impl Engine {
    pub fn decode_photoshop(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() < 26 || bytes.len() > LIMIT || !bytes.starts_with(b"8BPS") {
            return Err(invalid_art());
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
            import_rgb(&mut doc, icc, &mut report)
        }
        if file.header.color_mode == ColorMode::Cmyk {
            report.note(Warning::Precision);
            if file.header.depth == 8
                && file.header.channels >= 4
                && !icc.is_empty()
                && check_icc(icc, true).is_ok()
            {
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
                doc.layers[0].tiles = Ink::from_bytes(w, h, &rgba, 0);
                doc.proof_profile = Arc::new(icc.to_vec());
                doc.settings.proof_name = "Embedded CMYK".into();
                report.note(Warning::Composite);
                return finish_import(doc, report);
            }
            report.note(Warning::Profile)
        }
        if !file.layers().is_empty()
            && file.layers().len() <= MAX_LAYERS * 2
            && matches!(
                file.header.color_mode,
                ColorMode::Rgb | ColorMode::Grayscale
            )
        {
            let nodes = file.layer_tree_max_depth(MAX_DEPTH + 1);
            doc.layers.clear();
            let ok = receive_nodes(&mut doc, &file, &nodes, None, &mut report).is_ok();
            if ok && !doc.layers.is_empty() && doc.page.valid() {
                return finish_import(doc, report);
            }
            doc.page = Page::new(w, h, 1).unwrap();
        }
        let merged = file.composite_rgba8().map_err(io::Error::other)?;
        doc.layers[0].tiles = Ink::from_bytes(w, h, &merged.data, 0);
        report.note(Warning::Composite);
        finish_import(doc, report)
    }
}
