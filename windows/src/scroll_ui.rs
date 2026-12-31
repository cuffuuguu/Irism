//! Single source of truth for visible scroll handles and hit targets.
use super::*;
#[derive(Clone, Copy)]
pub(super) struct Track {
    pub rail: RECT,
    pub thumb: RECT,
    limit: usize,
    reversed: bool,
    offset: usize,
}
impl Track {
    fn calculate(
        rail: RECT,
        count: usize,
        rows: usize,
        offset: usize,
        reversed: bool,
    ) -> Option<Self> {
        let h = rail.bottom - rail.top;
        if count <= rows || rows == 0 || h < 12 {
            return None;
        }
        let limit = count - rows;
        let offset = offset.min(limit);
        let length = (h as usize * rows / count).clamp(10, h as usize - 1) as i32;
        let cursor = if reversed { limit - offset } else { offset };
        let y = rail.top + (((h - length) as f64 * cursor as f64) / limit as f64).round() as i32;
        let thumb = rect(rail.left, y, rail.right - rail.left, length);
        Some(Self {
            rail,
            thumb,
            limit,
            reversed,
            offset,
        })
    }
    fn drag(&self, y: i32, grab: i32) -> usize {
        let space = self.rail.bottom - self.rail.top - (self.thumb.bottom - self.thumb.top);
        let dist = (y - self.rail.top - grab).clamp(0, space);
        let pos = (dist as f64 * self.limit as f64 / space as f64).round() as usize;
        if self.reversed { self.limit - pos } else { pos }
    }
}
impl App {
    pub(super) fn panel_track(&self, p: Pane, d: &Dock) -> Option<Track> {
        let r = d.area(p);
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        if self.focus {
            return None;
        }
        if !self.painter() {
            return if p == Pane::Layers {
                Track::calculate(
                    rect(self.w - 9, LAYER_TOP, 8, self.bottom() - LAYER_TOP),
                    self.work.doc().layer_count(),
                    self.slots(),
                    self.scroll,
                    true,
                )
            } else {
                None
            };
        }
        if w < 54 || h < 25 {
            return None;
        }
        let rail = |y: i32, bottom: i32| rect(r.right - 12, r.top + y, 10, h - y - bottom);
        match p {
            Pane::Swatches if self.own_palette && h > 92 => Track::calculate(
                rail(47, 24),
                self.swatch_rows(),
                8,
                self.colors.swatch_row,
                false,
            ),
            Pane::Sizes => Track::calculate(
                rail(23, 4),
                SIZES.len().div_ceil(5),
                d.size_rows,
                self.size_scroll,
                false,
            ),
            Pane::Brush => Track::calculate(
                rail(75, 24),
                self.subtool_count(),
                d.brush_rows,
                self.sub_scroll,
                false,
            ),
            Pane::Layers if self.history => Track::calculate(
                rail(25, 4),
                self.work.e.history_position().1 + 1,
                d.history_rows,
                self.history_scroll,
                true,
            ),
            Pane::Layers => Track::calculate(
                rail(118, 4),
                self.work.doc().layer_count(),
                self.slots(),
                self.scroll,
                true,
            ),
            Pane::ColorHistory => {
                let cells = colors_panel::history_area(r);
                let (_, rows, first, n) = self.history_layout(cells);
                Track::calculate(
                    rect(
                        cells.right,
                        cells.top,
                        (r.right - cells.right - 2).max(6),
                        cells.bottom - cells.top,
                    ),
                    n,
                    rows as usize,
                    first,
                    false,
                )
            }
            _ => None,
        }
    }
    pub(super) fn panel_start(&mut self, p: Pane, y: i32) {
        if let Some(bar) = self.panel_track(p, &self.dock()) {
            let grab = if y >= bar.thumb.top && y < bar.thumb.bottom {
                y - bar.thumb.top
            } else {
                (bar.thumb.bottom - bar.thumb.top) / 2
            };
            self.drag = Drag::PanelScroll(p, grab, bar.offset);
            if !(bar.thumb.top..bar.thumb.bottom).contains(&y) {
                self.panel_set(p, bar.drag(y, grab))
            }
        }
    }
    pub(super) fn panel_motion(&mut self, p: Pane, grab: i32, y: i32) {
        if let Some(bar) = self.panel_track(p, &self.dock()) {
            self.panel_set(p, bar.drag(y, grab))
        }
    }
    pub(super) fn panel_set(&mut self, p: Pane, offset: usize) {
        match p {
            Pane::Swatches => self.colors.swatch_row = offset,
            Pane::Brush => self.sub_scroll = offset,
            Pane::Sizes => self.size_scroll = offset,
            Pane::Layers if self.history => self.history_scroll = offset,
            Pane::Layers => self.scroll = offset,
            Pane::ColorHistory => self.colors.offset = offset,
            _ => (),
        }
    }
    pub(super) fn rail_hit(&self, point: Option<(i32, i32)>) -> Option<usize> {
        if !self.custom_canvas_bars() {
            return None;
        }
        let (x, y) = point?;
        if y < self.bottom() - view::SCROLL && x < self.right() - view::SCROLL {
            return None;
        }
        let proj = self.projection();
        (0..2).find(|&i| hit(self.scrollbar(&proj, i).track, x, y))
    }
    pub(super) fn rail_colors(&self, p: Pane, hot: bool) -> (u32, u32) {
        match (
            self.painter(),
            matches!(self.drag,Drag::PanelScroll(source,..) if source==p),
            hot,
        ) {
            (true, true, _) => (0x344d5b, 0x75d4e3),
            (true, false, true) => (0x454e5a, 0xacc8e8),
            (true, false, false) => (0x303135, 0x71757e),
            (false, true, _) => (0xdbe0ff, 0x544fc9),
            (false, false, true) => (0xe3e8f8, 0x7885ba),
            (false, false, false) => (0xf2f4fa, 0xbac1d0),
        }
    }
    pub(super) unsafe fn draw_panel_bar(&self, dc: HDC, p: Pane, d: &Dock) {
        let Some(bar) = self.panel_track(p, d) else {
            return;
        };
        let hot = self.hover.is_some_and(|(x, y)| hit(bar.rail, x, y));
        let (bg, fg) = self.rail_colors(p, hot);
        paint::fill(dc, bar.rail, bg);
        let t = bar.thumb;
        paint::boxy(
            dc,
            rect(
                t.left + 1,
                t.top + 1,
                t.right - t.left - 2,
                t.bottom - t.top - 2,
            ),
            fg,
            6,
        )
    }
}
