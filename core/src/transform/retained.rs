//! A canvas is a viewport on the layer. Reproject its visible and hidden
//! channels from the same immutable source, keeping coordinates signed until
//! a destination pixel can be classified as inside or outside the viewport.
use super::*;
use off_canvas::Channel;

type Bounds = [i64; 4];

fn union(a: Bounds, b: Bounds) -> Bounds {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

pub(super) fn extent<const C: usize>(
    input: &Plane<C>,
    [w, h]: [usize; 2],
    default: u8,
) -> Option<Bounds> {
    let cols = w.div_ceil(SIDE);
    let mut bounds = [w as i64, h as i64, 0, 0];
    for (&key, tile) in input.iter() {
        let x = key as usize % cols * SIDE;
        let y = key as usize / cols * SIDE;
        for row in 0..(h - y).min(SIDE) {
            let start = row * SIDE * C;
            let data = tile[start..start + (w - x).min(SIDE) * C]
                .as_chunks::<C>()
                .0;
            let Some(left) = data.iter().position(|p| *p != [default; C]) else {
                continue;
            };
            let right = data.iter().rposition(|p| *p != [default; C]).unwrap();
            let v = (y + row) as i64;
            bounds = union(
                bounds,
                [(x + left) as i64, v, (x + right + 1) as i64, v + 1],
            );
        }
    }
    (bounds[0] < bounds[2]).then_some(bounds)
}

impl Map<'_> {
    /// A projective horizon crossing the actual painted source is unbounded.
    /// Reject the transaction rather than silently discarding that raster.
    pub(super) fn destination(self, source: Bounds) -> Option<Bounds> {
        let bounds = if let Some(mesh) = self.mesh {
            mesh.signed_bounds()
        } else {
            let [l, t, r, b] = source;
            let tr = self.inv.inverse();
            let mut sign = None;
            let mut output = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
            for (x, y) in [(l, t), (l, b), (r, t), (r, b)] {
                let z = (tr.0 * DVec3::new(x as f64, y as f64, 1.)).z;
                if z.abs() < 1e-12 || sign.replace(z > 0.).is_some_and(|v| v != (z > 0.)) {
                    return None;
                }
                let [x, y] = tr.point(x as f64, y as f64);
                if !(x.abs() < i32::MAX as f64 && y.abs() < i32::MAX as f64) {
                    return None;
                }
                output = union(
                    output,
                    [
                        x.floor() as i64 - 1,
                        y.floor() as i64 - 1,
                        x.ceil() as i64 + 1,
                        y.ceil() as i64 + 1,
                    ],
                );
            }
            output
        };
        let [l, t, r, b] = bounds;
        // Bound work even for a valid but extremely large numeric proposal.
        ((r - l).checked_mul(b - t)? <= 2 * MAX_PIXELS as i64).then_some(bounds)
    }

    pub(super) fn visit_outside(
        self,
        [l, t, r, b]: Bounds,
        mut pixel: impl FnMut([i64; 2]) -> bool,
    ) -> bool {
        let [w, h] = self.dst.map(|v| v as i64);
        if l >= 0 && t >= 0 && r <= w && b <= h {
            return true;
        }
        for y in t..b {
            let (left, right) = if (0..h).contains(&y) {
                (r.min(0), l.max(w))
            } else {
                (r, r)
            };
            for x in (l..left).chain(right..r) {
                if !pixel([x, y]) {
                    return false;
                }
            }
        }
        true
    }

    pub(super) fn retain_selection(self, layer: &mut Layer, sel: &Selection) -> bool {
        let Some(bounds) = self.destination(sel.bounds().map(|v| v as i64)) else {
            return false;
        };
        let channel = if layer.extra.has_pigment {
            Channel::Pigment
        } else {
            Channel::Tiles
        };
        self.visit_outside(bounds, |pos| {
            let (ink, _) = self.sample_signed(layer.tint_input(), pos, 0, Some(sel), None);
            if ink[3] == 0 {
                return true;
            }
            let mut base: Rgba = off_canvas::read(layer, channel, pos, 0);
            over(&mut base, [ink[0], ink[1], ink[2]], ink[3] as u32);
            off_canvas::write(layer, channel, pos, base, 0)
        })
    }

    fn channel<const C: usize>(
        self,
        src: &Layer,
        dst: &mut Layer,
        input: &Plane<C>,
        channel: Channel,
        default: u8,
    ) -> Option<Plane<C>> {
        let external = if self.mesh.is_none() {
            off_canvas::bounds(src, channel)
        } else {
            None
        };
        if external.is_none() && (self.edge || input.is_empty()) {
            return Some(self.warp(input, default));
        }
        let area = match (extent(input, self.src, default), external) {
            (Some(a), Some(b)) => union(a, b),
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => return Some(Plane::default()),
        };
        // A two-pixel kernel in source space can span many destination
        // pixels after enlargement. Include it on both sides of the seam.
        let [l, t, r, b] = area;
        let bounds = if self.filter != TransformFilter::Nearest && self.mesh.is_none() {
            self.destination([l - 2, t - 2, r + 2, b + 2])
                .or_else(|| self.destination(area))?
        } else {
            self.destination(area)?
        };
        let read = |pos| off_canvas::read(src, channel, pos, default);
        let sample = |pos| {
            self.sample_signed(
                input,
                pos,
                default,
                None,
                external.map(|_| &read as &dyn Fn([i64; 2]) -> [u8; C]),
            )
            .0
        };
        if !self.visit_outside(bounds, |pos| {
            let value = sample(pos);
            if value == [default; C] {
                return true;
            }
            if self.mesh.is_some() {
                let old = off_canvas::read::<C>(src, channel, pos, default);
                if old != [default; C] {
                    return false;
                }
            }
            off_canvas::write(dst, channel, pos, value, default)
        }) {
            return None;
        }
        if external.is_none() {
            return Some(self.warp(input, default));
        }
        let [l, t, r, b] = bounds;
        let [w, h] = self.dst;
        let clip = [
            (l.max(0) as usize).min(w),
            (t.max(0) as usize).min(h),
            (r.max(0) as usize).min(w),
            (b.max(0) as usize).min(h),
        ];
        Some(filter::render_tiles(self.dst, clip, default, |x, y| {
            sample([x as i64, y as i64])
        }))
    }

    pub(super) fn retained_channels(self, l: &mut Layer) -> Option<()> {
        if self.mesh.is_none()
            && let Some(delta) = off_canvas::integer_shift(self.inv.inverse())
        {
            return off_canvas::shift(l, self.src, self.dst, delta).then_some(());
        }
        let src = l.clone();
        // The mesh covers visible artwork only. Keep hidden tiles stationary,
        // and reject the transaction above on conflicting destination pixels.
        if self.mesh.is_none() {
            off_canvas::clear(l);
        }
        if src.extra.vector.is_none() {
            l.tiles = self.channel(&src, l, &src.tiles, Channel::Tiles, 0)?;
        }
        l.pigment = self.channel(&src, l, &src.pigment, Channel::Pigment, 0)?;
        l.mask = self.channel(&src, l, &src.mask, Channel::Mask, src.mask_default)?;
        l.guard = self.channel(&src, l, &src.guard, Channel::Guard, src.influence_default())?;
        l.divider = Self {
            filter: TransformFilter::Nearest,
            ..self
        }
        .channel(&src, l, &src.divider, Channel::Divider, 0)?;
        Some(())
    }
}
