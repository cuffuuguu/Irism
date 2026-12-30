//! The clean GDI backbuffer contains application pixels only. Hover restores
//! the previous bounds from that backbuffer and draws a device-pixel contour
//! on top. This never samples the desktop or modifies the document.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Style {
    #[default]
    Shape,
    Round,
    Cross,
}
#[derive(Default)]
pub struct TipCursor {
    pub position: Option<(f32, f32)>,
    pub inverted: bool,
    pub last_pen: Option<Instant>,
    pub cache: TipOutline,
    pub old: Option<RECT>,
    pub tracking: bool,
    pub frame: Option<Frame>,
}
pub struct Frame {
    pub dc: HDC,
    pub bitmap: HBITMAP,
    pub previous: HGDIOBJ,
    pub w: i32,
    pub h: i32,
}
impl Frame {
    pub unsafe fn allocate(screen: HDC, w: i32, h: i32) -> Option<Self> {
        let dc = CreateCompatibleDC(screen);
        if dc.is_null() {
            return None;
        }
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        if bitmap.is_null() {
            DeleteDC(dc);
            return None;
        }
        let previous = SelectObject(dc, bitmap);
        if previous.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return None;
        }
        Some(Self {
            dc,
            bitmap,
            previous,
            w,
            h,
        })
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
pub struct Outline {
    pub bounds: RECT,
    pub clip: RECT,
    centre: POINT,
    points: Vec<POINT>,
    lengths: Vec<u32>,
    dot: bool,
}
impl Outline {
    pub(super) unsafe fn draw(&self, dc: HDC) {
        let save = SaveDC(dc);
        SetMapMode(dc, MM_TEXT);
        let r = self.clip;
        IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
        let outline = |width, color| {
            let pen = CreatePen(PS_SOLID, width, color);
            let old = SelectObject(dc, pen);
            PolyPolyline(
                dc,
                self.points.as_ptr(),
                self.lengths.as_ptr(),
                self.lengths.len() as u32,
            );
            SelectObject(dc, old);
            DeleteObject(pen);
        };
        outline(3, 0x00222222);
        outline(1, 0x00ffffff);
        if self.dot {
            let (x, y) = (self.centre.x, self.centre.y);
            let brush = GetStockObject(BLACK_BRUSH);
            FillRect(dc, &rect(x - 1, y - 1, 3, 3), brush);
            SetPixelV(dc, x, y, 0xffffff);
        }
        RestoreDC(dc, save);
    }
}
impl TipCursor {
    unsafe fn replace(&mut self, dc: HDC, outline: Option<Outline>) {
        let Some(frame) = &self.frame else { return };
        if let Some(r) = self.old.take() {
            BitBlt(
                dc,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                frame.dc,
                r.left,
                r.top,
                SRCCOPY,
            );
        }
        if let Some(p) = outline {
            p.draw(dc);
            self.old = Some(p.bounds);
        }
    }
}
impl App {
    pub unsafe fn sync_pointer_icon(&self, h: HWND) -> bool {
        if h.is_null() || GetForegroundWindow() != h {
            return false;
        }
        let mut p = POINT::default();
        if GetCursorPos(&mut p) == 0 || WindowFromPoint(p) != h {
            return false;
        }
        let (x, y) = client(h, self.dpi, p);
        let id = if let Some(panel) = &self.coach {
            if self.tip.position.is_some() && self.tip.frame.is_some() && self.cursor_enabled(x, y)
            {
                SetCursor(null_mut());
                return true;
            }
            panel.cursor(self.w, self.h, x as i32, y as i32)
        } else if self.liquify.is_some() {
            if pressed(VK_SPACE) || matches!(self.drag, Drag::Pan(..)) {
                IDC_HAND
            } else if !self.liquify_cursor(x as i32, y as i32) {
                IDC_ARROW
            } else if self.tip.position.is_some()
                && self.tip.frame.is_some()
                && self.cursor_enabled(x, y)
            {
                SetCursor(null_mut());
                return true;
            } else {
                IDC_CROSS
            }
        } else if let Some(cur) = self.transform_cursor(x, y) {
            cur
        } else if let Some(cur) = self.split_cursor(x as i32, y as i32) {
            cur
        } else if let Some(cur) = self.view_cursor(x as i32, y as i32) {
            cur
        } else if self.in_view(x as i32, y as i32) {
            if pressed(VK_SPACE) || self.work.tool == Tool::Pan {
                IDC_HAND
            } else if self.work.tool == Tool::Text {
                IDC_IBEAM
            } else if self.tip.position.is_some()
                && self.tip.frame.is_some()
                && self.cursor_enabled(x, y)
            {
                SetCursor(null_mut());
                return true;
            } else {
                IDC_CROSS
            }
        } else {
            IDC_ARROW
        };
        SetCursor(LoadCursorW(null_mut(), id));
        true
    }
    pub fn cursor_enabled(&self, x: f32, y: f32) -> bool {
        if self.direct_mode().is_some(){return false;}
        if let Some(panel) = &self.coach {
            return self.flow.cursor != Style::Cross
                && !pressed(VK_MENU)
                && panel
                    .tip_area(self.w, self.h)
                    .is_some_and(|(r, _, _)| hit(r, x as i32, y as i32));
        }
        if self.liquify.is_some() {
            return self.flow.cursor != Style::Cross && self.liquify_cursor(x as i32, y as i32);
        }
        if self.flow.cursor == Style::Cross
            || self.transform_ui.is_some()
            || !matches!(self.drag, Drag::Idle | Drag::Draw)
            || !(self.work.tool.paints() || self.tip.inverted)
            || pressed(VK_SPACE)
            || pressed(VK_MENU)
        {
            return false;
        }
        let u = x.floor() as i32;
        let v = y.floor() as i32;
        // Show the nib while approaching a paper edge from the pasteboard.
        // Document hit testing in input::down still rejects starts off paper.
        self.in_view(u, v) && self.view_cursor(u, v).is_none()
    }
    pub fn tip_outline(&mut self) -> Option<Outline> {
        let (x, y) = self.tip.position?;
        if !self.cursor_enabled(x, y) {
            return None;
        }
        let (x, y) = if self.coach.is_none()
            && self.liquify.is_none()
            && let Some(end) = self.work.perspective_contact()
        {
            let (u, v) = self.projection().project(end);
            (u as f32, v as f32)
        } else {
            (x, y)
        };
        let (area, scale, work) = if let Some(panel) = &self.coach {
            panel.tip_area(self.w, self.h)?
        } else {
            let proj = self.projection();
            (proj.area, proj.scale, &self.work)
        };
        let device = self.dpi as f32 / 96.;
        let physical = |v: i32| (v as f32 * device).round() as i32;
        let clip = RECT {
            left: physical(area.left),
            top: physical(area.top),
            right: physical(area.right),
            bottom: physical(area.bottom),
        };
        let centre = POINT {
            x: (x * device).round() as i32,
            y: (y * device).round() as i32,
        };
        let contact = work.is_brushing() && self.meter.source.pressure_capable();
        let point = (self.coach.is_none() && self.liquify.is_none())
            .then(|| self.projection().unproject(x, y));
        let tip = work.footprint_at(
            &mut self.tip.cache,
            contact.then_some(self.meter.now),
            [self.tilt.0, self.tilt.1],
            self.tip.inverted || self.transparent && self.coach.is_none(),
            point,
        );
        let diameter = if self.liquify.is_some() {
            self.liquify_brush.diameter
        } else {
            tip.diameter
        };
        let radius = diameter * 0.5 * scale * device;
        // A hairline still needs an aim point at 25% view. The centre pixel is
        // always exact. For tiny brushes show a locator ring of at least 7 pixels.
        let marker = radius < 3.5;
        let round = self.liquify.is_some() || marker || self.flow.cursor == Style::Round;
        let radius = radius.clamp(3.5, 2000000.);
        let (ts, tc) = tip.angle.sin_cos();
        let (vs, vc) = work.angle.to_radians().sin_cos();
        let fx = if work.mirror_x { -1. } else { 1. };
        let fy = if work.view.mirror_y { -1. } else { 1. };
        let mut bounds = rect(centre.x, centre.y, 0, 0);
        let mut project = |[a, b]: [f32; 2]| {
            let (u, v) = if round {
                (radius * a, radius * b)
            } else {
                let dy = b * tip.aspect;
                let dx = (a * tc - dy * ts) * fx;
                let dy = (a * ts + dy * tc) * fy;
                (radius * (dx * vc - dy * vs), radius * (dx * vs + dy * vc))
            };
            let point = POINT {
                x: centre.x + u.round() as i32,
                y: centre.y + v.round() as i32,
            };
            bounds.left = bounds.left.min(point.x);
            bounds.right = bounds.right.max(point.x);
            bounds.top = bounds.top.min(point.y);
            bounds.bottom = bounds.bottom.max(point.y);
            point
        };
        let mut points = Vec::with_capacity(120);
        let mut lengths = vec![];
        if round || tip.paths.is_empty() {
            let steps = ((radius.sqrt() * 12.).ceil() as usize).clamp(24, 384);
            for i in 0..=steps {
                let (sin, cos) = (i as f32 * std::f32::consts::TAU / steps as f32).sin_cos();
                points.push(project([cos, sin]))
            }
            lengths.push(points.len() as u32);
        } else {
            for ring in tip.paths.iter() {
                let n = points.len();
                for &v in ring {
                    let point = project(v);
                    if points.len() == n
                        || points
                            .last()
                            .is_none_or(|p| p.x != point.x || p.y != point.y)
                    {
                        points.push(point)
                    }
                }
                if points.len() > n + 1 {
                    lengths.push((points.len() - n) as u32)
                } else {
                    points.truncate(n)
                }
            }
            if lengths.is_empty() {
                for i in 0..=24 {
                    let (s, c) = (i as f32 * std::f32::consts::TAU / 24.).sin_cos();
                    points.push(project([c, s]))
                }
                lengths.push(25)
            }
        }
        bounds.left = (bounds.left - 4).max(clip.left);
        bounds.top = (bounds.top - 4).max(clip.top);
        bounds.right = (bounds.right + 5).min(clip.right);
        bounds.bottom = (bounds.bottom + 5).min(clip.bottom);
        Some(Outline {
            bounds,
            clip,
            centre,
            points,
            lengths,
            dot: marker || radius > 8.,
        })
    }
    pub unsafe fn record_tip(&mut self, h: HWND, x: f32, y: f32, pen: bool, eraser: bool) {
        if h.is_null() {
            return;
        }
        self.tip.position = Some((x, y));
        self.tip.inverted = eraser;
        self.tip.last_pen = pen.then(Instant::now);
        if !self.tip.tracking {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            self.tip.tracking = TrackMouseEvent(&mut track) != 0;
        }
    }
    pub unsafe fn hide_tip(&mut self, h: HWND) {
        self.tip.position = None;
        self.tip.inverted = false;
        self.tip.last_pen = None;
        self.tip.tracking = false;
        if !h.is_null()
            && let Some(r) = self.tip.old.take()
        {
            InvalidateRect(h, &r, 0);
        }
    }
    pub unsafe fn invalidate_tip(&mut self, h: HWND) {
        if let Some(r) = self.tip.old {
            InvalidateRect(h, &r, 0);
        }
        if let Some(path) = self.tip_outline() {
            InvalidateRect(h, &path.bounds, 0);
        }
    }
    pub unsafe fn present_tip(&mut self, dc: HDC) {
        if let Some(p) = self.tip_outline() {
            p.draw(dc);
            self.tip.old = Some(p.bounds);
        } else {
            self.tip.old = None
        }
    }
    pub unsafe fn hover_tip(&mut self, h: HWND) {
        if h.is_null()
            || self.drag != Drag::Idle
            || self.coach.is_some() && GetForegroundWindow() != h
        {
            return;
        }
        let outline = self.tip_outline();
        if self.tip.old.is_none() != outline.is_none() {
            self.sync_pointer_icon(h);
        }
        if self.tip.old.is_none() && outline.is_none() {
            return;
        }
        if self.tip.frame.is_none() {
            self.invalidate_tip(h);
            return;
        };
        let dc = GetDC(h);
        if dc.is_null() {
            return;
        }
        self.tip.replace(dc, outline);
        ReleaseDC(h, dc);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> App {
        let mut a =
            App::init(std::env::temp_dir().join(format!("test-pointer-{}", blank().doc().id())));
        a.w = 1300;
        a.h = 850;
        a.dpi = 144;
        a.zoom = 1.5;
        a.work.brush.diameter = 80.;
        let c = a.center();
        a.tip.position = Some((c.0 as f32, c.1 as f32));
        a
    }

    #[test]
    fn tip_modes_preserve_legacy_settings_and_leave_non_brush_tools_alone() {
        let mut a = sample();
        let mut legacy = serde_json::to_value(&a.flow).unwrap();
        legacy.as_object_mut().unwrap().remove("cursor");
        a.flow = serde_json::from_value(legacy).unwrap();
        assert_eq!(a.flow.cursor, Style::Shape);
        a.work.choose(Tool::Flat);
        a.work.dynamics.angle = 0.;
        a.work.brush.diameter = 60.;
        let flat = a.tip_outline().unwrap().bounds;
        assert!(flat.right - flat.left > 2 * (flat.bottom - flat.top));
        a.flow.cursor = Style::Round;
        let round = a.tip_outline().unwrap().bounds;
        assert_eq!(round.right - round.left, round.bottom - round.top);
        a.flow.cursor = Style::Cross;
        assert!(a.tip_outline().is_none());
        let data = serde_json::to_vec(&a.flow).unwrap();
        assert_eq!(
            serde_json::from_slice::<flow::FlowBook>(&data)
                .unwrap()
                .cursor,
            Style::Cross
        );
        a.flow.cursor = Style::Shape;
        for tool in [Tool::Text, Tool::Pan, Tool::Rect, Tool::Pick, Tool::Lasso] {
            a.work.choose(tool);
            assert!(a.tip_outline().is_none());
        }
        a.work.choose(Tool::Erase);
        a.work.brush.diameter = 0.7;
        let small = a.tip_outline().unwrap();
        assert!(small.dot && small.bounds.right - small.bounds.left >= 15);
    }
    unsafe fn dib_surface(w: i32, h: i32) -> (Frame, *mut u32) {
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;

        let dc = CreateCompatibleDC(null_mut());
        assert!(!dc.is_null());
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!bitmap.is_null() && !bits.is_null());
        let previous = SelectObject(dc, bitmap);
        assert!(!previous.is_null());
        (
            Frame {
                dc,
                bitmap,
                previous,
                w,
                h,
            },
            bits.cast::<u32>(),
        )
    }
    #[test]
    fn wide_watercolor_hover_cost_and_clean_frame() {
        unsafe {
            let mut a = sample();
            a.dpi = 144;
            a.zoom = 1.;
            a.w = 1460;
            a.h = 980;
            a.work.choose(Tool::Water);
            let (x, y) = a.center();
            let (w, h) = (a.w * 3 / 2, a.h * 3 / 2);
            let (clean, src) = dib_surface(w, h);
            let (surface, dst) = dib_surface(w, h);
            paint::fill(clean.dc, rect(0, 0, w, h), 0x454948);
            BitBlt(surface.dc, 0, 0, w, h, clean.dc, 0, 0, SRCCOPY);
            a.tip.frame = Some(clean);
            let report = std::env::var_os("IRISM_HOVER_METRICS").is_some();
            let count = if report { 360usize } else { 16 };
            for size in [48, 128, 256, 512, 1024] {
                a.work.brush.diameter = size as f32;
                let mut times = Vec::with_capacity(count);
                for i in 0..count + 8 {
                    let t = (i as f32) * std::f32::consts::TAU / 120.;
                    let pos = (x as f32 + t.sin() * 31., y as f32 + (t * 2.).sin() * 24.);
                    let start = Instant::now();
                    a.tip.position = Some(pos);
                    let outline = a.tip_outline().expect("visible nib");
                    a.tip.replace(surface.dc, Some(outline));
                    GdiFlush();
                    if i >= 8 {
                        times.push(start.elapsed().as_secs_f64() * 1000.)
                    }
                }
                a.tip.replace(surface.dc, None);
                GdiFlush();
                let pixels = |data: *const u32| std::slice::from_raw_parts(data, (w * h) as usize);
                assert!(
                    pixels(dst) == pixels(src),
                    "trails with {size}px watercolor"
                );
                if report {
                    times.sort_by(f64::total_cmp);
                    println!(
                        "Hover {size}px n={count} median={:.4}ms p95={:.4}ms max={:.4}ms",
                        times[count / 2],
                        times[(count * 95).div_ceil(100) - 1],
                        times[count - 1]
                    );
                }
            }
        }
    }
    // Two memory-only DIBs. The cursor moves over a split black/light page,
    // crosses the viewport boundary and switches to the old crosshair.
    #[test]
    fn moving_and_hiding_the_outline_restores_every_background_pixel() {
        unsafe {
            let mut a = sample();
            a.dpi = 96;
            a.zoom = 1.;
            a.w = 900;
            a.h = 680;
            let (w, h) = (a.w, a.h);
            let (clean, src) = dib_surface(w, h);
            let (screen, dst) = dib_surface(w, h);
            let (x, y) = a.center();
            paint::fill(clean.dc, rect(0, 0, w, h), 0x222222);
            paint::fill(clean.dc, rect(x, 0, w - x, h), 0xffffff);
            BitBlt(screen.dc, 0, 0, w, h, clean.dc, 0, 0, SRCCOPY);
            a.tip.frame = Some(clean);
            let snapshot = |pixels: *const u32| {
                GdiFlush();
                std::slice::from_raw_parts(pixels, (w * h) as usize).to_vec()
            };
            let baseline = snapshot(src);
            let area = a.view_area();
            a.tip.position = Some((x as f32, y as f32));
            let outline = a.tip_outline();
            a.tip.replace(screen.dc, outline);
            let drawn = snapshot(dst);
            let mut left = 0;
            let mut right = 0;
            for (i, (&old, &new)) in baseline.iter().zip(drawn.iter()).enumerate() {
                if old != new {
                    if (i as i32 % w) < x {
                        left += 1
                    } else {
                        right += 1
                    }
                }
            }
            assert!(left > 20 && right > 20, "Rim must contrast on both halves");
            for i in 0..96 {
                a.tip.position = Some((
                    (area.left + 1 + i * 7 % (area.right - area.left - 2)) as f32,
                    (y - 35 + i * 3 % 75) as f32,
                ));
                a.work.angle = i as f32 * 5.;
                a.work.dynamics.aspect = 0.35;
                a.work.brush.diameter = 20. + (i * 9 % 300) as f32;
                let outline = a.tip_outline();
                a.tip.replace(screen.dc, outline);
            }
            a.flow.cursor = Style::Cross;
            let outline = a.tip_outline();
            a.tip.replace(screen.dc, outline);
            assert!(a.tip.old.is_none());
            assert!(
                snapshot(dst) == baseline,
                "stale rim after leaving the canvas"
            );
            assert!(
                snapshot(src) == baseline,
                "cursor must never enter the clean bitmap"
            );
            assert!(!a.work.e.can_undo());
        }
    }

