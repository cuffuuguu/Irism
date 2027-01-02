use super::*;
pub const PANEL: i32 = 282;
pub const RAIL: i32 = 52;
pub const HEADER: i32 = 88;
pub const STATUS: i32 = 30;
pub const LAYER_TOP: i32 = 414;
pub const ROW: i32 = 43;
pub const TOP: [&str; 10] = [
    "file", "edit", "canvas", "layer", "select", "filter", "view", "pages", "aids", "settings",
];
pub const TOOLS: [Tool; 18] = [
    Tool::Ink,
    Tool::Pencil,
    Tool::Erase,
    Tool::Airbrush,
    Tool::Water,
    Tool::Glaze,
    Tool::Smudge,
    Tool::Bucket,
    Tool::Gradient,
    Tool::Pick,
    Tool::Lasso,
    Tool::Rect,
    Tool::Wand,
    Tool::Move,
    Tool::Line,
    Tool::Text,
    Tool::Pan,
    Tool::Rotate,
];
#[derive(Clone, Copy, PartialEq)]
pub enum Slider {
    Diameter,
    Opacity,
    Steady,
    Layer,
    Flow,
    Hard,
    Pressure,
    Spacing,
}
pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
pub fn hit(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && y >= r.top && x < r.right && y < r.bottom
}
#[derive(Clone, Copy)]
pub enum Click {
    PanelScroll(Pane),
    Color(colors_panel::Control),
    Panel(Pane),
    PaneMenu(Pane),
    Width(usize),
    Height(usize, Pane),
    Collapse(usize),
    Cmd(&'static str),
    Menu(&'static str),
    Tool(Tool),
    Swatch(usize),
    Layer(usize),
    Slider(Slider),
    Hue,
    Sv,
    Wheel,
    Navigator,
    SampleColor(Rgb),
    Size(f32),
    SubTool(Tool),
    LibraryBrush(i64),
    History(usize),
}
pub type Element = (RECT, Click);
impl App {
    pub fn left(&self) -> i32 {
        if self.focus {
            0
        } else if self.painter() {
            self.dock().left
        } else {
            RAIL
        }
    }
    pub fn right(&self) -> i32 {
        if self.focus {
            self.w
        } else if self.painter() {
            self.dock().right
        } else {
            self.w - PANEL
        }
    }
    pub fn top(&self) -> i32 {
        if self.focus {
            0
        } else if self.painter() {
            DARK_HEADER + self.guide_height()
        } else {
            HEADER + 22 + self.guide_height()
        }
    }
    pub fn bottom(&self) -> i32 {
        if self.focus { self.h } else { self.h - STATUS }
    }
    pub fn center(&self) -> (i32, i32) {
        let area = self.view_area();
        ((area.left + area.right) / 2, (area.top + area.bottom) / 2)
    }
    pub fn in_view(&self, x: i32, y: i32) -> bool {
        x >= self.left() && x < self.right() && y >= self.top() && y < self.bottom()
    }
    pub fn slots(&self) -> usize {
        if self.painter() {
            let r = self.dock().area(Pane::Layers);
            ((r.bottom - r.top - 121) / ROW).max(1) as usize
        } else {
            ((self.h - STATUS - LAYER_TOP) / ROW).max(1) as usize
        }
    }
    pub fn show_active(&mut self) {
        let d = self.work.doc();
        let slots = self.slots();
        let active = d.active();
        self.scroll = self
            .scroll
            .min(active)
            .max((active + 1).saturating_sub(slots))
            .min(d.layer_count().saturating_sub(slots));
    }
    pub fn frame(&self) -> (i32, i32, i32, i32) {
        let r = self.projection().frame(1.);
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
    pub fn scale(&self) -> f32 {
        self.projection().scale
    }
    pub fn point(&self, x: f32, y: f32, p: f32) -> Sample {
        let [x, y] = self.projection().unproject(x, y);
        self.local_sample(x,y,p)
    }
    pub fn project(&self, p: [f32; 2]) -> (i32, i32) {
        self.projection().project(p)
    }
    pub fn zoom_to(&mut self, x: i32, y: i32, factor: f32) {
        self.stop_scroll();
        self.pen_keys.reset_pan();
        let proj = self.projection();
        let anchor = proj.unproject(x as f32, y as f32);
        let physical = self.dpi as f32 / 96.;
        let fit = proj.fit * physical;
        self.zoom = (proj.scale * physical * factor).clamp((fit * 0.06).min(0.001), fit.max(64.));
        self.place_at(anchor, (x, y));
    }
    pub fn sync_color(&mut self) {
        self.spectrum_ui.lit = None;
        self.colors.hsv = None;
        if self.drag == Drag::Idle {
            self.record_color();
        }
        let c = rgb_hsv(self.work.brush.rgb);
        if c[1] > 0. {
            self.hue = c[0]
        }
    }
    pub fn control_area(&self, kind: Slider) -> RECT {
        if self.painter() {
            return self.dock().slider(kind);
        }
        let size = ((self.w - 510) / 3).clamp(94, 169);
        match kind {
            Slider::Diameter => rect(176, 47, size, 35),
            Slider::Opacity => rect(190 + size, 47, size, 35),
            Slider::Steady => rect(204 + size * 2, 47, size, 35),
            Slider::Layer => rect(self.right() + 150, 323, 117, 31),
            _ => RECT::default(),
        }
    }
    pub fn gradient_area(&self) -> RECT {
        if self.painter() {
            return self.dock().sv();
        }
        rect(self.right() + 15, 132, 222, 126)
    }
    pub fn hue_area(&self) -> RECT {
        rect(self.right() + 246, 132, 21, 126)
    }
    pub fn layout(&self) -> Vec<Element> {
        let mut v = vec![];
        if self.focus {
            return v;
        }
        if self.painter() {
            let mut elements = self.dock().elements(self);
            elements.extend(self.guide_elements());
            return elements;
        }
        let panel = self.right();
        let start = if self.w >= 1060 {242} else {150};
        v.push((rect(100, 6, start - 105, 32), Click::Cmd("desk.guide.toggle")));
        let available = self.w - start - 193;
        for (i, id) in TOP.into_iter().enumerate() {
            let size = (available / TOP.len() as i32)
                .clamp(45, if self.work.lang() == Lang::Zh { 57 } else { 76 });
            v.push((
                rect(start + i as i32 * size, 5, size - 2, 34),
                Click::Menu(id),
            ));
        }
        for (r, key) in [
            (rect(self.w - 185, 6, 38, 32), "file.open"),
            (rect(self.w - 144, 6, 38, 32), "file.save"),
            (rect(self.w - 101, 6, 89, 32), "file.export"),
        ] {
            v.push((r, Click::Cmd(key)))
        }
        let tool_group = rect(12, 50, 144, 31);
        if self.work.tool == Tool::Bucket {
            subtools::bucket::buttons(tool_group, &mut v);
        } else if self.work.tool == Tool::Lasso {
            selection_tools::buttons(tool_group, &mut v);
        } else {
            v.push((
                tool_group,
                Click::Menu(if self.work.tool.comic() { "comic" } else if self.work.tool.selection() { "select" } else { "brush" }),
            ));
        }
        for s in [
            Slider::Diameter,
            Slider::Opacity,
            Slider::Steady,
            Slider::Layer,
        ] {
            if self.work.tool.selection() && s != Slider::Layer {
                if s == Slider::Diameter {
                    let (modes, sources) = selection_tools::controls::compact(self);
                    selection_tools::controls::buttons(self, modes, &mut v);
                    sampling::source_buttons(self, sources, &mut v);
                }
                continue;
            }
            if sampling::active(self) && s != Slider::Layer {
                if s == Slider::Diameter {
                    sampling::source_buttons(self, sampling::light_area(self), &mut v);
                }
                continue;
            }
            let click = if self.work.tool.comic() && s != Slider::Layer {
                let i = match s {
                    Slider::Diameter => 0,
                    Slider::Opacity => 1,
                    _ => 2,
                };
                Click::Cmd(self.comic_controls()[i])
            } else {
                Click::Slider(s)
            };
            v.push((self.control_area(s), click))
        }
        for (i, key) in [
            "undo",
            "redo",
            "view.fit",
            "view.actual",
            "view.flip",
            "view.reset",
        ]
        .into_iter()
        .enumerate()
        {
            let x = panel - 6 - (6 - i as i32) * 34;
            if x > self.control_area(Slider::Steady).right + 6 {
                v.push((rect(x, 49, 32, 32), Click::Cmd(key)))
            }
        }
        if !self.work.tool.selection() {
            v.push((rect(panel + 14, 50, 120, 30), Click::Menu("favorites")));
        }
        v.push((rect(panel + 143, 50, 124, 30), Click::Menu("tools")));
        let height = ((self.bottom() - HEADER - 12) / TOOLS.len() as i32).clamp(25, 43);
        for (i, tool) in TOOLS.into_iter().enumerate() {
            v.push((
                rect(6, HEADER + 7 + i as i32 * height, 39, height - 2),
                Click::Tool(tool),
            ))
        }
        v.push((rect(panel + 10, 95, 80, 30), Click::Menu("color")));
        v.push((rect(panel + 94, 95, 35, 30), Click::Cmd("color.swap")));
        v.push((rect(panel + 130, 95, 96, 30), Click::Cmd("color.fg")));
        v.push((rect(panel + 229, 95, 40, 30), Click::Cmd("color.bg")));
        v.push((self.gradient_area(), Click::Sv));
        v.push((self.hue_area(), Click::Hue));
        let offset = self.work.prefs.swatches.len().saturating_sub(12);
        for i in 0..self.work.prefs.swatches.len().min(12) {
            v.push((
                rect(panel + 15 + i as i32 * 21, 269, 21, 21),
                Click::Swatch(i + offset),
            ));
        }
        v.push((rect(panel + 9, 300, 82, 22), Click::Menu("layer")));
        v.push((rect(panel + 95, 297, 33, 27), Click::Cmd("layer.sampling")));
        for (i, cmd) in [
            "layer.add",
            "vector.38140",
            "layer.group",
            "layer.duplicate",
            "layer.remove",
        ]
        .into_iter()
        .enumerate()
        {
            v.push((
                rect(panel + 130 + i as i32 * 28, 297, 26, 27),
                Click::Cmd(cmd),
            ))
        }
        v.push((rect(panel + 14, 325, 125, 30), Click::Menu("blend")));
        for (i, cmd) in [
            "layer.lock",
            "layer.alpha",
            "layer.clip",
            "mask.edit",
            "layer.down",
            "layer.up",
        ]
        .into_iter()
        .enumerate()
        {
            v.push((
                rect(panel + 14 + i as i32 * 43, 365, 39, 33),
                Click::Cmd(cmd),
            ))
        }
        if let Some(bar) = self.panel_track(Pane::Layers, &self.dock()) {
            v.push((bar.rail, Click::PanelScroll(Pane::Layers)))
        }
        let end = (self.scroll + self.slots()).min(self.work.doc().layer_count());
        for (row, index) in (self.scroll..end).rev().enumerate() {
            v.push((
                rect(panel + 5, LAYER_TOP + row as i32 * ROW, PANEL - 13, ROW - 1),
                Click::Layer(index),
            ))
        }
        v.push((rect(0, self.h - STATUS, 142, STATUS), Click::Cmd("device")));
        v.push((
            rect(self.w - 140, self.h - STATUS, 140, STATUS),
            Click::Menu("pages"),
        ));
        v.extend(self.guide_elements());
        v
    }
}
