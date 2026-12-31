//! The tinted lead lives on the window DC alongside the nib. The clean frame
//! and document never contain it. Its last bounds are invalidated even when
//! the next packet drops pressure or ends the gesture.
use super::*;
use std::time::Duration;

const MIN_FRAME: Duration = Duration::from_millis(16);

pub(super) struct Lead {
    pub(super) bounds: RECT,
    paper: [POINT; 4],
    selection: Option<(Selection, view::Projection, f32)>,
    from: POINT,
    to: POINT,
    radius: f32,
    opacity: f32,
    rgb: Rgb,
}

impl Lead {
    pub(super) fn get(a: &App) -> Option<Self> {
        if a.drag != Drag::Draw
            || a.home.active
            || a.coach.is_some()
            || a.shapes.reviewing()
            || a.packet.line.joining()
            || a.tip.position.is_none()
            || a.work.preview != Preview::Normal
        {
            return None;
        }
        let ([last, raw], brush) = a.work.e.stabilizer_tail()?;
        let p = a.projection();
        let density = a.dpi.max(96) as f32 / 96.;
        let px = |n: i32| (n as f32 * density).round() as i32;
        let project = |xy| {
            let (x, y) = p.project(xy);
            POINT { x: px(x), y: px(y) }
        };
        let from = project([last.x, last.y]);
        let to = project([raw.x, raw.y]);
        let span = (to.x as f32 - from.x as f32).hypot(to.y as f32 - from.y as f32);
        // Avoid both subpixel flicker and connecting an implausible jump
        // across the screen following a lost pen packet or a mode change.
        if !(2. ..=(256. * density).min(512.)).contains(&span) || brush.opacity == 0 {
            return None;
        }
        let radius = (brush.diameter * p.scale * density * 0.5).clamp(0.75, 18.);
        let edge = radius.ceil() as i32 + 2;
        let bounds = RECT {
            left: from.x.min(to.x).saturating_sub(edge).max(px(p.area.left)),
            top: from.y.min(to.y).saturating_sub(edge).max(px(p.area.top)),
            right: from.x.max(to.x).saturating_add(edge).min(px(p.area.right)),
            bottom: from.y.max(to.y).saturating_add(edge).min(px(p.area.bottom)),
        };
        if bounds.right <= bounds.left || bounds.bottom <= bounds.top {
            return None;
        }
        let [w, h] = p.size;
        Some(Self {
            bounds,
            from,
            to,
            radius,
            paper: [[0., 0.], [w, 0.], [w, h], [0., h]].map(project),
            // Selection masks use shared immutable pixel storage.
            selection: a.work.e.selection().map(|s| (s.clone(), p, density)),
            opacity: brush.opacity as f32 * 0.68,
            rgb: brush.rgb,
        })
    }

    // A short antialiased capsule interpolates into a finer, fainter tip.
    // Its temporary pixels use premultiplied BGRA, as required by AlphaBlend.
    fn raster(&self, pixels: &mut [u32], width: usize) {
        let (u, v) = (self.from.x as f32, self.from.y as f32);
        let (dx, dy) = (self.to.x as f32 - u, self.to.y as f32 - v);
        let inv = (dx * dx + dy * dy).recip();
        let [r, g, b] = self.rgb.map(u32::from);
        for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
            let y = (self.bounds.top + y as i32) as f32 + 0.5 - v;
            for (x, c) in row.iter_mut().enumerate() {
                let x = (self.bounds.left + x as i32) as f32 + 0.5 - u;
                let f = ((x * dx + y * dy) * inv).clamp(0., 1.);
                let distance = (x - f * dx) * (x - f * dx) + (y - f * dy) * (y - f * dy);
                let edge = self.radius * (1. - 0.28 * f) + 0.5;
                if distance >= edge * edge {
                    *c = 0;
                    continue;
                }
                let coverage = self
                    .selection
                    .as_ref()
                    .map_or(1., |(selection, p, density)| {
                        let [x, y] = p.unproject((x + u) / density, (y + v) / density);
                        if x < 0. || y < 0. {
                            return 0.;
                        }
                        selection.sample(x as usize, y as usize) as f32 / 255.
                    });
                let alpha =
                    (coverage * self.opacity * (1. - 0.52 * f) * (edge - distance.sqrt()).min(1.))
                        .round() as u32;
                let mix = |v: u32| (v * alpha + 127) / 255;
                *c = alpha << 24 | mix(r) << 16 | mix(g) << 8 | mix(b);
            }
        }
    }

    pub(super) unsafe fn draw(&self, dc: HDC) {
        let r = self.bounds;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if !(1..=552).contains(&w) || !(1..=552).contains(&h) {
            return;
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mem = CreateCompatibleDC(dc);
        if mem.is_null() {
            return;
        }
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bitmap.is_null() && !bits.is_null() {
            self.raster(
                std::slice::from_raw_parts_mut(bits.cast(), (w * h) as usize),
                w as usize,
            );
            let old = SelectObject(mem, bitmap);
            let saved = SaveDC(dc);
            if saved != 0 {
                SetMapMode(dc, MM_TEXT);
                let mask = CreatePolygonRgn(self.paper.as_ptr(), 4, WINDING);
                if !mask.is_null() {
                    if ExtSelectClipRgn(dc, mask, RGN_AND) > 1 {
                        GdiAlphaBlend(
                            dc,
                            r.left,
                            r.top,
                            w,
                            h,
                            mem,
                            0,
                            0,
                            w,
                            h,
                            BLENDFUNCTION {
                                BlendOp: AC_SRC_OVER as u8,
                                BlendFlags: 0,
                                SourceConstantAlpha: 255,
                                AlphaFormat: AC_SRC_ALPHA as u8,
                            },
                        );
                    }
                    DeleteObject(mask);
                }
                RestoreDC(dc, saved);
            }
            SelectObject(mem, old);
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        DeleteDC(mem);
    }
}

impl App {
    // Coalesced Ink batches and WinTab bursts can keep WM_PAINT queued.
    // Request a single paint only after dispatch has finished. Never pump
    // messages from inside the stroke or the app's RefCell borrow.
    pub(crate) fn stroke_feedback_due(&self, m: u32) -> bool {
        if !matches!(m, WM_MOUSEMOVE | WM_POINTERUPDATE | tablet::PACKET)
            || self.drag != Drag::Draw
            || self.tip.frame.is_none()
            || self.tip.presented.is_some_and(|t| t.elapsed() < MIN_FRAME)
        {
            return false;
        }
        self.drawing_lasso() || Lead::get(self).is_some()
    }
}
