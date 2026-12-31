//! Interchange with CLIP STUDIO PAINT. Conventional exports start fresh,
//! source-preserving copies edit an in-memory duplicate, never the original.
mod gradient;
mod effect;
mod mask;
mod outer;
mod patch;
mod preview;
pub(crate) mod stack;
pub(crate) mod text;
mod correction;
mod vector;
use crate::*;
use csp_format::{
    ClipFile as Clip, GrayImage, LayerKind, NewCanvas, RgbaImage,
    edit::{NewLayer, mipmap_sizes, new_external_id},
    model::LayerNode,
    offscreen::{Attribute, Parameter, PixelKind},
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
        GlowDodge => 10,
        Add => 11,
        AddGlow => 12,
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
                report.layer_note(&src.name, Warning::Blend);
                Blend::Normal
            })
    };
    if src.kind.is_folder() {
        dst.kind = Kind::Group;
        if src.kind != LayerKind::Folder {
            report.layer_note(&src.name, Warning::SpecialLayers)
        }
        for child in &node.children {
            read_layer(f, doc, Some(id), child, report, depth + 1)?
        }
    } else if src.kind == LayerKind::Paper {
        if doc.span() > crate::memory::tile_limit().saturating_sub(doc.tile_count()) {
            return Err(too_large());
        }
        let [r, g, b] = src.color("DrawColorMain").unwrap_or([255; 3]);
        dst.tiles = Ink::solid(w, h, [r, g, b, 255]);
    } else if src.kind == LayerKind::Gradient
        && gradient::attach(src,&mut dst,w,h,doc.tile_count(),report)? {
        // The setting is the authoritative image, even without a cached bitmap.
    } else if src.kind == LayerKind::Correction && correction::attach(src, &mut dst) {
        // An adjustment has no raster cache of its own. Read its mask below.
    } else {
        let mut unavailable = false;
        if src.render_mipmap != 0
            && let Some(off) = f.mipmap_base(src.render_mipmap).map_err(err)?
        {
            let (ox, oy) = src.pixel_origin();
            let editable = src.kind == LayerKind::Raster && !src.row.truthy("LayerEffectAttached");
            if !outer::read(&mut dst, &off, (ox, oy), doc, None, editable,
                crate::memory::tile_limit().saturating_sub(doc.tile_count()))?
            {
                report.layer_note(&src.name, Warning::Cropped);
            }
            let (mut x, mut y, mut u, mut v) = (w as i64, h as i64, 0, 0);
            // Initialized blocks without a payload still have visible ink.
            // Don't replace those pixels with transparency on the next save.
            if src.kind == LayerKind::Raster
                && off
                    .attribute
                    .init_color()
                    .is_some_and(|c| c.do_initialize && c.alpha as u8 != 0)
            {
                x = ox.max(0);
                y = oy.max(0);
                u = (ox + i64::from(off.parameter.width)).min(w as i64);
                v = (oy + i64::from(off.parameter.height)).min(h as i64);
            } else {
                for (l, t, r, b) in off.stored_boxes() {
                    x = x.min((ox + i64::from(l)).max(0));
                    y = y.min((oy + i64::from(t)).max(0));
                    u = u.max((ox + i64::from(r)).min(w as i64));
                    v = v.max((oy + i64::from(b)).min(h as i64))
                }
            }
            if x < u && y < v {
                match off.to_rgba_region((x - ox, y - oy, u - ox, v - oy)) {
                    Ok(image) => {
                        dst.tiles = paste_plane(
                            [w, h],
                            [x as i32, y as i32],
                            [image.width as usize, image.height as usize],
                            &image.pixels,
                            0,
                        )?;
                        if src.kind != LayerKind::Raster && dst.tiles.is_empty() {
                            unavailable = true
                        }
                    }
                    Err(e) if src.kind == LayerKind::Raster => return Err(err(e)),
                    Err(_) => unavailable = true,
                }
            } else if !matches!(src.kind, LayerKind::Raster | LayerKind::StoryInfo) {
                unavailable = true
            }
        } else {
            unavailable = true
        }

        if unavailable && src.kind == LayerKind::Text && text::restore_cache(f, src, &mut dst, [w, h]) {
            // Border effects are applied separately by effect::preview.
            unavailable = false;
        }
        match src.kind {
            LayerKind::Text if text::attach(f, src, &mut dst, [w,h], doc.settings.dpi) => {
                report.layer_note(&src.name, Warning::PsdText);
            }
            LayerKind::Vector if vector::read(f, src, &mut dst, w, h) => {
                report.layer_note(&src.name, Warning::VectorAppearance);
                unavailable=false;
            }
            LayerKind::Text => report.layer_note(&src.name, Warning::RasterText),
            LayerKind::Raster => (),
            _ => report.layer_note(&src.name, Warning::SpecialLayers),
        }
        if unavailable {report.layer_note(&src.name,Warning::Unsupported);}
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
                    // CSP uses InitColor outside the mask rectangle. In
                    // particular an offset black mask must not expose a strip.
                    let outside = o.attribute.init_color().map_or(0, |init| init.alpha as u8);
                    dst.mask = paste_plane([w, h], pos, [mw, mh], &gray.pixels, outside)?;
                    dst.info.mask = true;
                    dst.mask_enabled = src.mask_enabled;
                    dst.mask_default = outside;
                    if !outer::read(&mut dst, &o, (x, y), doc, Some(&gray), true,
                        crate::memory::tile_limit().saturating_sub(doc.tile_count()))?
                    {
                        report.layer_note(&src.name, Warning::Cropped);
                    }
                }
                Err(_) => report.layer_note(&src.name, Warning::Mask),
            }
        } else {
            report.layer_note(&src.name, Warning::Mask)
        }
    }
    effect::preview(src, &mut dst, w, h, report)?;
    if doc.tile_count() + dst.count() > crate::memory::tile_limit() || doc.layer_count() >= MAX_LAYERS {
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
            affected: vec![],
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
        // The palette order in a CLIP tree is not Irism's postorder, and
        // names need not be unique. Use the stored id for a usable target.
        let current = c.row.int("CanvasCurrentLayer");
        let mut nodes = Vec::new();
        stack::postorder(tree, &mut nodes);
        let mut engine = finish_import(doc, report)?;
        if let Some(i) = nodes.iter().position(|&(id, _)| id == current)
            && engine.doc().info(i).is_some_and(|l| l.kind == Kind::Paint)
            && engine.doc().editable(i)
        {
            engine.select(i);
        }
        Ok(engine)
    }
}
/// Encode a dedicated grayscale mip pyramid. No mask ink is burned into the
/// colour plane. A second reader verifies the external chunks independently.
fn write_mask(f: &mut Clip, layer: i64, source: &Layer) -> io::Result<(i64, i64, i64)> {
    let (w, h) = (f.canvas.width_px as usize, f.canvas.height_px as usize);
    let (mut mask, x0, y0) = mask::window(source, w, h)?;
    let sizes = mipmap_sizes(mask.width, mask.height);
    let mip = f.next_main_id("Mipmap").map_err(err)?;
    let canvas = f.canvas.main_id;
    let mut ids = Vec::with_capacity(sizes.len());
    for _ in &sizes {
        ids.push(f.next_main_id("MipmapInfo").map_err(err)?)
    }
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
        let off = mask::level(f, layer, &mask, source.mask_default)?;
        let scale = 100. / (1u64 << level) as f64;
        f.database().execute("INSERT INTO MipmapInfo (MainId,CanvasId,LayerId,ThisScale,Offscreen,NextIndex) VALUES (?1,?2,?3,?4,?5,?6)",
   params![ids[level],canvas,layer,scale,off,ids.get(level+1).copied().unwrap_or_default()]).map_err(err)?;
    }
    f.database().execute("INSERT INTO Mipmap (MainId,CanvasId,LayerId,MipmapCount,BaseMipmapInfo) VALUES (?1,?2,?3,?4,?5)",
  params![mip,canvas,layer,sizes.len()as i64,ids[0]]).map_err(err)?;
    Ok((mip, x0, y0))
}
// Share the actual inclusion rule with the delivery dialog. A clipped
// layer inherits exclusion from its base, even if it is itself artwork.
fn export_rows(doc: &Snapshot, parent: Option<u32>) -> impl Iterator<Item = (usize, &Layer)> {
    let mut base_included = true;
    doc.layers.iter().enumerate().filter(move |(_, layer)| {
        if layer.parent != parent {
            return false;
        }
        let artwork = layer.role == Role::Artwork && layer.kind != Kind::Scene;
        if !layer.clip && layer.kind != Kind::Cleanup {
            base_included = artwork;
        }
        artwork && base_included
    })
}

