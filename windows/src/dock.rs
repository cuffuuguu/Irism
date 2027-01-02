//! Desktop painter layout. Side docks are independent and can collapse without
//! changing the artist's file. Shared rectangles drive hit tests and painting.
use super::*;
use selection_tools::controls as selection_bar;

impl App {
    pub(crate) fn subtool_top(&self) -> i32 {
        if self.work.tool.selection() { 49 } else { 75 }
    }
}
pub const DARK_HEADER: i32 = 72;
pub const DK_RAIL: i32 = 40;
pub const PROP: [Slider; 7] = [
    Slider::Diameter,
    Slider::Opacity,
    Slider::Flow,
    Slider::Pressure,
    Slider::Spacing,
    Slider::Hard,
    Slider::Steady,
];
pub const SIZES: [f32; 35] = [
    0.7, 1., 1.5, 2., 2.5, 3., 4., 5., 6., 7., 8., 10., 12., 15., 17., 20., 25., 30., 40., 50.,
    60., 70., 80., 100., 120., 150., 170., 200., 250., 300., 350., 400., 500., 600., 800.,
];
pub const RAIL_TOOLS: [Tool; 23] = [
    Tool::Pan,
    Tool::Rotate,
    Tool::Move,
    Tool::Lasso,
    Tool::Wand,
    Tool::Pick,
    Tool::Ink,
    Tool::Pencil,
    Tool::Water,
    Tool::Glaze,
    Tool::Flat,
    Tool::Airbrush,
    Tool::Spray,
    Tool::Erase,
    Tool::Smudge,
    Tool::Bucket,
    Tool::Gradient,
    Tool::Line,
    Tool::Rect,
    Tool::Oval,
    Tool::Text,
    Tool::Balloon,
    Tool::Frame,
];
pub const CMD_ROW: [&str; 18] = [
    "file.new",
    "file.open",
    "file.save",
    "file.export",
    "undo",
    "redo",
    "cut",
    "copy",
    "paste",
    "clear",
    "fill",
    "sel.none",
    "sel.invert",
    "transform",
    "view.fit",
    "view.flip",
    "view.reset",
    "help",
];
pub const DK_TOP: [&str; 11] = [
    "file", "edit", "canvas", "layer", "select", "view", "filter", "pages", "aids", "settings",
    "help",
];
// Natural label widths in menu order. Contract the gaps on smaller tablets
// before shortening the longer captions, especially in Japanese.
fn menu_widths(lang: Lang, w: i32) -> [i32; DK_TOP.len()] {
    let mut widths = match lang {
        Lang::Zh | Lang::ZhHans => [28, 28, 28, 28, 54, 28, 28, 28, 28, 28, 28],
        Lang::Ko => [28, 28, 41, 41, 57, 28, 28, 41, 28, 16, 41],
        Lang::Ja => [54, 28, 67, 54, 54, 28, 67, 41, 54, 67, 41],
        Lang::En => [21, 24, 42, 31, 34, 29, 30, 34, 35, 50, 29],
    };
    let padding = ((w - 140 - widths.iter().sum::<i32>()) / DK_TOP.len() as i32).clamp(0, 26);
    for width in &mut widths {
        *width += padding;
    }
    widths
}
const RAIL_BREAKS: [Tool; 4] = [Tool::Move, Tool::Pick, Tool::Smudge, Tool::Oval];
const COMMAND_BREAKS: [usize; 4] = [3, 5, 8, 13];
pub struct Dock {
    lighting:bool,
    pub w: i32,
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
    pub regions: Regions,
    pub sub_row: i32,
    pub brush_rows: usize,
    pub size_row: i32,
    pub size_rows: usize,
    pub prop_row: i32,
    pub history_rows: usize,
}
impl App {
    pub fn painter(&self) -> bool {
        self.work.prefs.painter
    }
    pub fn dock(&self) -> Dock {
        Dock::new(self)
    }
    pub fn layer_top(&self) -> i32 {
        if self.painter() {
            self.dock().area(Pane::Layers).top + 118
        } else {
            LAYER_TOP
        }
    }
    pub fn layer_left(&self) -> i32 {
        if self.painter() {
            self.dock().area(Pane::Layers).left
        } else {
            self.right()
        }
    }
    pub fn dock_scroll(&mut self, x: i32, y: i32, delta: i32) {
        let d = self.dock();
        let up = delta.signum();
        match d.regions.zone(x, y).map(|z| z.pane) {
            Some(Pane::Swatches) if self.own_palette => {
                let limit = self.swatch_rows().saturating_sub(8);
                let row = self.colors.swatch_row.min(limit);
                self.colors.swatch_row = (row as i32 - 3 * up).clamp(0, limit as i32) as usize;
            }
            Some(p @ (Pane::ColorHistory | Pane::SubView)) => {
                self.scroll_colors(p, d.area(p), x, y, delta)
            }
            Some(Pane::Layers) if self.history => {
                let (_, n) = self.work.e.history_position();
                self.history_scroll = (self.history_scroll as i32 + 2 * up)
                    .clamp(0, (n + 1).saturating_sub(d.history_rows) as i32)
                    as usize;
            }
            Some(Pane::Layers) => {
                self.scroll = (self.scroll as i32 + 2 * up).clamp(
                    0,
                    self.work.doc().layer_count().saturating_sub(self.slots()) as i32,
                ) as usize
            }
            Some(Pane::Navigator) => {
                let (cx, cy) = self.center();
                self.zoom_to(cx, cy, self.spaces.pen.wheel_zoom(delta))
            }
            Some(Pane::Sizes) => {
                self.size_scroll = (self.size_scroll as i32 - up)
                    .clamp(0, 7usize.saturating_sub(d.size_rows) as i32)
                    as usize
            }
            Some(Pane::Brush) if self.work.tool == Tool::Bucket => {}
            Some(Pane::Brush) => {
                self.sub_scroll = (self.sub_scroll as i32 - 2 * up)
                    .clamp(0, self.subtool_count().saturating_sub(d.brush_rows) as i32)
                    as usize
            }
            Some(Pane::Properties) if sampling::active(self) => {
                let r = d.area(Pane::Properties);
                sampling::scroll(self, if self.work.tool == Tool::Wand { selection_bar::sampler(r) } else { r }, x, y, up);
            }
            Some(Pane::Properties) if !self.work.tool.comic() && !self.work.tool.selection() => {
                self.work.brush.diameter = (self.work.brush.diameter * 1.15f32.powf(up as f32))
                    .round()
                    .clamp(1., 2048.)
            }
            _ => (),
        }
    }
    pub fn move_nav(&mut self, x: f32, y: f32) {
        let r = self.dock().nav_paper(self);
        let nx = ((x - r.left as f32) / (r.right - r.left).max(1) as f32).clamp(0., 1.);
        let ny = ((y - r.top as f32) / (r.bottom - r.top).max(1) as f32).clamp(0., 1.);
        let d = self.work.doc();
        let p = self.project([nx * d.width() as f32, ny * d.height() as f32]);
        let c = self.center();
        self.pan.0 += c.0 - p.0;
        self.pan.1 += c.1 - p.1
    }
}
impl Dock {
    fn new(a: &App) -> Self {
        let regions = a.regions();
        let h = (a.h - STATUS).max(350);
        let height = |p| regions.area(p).map_or(0, |r| r.bottom - r.top);
        let sub_row = if a.work.tool.paints() {
            (h / 24).clamp(31, 42)
        } else {
            (h / 36).clamp(22, 33)
        };
        // A minimum-height dock still has room for a single compact brush.
        let space = height(Pane::Brush) - a.subtool_top() - if a.work.tool.selection() { 31 } else { 24 };
        let space = if a.work.tool.paints() && space>=46 {space-26} else {space};
        let sub_row = sub_row.min(space.max(20));
        let brush_rows = if a.work.tool == Tool::Bucket {
            BucketMode::ALL.len()
        } else {
            (space / sub_row).max(0) as usize
        };
        let size_rows = ((height(Pane::Sizes) - 26) / 31).clamp(1, 7) as usize;
        let size_row = ((height(Pane::Sizes) - 26) / size_rows as i32).clamp(18, 57);
        let prop_row = ((height(Pane::Properties) - 65) / PROP.len() as i32).clamp(16, 44);
        let history_rows = ((height(Pane::Layers) - 28) / 25).max(1) as usize;
        Self {
            w: a.w,
            lighting:a.spaces.colors.lighting.show,
            bottom: h,
            left: regions.left,
            right: regions.right,
            regions,
            sub_row,
            brush_rows,
            size_row,
            size_rows,
            prop_row,
            history_rows,
        }
    }
    pub fn area(&self, p: Pane) -> RECT {
        self.regions.area(p).unwrap_or_default()
    }
    pub fn brush_preview(&self) -> RECT {
        let r = self.area(Pane::Properties);
        rect(r.left + 8, r.top + 26, r.right - r.left - 16, 30)
    }
    pub fn brush_strip(&self, l: Lang) -> [RECT; 2] {
        let r = self.brush_preview();
        let w = r.right - r.left;
        let label = match l {
            Lang::Zh | Lang::ZhHans => 70,
            Lang::En => 120,
            Lang::Ja | Lang::Ko => 105,
        };
        let split = r.right - if w >= label + 52 { label } else { 30 };
        [RECT { right: split - 5, ..r }, RECT { left: split, ..r }]
    }
    pub fn rail_colors(&self) -> [RECT; 2] {
        [rect(3, self.bottom - 60, 24, 25), rect(15, self.bottom - 47, 22, 24)]
    }
    pub fn wheel(&self) -> RECT {
        let r = self.area(Pane::Wheel);
        spectrum_ui::geometry(r,self.lighting).0
    }
    pub fn sv(&self) -> RECT {
        let w = self.wheel();
        let n = ((w.right - w.left) as f32 * 0.55).round() as i32;
        rect((w.left + w.right - n) / 2, (w.top + w.bottom - n) / 2, n, n)
    }
    pub fn nav_paper(&self, a: &App) -> RECT {
        let d = a.work.doc();
        let r = self.area(Pane::Navigator);
        let w = (r.right - r.left - 16).max(1);
        let h = (r.bottom - r.top - 72).max(1);
        let sc = (w as f32 / d.width() as f32).min(h as f32 / d.height() as f32);
        let x = (d.width() as f32 * sc).round().max(1.) as i32;
        let y = (d.height() as f32 * sc).round().max(1.) as i32;
        rect(r.left + 8 + (w - x) / 2, r.top + 25 + (h - y) / 2, x, y)
    }
    pub fn slider(&self, s: Slider) -> RECT {
        if s == Slider::Layer {
            let r = self.area(Pane::Layers);
            return rect(
                (r.left + r.right) / 2,
                r.top + 25,
                (r.right - r.left) / 2 - 7,
                23,
            );
        }
        let r = self.area(Pane::Properties);
        let i = PROP.iter().position(|&k| k == s).unwrap_or(0);
        rect(
            r.left + 11,
            r.top + 60 + i as i32 * self.prop_row,
            r.right - r.left - 23,
            self.prop_row - 1,
        )
    }
    pub fn palette_cell(&self, index: usize) -> RECT {
        let r = self.area(Pane::Swatches);
        let size = ((r.right - r.left - 26) / 16)
            .min((r.bottom - r.top - 71) / 8)
            .max(1);
        rect(
            (r.left + r.right - 16 * size) / 2 + index as i32 % 16 * size,
            r.top + 47 + index as i32 / 16 * size,
            size,
            size,
        )
    }
    pub fn palette_color(index: usize) -> Rgb {
        let row = index / 16;
        let col = index % 16;
        if row == 0 {
            return [(col * 17) as u8; 3];
        }
        if col >= 14 {
            let warm = if col == 14 { 24. } else { 340. };
            return hsv_rgb(warm, 0.12 + 0.062 * row as f32, 1.03 - 0.082 * row as f32);
        }
        let (s, v) = [
            (0., 0.),
            (0.98, 1.),
            (0.26, 1.),
            (0.49, 0.99),
            (0.7, 0.91),
            (0.85, 0.74),
            (0.87, 0.51),
            (0.83, 0.31),
        ][row.min(7)];
        hsv_rgb(
            [
                0., 19., 37., 51., 71., 112., 150., 174., 197., 213., 232., 256., 284., 319.,
            ][col],
            s,
            v,
        )
    }
    pub fn subtools(a: &App) -> Vec<Tool> {
        use Tool::*;
        match a.work.tool {
            Lasso | Rect | Ellipse | Wand => vec![Rect, Ellipse, Lasso, Wand],
            Pan | Rotate | Move => vec![Pan, Rotate, Move],
            Line | Box | Oval => vec![Line, Box, Oval],
            Gradient | Radial | Bucket => vec![Bucket, Gradient, Radial],
            tool if tool.comic() => Tool::COMICS.to_vec(),
            t if t.paints() => vec![a.brush_group()],
            t => vec![t],
        }
    }

