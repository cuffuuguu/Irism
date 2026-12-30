//! Drawing-only cursor geometry. The renderer receives unit contours and
//! dimensions in document pixels. No preview goes into a tile or undo entry.
use super::*;
use std::sync::Weak;

#[derive(Default)]
pub struct TipOutline {
    material: Weak<ImportedBrush>,
    frame: usize,
    contours: Arc<Vec<Vec<[f32; 2]>>>,
}
pub struct Footprint {
    pub diameter: f32,
    pub aspect: f32,
    pub angle: f32,
    pub paths: Arc<Vec<Vec<[f32; 2]>>>,
}
impl Studio {
    /// A hovering pen shows its full footprint. During contact the same size,
    /// pressure curve, rotation and tilt functions as raster stamping apply.
    pub fn footprint(
        &self,
        cache: &mut TipOutline,
        pressure: Option<f32>,
        tilt: [f32; 2],
        pen_eraser: bool,
    ) -> Footprint {
        self.footprint_at(cache, pressure, tilt, pen_eraser, None)
    }

    /// Supply the projected document point for a local-size hover preview.
    /// During contact use the diameter captured before the very first dab.
    pub fn footprint_at(
        &self,
        cache: &mut TipOutline,
        pressure: Option<f32>,
        tilt: [f32; 2],
        pen_eraser: bool,
        point: Option<[f32; 2]>,
    ) -> Footprint {
        let mut b = self.brush;
        if let Some(g) = self.gesture.as_ref().filter(|g| g.tool.paints()) {
            b.diameter = g.diameter;
        } else if let Some(point) = point {
            b.diameter = self.effective_diameter(point, pen_eraser);
        }
        let d = self.dynamics;
        if pen_eraser {
            b.tip = Tip::Eraser
        }
        let calibrated = pressure
            .filter(|p| p.is_finite() && *p > 0.)
            .unwrap_or(1.)
            .min(1.)
            .powf(self.prefs.gamma);
        let q = if d.gamma == 1. {
            calibrated
        } else {
            calibrated.powf(d.gamma)
        };
        let (serial, heading) = self.e.cursor_dab();
        let material = if pen_eraser {
            None
        } else {
            self.imported.as_ref()
        };
        let geo =
            crate::brush::dab_geometry(b, d, q, tilt, material.map(Arc::as_ref), serial, heading);
        if let Some(src) = material {
            let slot = src.tip_cache_key(serial);
            if cache.frame != slot || !cache.material.ptr_eq(&Arc::downgrade(src)) {
                cache.material = Arc::downgrade(src);
                cache.frame = slot;
                let dab = src.dab(96., serial);
                if dab.shaped() {
                    cache.contours = Arc::new(contour(|u, v| dab.shape(u, v)));
                } else {
                    cache.contours = Arc::default()
                }
            }
        } else if !cache.contours.is_empty() {
            *cache = TipOutline::default()
        }
        Footprint {
            diameter: geo.radius * 2.,
            aspect: geo.aspect,
            angle: geo.angle,
            paths: cache.contours.clone(),
        }
    }
}
/// Trace isocontours of a sampled brush tip. Ink boundaries are connected as
/// directed grid edges; a hollow nib can therefore show more than one ring.
fn contour(value: impl Fn(f32, f32) -> f32) -> Vec<Vec<[f32; 2]>> {
    const N: usize = 96;
    const STRIDE: usize = N + 1;
    let mut values = vec![0f32; N * N];
    let mut max = 0f32;
    for y in 0..N {
        for x in 0..N {
            let f = value(x as f32 + 0.5 - 48., y as f32 + 0.5 - 48.);
            values[y * N + x] = f;
            max = max.max(f)
        }
    }
    if max < 1e-5 {
        return vec![];
    }
    let mut edges = vec![[usize::MAX; 2]; STRIDE * STRIDE];
    let mut connect = |a: usize, b: usize| {
        let p = &mut edges[a];
        if p[0] == usize::MAX {
            p[0] = b
        } else {
            p[1] = b
        }
    };
    let ink = |x: usize, y: usize| values[y * N + x] >= max * 0.20;
    for y in 0..N {
        for x in 0..N {
            if !ink(x, y) {
                continue;
            }
            let id = y * STRIDE + x;
            if y == 0 || !ink(x, y - 1) {
                connect(id, id + 1)
            }
            if x + 1 == N || !ink(x + 1, y) {
                connect(id + 1, id + STRIDE + 1)
            }
            if y + 1 == N || !ink(x, y + 1) {
                connect(id + STRIDE + 1, id + STRIDE)
            }
            if x == 0 || !ink(x - 1, y) {
                connect(id + STRIDE, id)
            }
        }
    }
    let point = |id: usize| {
        [
            (id % STRIDE) as f32 / 48. - 1.,
            (id / STRIDE) as f32 / 48. - 1.,
        ]
    };
    let mut loops = vec![];
    for start in 0..edges.len() {
        while edges[start][0] != usize::MAX {
            let mut pos = start;
            let mut ring = Vec::new();
            let mut dir = 0;
            loop {
                let [next, extra] = edges[pos];
                if next == usize::MAX {
                    break;
                }
                edges[pos] = [extra, usize::MAX];
                let step = next as isize - pos as isize;
                if dir != step {
                    ring.push(point(pos));
                    dir = step
                }
                if next == start {
                    break;
                }
                pos = next;
            }
            if ring.len() >= 3 {
                ring.push(ring[0]);
                loops.push(ring)
            }
        }
    }
    loops.sort_by_key(|v| std::cmp::Reverse(v.len()));
    loops.truncate(48);
    // Only smooth staircase vertices, preserving true corners of chisel tips.
    for ring in &mut loops {
        if ring.len() < 12 {
            continue;
        }
        let copy = ring.clone();
        let n = copy.len() - 1;
        for (i, p) in ring.iter_mut().take(n).enumerate() {
            let (a, c) = (copy[(i + n - 1) % n], copy[(i + 1) % n]);
            if (a[0] - c[0]).abs() < 0.09 && (a[1] - c[1]).abs() < 0.09 {
                *p = std::array::from_fn(|k| (a[k] + 2. * p[k] + c[k]) * 0.25)
            }
        }
        ring[n] = ring[0];
    }
    loops
}

