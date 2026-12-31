//! CPU sampling shared by final transforms and their previews. Colour and
//! alpha are accumulated together, avoiding a halo from transparent RGB.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum TransformFilter {
    // Keep the old canvas.scale numeric IDs valid in recorded actions.
    Bilinear = 0,
    Nearest = 1,
    #[default]
    Bicubic = 2,
    Area = 3,
}
impl TransformFilter {
    pub const ALL: [Self; 4] = [Self::Nearest, Self::Bilinear, Self::Bicubic, Self::Area];
    pub fn from_id(id: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|&v| v as u8 == id)
    }
    pub fn label(self, l: Lang) -> &'static str {
        let strings = match self {
            Self::Nearest => [
                "最鄰近",
                "最近邻",
                "ニアレストネイバー",
                "Nearest neighbour",
                "최근접 이웃",
            ],
            Self::Bilinear => ["雙線性", "双线性", "バイリニア", "Bilinear", "양선형"],
            Self::Bicubic => [
                "雙三次",
                "双三次",
                "バイキュービック",
                "Bicubic",
                "바이큐빅",
            ],
            Self::Area => [
                "高品質縮小（面積平均）",
                "高质量缩小（区域平均）",
                "高品質縮小（面積平均）",
                "High-quality reduction (area)",
                "고품질 축소 (영역 평균)",
            ],
        };
        strings[match l {
            Lang::Zh => 0,
            Lang::ZhHans => 1,
            Lang::Ja => 2,
            Lang::En => 3,
            Lang::Ko => 4,
        }]
    }
    pub(super) fn legacy(nearest: bool) -> Self {
        if nearest {
            Self::Nearest
        } else {
            Self::Bicubic
        }
    }
}

struct Average<const C: usize> {
    data: [f64; C],
    weight: f64,
    coverage: f64,
}
impl<const C: usize> Average<C> {
    fn new() -> Self {
        Self {
            data: [0.; C],
            weight: 0.,
            coverage: 0.,
        }
    }
    fn add(&mut self, (sample, a): ([u8; C], u8), f: f64) {
        self.weight += f;
        self.coverage += a as f64 * f;
        if C == 4 {
            let w = sample[3] as f64 * f;
            self.data[3] += w;
            for i in 0..3 {
                self.data[i] += sample[i] as f64 * w;
            }
        } else {
            self.data[0] += sample[0] as f64 * f * a as f64;
        }
    }
    fn result(mut self) -> ([u8; C], u8) {
        let coverage = (self.coverage / self.weight).round() as u8;
        if C == 4 {
            if self.data[3] < 0.5 * self.weight {
                return ([0; C], coverage);
            }
            for i in 0..3 {
                self.data[i] /= self.data[3];
            }
            self.data[3] /= self.weight;
        } else {
            self.data[0] /= self.coverage.max(f64::EPSILON);
        }
        (self.data.map(|v| v.round() as u8), coverage)
    }
}
impl Map<'_> {
    /// Box integrate the exact pixel footprints for axis-aligned reduction.
    /// For angled or curved cells, sample across the local inverse Jacobian.
    /// Bound work for extreme projective proposals even before committing.
    pub(super) fn area_sample<const C: usize>(
        self,
        at: [f64; 2],
        src: [f64; 2],
        get: &impl Fn(isize, isize) -> ([u8; C], u8),
    ) -> Option<([u8; C], u8)> {
        let [sx, sy] = src;
        let m = self.inv.0;
        let affine = self.mesh.is_none() && m.x_axis.z == 0. && m.y_axis.z == 0.;
        let basis = |axis: usize| {
            if affine {
                return m.col(axis).truncate() / m.z_axis.z;
            }
            let mut d = [0., 0.];
            d[axis] = 0.25;
            let a = DVec2::from_array(at);
            let d = DVec2::from_array(d);
            let sample = |p: DVec2| {
                if let Some(mesh) = self.mesh {
                    mesh.inverse(p.to_array()).map(DVec2::from_array)
                } else {
                    Some(DVec2::from(self.inv.point(p.x, p.y)))
                }
            };
            match (sample(a - d), sample(a + d)) {
                (Some(p), Some(q)) => (q - p) * 2.,
                (None, Some(q)) => (q - DVec2::from(src)) * 4.,
                (Some(p), None) => (DVec2::from(src) - p) * 4.,
                _ => DVec2::ZERO,
            }
        };
        let dx = basis(0);
        let dy = basis(1);
        if !dx.is_finite()
            || !dy.is_finite()
            || dx.length_squared().max(dy.length_squared()) <= 1.00000001
        {
            return None;
        }
        let mut acc = Average::<C>::new();
        let orthogonal = (dx.y.abs() < 1e-10 && dy.x.abs() < 1e-10)
            || (dx.x.abs() < 1e-10 && dy.y.abs() < 1e-10);
        if affine && orthogonal {
            let span = (dx.abs() + dy.abs()).max(DVec2::ONE);
            if span.x * span.y <= 262144.
                || self.edge
                    && span.x <= self.src[0] as f64 + 1.
                    && span.y <= self.src[1] as f64 + 1.
            {
                let (l, r) = (sx - 0.5 * span.x, sx + 0.5 * span.x);
                let (t, b) = (sy - 0.5 * span.y, sy + 0.5 * span.y);
                for y in t.floor() as isize..b.ceil() as isize {
                    let fy = b.min(y as f64 + 1.) - t.max(y as f64);
                    for x in l.floor() as isize..r.ceil() as isize {
                        let fx = r.min(x as f64 + 1.) - l.max(x as f64);
                        acc.add(get(x, y), fx * fy);
                    }
                }
                return Some(acc.result());
            }
        }
        let counts = |v: DVec2| (v.length().ceil() as usize).clamp(2, 17);
        let nx = counts(dx);
        let ny = counts(dy);
        for j in 0..ny {
            let row = DVec2::from(src) + dy * ((j as f64 + 0.5) / ny as f64 - 0.5);
            for i in 0..nx {
                let p = (row + dx * ((i as f64 + 0.5) / nx as f64 - 0.5)).floor();
                acc.add(get(p.x as isize, p.y as isize), 1.);
            }
        }
        Some(acc.result())
    }
}