    pub fn elements(&self, a: &App) -> Vec<Element> {
        let mut v = Vec::with_capacity(260);
        let w = self.w;
        let h = self.bottom;
        let mut x = 5;
        for (id, width) in DK_TOP.into_iter().zip(menu_widths(a.work.lang(), w)) {
            v.push((rect(x, 0, width, 26), Click::Menu(id)));
            x += width;
        }
        // Preserve space for localized menus. Keep both actions reachable on
        // compact screens, substituting the workspace icon for its full name.
        let free = w - x - 14;
        let workspace = if free >= 225 {118} else {32};
        let figures = (free - workspace - 3).min(149);
        if figures >= 28 {
            v.push((rect(w - workspace - figures - 11, 1, figures, 24), Click::Cmd("desk.guide.toggle")));
        }
        v.push((rect(w - workspace - 8, 1, workspace, 24), Click::Menu("flow")));
        v.push((rect(0, 27, DK_RAIL, 15), Click::Cmd("view.focus")));
        for (i, column) in self.regions.columns.iter().enumerate() {
            let Some(r) = column else { continue };
            let width = r.right - r.left;
            v.push((rect(r.left, 27, width, 15), Click::Collapse(i)));
            if width > 20 {
                v.push((
                    rect(
                        if i < 2 { r.right - 3 } else { r.left },
                        42,
                        3,
                        r.bottom - 42,
                    ),
                    Click::Width(i),
                ))
            }
        }
        let mut x = self.left + 5;
        let gaps = a.flow.bar.iter().filter(|i| COMMAND_BREAKS.contains(i)).count() as i32;
        let available = self.right - x - 33 - gaps * 7;
        let step = (available / a.flow.bar.len().max(1) as i32).clamp(25, 31);
        for &i in a.flow.bar.iter().filter(|_| a.flow.commands) {
            let key = CMD_ROW[i];
            if x + step > self.right - 33 {
                break;
            }
            v.push((rect(x, 27, step - 1, 25), Click::Cmd(key)));
            x += step;
            if COMMAND_BREAKS.contains(&i) {
                x += 7
            }
        }
        v.push((rect(self.right - 31, 27, 28, 25), Click::Menu("quick")));
        let room = h - 131;
        let count = RAIL_TOOLS.len() as i32;
        let baseline = (room / count).min(21);
        let gap = ((room - count * baseline) / RAIL_BREAKS.len() as i32).clamp(0, 6);
        let tool_h = ((room - gap * RAIL_BREAKS.len() as i32) / count).clamp(16, 34);
        v.push((rect(3, 43, 34, 24), Click::Menu("tools")));
        let mut y = 69;
        for t in RAIL_TOOLS.into_iter().filter(|_| a.flow.tools) {
            // Keep the full click target in short windows. Only taller cells
            // spend a pixel on spacing.
            let target = if tool_h > 18 { tool_h - 1 } else { tool_h };
            v.push((rect(3, y, 34, target), Click::Tool(t)));
            y += tool_h;
            if RAIL_BREAKS.contains(&t) {
                y += gap;
            }
        }
        let [fg, bg] = self.rail_colors();
        v.push((fg, Click::Cmd("rail.foreground")));
        v.push((bg, Click::Cmd("rail.background")));
        v.push((rect(3, h - 18, 34, 14), Click::Cmd("transparent")));

        for &zone in &self.regions.panels {
            self.panel(a, zone, &mut v)
        }
        v.push((rect(0, h, 145, STATUS), Click::Cmd("device")));
        v.push((rect(w - 140, h, 140, STATUS), Click::Menu("pages")));
        v
    }

