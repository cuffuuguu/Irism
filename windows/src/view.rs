//! Canvas navigation and hit testing. All UI coordinates use logical Windows
//! pixels. Explicit zoom values are device pixels per image pixel, so 100%
//! survives window resizing, moving a dock and changing the display DPI.
use super::*;
mod perspective;
pub(crate) use perspective::RulerHandle;
pub(super) use perspective::PointDrag;
mod symmetry;
pub(super) use symmetry::AxisDrag;



pub(super) const RULER: i32 = 21;
pub(super) const SCROLL: i32 = 14;
#[derive(Clone, Copy)]
pub(super) struct Projection {
    pub area: RECT,
    pub size: [f32; 2],
    pub extent: [f32; 2],
    pub scale: f32,
    pub fit: f32,
    centre: [f32; 2],
    c: f32,
    s: f32,
    flips: [f32; 2],
}

impl Projection {
    pub fn unproject(&self, x: f32, y: f32) -> [f32; 2] {
        let dx = x - self.centre[0];
        let dy = y - self.centre[1];
        [
            self.size[0] * 0.5 + (self.c * dx + self.s * dy) * self.flips[0] / self.scale,
            self.size[1] * 0.5 + (self.c * dy - self.s * dx) * self.flips[1] / self.scale,
        ]
    }
    pub fn project(&self, p: [f32; 2]) -> (i32, i32) {
        let x = (p[0] - self.size[0] * 0.5) * self.scale * self.flips[0];
        let y = (p[1] - self.size[1] * 0.5) * self.scale * self.flips[1];
        (
            (self.centre[0] + self.c * x - self.s * y).round() as i32,
            (self.centre[1] + self.s * x + self.c * y).round() as i32,
        )
    }
    /// Pixel-align the unrotated destination without rounding the dimensions
    /// to whole logical pixels first, e.g. 100% at Windows 150% scaling.
    pub fn frame(&self, density: f32) -> RECT {
        let dim = self
            .size
            .map(|v| (v * self.scale * density).round().max(1.) as i32);
        let pos = std::array::from_fn::<_, 2, _>(|i| {
            (self.centre[i] * density - dim[i] as f32 * 0.5).round() as i32
        });
        rect(pos[0], pos[1], dim[0], dim[1])
    }
    /// For a quarter turn the horizontal ruler measures Y, not X. At
    /// non-orthogonal angles use the dominant axis along each ruler.
    pub fn ruler_axis(&self, side: usize) -> usize {
        side ^ usize::from(self.s.abs() > self.c.abs())
    }
    pub fn visible_bounds(&self) -> [[f32; 2]; 2] {
        let a = self.area;
        let mut bounds = [[f32::INFINITY, f32::NEG_INFINITY]; 2];
        for x in [a.left, a.right] {
            for y in [a.top, a.bottom] {
                let p = self.unproject(x as f32, y as f32);
                for i in 0..2 {
                    bounds[i][0] = bounds[i][0].min(p[i]).max(0.);
                    bounds[i][1] = bounds[i][1].max(p[i]).min(self.size[i]);
                }
            }
        }
        bounds
    }
}

#[derive(Clone, Copy)]
pub(super) struct Scrollbar {
    pub track: RECT,
    pub thumb: RECT,
    limit: i32,
    travel: i32,
}
impl Scrollbar {
    fn pan(&self, distance: i32) -> i32 {
        (distance as f32 * 2. * self.limit as f32 / self.travel.max(1) as f32).round() as i32
    }
}

