//! The drawing, its camera and its undo stack are independent of this deck.
//! Only the selected reference gets a display cache, even in a large batch.
use super::*;
use std::io::{self, Read};

pub(super) struct Picture {
    pub(super) name: String,
    width: i32,
    height: i32,
    pub(super) bgra: Vec<u8>,
    pub(super) view: View,
}
#[derive(Clone, Copy)]
pub(super) struct View {
    zoom: f32,
    pan: [f32; 2],
    pub(super) angle: i32,
    pub(super) flip: [bool; 2],
}
impl Picture {
    pub(super) fn load(path: &Path) -> io::Result<Self> {
        const MAX: u64 = 128 * 1024 * 1024;
        let file = std::fs::File::open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.len() > MAX {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut data = Vec::new();
        file.take(MAX + 1).read_to_end(&mut data)?;
        if data.len() as u64 > MAX {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut image = Self::decode(&data)?;
        image.name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Ok(image)
    }
    pub fn decode(data: &[u8]) -> io::Result<Self> {
        let loaded = Engine::decode_raster(data)?;
        let d = loaded.doc();
        let mut bgra = d.rgba(true);
        if let Some(transform) = d.display_transform(false)? {
            transform.paint(&mut bgra)?;
        }
        for c in bgra.as_chunks_mut::<4>().0 {
            c.swap(0, 2);
        }
        Ok(Self {
            name: String::new(),
            width: d.width() as i32,
            height: d.height() as i32,
            bgra,
            view: View {
                zoom: 1.,
                pan: [0.; 2],
                angle: 0,
                flip: [false; 2],
            },
        })
    }
    fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        self.bgra[i..i + 4].try_into().unwrap()
    }
    fn at(&self, [x, y]: [f32; 2]) -> Option<[u8; 4]> {
        if x >= 0. && y >= 0. && x < self.width as f32 && y < self.height as f32 {
            Some(self.pixel(x as i32, y as i32))
        } else {
            None
        }
    }
    // Both the eyedropper and the cached preview use this inverse map.
    // Pan is kept in image coordinates so a dock resize, a turn or a flip
    // preserves the point under the centre of the viewport.
    pub(super) fn project(&self, r: RECT) -> Map {
        let (mut s, mut c) = (self.view.angle as f32).to_radians().sin_cos();
        if s.abs() < 1e-6 {
            s = 0.;
        }
        if c.abs() < 1e-6 {
            c = 0.;
        }
        let w = self.width as f32;
        let h = self.height as f32;
        let bounds = [c.abs() * w + s.abs() * h, s.abs() * w + c.abs() * h];
        let fit = ((r.right - r.left).max(1) as f32 / bounds[0])
            .min((r.bottom - r.top).max(1) as f32 / bounds[1]);
        let scale = fit * self.view.zoom;
        let [fx, fy] = self.view.flip.map(|flip| if flip { -1. } else { 1. });
        Map {
            scale,
            centre: [
                (r.left + r.right) as f32 * 0.5,
                (r.top + r.bottom) as f32 * 0.5,
            ],
            source: [w * 0.5 + self.view.pan[0], h * 0.5 + self.view.pan[1]],
            // Invert the screen rotation before undoing the image flips.
            // Positive angles always turn clockwise, including a mirrored view.
            dx: [c * fx / scale, -s * fy / scale],
            dy: [s * fx / scale, c * fy / scale],
        }
    }
    fn shift(&mut self, [x, y]: [f32; 2]) {
        let limit = [
            (self.width - 1) as f32 * 0.5,
            (self.height - 1) as f32 * 0.5,
        ];
        for (i, delta) in [x, y].into_iter().enumerate() {
            self.view.pan[i] = (self.view.pan[i] + delta).clamp(-limit[i], limit[i]);
        }
    }
}

#[derive(Copy, Clone)]
pub(super) struct Map {
    pub(super) scale: f32,
    centre: [f32; 2],
    source: [f32; 2],
    dx: [f32; 2],
    dy: [f32; 2],
}
impl Map {
    fn delta(self, x: f32, y: f32) -> [f32; 2] {
        [
            x * self.dx[0] + y * self.dy[0],
            x * self.dx[1] + y * self.dy[1],
        ]
    }
    fn at(self, x: f32, y: f32) -> [f32; 2] {
        let [u, v] = self.delta(x - self.centre[0], y - self.centre[1]);
        [self.source[0] + u, self.source[1] + v]
    }
}

pub(crate) struct Reference {
    pub(super) pages: Vec<Picture>,
    pub(super) index: usize,
    cache: RefCell<Option<Preview>>,
}

struct Preview {
    size: [i32; 4],
    pixels: Vec<u8>,
}
impl Preview {
    fn render(p: &Picture, area: RECT, size: [i32; 4]) -> Self {
        let [w, h, nx, ny] = size;
        let sx = w as f32 / nx as f32;
        let sy = h as f32 / ny as f32;
        let map = p.project(area);
        let smooth = map.scale < sx;
        let mut pixels = vec![0; nx as usize * ny as usize * 4];
        for (row, line) in pixels.chunks_exact_mut(nx as usize * 4).enumerate() {
            let y = area.top as f32 + (row as f32 + 0.5) * sy;
            for (column, dst) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = area.left as f32 + (column as f32 + 0.5) * sx;
                let uv = map.at(x, y);
                *dst = match p.at(uv) {
                    None => [0x2d, 0x2a, 0x28, 0xff],
                    Some(_) if smooth => p.filtered(uv),
                    Some(value) => value,
                }
            }
        }
        Self { size, pixels }
    }
}
impl Picture {
    fn filtered(&self, [x, y]: [f32; 2]) -> [u8; 4] {
        let x = (x - 0.5).max(0.);
        let y = (y - 0.5).max(0.);
        let (u, v) = (x as i32, y as i32);
        let (u1, v1) = ((u + 1).min(self.width - 1), (v + 1).min(self.height - 1));
        let (tx, ty) = (x - u as f32, y - v as f32);
        let [a, b, c, d] = [
            self.pixel(u, v),
            self.pixel(u1, v),
            self.pixel(u, v1),
            self.pixel(u1, v1),
        ];
        std::array::from_fn(|i| {
            let top = a[i] as f32 * (1. - tx) + b[i] as f32 * tx;
            let bottom = c[i] as f32 * (1. - tx) + d[i] as f32 * tx;
            (top * (1. - ty) + bottom * ty).round() as u8
        })
    }
}
impl Reference {
    pub(super) fn new(pages: Vec<Picture>) -> Self {
        debug_assert!(!pages.is_empty());
        Self {
            pages,
            index: 0,
            cache: RefCell::default(),
        }
    }

