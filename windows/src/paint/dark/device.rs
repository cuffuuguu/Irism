//! Small UI rasters are authored in logical units, sampled at device pixel
//! centres, and copied 1:1. Floating palettes use a negative window origin.
use super::*;
use super::WHEEL_BG as BG;

pub(crate) unsafe fn bounds(dc: HDC, r: RECT) -> Option<RECT> {
    let mut pts = [
        POINT {
            x: r.left,
            y: r.top,
        },
        POINT {
            x: r.right,
            y: r.bottom,
        },
    ];
    if LPtoDP(dc, pts.as_mut_ptr(), 2) == 0 {
        return None;
    }
    let [a, b] = pts;
    (b.x > a.x && b.y > a.y).then_some(RECT {
        left: a.x,
        top: a.y,
        right: b.x,
        bottom: b.y,
    })
}

pub(crate) unsafe fn pixels(dc: HDC, paint: impl FnOnce()) {
    let saved = SaveDC(dc);
    if saved == 0 {
        return;
    }
    if SetMapMode(dc, MM_TEXT) != 0
        && SetWindowOrgEx(dc, 0, 0, null_mut()) != 0
        && SetViewportOrgEx(dc, 0, 0, null_mut()) != 0
    {
        paint();
    }
    RestoreDC(dc, saved);
}

fn blend(bg: u32, fg: u32, coverage: f32) -> u32 {
    let a = (coverage.clamp(0., 1.) * 255.).round() as u32;
    let channel =
        |s: u32| ((((bg >> s) & 255) * (255 - a) + ((fg >> s) & 255) * a + 127) / 255) << s;
    channel(0) | channel(8) | channel(16)
}

/// Keep opposite borders equally thick at fractional display scales.
pub(super) unsafe fn chip(dc: HDC, r: RECT, colour: u32, borders: &[u32]) {
    let Some(mut area) = bounds(dc, r) else {
        return;
    };
    let t = ((area.right - area.left) as f32 / (r.right - r.left) as f32)
        .round()
        .max(1.) as i32;
    pixels(dc, || {
        for &edge in borders {
            if area.right - area.left <= 2 * t || area.bottom - area.top <= 2 * t {
                break;
            }
            fill(dc, area, edge);
            area.left += t;
            area.right -= t;
            area.top += t;
            area.bottom -= t;
        }
        fill(dc, area, colour);
    });
}

pub(super) unsafe fn dot(dc: HDC, r: RECT, fg: u32, bg: u32) {
    let Some(area) = bounds(dc, r) else {
        return;
    };
    let disc = Disc::new(area);
    pixels(dc, || {
        patch(dc, disc.cx, disc.cy, disc.radius, disc.radius, |x, y| {
            let dx = x - disc.cx;
            let dy = y - disc.cy;
            blend(bg, fg, disc.radius + 0.5 - (dx * dx + dy * dy).sqrt())
        })
    });
}

// One entry per surface, shared by docked and floating views. Bound the
// persistent allocation to 16 MiB total, even when resizing a floating dock.
const LIMIT: usize = 2 * 1024 * 1024;
#[derive(Default)]
struct Surface {
    key: Option<(i32, i32, u32)>,
    data: Vec<u32>,
}
thread_local! {
    static WHEEL:RefCell<Surface>=RefCell::new(Surface::default());
    static FIELD:RefCell<Surface>=RefCell::new(Surface::default());
}

impl Surface {
    unsafe fn draw(&mut self, dc: HDC, r: RECT, variant: u32, sample: impl Fn(i32, i32) -> u32) {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let key = Some((w, h, variant));
        if self.key == key {
            dib(dc, r, w, h, self.data.as_ptr().cast(), false);
            return;
        }
        self.key = None;
        let rows = (LIMIT / w as usize).max(1) as i32;
        for y0 in (0..h).step_by(rows as usize) {
            let height = (h - y0).min(rows);
            let count = w as usize * height as usize;
            if self.data.capacity() < count {
                self.data = Vec::with_capacity(count);
            }
            self.data.clear();
            for y in y0..y0 + height {
                self.data.extend((0..w).map(|x| sample(x, y)));
            }
            dib(
                dc,
                rect(r.left, r.top + y0, w, height),
                w,
                height,
                self.data.as_ptr().cast(),
                false,
            );
        }
        if h <= rows {
            self.key = key;
        }
    }
}

// The markers move much more often than their backgrounds. Resample only
// their tight bounds so that dragging does not rebuild the entire colour ring.
unsafe fn patch(dc: HDC, x: f32, y: f32, rx: f32, ry: f32, sample: impl Fn(f32, f32) -> u32) {
    let left = (x - rx).floor() as i32;
    let top = (y - ry).floor() as i32;
    let w = (x + rx).ceil() as i32 - left;
    let h = (y + ry).ceil() as i32 - top;
    let mut data = Vec::with_capacity((w * h) as usize);
    for j in top..top + h {
        for i in left..left + w {
            data.push(sample(i as f32 + 0.5, j as f32 + 0.5));
        }
    }
    dib(dc, rect(left, top, w, h), w, h, data.as_ptr().cast(), false);
}