fn send_layers(
    f: &mut Clip,
    doc: &Snapshot,
    parent: Option<u32>,
    dest: i64,
    display: Option<&DisplayTransform>,
    targets: &mut [Option<i64>; 2],
) -> io::Result<usize> {
    let mut n = 0;
    for (i, layer) in export_rows(doc, parent) {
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
            n += send_layers(f, doc, Some(layer.id), id, display, targets)?
        } else if let Some(vector) = layer.extra.vector.as_ref()
            && vector.extends_beyond(doc.w, doc.h)
        {
            // Conventional CLIP export rasterizes vectors. The existing
            // cache only covers the page, so add the missing strokes first.
            let mut rendered = layer.clone();
            vector.rasterize_outer(&mut rendered, doc.w, doc.h).ok_or_else(too_large)?;
            patch::layer_pixels(f, id, None, &rendered, false, display)?;
        } else if layer.outer_bounds(false).is_some() {
            patch::layer_pixels(f, id, None, layer, false, display)?;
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
        if layer.info.mask {
            mask::attach(f, id, layer)?;
        }
        // Prefer the actual active layer. Otherwise remember the topmost
        // editable raster, respecting hidden or locked ancestor folders.
        if !folder && doc.editable(i) && (!layer.alpha_lock || !layer.tiles.is_empty()) {
            targets[1] = Some(id);
            if i == doc.active() {
                targets[0] = Some(id);
            }
        }
        let composite = if layer.pass_through {
            30
        } else {
            blend(layer.blend)
        };
        let flags = i64::from(!layer.hidden) + 2 * i64::from(layer.info.mask && layer.mask_enabled);
        let lock = i64::from(layer.locked) + 16 * i64::from(layer.alpha_lock);
        let opacity = (layer.opacity as i64 * 256 + 127) / 255;
        f.database().execute("UPDATE Layer SET LayerVisibility=?1,LayerLock=?2,LayerClip=?3,LayerComposite=?4,LayerOpacity=?5 WHERE MainId=?6",
   params![flags,lock,i64::from(layer.clip),composite,opacity,id]).map_err(err)?;
        n += 1;
    }
    Ok(n)
}
impl Snapshot {
    /// Which original layers contribute to the regular CLIP export before
    /// object rasterization. A hidden artwork layer can still be included.
    pub fn clip_export_inclusion(&self) -> Vec<bool> {
        fn mark(doc: &Snapshot, parent: Option<u32>, included: &mut [bool]) {
            for (i, layer) in export_rows(doc, parent) {
                included[i] = true;
                if layer.kind == Kind::Group {
                    mark(doc, Some(layer.id), included);
                }
            }
        }
        let mut included = vec![false; self.layer_count()];
        mark(self, None, &mut included);
        included
    }

