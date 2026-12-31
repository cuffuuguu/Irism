//! A CSP layer mask owns a separate alpha pyramid and a colour thumbnail
//! atlas. Neither may share the source layer's render storage.
use super::*;
use crate::exchange::unsupported;
use csp_format::{
    database::{columns, quote},
    model::{LAYER_TYPE_MASKED, LAYER_TYPE_RASTER},
    offscreen::{BLOCK_SIZE, BlockData, InitColor},
};

fn store(
    f: &mut Clip,
    layer: i64,
    mut attr: Attribute,
    blocks: BlockData,
) -> io::Result<i64> {
    attr.set_block_sizes(&blocks.record_sizes());
    let key = new_external_id();
    let id = f.next_main_id("Offscreen").map_err(err)?;
    f.set_external(&key, blocks.to_bytes());
    f.database().execute(
        "INSERT INTO Offscreen (MainId,CanvasId,LayerId,Attribute,BlockData)
         VALUES (?1,?2,?3,?4,?5)",
        params![id, f.canvas.main_id, layer, attr.to_bytes(), key.as_bytes()],
    ).map_err(err)?;
    Ok(id)
}

pub(super) fn window(layer: &Layer, w: usize, h: usize) -> io::Result<(GrayImage, i64, i64)> {
    let mut rect = [0, 0, w as i64, h as i64];
    outer::Edit { before: None, after: layer, mask: true }.expand(&mut rect);
    let [x0, y0, x1, y1] = rect;
    let (width, height) = ((x1 - x0) as usize, (y1 - y0) as usize);
    if !shape_ok(width, height) {
        return Err(too_large());
    }
    let inner = layer.mask.bytes(w, h, layer.mask_default);
    let pixels = if (width, height) == (w, h) {
        inner
    } else {
        let mut all = vec![layer.mask_default; width * height];
        for (y, row) in inner.chunks_exact(w).enumerate() {
            let at = (y + (-y0) as usize) * width + (-x0) as usize;
            all[at..at + w].copy_from_slice(row);
        }
        layer.for_each_outer(true, |x, y, value| {
            let at = (i64::from(y) - y0) as usize * width + (i64::from(x) - x0) as usize;
            all[at..at + value.len()].copy_from_slice(value);
        });
        all
    };
    Ok((GrayImage { width: width as u32, height: height as u32, pixels }, x0, y0))
}

pub(super) fn level(
    f: &mut Clip,
    id: i64,
    image: &GrayImage,
    default: u8,
) -> io::Result<i64> {
    let mut p = Parameter::new(PixelKind::Alpha, image.width, image.height);
    p.block_pixels = 0; // No colour plane in CSP's mask layout.
    let init = InitColor {
        do_initialize: default != 0,
        alpha: u32::from(default) * 0x0101_0101,
        image_values: Vec::new(),
    };
    // A missing block takes InitColor. On a white mask even an all-zero
    // block is meaningful and must have its own compressed payload.
    let mut raw = Vec::with_capacity(p.block_count());
    for i in 0..p.block_count() {
        let (left, top) = p.block_origin(i);
        let width = BLOCK_SIZE.min(image.width - left) as usize;
        let mut block = None;
        for y in 0..BLOCK_SIZE.min(image.height - top) {
            let start = ((top + y) * image.width + left) as usize;
            let row = &image.pixels[start..start + width];
            if row.iter().any(|&v| v != default) {
                let at = (y * BLOCK_SIZE) as usize;
                let data = block.get_or_insert_with(|| vec![default; p.block_bytes()]);
                data[at..at + width].copy_from_slice(row);
            }
        }
        raw.push(block);
    }
    let data = BlockData::from_raw_blocks(&raw, p.block_bytes()).map_err(err)?;
    store(f, id, Attribute::new(&p, Some(&init)), data)
}