#[derive(Default)]
pub struct BrushSwatch {
    source: Weak<ImportedBrush>,
    key: Option<(Tool, Brush, Dynamics, f32, bool)>,
    pixels: Vec<u8>,
}
impl BrushSwatch {
    pub const WIDTH: usize = 240;
    pub const HEIGHT: usize = 48;
    /// Draw with the active brush engine into a disposable surface. Size is
    /// compressed to fit the strip. The live canvas cursor is true to scale.
    /// The cached output is opaque RGBA, over a contrasting neutral ground.
    pub fn pixels(&mut self, studio: &Studio, transparent: bool) -> &[u8] {
        let key = (
            studio.tool,
            studio.brush,
            studio.dynamics,
            studio.prefs.gamma,
            transparent,
        );
        let source = studio
            .imported
            .as_ref()
            .map(Arc::downgrade)
            .unwrap_or_default();
        if self.key == Some(key) && source.ptr_eq(&self.source) {
            return &self.pixels;
        }
        let mut s = Studio::new(Engine::new(Self::WIDTH, Self::HEIGHT, 1).unwrap());
        s.tool = studio.tool;
        s.imported = studio.imported.clone();
        s.brush = studio.brush;
        s.brush.diameter = (s.brush.diameter.sqrt() * 3.6).clamp(2., 26.);
        s.dynamics = studio.dynamics;
        s.prefs.gamma = studio.prefs.gamma;
        let erasing = transparent || s.tool == Tool::Erase;
        let [red, green, blue] = s.brush.rgb.map(u32::from);
        let dark = 54 * red + 183 * green + 19 * blue < 128 * 256;
        let backdrop = if dark || erasing {
            [223, 225, 228]
        } else {
            [53, 55, 59]
        };
        if erasing {
            s.e.fill([65, 69, 76, 255]);
        } else if matches!(s.tool, Tool::Smudge | Tool::Blur | Tool::Glaze) {
            // A paint seam for the mixing tools to act on.
            for i in 0..6 {
                let x = 29. + i as f32 * 36.;
                s.e.shape(
                    Shape::Line,
                    [x, 6.],
                    [x - 8., 41.],
                    Brush {
                        diameter: 6.,
                        rgb: if dark {
                            [126, 131, 144]
                        } else {
                            [172, 180, 193]
                        },
                        ..Brush::default()
                    },
                    Dynamics::default(),
                );
            }
        }
        let point = |i: u32| {
            let t = i as f32 / 120.;
            let theta = t * std::f32::consts::TAU;
            Sample::new(
                15. + 210. * t,
                24. - 9.4 * theta.sin(),
                (0.5 * theta).sin().max(0.035).powf(0.82),
            )
            .pen(0., 0., i * 5)
        };
        if s.begin(point(0), transparent, None) {
            for i in 1..=120 {
                s.update(point(i));
            }
            s.finish();
        }
        let mut pixels = s.doc().rgba(false);
        for p in pixels.as_chunks_mut::<4>().0 {
            for k in 0..3 {
                p[k] = crate::mix(backdrop[k], p[k], p[3]);
            }
            p[3] = 255;
        }
        self.key = Some(key);
        self.source = source;
        self.pixels = pixels;
        &self.pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swatch_uses_current_pigment_dynamics_and_eraser_without_editing_the_document() {
        let mut s = Studio::new(Engine::new(72, 72, 1).unwrap());
        let mut sample = BrushSwatch::default();
        let original = s.doc().encode();
        s.brush.rgb = [195, 36, 58];
        let red = sample.pixels(&s, false).to_vec();
        assert_eq!(red.len(), BrushSwatch::WIDTH * BrushSwatch::HEIGHT * 4);
        assert!(
            red.as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] > 150 && p[1] < 90)
        );
        let storage = sample.pixels(&s, false).as_ptr();
        assert_eq!(sample.pixels(&s, false).as_ptr(), storage);
        let erased = sample.pixels(&s, true).to_vec();
        assert_ne!(erased, red);
        s.brush.opacity = 70;
        let faded = sample.pixels(&s, false).to_vec();
        assert_ne!(faded, red);
        s.dynamics.aspect = 0.25;
        assert_ne!(sample.pixels(&s, false), faded);
        assert_eq!(original, s.doc().encode());
        assert!(!s.e.can_undo() && !s.busy());
    }
    #[test]
    fn hollow_and_asymmetric_custom_shapes() {
        let rings = contour(|x, y| {
            if ((x + 16.) / 20.).hypot(y / 36.) < 1. && ((x + 16.) / 20.).hypot(y / 36.) > 0.4 {
                1.
            } else {
                0.
            }
        });
        assert_eq!(rings.len(), 2);
        assert!(
            rings
                .iter()
                .all(|p| p.first() == p.last() && p.iter().all(|q| q[0] < 0.12))
        );
    }
    #[test]
    fn time_pressure_tilt_and_aspect_match_the_actual_dab() {
        let mut s = Studio::new(Engine::new(200, 200, 1).unwrap());
        s.choose(Tool::Flat);
        s.brush.diameter = 100.;
        s.prefs.gamma = 1.5;
        let mut cache = TipOutline::default();
        let f = s.footprint(&mut cache, None, [0., 0.], false);
        assert!((f.diameter - 100.).abs() < 0.001 && (f.aspect - 0.32).abs() < 0.001);
        let f = s.footprint(&mut cache, Some(0.5), [34., 18.], false);
        assert!(f.aspect < 0.32 && f.diameter < 50.);
        let p = Sample::new(100., 100., 0.5).pen(34., 18., 0);
        s.begin(p, false, None);
        s.finish();
        let (sn, cs) = f.angle.sin_cos();
        let mut outside = 0;
        let mut inside = 0;
        for y in 0..200 {
            for x in 0..200 {
                let (dx, dy) = (x as f32 - 99.5, y as f32 - 99.5);
                let r = (cs * dx + sn * dy).hypot((cs * dy - sn * dx) / f.aspect);
                let painted = s.doc().pixel(0, x, y)[3] != 0;
                if painted && r > f.diameter * 0.5 + 0.51 {
                    outside += 1
                }
                if !painted && r < f.diameter * 0.5 - 0.51 {
                    inside += 1
                }
            }
        }
        assert_eq!((outside, inside), (0, 0));
    }
}