impl App {
    pub(super) fn view_area(&self) -> RECT {
        let ruler = if self.work.prefs.view.rulers && !self.focus {
            RULER
        } else {
            0
        };
        let bar = if self.custom_canvas_bars() {
            SCROLL
        } else {
            0
        };
        let left = self.left() + ruler;
        let top = self.top() + ruler;
        RECT {
            left,
            top,
            right: (self.right() - bar).max(left + 1),
            bottom: (self.bottom() - bar).max(top + 1),
        }
    }
    pub(super) fn projection(&self) -> Projection {
        let area = self.view_area();
        let d = self.work.doc();
        let size = [d.width() as f32, d.height() as f32];
        let (mut s, mut c) = self.work.angle.to_radians().sin_cos();
        if s.abs() < 1e-6 {
            s = 0.
        }
        if c.abs() < 1e-6 {
            c = 0.
        }
        let extent = [
            c.abs() * size[0] + s.abs() * size[1],
            s.abs() * size[0] + c.abs() * size[1],
        ];
        let fit = ((area.right - area.left - 54).max(1) as f32 / extent[0])
            .min((area.bottom - area.top - 48).max(1) as f32 / extent[1]);
        let scale = if self.zoom > 0. {
            self.zoom * 96. / self.dpi as f32
        } else {
            fit
        };
        Projection {
            area,
            size,
            scale,
            fit,
            s,
            c,
            extent: extent.map(|n| n * scale),
            centre: [
                ((area.left + area.right) / 2 + self.pan.0) as f32,
                ((area.top + area.bottom) / 2 + self.pan.1) as f32,
            ],
            flips: [self.work.mirror_x, self.work.view.mirror_y].map(|v| if v { -1. } else { 1. }),
        }
    }
    pub(super) fn place_at(&mut self, p: [f32; 2], screen: (i32, i32)) {
        let q = self.project(p);
        self.pan.0 += screen.0 - q.0;
        self.pan.1 += screen.1 - q.1;
    }
    fn center_point(&self) -> [f32; 2] {
        let (x, y) = self.center();
        self.projection().unproject(x as f32, y as f32)
    }
    pub(super) fn rotate_view(&mut self, delta: f32) {
        self.stop_scroll();
        self.pen_keys.reset_pan();
        let anchor = self.center_point();
        self.work.angle = (self.work.angle + delta + 180.).rem_euclid(360.) - 180.;
        self.place_at(anchor, self.center());
    }
    pub(super) fn view_zoom_command(&mut self, id: &str) -> bool {
        match id {
            "view.fit" => {
                self.zoom = 0.;
                self.pan = (0, 0)
            }
            "view.center" => self.pan = (0, 0),
            "view.webtoon_fit" => {
                self.work.view.webtoon = true;
                self.work.angle = 0.;
                self.work.mirror_x = false;
                self.work.view.mirror_y = false;
                let area = self.view_area();
                let width = self.work.doc().width() as f32;
                self.zoom = ((area.right - area.left - 40).max(1) as f32 * self.dpi as f32
                    / (96. * width))
                    .min(64.);
                self.place_at([width * 0.5, 0.], (self.center().0, area.top + 18));
            }
            "view.optimize" => {
                let fit = self.projection().fit * self.dpi as f32 / 96.;
                self.zoom = if fit >= 1. {
                    fit.floor()
                } else {
                    fit.recip().ceil().recip()
                };
                self.pan = (0, 0)
            }
            "view.actual" | "view.double" | "view.print" => {
                let p = self.center_point();
                self.zoom = match id {
                    "view.double" => 2.,
                    "view.print" => {
                        self.work.prefs.view.screen_dpi
                            / self.work.doc().settings().dpi.max(1) as f32
                    }
                    _ => 1.,
                };
                self.place_at(p, self.center());
            }
            "view.in" | "view.out" => {
                let (x, y) = self.center();
                self.zoom_to(x, y, if id == "view.in" { 1.25 } else { 0.8 });
            }
            _ => return false,
        }
        true
    }
    pub(super) fn apply_view_command(&mut self, id: &str, arg: &str) -> Result<bool, String> {
        let anchor = self.center_point();
        let ok = self.work.action(id, arg)?;
        if ok {
            self.place_at(anchor, self.center());
            if id.starts_with("view.perspective.")
                || id == "view.snap" && self.work.view.perspective.enabled
            {
                self.perspective_hint();
                return Ok(true);
            }
            if id.starts_with("view.sym.") {
                self.symmetry_hint();
                return Ok(true);
            }
            self.save_due = true;
            if id == "view.screen_dpi" {
                self.view_zoom_command("view.print");
            }
            if self.work.view.trim && matches!(id, "view.trim" | "view.trim_settings") {
                self.status = format!(
                    "{} {:.2} mm",
                    self.work.lang().text("出血", "裁ち落とし", "Bleed"),
                    self.delivery_bleed_mm()
                );
            }
            if (id == "view.rulers" && self.work.prefs.view.rulers)
                || matches!(id, "view.guide_x" | "view.guide_y")
            {
                self.guide_hint()
            }
        }
        Ok(ok)
    }
    pub(super) fn delivery_bleed_mm(&self) -> f64 {
        if self.work.view.trim {
            self.work.margins_mm()[0] as f64
        } else {
            0.
        }
    }
    pub(super) fn delivery_webtoon_size(&self) -> (usize, usize) {
        if self.work.view.webtoon {
            let [width, height] = self.work.view.webtoon_size;
            (width, height)
        } else {
            (800, 1280)
        }
    }
    /// Keep the webtoon frame centred in the visible part of a long document.
    pub(super) fn webtoon_bounds(&self, proj: &Projection) -> [f32; 2] {
        let (w, h) = self.delivery_webtoon_size();
        let height = (proj.size[0] * h as f32 / w as f32).min(proj.size[1]);
        let y = (self.center_point()[1] - 0.5 * height).clamp(0., proj.size[1] - height);
        [y, y + height]
    }
    pub(super) fn scrollbar(&self, proj: &Projection, axis: usize) -> Scrollbar {
        let area = proj.area;
        let len = [area.right - area.left, area.bottom - area.top][axis];
        let limit = (proj.extent[axis] * 0.5 + len as f32 * 0.25).ceil() as i32;
        let thumb = ((len as f32).powi(2) / (2 * limit + len) as f32).round() as i32;
        let thumb = thumb.max(24).min(len);
        let travel = len - thumb;
        let pos = [self.pan.0, self.pan.1][axis].clamp(-limit, limit);
        let offset = ((limit - pos) as f32 * travel as f32 / (2 * limit) as f32).round() as i32;
        let track = if axis == 0 {
            rect(area.left, area.bottom, len, SCROLL)
        } else {
            rect(area.right, area.top, SCROLL, len)
        };
        let thumb = if axis == 0 {
            rect(area.left + offset, area.bottom + 2, thumb, SCROLL - 4)
        } else {
            rect(area.right + 2, area.top + offset, SCROLL - 4, thumb)
        };
        Scrollbar {
            track,
            thumb,
            limit,
            travel,
        }
    }
    pub(super) fn set_axis_pan(&mut self, axis: usize, v: i32) {
        if axis == 0 {
            self.pan.0 = v
        } else {
            self.pan.1 = v
        }
    }
    pub(super) fn scroll_drag(&mut self, axis: usize, anchor: i32, before: i32, to: i32) {
        let b = self.scrollbar(&self.projection(), axis);
        let pos = before.clamp(-b.limit, b.limit) - b.pan(to - anchor);
        self.set_axis_pan(axis, pos.clamp(-b.limit, b.limit));
    }
    pub(super) fn snap_position(&self, p: [f32; 2]) -> [f32; 2] {
        if !self.work.view.snaps() {
            return p;
        }
        self.work.snap_position(p, self.scale())
    }
    pub(super) fn snap_sample(&self, mut s: Sample, starting: bool) -> Sample {
        if !self.work.view.snaps()
            || matches!(self.work.tool, Tool::Pick | Tool::Wand | Tool::Bucket)
        {
            return s;
        }
        [s.x, s.y] = self.snap_position([s.x, s.y]);
        if starting {
            // begin() requires a point strictly inside the canvas.
            s.x = s.x.min((self.work.doc().width() as f32).next_down());
            s.y = s.y.min((self.work.doc().height() as f32).next_down());
        }
        s
    }
    fn guide_hint(&mut self) {
        self.status = self.work.lang().text(
            "從尺標拉出輔助線，Ctrl 拖曳可移動，拖出畫布可移除",
            "ルーラーからドラッグでガイドを追加。Ctrl＋ドラッグで移動、外へドラッグで削除",
            "Drag from a ruler to add a guide. Ctrl-drag to move it or drag it off the page to remove it."
        ).into();
    }
    fn guide_hit(&self, x: i32, y: i32) -> Option<usize> {
        let v = &self.work.view;
        if !v.show_guides || v.lock_guides || v.guides.is_empty() {
            return None;
        }
        let proj = self.projection();
        let p = proj.unproject(x as f32, y as f32);
        if p[0] < 0. || p[0] > proj.size[0] || p[1] < 0. || p[1] > proj.size[1] {
            return None;
        }
        let dist = |g: &Guide| (p[g.axis] - g.at).abs() * proj.scale;
        v.guides
            .iter()
            .enumerate()
            .filter(|(_, g)| dist(g) <= 5.)
            .min_by(|(_, a), (_, b)| dist(a).total_cmp(&dist(b)))
            .map(|(i, _)| i)
    }
    pub(super) fn drag_guide(&self) -> Option<Guide> {
        let Drag::Guide(axis, _) = self.drag else {
            return None;
        };
        let (x, y) = self.hover?;
        let proj = self.projection();
        if !hit(proj.area, x, y) {
            return None;
        }
        let point = proj.unproject(x as f32, y as f32);
        if (0..2).any(|i| !(0.0..=proj.size[i]).contains(&point[i])) {
            return None;
        }
        Some(Guide {
            axis,
            at: point[axis].round(),
        })
    }
    pub(super) fn finish_guide(&mut self, index: Option<usize>) {
        let current = self.drag_guide();
        let a = &mut self.work.view;
        if let Some(i) = index {
            a.guides.remove(i);
        }
        if let Some(g) = current
            && !a.guides.contains(&g)
        {
            a.guides.push(g);
            a.show_guides = true;
        }
        self.guide_hint();
    }
    pub(super) fn selection_border(&self) -> bool {
        self.work.prefs.view.border && self.transform_ui.is_none()
    }
    /// Both painting and hit testing consume this one list, including the
    /// above-selection fallback when the selection is at the bottom.
    pub(super) fn selection_launcher(&self) -> Vec<(RECT, &'static str)> {
        let prefs = &self.work.prefs.view;
        if !prefs.launcher || self.focus || self.transform_ui.is_some() || self.polygon_active()
            || self.work.gesture().is_some_and(|(tool, ..)| tool.selection()) {
            return Vec::new();
        }
        let Some(s) = self.work.e.selection() else {
            return Vec::new();
        };
        let [l, t, r, b] = s.bounds().map(|v| v as f32);
        let proj = self.projection();
        let a = proj.area;
        let pts = [[l, t], [r, t], [l, b], [r, b]].map(|p| proj.project(p));
        let left = pts.iter().map(|p| p.0).min().unwrap();
        let right = pts.iter().map(|p| p.0).max().unwrap();
        let top = pts.iter().map(|p| p.1).min().unwrap();
        let bottom = pts.iter().map(|p| p.1).max().unwrap();
        if right < a.left || left > a.right || top > a.bottom || bottom < a.top {
            return Vec::new();
        }
        let count = prefs.launcher_buttons().filter(|&b| b).count().max(1) as i32;
        // Preserve pen-sized targets when all optional commands are enabled
        // on a narrow canvas. Painting and hit testing use the same grid.
        let capacity = ((a.right - a.left - 8) / 25).max(1);
        let rows = (count + capacity - 1) / capacity;
        let columns = (count + rows - 1) / rows;
        let size = ((a.right - a.left - 8) / columns).min((a.bottom - a.top - 8) / rows).clamp(1, 28);
        let width = size * columns;
        let height = rows * size;
        let x =
            ((left + right - width) / 2).clamp(a.left + 4, (a.right - width - 4).max(a.left + 4));
        let y = if bottom + height + 10 <= a.bottom {
            bottom + 6
        } else if top - height - 10 >= a.top {
            top - 6 - height
        } else {
            a.bottom - 4 - height
        };
        QUICK_COMMANDS
            .into_iter()
            .zip(prefs.launcher_buttons())
            .filter(|(_, enabled)| *enabled)
            .enumerate()
            .map(|(i, (key, _))| (rect(x + i as i32 % columns * size, y + i as i32 / columns * size, size, size), key))
            .collect()
    }
    pub(super) fn launcher_hit(&self, x: i32, y: i32) -> Option<&'static str> {
        self.selection_launcher()
            .into_iter()
            .find(|(r, _)| hit(*r, x, y))
            .map(|(_, key)| key)
    }
    pub(super) fn view_cursor(&self, x: i32, y: i32) -> Option<*const u16> {
        if pressed(VK_CONTROL) && self.perspective_hit(x, y).is_some() {
            return Some(IDC_SIZEALL);
        }
        if self.work.view.symmetry.enabled
            && pressed(VK_CONTROL)
            && self.symmetry_hit(x, y).is_some()
        {
            return Some(IDC_SIZEALL);
        }
        if self.focus || !self.in_view(x, y) {
            return None;
        }
        if self.launcher_hit(x, y).is_some() {
            return Some(IDC_HAND);
        }
        if pressed(VK_CONTROL) && self.guide_hit(x, y).is_some() {
            return Some(IDC_SIZEALL);
        }
        let a = self.view_area();
        if x < a.left || y < a.top {
            return Some(if self.work.view.lock_guides {
                IDC_ARROW
            } else {
                IDC_HAND
            });
        }
        if x >= a.right || y >= a.bottom {
            return Some(IDC_ARROW);
        }
        None
    }
    pub(super) unsafe fn view_down(&mut self, h: HWND, x: i32, y: i32) -> bool {
        if !pressed(VK_SPACE) && pressed(VK_CONTROL)
            && let Some(second) = self.perspective_hit(x, y)
        {
            self.start_point_drag(second, x, y);
            return true;
        }
        if self.work.view.symmetry.enabled
            && !pressed(VK_SPACE)
            && pressed(VK_CONTROL)
            && let Some(grip) = self.symmetry_hit(x, y)
        {
            self.start_axis_drag(grip, x, y);
            return true;
        }
        if self.focus {
            return false;
        }
        let proj = self.projection();
        let a = proj.area;
        if !hit(a, x, y) {
            if x >= a.right || y >= a.bottom {
                if self.custom_canvas_bars() {
                    for axis in 0..2 {
                        let bar = self.scrollbar(&proj, axis);
                        if hit(bar.track, x, y) {
                            let pos = [x, y][axis];
                            let before = [self.pan.0, self.pan.1][axis];
                            let t = bar.thumb;
                            let anchor = if hit(t, x, y) {
                                pos
                            } else {
                                [(t.left + t.right) / 2, (t.top + t.bottom) / 2][axis]
                            };
                            self.drag = Drag::Scrollbar(axis, anchor, before);
                            self.scroll_drag(axis, anchor, before, pos);
                            break;
                        }
                    }
                }
            } else if x < a.left && y < a.top {
                self.show_menu(h, "view.grid_settings", Some((a.left, a.top)));
            } else if !self.work.view.lock_guides && self.work.view.guides.len() < GUIDE_LIMIT {
                self.drag = Drag::Guide(proj.ruler_axis(usize::from(y < a.top)), None);
                self.guide_hint();
            }
            return true;
        }
        if pressed(VK_SPACE) {
            return false;
        }
        if let Some(id) = self.launcher_hit(x, y) {
            self.invoke(h, id);
            return true;
        }
        if pressed(VK_CONTROL)
            && let Some(index) = self.guide_hit(x, y)
        {
            self.drag = Drag::Guide(self.work.view.guides[index].axis, Some(index));
            return true;
        }
        false
    }
}