#[derive(Clone, Copy)]
struct Disc {
    cx: f32,
    cy: f32,
    radius: f32,
}
impl Disc {
    fn new(r: RECT) -> Self {
        Self {
            cx: (r.left + r.right) as f32 * 0.5,
            cy: (r.top + r.bottom) as f32 * 0.5,
            radius: (r.right - r.left).min(r.bottom - r.top) as f32 * 0.5,
        }
    }
    fn sample(self, x: f32, y: f32) -> u32 {
        let (dx, dy) = (x - self.cx, y - self.cy);
        let distance = (dx * dx + dy * dy).sqrt();
        let coverage = (self.radius - distance).min(distance - self.radius * 0.828) + 0.5;
        if coverage <= 0. {
            return BG;
        }
        let angle = (dy.atan2(dx).to_degrees() + 150.).rem_euclid(360.);
        let colour = hex(hsv_rgb(angle, 0.99, 1.));
        if coverage >= 1. {
            colour
        } else {
            blend(BG, colour, coverage)
        }
    }
    unsafe fn marker(self, dc: HDC, hue: f32, scale: f32) {
        let (s, c) = (hue - 150.).to_radians().sin_cos();
        let radius = self.radius * 0.914;
        let x = self.cx + c * radius;
        let y = self.cy + s * radius;
        let (u, v) = (self.radius * 0.086, 3. * scale);
        let margin = 1.5 * scale + 1.;
        patch(
            dc,
            x,
            y,
            u * c.abs() + v * s.abs() + margin,
            u * s.abs() + v * c.abs() + margin,
            |px, py| {
                let (dx, dy) = (px - x, py - y);
                // Signed distance to a box rotated along the selected hue.
                let a = (dx * c + dy * s).abs() - u;
                let b = (dy * c - dx * s).abs() - v;
                let d = (a.max(0.).hypot(b.max(0.)) + a.max(b).min(0.)).abs();
                let base = blend(self.sample(px, py), 0x141416, 1.5 * scale + 0.5 - d);
                blend(base, WHITE, 0.5 * scale + 0.5 - d)
            },
        );
    }
}

pub(super) unsafe fn wheel(a: &App, dc: HDC, r: RECT) {
    if r.right - r.left < 16 {
        return;
    }
    let Some(area) = bounds(dc, r) else { return };
    let Some(square) = bounds(dc, a.gradient_area()) else {
        return;
    };
    let disc = Disc::new(area);
    let scale = 2. * disc.radius / (r.right - r.left) as f32;
    pixels(dc, || {
        WHEEL.with(|cache| {
            cache.borrow_mut().draw(dc, area, 0, |x, y| {
                disc.sample((x + area.left) as f32 + 0.5, (y + area.top) as f32 + 0.5)
            })
        });
        disc.marker(dc, a.hue, scale);
        gradient(a, dc, square, scale, Some(disc));
    });
}

fn sv(hue: f32, x: i32, y: i32, w: i32, h: i32) -> u32 {
    hex(hsv_rgb(
        hue,
        x as f32 / (w - 1).max(1) as f32,
        1. - y as f32 / (h - 1).max(1) as f32,
    ))
}

unsafe fn gradient(a: &App, dc: HDC, r: RECT, scale: f32, disc: Option<Disc>) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let hue = a.hue;
    FIELD.with(|cache| {
        cache
            .borrow_mut()
            .draw(dc, r, hue.to_bits(), |x, y| sv(hue, x, y, w, h))
    });
    let border = if disc.is_some() {
        scale.round().max(1.) as i32
    } else {
        0
    };
    if border > 0 {
        for edge in [
            rect(r.left, r.top, w, border),
            rect(r.left, r.bottom - border, w, border),
            rect(r.left, r.top, border, h),
            rect(r.right - border, r.top, border, h),
        ] {
            fill(dc, edge, WHEEL_LINE);
        }
    }
    let [_, sat, val] = rgb_hsv(a.work.brush.rgb);
    let x = r.left as f32 + 0.5 + sat * (w - 1) as f32;
    let y = r.top as f32 + 0.5 + (1. - val) * (h - 1) as f32;
    let extent = 7. * scale + 1.;
    patch(dc, x, y, extent, extent, |px, py| {
        let (i, j) = (px.floor() as i32 - r.left, py.floor() as i32 - r.top);
        let inset = i.min(j).min(w - 1 - i).min(h - 1 - j);
        let base = if inset < 0 {
            disc.map_or(PAPER, |d| d.sample(px, py))
        } else if inset < border {
            WHEEL_LINE
        } else {
            sv(hue, i, j, w, h)
        };
        let d = ((px - x).hypot(py - y) - 5. * scale).abs();
        let edge = blend(base, TEXT, 1.95 * scale + 0.5 - d);
        blend(edge, WHITE, 0.95 * scale + 0.5 - d)
    });
}

pub(crate) unsafe fn field(a: &App, dc: HDC, r: RECT, hue: bool) {
    let Some(area) = bounds(dc, r) else { return };
    let w = area.right - area.left;
    let h = area.bottom - area.top;
    let scale = h as f32 / (r.bottom - r.top) as f32;
    pixels(dc, || {
        if !hue {
            gradient(a, dc, area, scale, None);
            return;
        }
        let mut data = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            let c = hex(hsv_rgb(360. * y as f32 / (h - 1).max(1) as f32, 1., 1.));
            data.extend(std::iter::repeat_n(c, w as usize));
        }
        dib(dc, area, w, h, data.as_ptr().cast(), false);
        let y = area.top + (a.hue * (h - 1) as f32 / 360.).round() as i32;
        let t = scale.round().max(1.) as i32;
        fill(
            dc,
            rect(area.left - 2 * t, y - 2 * t, w + 4 * t, 5 * t),
            TEXT,
        );
        fill(dc, rect(area.left - t, y - t, w + 2 * t, 3 * t), WHITE);
    });
}
