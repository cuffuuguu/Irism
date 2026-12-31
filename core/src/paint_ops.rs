use crate::*;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Line,
    Rectangle,
    Ellipse,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Adjustment {
    Invert,
    Greyscale,
    Threshold(u8),
    Hsv {
        hue: f32,
        saturation: f32,
        brightness: f32,
    },
    Levels {
        black: u8,
        white: u8,
        gamma: f32,
    },
    Balance([i16; 3]),
    ScreenTone {
        pitch: u16,
        degrees: f32,
    },
    Blur(u8),
}
/// Span fill. Each row segment is queued once. Dragged cells get a
/// separate label so a sweep out of a closed area cannot flood the paper.
pub(crate) fn flood(mask: &mut [u8], w: usize, h: usize, x: usize, y: usize, from: u8, to: u8) {
    debug_assert_ne!(from, to);
    if x >= w || y >= h || mask[y * w + x] != from {
        return;
    }
    let span = |mask: &mut [u8], x: usize, y: usize| {
        let row = &mut mask[y * w..(y + 1) * w];
        let mut l = x;
        let mut r = x + 1;
        while l > 0 && row[l - 1] == from {
            l -= 1
        }
        while r < w && row[r] == from {
            r += 1
        }
        row[l..r].fill(to);
        (l, r, y)
    };
    let mut todo = vec![span(mask, x, y)];
    while let Some((l, r, row)) = todo.pop() {
        for j in [row.wrapping_sub(1), row + 1] {
            if j >= h {
                continue;
            }
            let mut x = l;
            while x < r {
                if mask[j * w + x] != from {
                    x += 1;
                    continue;
                }
                let next = span(mask, x, j);
                x = next.1;
                todo.push(next)
            }
        }
    }
}

struct RegionQuery {
    source: SampleOptions,
    tolerance: u8,
    gap: u8,
    expand: i8,
    contiguous: bool,
}

fn perimeter(w: usize, h: usize) -> impl Iterator<Item = usize> {
    (0..w)
        .flat_map(move |i| [i, (h - 1) * w + i])
        .chain((0..h).flat_map(move |j| [j * w, (j + 1) * w - 1]))
}

/// Reopen a virtual bridge only when it connects enclosed spaces.
/// Any bridge touching the outer paper stays closed, including a run
/// with only one pixel facing the exterior.
pub(crate) fn recover_narrow(mask: &mut [u8], w: usize, h: usize) {
    if !mask.contains(&2) {
        return;
    }
    for i in perimeter(w, h) {
        if mask[i] == 1 {
            flood(mask, w, h, i % w, i / w, 1, 3);
        }
    }
    for i in 0..mask.len() {
        if mask[i] != 2 {
            continue;
        }
        let (x, y) = (i % w, i / w);
        if x == 0
            || y == 0
            || x + 1 == w
            || y + 1 == h
            || [i - 1, i + 1, i - w, i + w]
                .into_iter()
                .any(|j| mask[j] == 3)
        {
            flood(mask, w, h, x, y, 2, 0);
        }
    }
    for v in mask {
        *v = u8::from(*v != 0);
    }
}

/// Grow only uphill, stopping before a plateau or falling edge. Label
/// growth separately so it cannot repeatedly restart the radius budget.
pub(crate) fn grow_to_ink(mask: &mut [u8], density: &[u8], w: usize, radius: usize) {
    let h = mask.len() / w;
    for i in 0..mask.len() {
        if mask[i] != 255 {
            continue;
        }
        let (x, y) = (i % w, i / w);
        for (dx, dy) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let mut u = x;
            let mut v = y;
            let mut last = density[i];
            for _ in 0..radius {
                u = u.wrapping_add_signed(dx);
                v = v.wrapping_add_signed(dy);
                if u >= w || v >= h {
                    break;
                }
                let j = v * w + u;
                if mask[j] == 255 || density[j] <= last {
                    break;
                }
                mask[j] = 1;
                last = density[j];
            }
        }
    }
    for v in mask {
        if *v != 0 {
            *v = 255;
        }
    }
}