    #[test]
    fn footprint_follows_zoom_pressure_rotation_and_panel_hit_testing() {
        let mut a = sample();
        let before = a.work.doc().encode();
        let size = |a: &mut App| {
            let o = a.tip_outline().unwrap();
            (
                o.bounds.right - o.bounds.left - 9,
                o.bounds.bottom - o.bounds.top - 9,
            )
        };
        assert_eq!(size(&mut a), (120, 120));
        a.zoom = 0.75;
        assert_eq!(size(&mut a), (60, 60));
        a.zoom = 1.5;
        a.work.dynamics.aspect = 0.25;
        assert_eq!(size(&mut a), (120, 30));
        a.work.angle = 90.;
        assert_eq!(size(&mut a), (30, 120));
        a.work.mirror_x = true;
        a.work.view.mirror_y = true;
        assert_eq!(size(&mut a), (30, 120));
        a.work.angle = 0.;
        a.work.dynamics.aspect = 1.;
        a.drag = Drag::Draw;
        a.meter.begin(Source::WinTab, 0.25);
        a.work.begin(Sample::new(110., 101., 0.25), false, None);
        assert_eq!(size(&mut a), (38, 38));
        a.work.cancel();
        a.drag = Drag::Idle;
        a.tip.position = Some((3., 4.));
        assert!(a.tip_outline().is_none());
        a.tip.position = None;
        assert!(a.tip_outline().is_none());
        assert_eq!(before, a.work.doc().encode());
        assert!(!a.work.e.can_undo());
    }
}
