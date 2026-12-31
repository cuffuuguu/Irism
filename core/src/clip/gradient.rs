use super::*;
use crate::exchange::unsupported;
use csp_format::gradient::Gradient;
use std::sync::Arc;

fn parse(src: &csp_format::Layer) -> Option<Gradient> {
    let raw = src.row.blob("GradationFillInfo")?;
    if raw.len() > 128 * 1024
        || raw.len() < 8
        || u32::from_be_bytes(raw[..4].try_into().ok()?) as usize != raw.len()
    {
        return None;
    }
    let g = Gradient::parse(raw).ok()?;
    if g.ramp.stops.is_empty()
        || geometry(&g)
            .iter()
            .any(|x| !x.is_finite() || x.abs() > 1.0e9)
        || g.ramp
            .stops
            .iter()
            .flat_map(|s| &s.curve)
            .any(|(u, v)| !u.is_finite() || !v.is_finite())
    {
        return None;
    }
    Some(g)
}
fn geometry(g: &Gradient) -> [f64; 7] {
    let [w, h, turn] = g.ellipse;
    [w, h, turn, g.start.0, g.start.1, g.end.0, g.end.1]
}
fn draw(mut g: Gradient, origin: (i64, i64), w: usize, h: usize) -> Ink {
    let (x, y) = (origin.0 as f64, origin.1 as f64);
    g.start.0 += x;
    g.end.0 += x;
    g.start.1 += y;
    g.end.1 += y;
    if g.fill {
        let color = g
            .color(0.)
            .map(|v| (v * 255.).round().clamp(0., 255.) as u8);
        return if color[3] == 0 {
            Ink::default()
        } else {
            Ink::solid(w, h, color)
        };
    }
    let image = g.draw(w as u32, h as u32, 1.);
    Ink::from_bytes(w, h, &image.pixels, 0)
}
pub(super) fn attach(
    src: &csp_format::Layer,
    dst: &mut Layer,
    w: usize,
    h: usize,
    used: usize,
    report: &mut ImportReport,
) -> io::Result<bool> {
    let Some(g) = parse(src) else {
        return Ok(false);
    };
    // A procedural fill can be enormous even if its file record is tiny.
    if w.div_ceil(SIDE) * h.div_ceil(SIDE) > crate::memory::tile_limit().saturating_sub(used) {
        return Err(too_large());
    }
    if !g.fill {
        Arc::make_mut(&mut dst.extra).clip_gradient = Some((src.main_id, geometry(&g)));
    }
    report.layer_note(&src.name, Warning::GradientAppearance);
    dst.tiles = draw(g, src.offset, w, h);
    Ok(true)
}
fn place(g: &mut Gradient, [w, h, angle, x, y, u, v]: [f64; 7]) {
    g.ellipse = [w, h, angle];
    g.start = (x, y);
    g.end = (u, v);
}

impl Engine {
    pub fn can_adjust_clip_gradient(&self) -> bool {
        self.source_format() == Some("CLIP")
            && self.doc().layers[self.doc().active()]
                .extra
                .clip_gradient
                .is_some()
            && self.doc().editable(self.doc().active())
            && !self.is_drawing()
    }
    /// Offset in canvas pixels, relative scale about the start point.
    pub fn adjust_clip_gradient(&mut self, dx: f64, dy: f64, scale: f64) -> io::Result<bool> {
        if !self.can_adjust_clip_gradient()
            || !dx.is_finite()
            || !dy.is_finite()
            || !(0.01..=100.).contains(&scale)
        {
            return Err(unsupported());
        }
        let d = self.doc();
        let (id, mut coords) = d.layers[d.active()]
            .extra
            .clip_gradient
            .ok_or_else(unsupported)?;
        let file = Clip::from_bytes(self.foreign.as_ref().ok_or_else(unsupported)?.read()?)
            .map_err(err)?;
        let src = file.layers.get(id).ok_or_else(unsupported)?;
        let mut g = parse(src).ok_or_else(unsupported)?;
        if g.fill {
            return Err(unsupported());
        }
        place(&mut g, coords);
        // Do not overwrite a brush or transform made on the raster preview.
        if draw(g.clone(), src.offset, d.w, d.h) != d.layers[d.active()].tiles {
            return Err(unsupported());
        }
        if dx == 0. && dy == 0. && scale == 1. {
            return Ok(false);
        }
        coords[0] *= scale;
        coords[1] *= scale;
        for (i, delta) in [(3, dx), (4, dy)] {
            coords[i + 2] = coords[i] + delta + (coords[i + 2] - coords[i]) * scale;
            coords[i] += delta;
        }
        if coords.iter().any(|n| !n.is_finite() || n.abs() > 1.0e9) {
            return Err(unsupported());
        }
        place(&mut g, coords);
        let pixels = draw(g, src.offset, d.w, d.h);
        Ok(self.edit(move |s| {
            let i = s.active();
            let l = &mut s.layers[i];
            Arc::make_mut(&mut l.extra).clip_gradient = Some((id, coords));
            l.tiles = pixels;
            true
        }))
    }
}
pub(super) fn patch(file: &mut Clip, id: i64, old: &Layer, new: &Layer) -> io::Result<()> {
    let src = file.layers.get(id).ok_or_else(unsupported)?;
    let (layer_id, coords) = new.extra.clip_gradient.ok_or_else(unsupported)?;
    let g = parse(src).ok_or_else(unsupported)?;
    if layer_id != id || g.fill || old.extra.clip_gradient != Some((id, geometry(&g))) {
        return Err(unsupported());
    }
    let mut raw = src
        .row
        .blob("GradationFillInfo")
        .ok_or_else(unsupported)?
        .to_vec();
    let marker: Vec<u8> = 16u32
        .to_be_bytes()
        .into_iter()
        .chain("GradationSetting".encode_utf16().flat_map(u16::to_be_bytes))
        .collect();
    let mut matches = raw
        .windows(marker.len())
        .enumerate()
        .filter(|(_, s)| *s == marker)
        .map(|(i, _)| i);
    let start = matches.next().ok_or_else(unsupported)? + marker.len() + 12;
    if matches.next().is_some() {
        return Err(unsupported());
    }
    for (slot, (from, to)) in raw
        .get_mut(start..start + 56)
        .ok_or_else(unsupported)?
        .chunks_exact_mut(8)
        .zip(geometry(&g).into_iter().zip(coords))
    {
        if slot != from.to_be_bytes() {
            return Err(unsupported());
        }
        slot.copy_from_slice(&to.to_be_bytes());
    }
    if geometry(&Gradient::parse(&raw).map_err(err)?) != coords {
        return Err(unsupported());
    }
    file.set_layer_value(id, "GradationFillInfo", rusqlite::types::Value::Blob(raw))
        .map_err(err)
}