    pub fn clip_bytes(&self) -> io::Result<Vec<u8>> {
        if let Some(copy) = self.cleanup_export() {
            return copy.clip_bytes();
        }
        if let Some(copy) = self.layer_style_export()? {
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
        let mut targets = [None, None];
        if send_layers(&mut file, self, None, root, display.as_ref(), &mut targets)? == 0 {
            return Err(invalid_art());
        }
        file.remove_layer(starter).map_err(err)?;
        // A hidden top layer is a common export convention. Selecting it as
        // the initial paint target makes an otherwise valid file feel locked.
        if let Some(id) = targets[0].or(targets[1])
            .or_else(|| file.layers.root.children.last().map(|n| n.layer.main_id))
        {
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

pub(crate) fn preserve(data: Vec<u8>, before: &Snapshot, now: &Snapshot) -> io::Result<Vec<u8>> {
    use crate::exchange::unsupported;
    let mut file = Clip::from_bytes(data).map_err(err)?;
    // CSP caches open documents by file id. An edited Save As copy needs a
    // new document id, while each original layer retains its MainId and UUID.
    // Exact, untouched copies bypass this function in exchange::save_source_copy.
    file.renew_file_id();
    // ClipFile selects a single canvas. A global preview update would
    // otherwise also touch other pages in a multi-canvas database.
    let single_canvas: bool = file
        .database()
        .query_row(
            "SELECT (SELECT COUNT(*) FROM Canvas)=1 AND (SELECT COUNT(*) FROM CanvasPreview)<=1",
            [],
            |row| row.get(0),
        )
        .map_err(err)?;
    if !single_canvas {
        return Err(unsupported());
    }
    let stack = stack::Stack::prepare(&mut file, before, now)?;
    let mut refresh = patch::Thumbnails::default();
    let mut changed_ink = std::collections::BTreeSet::new();
    let mut moved = Vec::new();
    let mut reordered = std::collections::BTreeSet::new();
    let mut base_changed = now.layers.len() < before.layers.len();
    for (i, l) in now.layers.iter().enumerate() {
        let entry = stack.get(l.id)?;
        let (id, kind) = (entry.id, entry.kind);
        let source = entry.original.map(|index| &before.layers[index]);
        if let Some(old) = source {
            effect::guard(&file, id, old, l)?;
            let type_edit = old.extra.lettering != l.extra.lettering;
            let vector_edit = old.extra.vector != l.extra.vector;
            let ink_changed = old.tiles != l.tiles || !old.same_outer(l, false);
            let gradient_edit = old.extra.clip_gradient != l.extra.clip_gradient;
            let correction_edit = old.adjustment != l.adjustment
                || old.extra.clip_curve_points != l.extra.clip_curve_points;
            if kind == LayerKind::Text && (type_edit || l.tiles != old.tiles) {
                text::replace(&mut file, id, old, l)?;
            } else if kind == LayerKind::Vector && vector_edit {
                vector::patch(&mut file, id, old, l)?;
            } else if kind == LayerKind::Gradient && gradient_edit {
                gradient::patch(&mut file,id,old,l)?;
            } else if kind == LayerKind::Correction && correction_edit {
                correction::replace(&mut file, id, old, l)?;
            } else if ink_changed {
                if kind != LayerKind::Raster {
                    return Err(unsupported());
                }
                patch::layer_pixels(&mut file, id, Some(old), l, false, None)?;
            }
            let mask_changed = old.info.mask != l.info.mask
                || old.mask_default != l.mask_default || old.mask != l.mask
                || !old.same_outer(l, true);
            if !old.info.mask && l.info.mask {
                mask::attach(&mut file, id, l)?;
            } else if mask_changed && old.info.mask && l.info.mask {
                patch::layer_pixels(&mut file, id, Some(old), l, true, None)?;
            } else if mask_changed {
                return Err(unsupported());
            }
            if old.parent != l.parent {
                moved.push(id);
            }
            if entry.original != Some(i) {
                base_changed = true;
                // Inserting a layer shifts every row above it. Do not disturb
                // thumbnail data for unchanged layers or unrelated folders.
                if old.parent == l.parent && reordered.insert(l.parent) {
                    let children = |doc: &Snapshot| {
                        doc.layers.iter().filter(|a| a.parent == l.parent)
                            .map(|a| a.id).collect::<Vec<_>>()
                    };
                    if children(before) != children(now) {
                        refresh.mark(&file, stack.parent(l)?, false)?;
                    }
                }
            }
            if old.parent != l.parent
                || old.hidden != l.hidden
                || old.opacity != l.opacity
                || old.clip != l.clip
                || old.blend != l.blend
                || old.pass_through != l.pass_through
                || correction_edit
                || old.mask_enabled != l.mask_enabled
                || ink_changed
                || mask_changed
                || type_edit
                || vector_edit
                || gradient_edit
            {
                base_changed = true;
                changed_ink.insert(l.id);
                refresh.mark(&file, id, mask_changed)?;
            }
        } else {
            if l.info.mask {
                mask::attach(&mut file, id, l)?;
            }
            base_changed |= l.parent.is_some() || l.kind != Kind::Paint;
            refresh.mark(&file, id, false)?;
        }
        stack::properties(&file, id, source, l)?;
    }
    stack.relink(&mut file, now)?;
    for id in moved {
        refresh.mark(&file, id, false)?;
    }
    refresh.apply(&file)?;
    patch::cache::invalidate(&mut file, &stack, before, now, &changed_ink)?;
    let added = now.layers.get(before.layers.len()..).unwrap_or_default();
    if !base_changed && added.is_empty() {
        return file.to_bytes().map_err(err);
    }
    if !base_changed
        && added
            .iter()
            .all(|l| !l.clip && l.blend == Blend::Normal)
        && let Some(mut preview) = file.preview().map_err(err)?
    {
        // Keep the source application's own render of special layers under
        // ordinary new ink. Re-rendering these from raster caches could lose
        // corrections and unsupported effects even far from the retouch.
        for layer in added
            .iter()
            .filter(|l| !l.hidden && l.opacity > 0 && !l.tiles.is_empty())
        {
            let (mut image,(x,y))=stack::raster_window(
                now,layer,Some((preview.width,preview.height)),
            )?;
            for px in image.pixels.chunks_exact_mut(4) {
                px[3] = mul(px[3], layer.opacity);
            }
            preview.draw_over(&image,x,y);
        }
        file.set_preview(&preview).map_err(err)?;
    } else {
        preview::refresh(&mut file,before,now)?;
    }
    file.to_bytes().map_err(err)
}