impl RegionQuery {
    fn matching(
        &self,
        engine: &Engine,
        x: usize,
        y: usize,
        path: &[[f32; 2]],
        clip: Option<&Selection>,
    ) -> Option<Selection> {
        let (w, h) = (engine.state.w, engine.state.h);
        if x >= w
            || y >= h
            || self.gap > 32
            || self.expand.unsigned_abs() > 32
            || clip.is_some_and(|s| s.sample(x, y) == 0)
        {
            return None;
        }
        let mut view = engine.sample_view(self.source)?;
        if let Some(skip) = self.source.skip_color {
            let [r, g, b, alpha] = view.pixel(x, y)?;
            if alpha != 0 && [r, g, b] == skip {
                return None;
            }
        }
        let center = if self.source.vector_path {
            view.use_centerlines()?
        } else {
            Vec::new()
        };
        let target = view.pixel(x, y)?;
        // Compare premultiplied channels. Transparent pixels can carry
        // arbitrary hidden RGB, which must not create phantom contours.
        let mut mask = view.mask(|c| {
            u8::from(
                c[3].abs_diff(target[3]) <= self.tolerance
                    && (0..3).all(|i| {
                        mul(c[i], c[3]).abs_diff(mul(target[i], target[3])) <= self.tolerance
                    }),
            )
        })?;
        for &i in &center {
            mask[i as usize] = 0;
        }
        if mask[y * w + x] == 0 {
            return None;
        }
        if self.contiguous {
            if self.gap != 0 {
                mask = crate::sampling::seal_sample_gaps(
                    mask,
                    w,
                    h,
                    self.gap as usize,
                    self.source.fill_narrow,
                );
                if self.source.fill_narrow {
                    recover_narrow(&mut mask, w, h);
                }
            }
            if let Some(selection) = clip {
                // An existing selection also blocks traversal. Soft-edge
                // alpha is applied exactly once by paint_selection.
                for (j, row) in mask.chunks_exact_mut(w).enumerate() {
                    for (i, v) in row.iter_mut().enumerate() {
                        if selection.sample(i, j) == 0 {
                            *v = 0;
                        }
                    }
                }
            }
            if mask[y * w + x] != 1 {
                return None;
            }
            flood(&mut mask, w, h, x, y, 1, 2);
            if path.len() > 1 {
                let closed = !perimeter(w, h).any(|i| mask[i] == 2);
                if !crate::flats::sample_drag(w, h, path, |i| {
                    if mask[i] == 1 {
                        flood(&mut mask, w, h, i % w, i / w, 1, 3);
                    }
                }) {
                    return None;
                }
                if closed {
                    for i in perimeter(w, h) {
                        if mask[i] == 3 {
                            flood(&mut mask, w, h, i % w, i / w, 3, 0);
                        }
                    }
                }
            }
        }
        let wanted = if self.contiguous { 2 } else { 1 };
        if self.source.include_path {
            // Only grow the fill onto the immediately adjacent centerline.
            // The temporary label cannot propagate to unfilled cells.
            for i in center {
                let i = i as usize;
                let (u, v) = (i % w, i / w);
                if (v.saturating_sub(1)..=(v + 1).min(h - 1)).any(|j| {
                    (u.saturating_sub(1)..=(u + 1).min(w - 1))
                        .any(|k| (wanted..=3).contains(&mask[j * w + k]))
                }) {
                    mask[i] = 4;
                }
            }
        }
        for v in &mut mask {
            *v = if *v >= wanted { 255 } else { 0 }
        }
        if self.expand > 0 && self.source.expansion == SampleExpansion::Dense {
            let density = view.mask(|[r, g, b, a]| {
                if target[3] == 255 {
                    mul(a, 255 - grey([r, g, b]))
                } else {
                    a
                }
            })?;
            grow_to_ink(&mut mask, &density, w, self.expand as usize);
            return Selection::from_mask(w, h, mask);
        }
        let region = Selection::from_mask(w, h, mask)?;
        if self.expand == 0 {
            Some(region)
        } else {
            region.offset(
                w,
                h,
                self.expand.unsigned_abs() as usize,
                self.expand > 0,
                self.source.expansion == SampleExpansion::Square,
            )
        }
    }
}
impl Engine {
    pub fn magic_wand(
        &mut self,
        x: usize,
        y: usize,
        tolerance: u8,
        merged: bool,
        contiguous: bool,
        mode: Combine,
    ) -> bool {
        self.magic_wand_from(
            x,
            y,
            tolerance,
            SampleSource::from_merged(merged),
            0,
            0,
            contiguous,
            mode,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn magic_wand_from(
        &mut self,
        x: usize,
        y: usize,
        tolerance: u8,
        source: impl Into<SampleOptions>,
        gap: u8,
        expand: i8,
        contiguous: bool,
        mode: Combine,
    ) -> bool {
        if self.is_drawing() || self.quick_mask() {
            return false;
        }
        let query = RegionQuery {
            source: source.into(),
            tolerance,
            gap,
            expand,
            contiguous,
        };
        let Some(mask) = query.matching(self, x, y, &[], None) else {
            return false;
        };
        self.set_selection(Some(mask.sample_edges(query.source.anti_alias)), mode)
    }
    pub fn bucket(&mut self, x: usize, y: usize, tolerance: u8, merged: bool, color: Rgba) -> bool {
        self.bucket_from(
            x,
            y,
            tolerance,
            SampleSource::from_merged(merged),
            0,
            0,
            color,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn bucket_from(
        &mut self,
        x: usize,
        y: usize,
        tolerance: u8,
        source: impl Into<SampleOptions>,
        gap: u8,
        expand: i8,
        color: Rgba,
    ) -> bool {
        if x >= self.state.w || y >= self.state.h {
            return false;
        }
        self.bucket_drag_from(
            &[[x as f32, y as f32]],
            tolerance,
            source,
            gap,
            expand,
            color,
        )
    }
    pub fn bucket_drag_from(
        &mut self,
        path: &[[f32; 2]],
        tolerance: u8,
        source: impl Into<SampleOptions>,
        gap: u8,
        expand: i8,
        color: Rgba,
    ) -> bool {
        let Some(&[x, y]) = path.first() else {
            return false;
        };
        if self.is_drawing()
            || self.quick_mask()
            || !self.state.editable(self.state.active)
            || !crate::flats::path_valid(path)
            || x < 0.
            || y < 0.
            || color[3] == 0
        {
            return false;
        }
        let source = source.into();
        let query = RegionQuery {
            source,
            tolerance,
            gap,
            expand,
            contiguous: !source.fill_disconnected,
        };
        let Some(region) = query.matching(self, x as usize, y as usize, path, self.selection())
        else {
            return false;
        };
        self.paint_region(
            Some(region.sample_edges(query.source.anti_alias)),
            |_, _| color,
        )
    }
    pub fn fill(&mut self, color: Rgba) -> bool {
        if self.quick.is_some() {
            return self.edit_quick(|q| q.fill(color));
        }
        // Solid fills share the interior tile. Never materialize millions
        // of pixels just to assign a single colour to a blank paint layer.
        let p=&self.state.page;
        let l=&p.layers[p.active];
        if self.target==Target::Pixels && self.selection.is_none() && l.kind==Kind::Paint
            && !l.alpha_lock && l.extra.flats.is_none() && !l.extra.has_pigment
            && !p.glaze_missing(p.active) && p.editable(p.active)
            && (color[3]==255 || color[3]!=0 && l.tiles.is_empty()){
            return self.edit(|d|{
                let p=&mut d.page;
                let ink=Ink::solid(p.w,p.h,color);
                let l=&mut p.layers[p.active];
                if l.tiles==ink{return false}
                l.tiles=ink;
                true
            })
        }
        self.paint_region(None, |_, _| color)
    }
    pub fn gradient(
        &mut self,
        from: [f32; 2],
        to: [f32; 2],
        a: Rgba,
        b: Rgba,
        radial: bool,
    ) -> bool {
        let u = to[0] - from[0];
        let v = to[1] - from[1];
        let len = u * u + v * v;
        if !len.is_finite() || len < 0.25 {
            return false;
        }
        self.paint_region(None, |x, y| {
            let dx = x as f32 + 0.5 - from[0];
            let dy = y as f32 + 0.5 - from[1];
            let t = if radial {
                ((dx * dx + dy * dy) / len).sqrt()
            } else {
                (dx * u + dy * v) / len
            };
            let f = (t.clamp(0., 1.) * 255.).round() as u8;
            std::array::from_fn(|i| mix(a[i], b[i], f))
        })
    }
    fn paint_region(&mut self, mask: Option<Selection>, f: impl Fn(usize, usize) -> Rgba) -> bool {
        self.paint_selection(self.selection.clone(), mask, f)
    }
    pub(crate) fn paint_selection(
        &mut self,
        selection: Option<Selection>,
        mask: Option<Selection>,
        f: impl Fn(usize, usize) -> Rgba,
    ) -> bool {
        let target = self.target;
        self.edit(|d| {
            let p = &mut d.page;
            if !p.editable(p.active) {
                return false;
            }
            let cols = p.cols();
            let (w, h) = (p.w, p.h);
            if target == Target::Pixels && p.glaze_missing(p.active) {
                return false;
            }
            let l = &mut p.layers[p.active];
            if target == Target::Pixels
                && !matches!(l.kind, Kind::Paint | Kind::Glaze | Kind::Flats)
            {
                return false;
            }
            let [x0, y0, x1, y1] = mask
                .as_ref()
                .or(selection.as_ref())
                .map_or([0, 0, w, h], Selection::bounds);
            let mut changed = false;
            let lock = l.alpha_lock;
            let fallback = l.mask_default;
            let ink = if l.extra.has_pigment {
                &mut l.pigment
            } else {
                &mut l.tiles
            };
            for ty in y0 / SIDE..=(y1 - 1) / SIDE {
                for tx in x0 / SIDE..=(x1 - 1) / SIDE {
                    let k = (ty * cols + tx) as u32;
                    if target == Target::Pixels && lock && !ink.contains_key(&k) {
                        continue;
                    }
                    let (mut tile, mut guard) = (None, None);
                    let guard_default = l.info.influence_default();
                    let mask_tile = match target {
                        Target::Pixels => {
                            tile = Some(ink.edit(k, 0));
                            if l.info.kind == Kind::Flats || l.extra.flats.is_some() {
                                guard = Some(l.guard.edit(k, 0))
                            }
                            None
                        }
                        Target::Mask => Some(l.mask.edit(k, fallback)),
                        Target::Divider => Some(l.divider.edit(k, 0)),
                        Target::Influence => Some(l.guard.edit(k, guard_default)),
                    };
                    let mut mask_tile = mask_tile;
                    for y in y0.max(ty * SIDE)..y1.min((ty + 1) * SIDE) {
                        for x in x0.max(tx * SIDE)..x1.min((tx + 1) * SIDE) {
                            let a = mul(
                                mask.as_ref().map_or(255, |s| s.sample(x, y)),
                                selection.as_ref().map_or(255, |s| s.sample(x, y)),
                            );
                            if a == 0 {
                                continue;
                            }
                            let mut c = f(x, y);
                            c[3] = mul(a, c[3]);
                            if c[3] == 0 {
                                continue;
                            }
                            let j = y % SIDE * SIDE + x % SIDE;
                            if let Some(v) = mask_tile.as_mut() {
                                let color = grey([c[0], c[1], c[2]]);
                                let next = mix(v[j], color, c[3]);
                                changed |= next != v[j];
                                v[j] = next;
                            } else if let Some(tile) = tile.as_mut() {
                                let dst = &mut tile[j * 4..j * 4 + 4];
                                if lock && dst[3] == 0 {
                                    continue;
                                }
                                let before = [dst[0], dst[1], dst[2], dst[3]];
                                if lock {
                                    for i in 0..3 {
                                        dst[i] = mix(dst[i], c[i], c[3])
                                    }
                                } else {
                                    over(dst, [c[0], c[1], c[2]], c[3] as u32)
                                }
                                changed |= dst != before;
                                if let Some(v) = guard.as_mut() {
                                    changed |= v[j] != 255;
                                    v[j] = 255
                                }
                            }
                        }
                    }
                    ink.compact(k, 0);
                    l.mask.compact(k, fallback);
                    l.divider.compact(k, 0);
                    l.guard.compact(
                        k,
                        if l.info.kind == Kind::Cleanup {
                            guard_default
                        } else {
                            0
                        },
                    );
                }
            }
            changed
        })
    }
    pub fn shape(
        &mut self,
        shape: Shape,
        start: [f32; 2],
        end: [f32; 2],
        b: Brush,
        d: Dynamics,
    ) -> bool {
        self.symmetric_shape(shape, start, end, b, d, Symmetry::default())
    }
    pub fn symmetric_shape(
        &mut self,
        shape: Shape,
        start: [f32; 2],
        end: [f32; 2],
        b: Brush,
        d: Dynamics,
        ruler: Symmetry,
    ) -> bool {
        let [x0, y0] = start;
        let [x1, y1] = end;
        let pt = |x: f32, y: f32| Sample::new(x, y, 1.);
        if !pt(x0, y0).valid() || !pt(x1, y1).valid() {
            return false;
        }
        let d = Dynamics {
            stabilizer: 0.,
            ..d
        };
        match shape {
            Shape::Line | Shape::Rectangle => {
                if !self.begin_symmetric(b, d, pt(x0, y0), None, ruler) {
                    return false;
                }
                if shape == Shape::Rectangle {
                    self.push(pt(x1, y0))
                }
                self.push(pt(x1, y1));
                if shape == Shape::Rectangle {
                    self.push(pt(x0, y1));
                    self.push(pt(x0, y0))
                }
            }
            Shape::Ellipse => {
                let rx = (x1 - x0) * 0.5;
                let ry = (y1 - y0) * 0.5;
                if !self.begin_symmetric(b, d, pt(x1, y0 + ry), None, ruler) {
                    return false;
                }
                let steps = ((rx.abs() + ry.abs()).sqrt() * 8.).ceil().clamp(32., 4096.) as usize;
                for i in 1..=steps {
                    let (s, c) = (std::f32::consts::TAU * i as f32 / steps as f32).sin_cos();
                    self.push(pt(x0 + rx * (1. + c), y0 + ry * (1. + s)))
                }
            }
        }
        self.end()
    }
    pub fn adjust(&mut self, op: Adjustment) -> bool {
        let sel = self.selection.clone();
        let valid = match op {
            Adjustment::Levels {
                black,
                white,
                gamma,
            } => white > black && (0.05..=12.).contains(&gamma),
            Adjustment::Hsv {
                hue,
                saturation,
                brightness,
            } => [hue, saturation, brightness].iter().all(|f| f.is_finite()),
            Adjustment::ScreenTone { pitch, degrees } => pitch >= 2 && degrees.is_finite(),
            Adjustment::Blur(r) => r != 0 && r <= 96,
            _ => true,
        };
        if !valid {
            return false;
        }
        self.edit(|d| {
            let p = &mut d.page;
            if !p.editable(p.active) || p.current().kind != Kind::Paint {
                return false;
            }
            let (w, h, cols) = (p.w, p.h, p.cols());
            let l = &mut p.layers[p.active];
            if l.tiles.is_empty() {
                return false;
            }
            if let Adjustment::Blur(radius) = op {
                let mut src = l.tiles.bytes(w, h, 0);
                for v in src.as_chunks_mut::<4>().0 {
                    for j in 0..3 {
                        v[j] = mul(v[j], v[3])
                    }
                }
                let mut out = image::imageops::blur(
                    &image::RgbaImage::from_raw(w as u32, h as u32, src).unwrap(),
                    radius as f32,
                )
                .into_raw();
                for (j, c) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let old = l.tiles.read(cols, j % w, j / w, 0);
                    let a = sel.as_ref().map_or(255, |s| s.sample(j % w, j / w));
                    for k in 0..3 {
                        c[k] = mix(
                            old[k],
                            ((c[k] as u32 * 255) / c[3].max(1) as u32).min(255) as u8,
                            a,
                        )
                    }
                    c[3] = if l.alpha_lock {
                        old[3]
                    } else {
                        mix(old[3], c[3], a)
                    };
                    if c[3] == 0 {
                        *c = [0; 4]
                    }
                }
                l.tiles = Ink::from_bytes(w, h, &out, 0);
                return true;
            }
            for (&key, tile) in l.tiles.iter_mut() {
                let left = key as usize % cols * SIDE;
                let top = key as usize / cols * SIDE;
                for (idx, c) in Arc::make_mut(tile)
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .enumerate()
                {
                    if c[3] == 0 {
                        continue;
                    }
                    let (x, y) = (left + idx % SIDE, top + idx / SIDE);
                    let f = sel.as_ref().map_or(255, |s| s.sample(x, y));
                    if f == 0 {
                        continue;
                    }
                    let old = [c[0], c[1], c[2]];
                    let color = match op {
                        Adjustment::Invert => old.map(|v| 255 - v),
                        Adjustment::Greyscale => [grey(old); 3],
                        Adjustment::Threshold(t) => [if grey(old) >= t { 255 } else { 0 }; 3],
                        Adjustment::Hsv {
                            hue,
                            saturation,
                            brightness,
                        } => {
                            let [h, s, v] = rgb_hsv(old);
                            hsv_rgb(h + hue, s + saturation, v + brightness)
                        }
                        Adjustment::Levels {
                            black,
                            white,
                            gamma,
                        } => old.map(|v| {
                            (255.
                                * (v.saturating_sub(black) as f32 / (white - black) as f32)
                                    .min(1.)
                                    .powf(1. / gamma))
                            .round() as u8
                        }),
                        Adjustment::Balance(offset) => std::array::from_fn(|j| {
                            (old[j] as i32 + offset[j] as i32).clamp(0, 255) as u8
                        }),
                        Adjustment::ScreenTone { pitch, degrees } => {
                            let (s, t) = degrees.to_radians().sin_cos();
                            let scale = std::f32::consts::TAU / pitch as f32;
                            let a = ((t * x as f32 + s * y as f32) * scale).cos();
                            let b = ((t * y as f32 - s * x as f32) * scale).cos();
                            let threshold = ((2. + a + b) * 0.25 * 254.).round() as u8;
                            [if grey(old) > threshold { 255 } else { 0 }; 3]
                        }
                        _ => old,
                    };
                    for i in 0..3 {
                        c[i] = mix(c[i], color[i], f)
                    }
                }
            }
            true
        })
    }
}