    pub(super) fn current(&self) -> &Picture {
        &self.pages[self.index]
    }
    pub(super) fn change(&mut self) -> &mut Picture {
        self.cache.get_mut().take();
        &mut self.pages[self.index]
    }
    pub(super) fn select(&mut self, i: usize) {
        if i < self.pages.len() {
            self.index = i;
            self.cache.get_mut().take();
        }
    }
    pub(super) unsafe fn draw(&self, dc: HDC, r: RECT) {
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        if w <= 0 || h <= 0 {
            return;
        }
        let mut points = [
            POINT {
                x: r.left,
                y: r.top,
            },
            POINT {
                x: r.right,
                y: r.bottom,
            },
        ];
        LPtoDP(dc, points.as_mut_ptr(), 2);
        let nx = (points[1].x - points[0].x).max(1) as f32;
        let ny = (points[1].y - points[0].y).max(1) as f32;
        let reduction = (4_000_000. / (nx * ny)).sqrt().min(1.);
        let size = [
            w,
            h,
            (nx * reduction).round().max(1.) as i32,
            (ny * reduction).round().max(1.) as i32,
        ];
        let mut cache = self.cache.borrow_mut();
        if cache.as_ref().is_none_or(|old| old.size != size) {
            *cache = Some(Preview::render(self.current(), r, size));
        }
        if let Some(preview) = cache.as_ref() {
            paint::dib(
                dc,
                r,
                size[2],
                size[3],
                preview.pixels.as_ptr().cast(),
                false,
            );
        }
    }
    pub fn fit(&mut self) {
        let v = &mut self.change().view;
        v.zoom = 1.;
        v.pan = [0.; 2];
    }

    pub fn zoom(&mut self, r: RECT, x: i32, y: i32, factor: f32) {
        if !factor.is_finite() || factor <= 0. {
            return;
        }
        let p = self.change();
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let [u, v] = p.project(r).at(x, y);
        p.view.zoom = (p.view.zoom * factor).clamp(0.125, 1024.);
        // Over the letterbox, zoom around the centre instead of dragging
        // an off-image point under the pointer.
        if p.at([u, v]).is_none() {
            return;
        }
        let [a, b] = p.project(r).at(x, y);
        p.shift([u - a, v - b]);
    }
    pub fn pan(&mut self, r: RECT, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        let p = self.change();
        p.shift(p.project(r).delta(-(dx as f32), -(dy as f32)));
    }
    pub fn sample(&self, r: RECT, x: i32, y: i32) -> Option<Rgb> {
        if !hit(r, x, y) {
            return None;
        }
        let p = self.current();
        let [b, g, r, _] = p.at(p.project(r).at(x as f32 + 0.5, y as f32 + 0.5))?;
        Some([r, g, b])
    }
}
