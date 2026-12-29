//! Interchange with CLIP STUDIO PAINT. Only a newly constructed canvas is
//! written. The source database of an imported drawing stays read-only.
use crate::*;
use csp_format::{
    ClipFile as Clip, GrayImage, LayerKind, NewCanvas, RgbaImage,
    edit::{NewLayer, mipmap_sizes, new_external_id},
    model::LayerNode,
    offscreen::{Attribute, Parameter, PixelKind, encode},
};
use rusqlite::params;
use std::{io, path::Path};
fn err(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}
fn blend(mode: Blend) -> i64 {
    use Blend::*;
    match mode {
        Normal => 0,
        Darken => 1,
        Multiply => 2,
        ColorBurn => 3,
        LinearBurn => 4,
        Subtract => 5,
        Lighten => 7,
        Screen => 8,
        ColorDodge => 9,
        Add => 11,
        Overlay => 14,
        SoftLight => 15,
        HardLight => 16,
        Difference => 21,
        Exclusion => 22,
        Hue => 23,
        Saturation => 24,
        Color => 25,
        Luminosity => 26,
        HardMix => 20,
        VividLight => 17,
        LinearLight => 18,
        PinLight => 19,
        LighterColor => 13,
        DarkerColor => 6,
        Divide => 36,
    }
}
fn read_layer(
    f: &Clip,
    doc: &mut Snapshot,
    parent: Option<u32>,
    node: &LayerNode,
    report: &mut ImportReport,
    depth: usize,
) -> io::Result<()> {
    if depth > MAX_DEPTH || doc.layer_count() >= MAX_LAYERS {
        return Err(too_large());
    }
    let src = &node.layer;
    let id = doc.next;
    let mut dst = doc.page.fresh(imported_name(&src.name, id));
    let (w, h) = (doc.w, doc.h);
    dst.parent = parent;
    dst.hidden = !src.visible;
    dst.opacity = (src.opacity_fraction() * 255.).round() as u8;
    dst.clip = src.clipping;
    dst.locked = src.row.int("LayerLock") & 1 != 0;
    dst.alpha_lock = src.row.int("LayerLock") & 16 != 0;
    if src.row.truthy("DraftLayer") {
        dst.role = Role::Practice
    }
    dst.pass_through = src.blend == 30;
    dst.blend = if dst.pass_through {
        Blend::Normal
    } else {
        Blend::ALL
            .into_iter()
            .find(|&b| blend(b) == src.blend)
            .unwrap_or_else(|| {
                report.note(Warning::Blend);
                match src.blend {
                    10 => Blend::ColorDodge,
                    12 => Blend::Add,
                    _ => Blend::Normal,
                }
            })
    };
    if src.kind.is_folder() {
        dst.kind = Kind::Group;
        if src.kind != LayerKind::Folder {
            report.note(Warning::SpecialLayers)
        }
        for child in &node.children {
            read_layer(f, doc, Some(id), child, report, depth + 1)?
        }
    } else if src.kind == LayerKind::Paper {
        let [r, g, b] = src.color("DrawColorMain").unwrap_or([255; 3]);
        dst.tiles = Ink::solid(w, h, [r, g, b, 255]);
    } else {
        if src.kind != LayerKind::Raster {
            report.note(Warning::SpecialLayers)
        }
        if src.render_mipmap != 0 {
            let (mut x, mut y, mut u, mut v) = (w as i64, h as i64, 0, 0);
            for (l, t, r, b) in f.stored_pixel_boxes(src).map_err(err)? {
                x = x.min(l.max(0));
                y = y.min(t.max(0));
                u = u.max(r.min(w as i64));
                v = v.max(b.min(h as i64))
            }
            if x < u && y < v {
                match f.layer_pixels_in_box(src, (x, y, u, v)) {
                    Ok(image) => {
                        dst.tiles = paste_plane(
                            [w, h],
                            [x as i32, y as i32],
                            [image.width as usize, image.height as usize],
                            &image.pixels,
                            0,
                        )?;
                        if src.kind != LayerKind::Raster && dst.tiles.is_empty() {
                            report.note(Warning::Unsupported)
                        }
                    }
                    Err(e) if src.kind == LayerKind::Raster => return Err(err(e)),
                    Err(_) => report.note(Warning::Unsupported),
                }
            } else if !matches!(src.kind, LayerKind::Raster | LayerKind::StoryInfo) {
                report.note(Warning::Unsupported)
            }
        } else {
            report.note(Warning::Unsupported)
        }
    }
    if src.has_mask() {
        let off = f.mipmap_base(src.mask_mipmap).map_err(err)?;
        if let Some(o) = off {
            let (mw, mh) = (o.parameter.width as usize, o.parameter.height as usize);
            if !shape_ok(mw, mh) {
                return Err(too_large());
            }
            match o.to_alpha() {
                Ok(gray) => {
                    let (x, y) = src.mask_origin();
                    let pos = [
                        i32::try_from(x).map_err(err)?,
                        i32::try_from(y).map_err(err)?,
                    ];
                    dst.mask = paste_plane([w, h], pos, [mw, mh], &gray.pixels, 255)?;
                    dst.info.mask = true;
                    dst.mask_enabled = src.mask_enabled;
                    dst.mask_default = 255;
                }
                Err(_) => report.note(Warning::Mask),
            }
        } else {
            report.note(Warning::Mask)
        }
    }
    if doc.tile_count() + dst.count() > MAX_TILES || doc.layer_count() >= MAX_LAYERS {
        return Err(too_large());
    }
    doc.layers.push(dst);
    Ok(())
}
impl Engine {
    pub fn decode_clip(data: Vec<u8>) -> io::Result<Self> {
        if !data.starts_with(b"CSFCHUNK") || data.len() > LIMIT {
            return Err(invalid_art());
        }
        let file = Clip::from_bytes(data).map_err(err)?;
        let f = &file;
        let c = &f.canvas;
        let (w, h) = (c.width_px as usize, c.height_px as usize);
        let mut report = ImportReport {
            format: "CLIP",
            warnings: vec![],
        };
        let mut doc = Snapshot::fresh(Page::new(w, h, 1).ok_or_else(too_large)?);
        doc.layers.clear();
        doc.settings.dpi = (c.resolution.round() as u16).clamp(1, 9600);
        if c.channel_bytes > 1 {
            report.note(Warning::Precision)
        }
        if !f.layers.unreachable.is_empty() {
            report.note(Warning::Unsupported)
        }
        let tree = &f.layers.root.children;
        let mut read_error = None;
        for node in tree {
            if let Err(e) = read_layer(f, &mut doc, None, node, &mut report, 0) {
                read_error = Some(e);
                break;
            }
        }
        if read_error.is_some() || doc.layers.is_empty() || !doc.valid() {
            if let Some(preview) = file.preview().map_err(err)? {
                let mut e = Self::from_rgba(
                    preview.width as usize,
                    preview.height as usize,
                    &preview.pixels,
                )
                .ok_or_else(too_large)?;
                report.note(if e.doc().width() == w && e.doc().height() == h {
                    Warning::Composite
                } else {
                    Warning::Thumbnail
                });
                e.import = report;
                e.state.settings.dpi = doc.settings.dpi;
                return Ok(e);
            }
            return Err(read_error.unwrap_or_else(invalid_art));
        }
        finish_import(doc, report)
    }
}
/// Encode a dedicated grayscale mip pyramid. No mask ink is burned into the
/// colour plane. A second reader verifies the external chunks independently.
fn write_mask(f: &mut Clip, layer: i64, w: usize, h: usize, raw: Vec<u8>) -> io::Result<i64> {
    let sizes = mipmap_sizes(w as u32, h as u32);
    let mip = f.next_main_id("Mipmap").map_err(err)?;
    let canvas = f.canvas.main_id;
    let mut ids = Vec::with_capacity(sizes.len());
    for _ in &sizes {
        ids.push(f.next_main_id("MipmapInfo").map_err(err)?)
    }
    let mut mask = GrayImage {
        width: w as u32,
        height: h as u32,
        pixels: raw,
    };
    for (level, &(width, height)) in sizes.iter().enumerate() {
        if level > 0 {
            let mut next = GrayImage::try_new(width, height).map_err(err)?;
            let stride = mask.width as usize;
            for y in 0..height as usize {
                for x in 0..width as usize {
                    let a = (x * 2).min(stride - 1);
                    let b = (a + 1).min(stride - 1);
                    let t = (y * 2).min(mask.height as usize - 1);
                    let u = (t + 1).min(mask.height as usize - 1);
                    let sum = [
                        t * stride + a,
                        t * stride + b,
                        u * stride + a,
                        u * stride + b,
                    ]
                    .into_iter()
                    .map(|j| mask.pixels[j] as u32)
                    .sum::<u32>();
                    next.pixels[y * width as usize + x] = ((sum + 2) / 4) as u8
                }
            }
            mask = next
        }
        let param = Parameter::new(PixelKind::Alpha, width, height);
        let mut attr = Attribute::new(&param, None);
        let blocks = encode(&param, None, Some(&mask)).map_err(err)?;
        attr.set_block_sizes(&blocks.record_sizes());
        let ext = new_external_id();
        let off = f.next_main_id("Offscreen").map_err(err)?;
        f.set_external(&ext, blocks.to_bytes());
        f.database().execute("INSERT INTO Offscreen (MainId,CanvasId,LayerId,Attribute,BlockData) VALUES (?1,?2,?3,?4,?5)",
   params![off,canvas,layer,attr.to_bytes(),ext.as_bytes()]).map_err(err)?;
        let scale = 100. / (1u64 << level) as f64;
        f.database().execute("INSERT INTO MipmapInfo (MainId,CanvasId,LayerId,ThisScale,Offscreen,NextIndex) VALUES (?1,?2,?3,?4,?5,?6)",
   params![ids[level],canvas,layer,scale,off,ids.get(level+1).copied().unwrap_or_default()]).map_err(err)?;
    }
    f.database().execute("INSERT INTO Mipmap (MainId,CanvasId,LayerId,MipmapCount,BaseMipmapInfo) VALUES (?1,?2,?3,?4,?5)",
  params![mip,canvas,layer,sizes.len()as i64,ids[0]]).map_err(err)?;
    Ok(mip)
}
fn send_layers(
    f: &mut Clip,
    doc: &Snapshot,
    parent: Option<u32>,
    dest: i64,
    display: Option<&DisplayTransform>,
) -> io::Result<usize> {
    let mut n = 0;
    let mut base_included = true;
    for layer in doc.layers.iter().filter(|l| l.parent == parent) {
        if !layer.clip {
            base_included = layer.role == Role::Artwork && layer.kind != Kind::Scene
        }
        if layer.role != Role::Artwork || layer.kind == Kind::Scene || !base_included {
            continue;
        }
        let folder = layer.kind == Kind::Group;
        let id = f
            .add_layer(
                dest,
                if folder {
                    NewLayer::Folder
                } else {
                    NewLayer::Raster
                },
                &layer.name,
            )
            .map_err(err)?;
        if folder {
            n += send_layers(f, doc, Some(layer.id), id, display)?
        } else if !layer.tiles.is_empty() {
            let mut img = RgbaImage {
                width: doc.w as u32,
                height: doc.h as u32,
                pixels: layer.tiles.bytes(doc.w, doc.h, 0),
            };
            if let Some(op) = display {
                op.paint(&mut img.pixels)?
            }
            f.set_layer_pixels(id, &img, (0, 0)).map_err(err)?
        }
        let mask = if layer.info.mask {
            write_mask(
                f,
                id,
                doc.w,
                doc.h,
                layer.mask.bytes(doc.w, doc.h, layer.mask_default),
            )?
        } else {
            0
        };
        let composite = if layer.pass_through {
            30
        } else {
            blend(layer.blend)
        };
        let flags = i64::from(!layer.hidden) + 2 * i64::from(layer.info.mask && layer.mask_enabled);
        let lock = i64::from(layer.locked) + 16 * i64::from(layer.alpha_lock);
        let opacity = (layer.opacity as i64 * 256 + 127) / 255;
        f.database().execute("UPDATE Layer SET LayerVisibility=?1,LayerLock=?2,LayerClip=?3,LayerComposite=?4,LayerOpacity=?5,LayerLayerMaskMipmap=?6 WHERE MainId=?7",
   params![flags,lock,i64::from(layer.clip),composite,opacity,mask,id]).map_err(err)?;
        n += 1;
    }
    Ok(n)
}
impl Snapshot {
    pub fn clip_bytes(&self) -> io::Result<Vec<u8>> {
        if let Some(copy) = self.cleanup_export() {
            return copy.clip_bytes();
        }
        if let Some(copy) = self.bake_adjustments_for_export() {
            return copy.clip_bytes();
        }
        let setup = NewCanvas {
            width: self.w as u32,
            height: self.h as u32,
            resolution: self.settings.dpi as f64,
            paper: None,
            layer_name: "Irism".into(),
        };
        let mut file = Clip::create(&setup).map_err(err)?;
        let root = file.canvas.root_folder;
        let starter = file
            .layer_children(root)
            .map_err(err)?
            .first()
            .copied()
            .ok_or_else(invalid_art)?;
        let display = self.display_transform(false)?;
        if send_layers(&mut file, self, None, root, display.as_ref())? == 0 {
            return Err(invalid_art());
        }
        file.remove_layer(starter).map_err(err)?;
        // A hidden top layer is a common export convention. Selecting it as
        // the initial paint target makes an otherwise valid file feel locked.
        let selected = self.current();
        let mut first_visible = None;
        for (l, _) in file.layers.flatten() {
            if l.kind == LayerKind::Raster && l.visible && !l.locked {
                first_visible = Some(l.main_id);
                if l.name == selected.name && selected.role == Role::Artwork && !selected.hidden {
                    break;
                }
            }
        }
        if let Some(id) = first_visible {
            file.database()
                .execute("UPDATE Canvas SET CanvasCurrentLayer=?1", [id])
                .map_err(err)?;
        }
        file.reload().map_err(err)?;
        file.update_preview().map_err(err)?;
        let bytes = file.to_bytes().map_err(err)?;
        if bytes.len() > LIMIT || !bytes.starts_with(b"CSFCHUNK") {
            return Err(invalid_art());
        }
        Ok(bytes)
    }
    pub fn save_clip(&self, path: &Path) -> io::Result<()> {
        atomic(path, &self.clip_bytes()?, false)
    }
}