fn thumbnail(f: &mut Clip, layer: i64) -> io::Result<i64> {
    let p = Parameter::new(PixelKind::Color, 512, 512);
    let blocks = BlockData::from_raw_blocks(&vec![None; p.block_count()], p.block_bytes())
        .map_err(err)?;
    let off = store(f, layer, Attribute::new(&p, None), blocks)?;
    let thumb = f.next_main_id("LayerThumbnail").map_err(err)?;
    // CSP versions differ in their available atlas sizes. Populate the
    // standard fields only, leaving extension columns at their defaults.
    let mut names = Vec::new();
    let mut values = Vec::new();
    for (name, _) in columns(f.database(), "LayerThumbnail").map_err(err)? {
        let value = match name.as_str() {
            "MainId" => thumb,
            "CanvasId" => f.canvas.main_id,
            "LayerId" => layer,
            "ThumbnailOffscreen" => off,
            "ThumbnailCanvasWidth" => i64::from(f.canvas.width_px),
            "ThumbnailCanvasHeight" => i64::from(f.canvas.height_px),
            "ThumbnailFixMode" => -1,
            "ThumbnailColorTypeBlack" | "ThumbnailColorTypeWhite"
            | "ThumbnailPrewviewColorTypeBlack" | "ThumbnailPrewviewColorTypeWhite"
            | "ThumbnailPrewviewColorTypeOpacity" | "ThumbnailDrewUseCanvasAspect0"
            | "ThumbnailDrewUseCanvasAspect1" => 1,
            "ThumbnailPrewviewColorTypeImage" | "ThumbnailPrewviewColorTypeAlpha"
            | "ThumbnailPrewviewMaskThreshold" => 0x8000_0000,
            "ThumbnailDrewMode" | "ThumbnailUseDrawColor" | "ThumbnailMainColorRed"
            | "ThumbnailMainColorGreen" | "ThumbnailMainColorBlue" | "ThumbnailSubColorRed"
            | "ThumbnailSubColorGreen" | "ThumbnailSubColorBlue" | "ThumbnailColorTypeIndex"
            | "ThumbnailPrewviewColorTypeIndex" | "ThumbnailPrewviewMaskBinarize" => 0,
            s if s.starts_with("Thumbnail") &&
                (s.ends_with("NeedRefresh") || s.ends_with("NeedRefresh1")) => 5,
            _ => continue,
        };
        names.push(quote(&name));
        values.push(value);
    }
    let sql = format!("INSERT INTO LayerThumbnail ({}) VALUES ({})",
        names.join(","), vec!["?"; values.len()].join(","));
    f.database().execute(&sql, rusqlite::params_from_iter(values)).map_err(err)?;
    Ok(thumb)
}

pub(super) fn attach(f: &mut Clip, id: i64, layer: &Layer) -> io::Result<()> {
    let src = f.layers.get(id).ok_or_else(unsupported)?;
    if !matches!((src.kind, src.layer_type),
        (LayerKind::Raster, LAYER_TYPE_RASTER) | (LayerKind::Folder, 0))
        || src.has_mask()
        || src.row.int("LayerLayerMaskThumbnail") != 0
        || src.row.int("CanvasId") != f.canvas.main_id
        || src.row.is_set("TextLayerString")
        || ["TimeLineOriginalMaskMipmap", "LayerEffectAttached", "GradationFillInfo",
            "FilterLayerInfo", "FirstLayerObject", "ResizableImageInfo", "SpecialRenderType"]
            .iter().any(|field| src.row.truthy(field))
    {
        return Err(unsupported());
    }
    // The mask is in page coordinates even when the render is offset.
    let x = i32::try_from(-src.offset.0).map_err(|_| unsupported())?;
    let y = i32::try_from(-src.offset.1).map_err(|_| unsupported())?;
    let (mip, ox, oy) = write_mask(f, id, layer)?;
    let thumb = thumbnail(f, id)?;
    let changed = f.database().execute(
        "UPDATE Layer SET LayerType=COALESCE(LayerType,0) | ?1,
            LayerLayerMaskMipmap=?2,LayerLayerMaskThumbnail=?3,
            LayerMaskOffsetX=?4,LayerMaskOffsetY=?5,
            LayerMaskOffscrOffsetX=?7,LayerMaskOffscrOffsetY=?8
         WHERE MainId=?6 AND COALESCE(LayerLayerMaskMipmap,0)=0",
        params![LAYER_TYPE_MASKED, mip, thumb, x, y, id, ox, oy],
    ).map_err(err)?;
    if changed != 1 {
        return Err(unsupported());
    }
    Ok(())
}
