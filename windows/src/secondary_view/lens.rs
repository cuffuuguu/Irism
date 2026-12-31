//! Device-space projection owned only by the comparison window.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Lens {
    pub size: [usize; 2],
    pub center: [f32; 2],
    pub zoom: Option<f32>,
    pub angle: f32,
    pub flipped: bool,
}
impl Lens {
    pub fn fitted(size: [usize; 2]) -> Self {
        Self {
            size,
            center: size.map(|v| v as f32 * 0.5),
            ..Self::default()
        }
    }
    pub fn scale(self, [w, h]: [i32; 2]) -> f32 {
        self.zoom.unwrap_or_else(|| {
            let [iw, ih] = self.size.map(|v| v.max(1) as f32);
            let (s, c) = self.angle.to_radians().sin_cos();
            let (s, c) = (s.abs(), c.abs());
            let inset = (w.min(h) / 25).clamp(0, 14) * 2;
            let sx = (w - inset).max(1) as f32 / (iw * c + ih * s);
            let sy = (h - inset).max(1) as f32 / (ih * c + iw * s);
            sx.min(sy)
        })
    }
    fn delta(self, area: [i32; 2], [x, y]: [f32; 2]) -> [f32; 2] {
        let (s, c) = self.angle.to_radians().sin_cos();
        let sign = if self.flipped { -1. } else { 1. };
        let unit = self.scale(area).recip();
        [sign * (c * x + s * y) * unit, (c * y - s * x) * unit]
    }
    pub fn unproject(self, area: [i32; 2], point: [f32; 2]) -> [f32; 2] {
        let [x, y] = self.delta(
            area,
            [
                point[0] - area[0] as f32 * 0.5,
                point[1] - area[1] as f32 * 0.5,
            ],
        );
        [self.center[0] + x, self.center[1] + y]
    }
    pub fn pan(&mut self, area: [i32; 2], dx: f32, dy: f32) {
        let d = self.delta(area, [dx, dy]);
        self.zoom = Some(self.scale(area));
        for i in 0..2 {
            self.center[i] = (self.center[i] - d[i]).clamp(0., self.size[i] as f32);
        }
    }
    pub fn at(&mut self, area: [i32; 2], anchor: [f32; 2], factor: f32, degrees: f32) {
        if !(factor > 0. && factor.is_finite() && degrees.is_finite()) {
            return;
        }
        let before = self.unproject(area, anchor);
        if factor != 1. {
            self.zoom = Some((self.scale(area) * factor).clamp(1. / 4096., 128.));
        }
        self.angle = (self.angle + degrees + 180.).rem_euclid(360.) - 180.;
        let after = self.unproject(area, anchor);
        for i in 0..2 {
            self.center[i] = (self.center[i] + before[i] - after[i]).clamp(0., self.size[i] as f32);
        }
    }
    pub fn projection<'a>(
        self,
        area: [i32; 2],
        dest: [usize; 2],
        src: &'a [u8],
        preview: Option<&'a TransformPreview>,
    ) -> DisplayView<'a> {
        let dx = area[0] as f32 / dest[0].max(1) as f32;
        let dy = area[1] as f32 / dest[1].max(1) as f32;
        DisplayView {
            pixels: src,
            preview,
            size: self.size,
            desk: DESK,
            origin: self.unproject(area, [dx * 0.5, dy * 0.5]),
            step_x: self.delta(area, [dx, 0.]),
            step_y: self.delta(area, [0., dy]),
        }
    }
}

// Never allocate a second document-sized buffer. Keep an inexpensive moving
// image, then sample the shared display surface in short, low-priority slices.
#[derive(Default)]
pub(super) struct Buffer {
    pub pixels: Vec<u32>,
    pub dims: [usize; 2],
}
impl Buffer {
    pub fn resize(&mut self, [w, h]: [i32; 2], budget: usize) {
        let (w, h) = (w.max(1) as usize, h.max(1) as usize);
        let scale = (budget as f64 / (w as f64 * h as f64)).sqrt().min(1.);
        self.dims = [w, h].map(|n| ((n as f64 * scale) as usize).max(1));
        self.pixels.resize(self.dims[0] * self.dims[1], DESK);
    }
    pub fn fast(&mut self, v: &DisplayView<'_>) {
        let [width, height] = v.size;
        if v.pixels.len() != width * height * 4 {
            self.pixels.fill(DESK);
            return;
        }
        for (j, row) in self.pixels.chunks_mut(self.dims[0]).enumerate() {
            let ox = v.origin[0] + j as f32 * v.step_y[0];
            let oy = v.origin[1] + j as f32 * v.step_y[1];
            for (i, pixel) in row.iter_mut().enumerate() {
                let x = ox + i as f32 * v.step_x[0];
                let y = oy + i as f32 * v.step_x[1];
                *pixel = if x >= 0. && y >= 0. && x < width as f32 && y < height as f32 {
                    let (x, y) = (x as usize, y as usize);
                    v.preview.and_then(|p| p.bgra(x, y)).unwrap_or_else(|| {
                        let start = 4 * (y * width + x);
                        u32::from_le_bytes(v.pixels[start..start + 4].try_into().unwrap())
                    })
                } else {
                    DESK
                };
            }
        }
    }
}
#[derive(Default)]
pub(super) struct Cache {
    pub front: Buffer,
    work: Buffer,
    pub dirty: bool,
    pub row: usize,
}
impl Cache {
    pub fn refresh(&mut self) {
        self.dirty = true;
        self.row = 0;
    }
    pub fn step(
        &mut self,
        lens: Lens,
        area: [i32; 2],
        pixels: &[u8],
        preview: Option<&TransformPreview>,
        moving: bool,
    ) -> (bool, bool) {
        if self.dirty {
            self.front.resize(area, 140_000);
            self.front
                .fast(&lens.projection(area, self.front.dims, pixels, preview));
            self.dirty = false;
            self.row = 0;
            return (true, true);
        }
        if moving {
            return (false, true);
        }
        let started = Instant::now();
        if self.row == 0 {
            self.work.resize(area, 2_300_000);
        }
        let [w, h] = self.work.dims;
        let mut v = lens.projection(area, [w, h], pixels, preview);
        let origin = v.origin;
        // The box filter uses at most 16 samples per pixel at deep reductions.
        let samples = match v.step_x[0].hypot(v.step_x[1]) {
            x if x > 3.2 => 16,
            x if x > 1.42 => 4,
            _ => 1,
        };
        let stripe = (48_000 / (samples * w)).max(1);
        while self.row < h {
            let next = (self.row + stripe).min(h);
            v.origin = [
                origin[0] + self.row as f32 * v.step_y[0],
                origin[1] + self.row as f32 * v.step_y[1],
            ];
            v.rasterize(&mut self.work.pixels[self.row * w..next * w], w);
            self.row = next;
            if started.elapsed().as_micros() >= 3200 {
                break;
            }
        }
        if self.row == h {
            std::mem::swap(&mut self.front, &mut self.work);
            self.row = 0;
            (true, false)
        } else {
            (false, true)
        }
    }
}
