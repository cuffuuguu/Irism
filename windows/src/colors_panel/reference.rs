//! Read-only reference viewer. Positions are in the same logical coordinates
//! used by the palette on the main display and in a floating Win32 window.
use super::*;
use std::io::{self, Read};

pub struct Reference {
    pub width: i32,
    pub height: i32,
    pub bgra: Vec<u8>,
    zoom: f32,
    pan: (i32, i32),
}
impl Reference {
    pub fn load(path: &Path) -> io::Result<Self> {
        const MAX: u64 = 128 * 1024 * 1024;
        let mut data = Vec::new();
        std::fs::File::open(path)?
            .take(MAX + 1)
            .read_to_end(&mut data)?;
        if data.len() as u64 > MAX {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Self::decode(&data)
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
            width: d.width() as i32,
            height: d.height() as i32,
            bgra,
            zoom: 1.,
            pan: (0, 0),
        })
    }
    pub fn fit(&mut self) {
        self.pan = (0, 0);
        self.zoom = 1.;
    }
    pub fn frame(&self, r: RECT) -> RECT {
        let w = (r.right - r.left).max(1);
        let h = (r.bottom - r.top).max(1);
        let scale = (w as f32 / self.width as f32).min(h as f32 / self.height as f32) * self.zoom;
        let size = |n: i32| (n as f32 * scale).round().max(1.) as i32;
        let (iw, ih) = (size(self.width), size(self.height));
        let (cx, cy) = ((iw - w).max(0) / 2, (ih - h).max(0) / 2);
        rect(
            r.left + (w - iw) / 2 + self.pan.0.clamp(-cx, cx),
            r.top + (h - ih) / 2 + self.pan.1.clamp(-cy, cy),
            iw,
            ih,
        )
    }
    pub fn zoom(&mut self, r: RECT, x: i32, y: i32, factor: f32) {
        let old = self.frame(r);
        self.zoom = (self.zoom * factor).clamp(0.125, 64.);
        self.pan = (0, 0);
        let center = self.frame(r);
        let transform = |n: i32, start: i32, end: i32, size: i32| {
            (((n - start) as f32 / (end - start) as f32) * size as f32).round() as i32
        };
        self.pan = (
            x - center.left - transform(x, old.left, old.right, center.right - center.left),
            y - center.top - transform(y, old.top, old.bottom, center.bottom - center.top),
        );
    }
    pub fn pan(&mut self, r: RECT, dx: i32, dy: i32) {
        let current = self.frame(r);
        self.pan = (0, 0);
        let center = self.frame(r);
        self.pan = (
            current.left - center.left + dx,
            current.top - center.top + dy,
        );
    }
    pub fn sample(&self, r: RECT, x: i32, y: i32) -> Option<Rgb> {
        let frame = self.frame(r);
        if !hit(r, x, y) || !hit(frame, x, y) {
            return None;
        }
        let u =
            (x - frame.left) as usize * self.width as usize / (frame.right - frame.left) as usize;
        let v =
            (y - frame.top) as usize * self.height as usize / (frame.bottom - frame.top) as usize;
        let i = (v * self.width as usize + u) * 4;
        Some([self.bgra[i + 2], self.bgra[i + 1], self.bgra[i]])
    }
}