    pub fn panel(&self, a: &App, zone: Zone, v: &mut Vec<Element>) {
        let r = zone.rect;
        let p = zone.pane;
        let x = r.left;
        let y = r.top;
        let w = r.right - x;
        let h = r.bottom - y;
        if w < 54 || h < 20 {
            return;
        }
        let start = v.len();
        v.push((rect(x + 3, y + 1, w - 28, 21), Click::Panel(p)));
        v.push((rect(r.right - 25, y + 1, 22, 21), Click::PaneMenu(p)));
        if let Some(c) = zone.col
            && r.bottom < self.bottom
        {
            v.push((rect(x + 3, r.bottom - 4, w - 6, 4), Click::Height(c, p)))
        }
        if let Some(bar) = a.panel_track(p, self) {
            v.push((bar.rail, Click::PanelScroll(p)))
        }
        match p {
            Pane::Brush if a.work.tool == Tool::Bucket => {
                // Fixed modes replace the scrollable brush catalogue. Short
                // floating palettes use the same strip as the compact layout.
                let body = rect(x + 4, y + 25, w - 8, h - 30);
                subtools::bucket::buttons(body, v);
            }
            Pane::Brush => {
                let category = a.brush_group();
                let grouped = category.paints();
                if grouped {
                    v.push((rect(x + 3, y + 23, w - 32, 24), Click::Menu("brush.groups")));
                    v.push((rect(r.right - 28, y + 23, 25, 24), Click::Menu("brush")));
                } else {
                    v.push((
                        rect(x + 3, y + 23, w - 6, 24),
                        Click::Menu(if a.work.tool.comic() {
                            "comic"
                        } else if a.work.tool.selection() {
                            "select"
                        } else {
                            "brush"
                        }),
                    ));
                }
                if h >= 99 && !a.work.tool.selection() {
                    v.push((rect(x + 3, y + 49, w - 6, 24), Click::Cmd("brush.library")));
                }
                let ts = if grouped {
                    Vec::new()
                } else {
                    Self::subtools(a)
                };
                let count = if grouped {
                    a.shelf.count(category)
                } else {
                    ts.len()
                };
                let offset = a.sub_scroll.min(count.saturating_sub(self.brush_rows));
                let order=a.row_order();
                for i in 0..self.brush_rows.min(count.saturating_sub(offset)) {
                    let item = if let Some(id)=order.as_ref().and_then(|v|v.get(offset+i)).copied(){
                        if id>0{ Click::LibraryBrush(id) }else if id==0{Click::SubTool(category)}
                        else{Click::SubTool(ts[(-id-1)as usize])}
                    }else if grouped {
                        a.shelf.row(category, offset + i).unwrap()
                    } else {
                        Click::SubTool(ts[offset + i])
                    };
                    v.push((
                        rect(
                            x + 3,
                            y + a.subtool_top() + i as i32 * self.sub_row,
                            w - 16,
                            self.sub_row - 1,
                        ),
                        item,
                    ))
                }
                if a.work.tool == Tool::Lasso && h >= 78 {
                    let after = y + a.subtool_top() + self.brush_rows.min(count) as i32 * self.sub_row;
                    selection_tools::buttons(rect(x + 4, after + 2, w - 8, 24), v);
                }
                if a.work.tool.paints() && h>=a.subtool_top()+70 {
                    for (n,command) in brush_palette::ACTIONS.into_iter().enumerate(){
                        let left=|i:i32|x+3+(w-6)*i/6;
                        let i=n as i32;
                        v.push((rect(left(i),r.bottom-50,left(i+1)-left(i)-1,23),Click::Cmd(command)));
                    }
                }
                if h > 75 && !a.work.tool.selection() {
                    v.push((
                        rect(x + 4, r.bottom - 24, w - 32, 20),
                        Click::Menu("favorites"),
                    ));
                    v.push((
                        rect(r.right - 28, r.bottom - 24, 24, 20),
                        Click::Cmd("favorite.add"),
                    ));
                }
            }
            Pane::Properties if a.inline_active() => {},
            Pane::Properties if a.work.tool.comic() => {
                let controls = a.comic_controls();
                let row = ((h - 30) / controls.len() as i32).clamp(17, 32);
                for (i, id) in controls.iter().enumerate() {
                    v.push((
                        rect(x + 6, y + 25 + i as i32 * row, w - 12, row - 2),
                        Click::Cmd(id),
                    ));
                }
            }
            Pane::Properties if a.work.tool.selection() => {
                selection_bar::buttons(a, selection_bar::strip(r), v);
                if a.work.tool == Tool::Wand {
                    sampling::source_buttons(a, selection_bar::sources(r), v);
                    sampling::details(a, selection_bar::sampler(r), v);
                }
            }
            Pane::Properties if a.work.cleanup_brush_strength().is_some() => {
                for s in [Slider::Diameter, Slider::Opacity] {
                    v.push((self.slider(s), Click::Slider(s)));
                }
            }
            Pane::Properties if sampling::active(a) => {
                sampling::source_buttons(a, self.brush_preview(), v);
                sampling::details(a, r, v);
            }
            Pane::Properties => {
                if a.work.tool.paints() {
                    v.push((self.brush_strip(a.work.lang())[1], Click::Cmd("brush.overflow")));
                }
                for s in PROP {
                    v.push((self.slider(s), Click::Slider(s)))
                }
            }
            Pane::Sizes => {
                let sw = (w - 15) / 5;
                for i in 0..self.size_rows * 5 {
                    let pos = 5 * a.size_scroll.min(7 - self.size_rows) + i;
                    v.push((
                        rect(
                            x + 3 + i as i32 % 5 * sw,
                            y + 23 + i as i32 / 5 * self.size_row,
                            sw - 1,
                            self.size_row - 1,
                        ),
                        Click::Size(SIZES[pos]),
                    ))
                }
            }
            Pane::Navigator => {
                if h > 74 {
                    v.push((rect(x + 3, y + 23, w - 6, h - 68), Click::Navigator))
                }
                for (i, k) in [
                    "view.out",
                    "view.in",
                    "view.fit",
                    "view.actual",
                    "view.flip",
                    "view.reset",
                ]
                .into_iter()
                .enumerate()
                {
                    v.push((
                        rect(
                            x + 3 + i as i32 * ((w - 6) / 6),
                            r.bottom - 43,
                            (w - 6) / 6 - 1,
                            19,
                        ),
                        Click::Cmd(k),
                    ))
                }
                v.push((
                    rect(x + 3, r.bottom - 24, w - 6, 19),
                    Click::Cmd("view.angle"),
                ));
            }
            Pane::Swatches => {
                v.push((
                    rect(x + 5, y + 23, w - 10, 21),
                    Click::Cmd("palette.switch"),
                ));
                if h > 92 {
                    if a.own_palette {
                        for (slot, i) in a.visible_swatches().enumerate() {
                            v.push((self.palette_cell(slot), Click::Swatch(i)))
                        }
                    } else {
                        for i in 0..128 {
                            v.push((
                                self.palette_cell(i),
                                Click::SampleColor(Self::palette_color(i)),
                            ))
                        }
                    }
                    v.push((
                        rect(x + 5, r.bottom - 24, w - 10, 20),
                        Click::Cmd("color.save"),
                    ));
                }
            }
            Pane::Wheel => {
                let lab = a.spectrum_elements(r, v);
                if !lab && h > 76 {
                    v.push((self.sv(), Click::Sv));
                    v.push((self.wheel(), Click::Wheel))
                }
            }
            Pane::Layers => {
                // The history tab shares the layer pane, including after undocking.
                v[start].0.right = x + (w - 24) / 2;
                v.push((
                    rect(x + (w - 24) / 2, y + 1, (w - 24) / 2 - 2, 21),
                    Click::Cmd("dock.history"),
                ));
                if !a.history {
                    v.push((rect(x + 5, y + 25, w / 2 - 10, 23), Click::Menu("blend")));
                    v.push((self.slider(Slider::Layer), Click::Slider(Slider::Layer)));
                    for (idx, id) in [
                        "layer.clip",
                        "layer.alpha",
                        "layer.lock",
                        "mask.edit",
                        "layer.down",
                        "layer.up",
                        "layer.sampling",
                        "menu.vector",
                        "layer.add",
                        "vector.38140",
                        "layer.duplicate",
                        "layer.group",
                        "layer.merge",
                        "mask.add",
                        "layer.remove",
                        "menu.layer",
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let step = (w - 7) / 8;
                        v.push((
                            rect(
                                x + 4 + idx as i32 % 8 * step,
                                y + 52 + idx as i32 / 8 * 28,
                                step - 1,
                                26,
                            ),
                            Click::Cmd(id),
                        ))
                    }
                    let slots = ((h - 121) / ROW).max(1) as usize;
                    let first = a
                        .scroll
                        .min(a.work.doc().layer_count().saturating_sub(slots));
                    let end = (first + slots).min(a.work.doc().layer_count());
                    for (i, layer) in (first..end).rev().enumerate() {
                        v.push((
                            rect(x + 4, y + 118 + i as i32 * ROW, w - 16, ROW - 1),
                            Click::Layer(layer),
                        ))
                    }
                } else {
                    let (_, total) = a.work.e.history_position();
                    let n = total + 1;
                    let start = a.history_scroll.min(n.saturating_sub(self.history_rows));
                    let end = (start + self.history_rows).min(n);
                    for (row, i) in (start..end).rev().enumerate() {
                        v.push((
                            rect(x + 4, y + 25 + row as i32 * 25, w - 16, 24),
                            Click::History(i),
                        ))
                    }
                }
            }
            _ => a.color_elements(p, r, v),
        }
        let mut index = v.len();
        while index > start {
            index -= 1;
            let q = v[index].0;
            if q.top < y || q.bottom > r.bottom || q.right <= q.left || q.bottom <= q.top {
                v.remove(index);
            }
        }
    }
}