/// Build the sparse result in bounded strips of tiles. Even at full page
/// resolution, completed tiles are moved directly into the output plane.
pub(super) fn render_tiles<const C: usize>(
    dims: [usize; 2],
    bounds: [usize; 4],
    default: u8,
    sample: impl Fn(usize, usize) -> [u8; C] + Sync,
) -> Plane<C> {
    use rayon::prelude::*;
    let mut result = Plane::default();
    let [l, t, r, b] = bounds;
    if l >= r || t >= b {
        return result;
    }
    let cols = dims[0].div_ceil(SIDE);
    let nx = r.div_ceil(SIDE) - l / SIDE;
    let count = nx * (b.div_ceil(SIDE) - t / SIDE);
    let task = |i: usize| {
        let (tx, ty) = (l / SIDE + i % nx, t / SIDE + i / nx);
        let (x0, y0) = (tx * SIDE, ty * SIDE);
        let mut tile = Vec::new();
        for y in t.max(y0)..b.min(y0 + SIDE) {
            for x in l.max(x0)..r.min(x0 + SIDE) {
                let c = sample(x, y);
                if c == [default; C] {
                    continue;
                }
                if tile.is_empty() {
                    tile.resize(C * AREA, default);
                }
                let i = ((y - y0) * SIDE + x - x0) * C;
                tile[i..i + C].copy_from_slice(&c);
            }
        }
        (!tile.is_empty()).then(|| ((ty * cols + tx) as u32, Arc::new(tile)))
    };
    if let Some(pool) = crate::parallel::workers().filter(|_| count >= 8) {
        for i in (0..count).step_by(128) {
            let end = (i + 128).min(count);
            let chunk: Vec<_> =
                pool.install(|| (i..end).into_par_iter().filter_map(task).collect());
            result.extend(chunk);
        }
    } else {
        result.extend((0..count).filter_map(task));
    }
    result
}
