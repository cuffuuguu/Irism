//! The clean GDI backbuffer contains application pixels only. Hover restores
//! the previous bounds from that backbuffer and draws a device-pixel contour
//! on top. This never samples the desktop or modifies the document.
use super::*;
use serde::{Deserialize, Serialize};
mod lag;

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
    presented: Option<Instant>,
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
            || !(self.work.tool.paints() || self.work.painting_leftovers() || self.tip.inverted)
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
        let tip = work.footprint_at_with_twist(
            &mut self.tip.cache,
            contact.then_some(self.meter.now),
            [self.tilt.0, self.tilt.1],
            self.tip.inverted || self.transparent && self.coach.is_none()
                && (work.e.quick_mask() || work.e.target() != Target::Pixels
                    && !(work.e.target() == Target::Mask && work.prefs.mask_alpha_brush)),
            point,
            self.twist,
        );
        let leftovers=self.coach.is_none() && !self.tip.inverted && self.work.painting_leftovers();
        let diameter = if self.liquify.is_some() {
            self.liquify_brush.diameter
        } else if leftovers {
            self.work.prefs.bucket_diameter
        } else {
            tip.diameter
        };
        let radius = diameter * 0.5 * scale * device;
        // A hairline still needs an aim point at 25% view. The centre pixel is
        // always exact. For tiny brushes show a locator ring of at least 7 pixels.
        // CSP can narrow X instead of Y. A long narrow nib still needs
        // its orientation, even when the short axis alone is subpixel.
        let extent = if self.liquify.is_some() || leftovers {
            radius
        } else {
            radius * tip.aspect.max(1.)
        };
        let marker = extent < 3.5;
        let round = self.liquify.is_some() || leftovers || marker || self.flow.cursor == Style::Round;
        let radius = if round {
            extent.clamp(3.5, 2000000.)
        } else {
            radius.min(2000000.)
        };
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
            let steps = ((extent.sqrt() * 12.).ceil() as usize).clamp(24, 384);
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
            dot: marker || extent > 8.,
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
        if let Some(lead) = lag::Lead::get(self) {
            InvalidateRect(h, &lead.bounds, 0);
        }
    }
    pub unsafe fn present_tip(&mut self, dc: HDC) {
        let lead = lag::Lead::get(self);
        if let Some(lead) = &lead {
            lead.draw(dc);
        }
        if let Some(p) = self.tip_outline() {
            p.draw(dc);
            self.tip.old = Some(p.bounds);
        } else {
            self.tip.old = None
        }
        if let Some(lead) = lead {
            let mut dirty = lead.bounds;
            if let Some(cursor) = self.tip.old {
                UnionRect(&mut dirty, &lead.bounds, &cursor);
            }
            self.tip.old = Some(dirty);
        }
        self.tip.presented = Some(Instant::now());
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
