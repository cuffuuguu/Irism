use super::*;
mod straight;
mod layer_pick;
pub(super) use straight::StrokeChain;
impl App {
    fn mask_row_shortcut(&mut self, row: usize, shift: bool, alt: bool) -> bool {
        if shift == alt || !self.work.doc().info(row).is_some_and(|l| l.mask) {
            return false;
        }
        self.last_click = None;
        if self.work.busy() || self.work.e.quick_mask() {
            return true;
        }
        if shift {
            if self.work.e.toggle_mask_row(row) {
                self.modified();
            }
        } else if self.work.doc().active() == row || self.work.choose_layer(row) {
            if self.work.action("mask.overlay", "") == Ok(true) && self.work.mask_area_visible() {
                self.work.e.set_target(Target::Mask);
            }
        }
        true
    }
    pub(super) unsafe fn mouse_hover(&mut self, h: HWND, x: i32, y: i32) {
        if !h.is_null() {
            tooltips::hover(h, x, y)
        }
        if self.coach.is_some() {
            return;
        }
        let old = self.hover;
        self.hover = Some((x, y));
        if self.polygon_active() && old != self.hover && !h.is_null() {
            InvalidateRect(h, null_mut(), 0);
        }
        if self.painter() && !self.focus && !self.spaces.current.hidden.contains(&Pane::Info) {
            self.refresh_info();
        }
        if old.is_some_and(|(ox, oy)| self.in_view(ox, oy)) && self.in_view(x, y) {
            if self.rail_hit(old) != self.rail_hit(self.hover) {
                InvalidateRect(h, null_mut(), 0);
            }
            if self.work.e.selection().is_some()
                && old.and_then(|(ox, oy)| self.launcher_hit(ox, oy)) != self.launcher_hit(x, y)
            {
                InvalidateRect(h, null_mut(), 0);
            }
            return;
        }
        let locate = |p: Option<(i32, i32)>| {
            p.and_then(|(x, y)| {
                if let Some((r, _)) = self.document_hit(x, y) {
                    return Some((r.left, r.top));
                }
                self.layout()
                    .into_iter()
                    .find(|(r, _)| hit(*r, x, y))
                    .map(|(r, click)| match click {
                        Click::Color(
                            colors_panel::Control::Grid(_)
                            | colors_panel::Control::History
                            | colors_panel::Control::Pad,
                        ) => (x, y),
                        _ => (r.left, r.top),
                    })
            })
        };
        if locate(old) != locate(self.hover) {
            InvalidateRect(h, null_mut(), 0);
        }
    }
    pub(super) unsafe fn down(
        &mut self,
        h: HWND,
        x: f32,
        y: f32,
        p: f32,
        eraser: bool,
        source: Source,
    ) {
        self.stop_scroll();
        tooltips::dismiss_all();
        self.end_narrative(h,false);
        if self.drag != Drag::Idle {
            return;
        }
        let (u, v) = (x as i32, y as i32);
        self.hover = Some((u, v));
        if self.coach.is_some() {
            self.coach_down(x, y, p, eraser, source);
            return;
        }
        if self.liquify.is_some() {
            self.liquify_down(h, x, y, p, eraser, source);
            return;
        }
        if self.shapes.reviewing() {
            self.shape_click(u, v);
            return;
        }
        if self.transform_ui.is_some() {
            self.transform_down(h, x, y, source);
            return;
        }
        if !self.in_view(u, v) {
            if self.inline_properties_down(u,v){return;}
            if self.click_document(h, u, v) {
                return;
            }
            if let Some((r, action)) = self.layout().into_iter().find(|(r, _)| hit(*r, u, v)) {
                if self.inline_active() {
                    match action {
                        Click::Tool(_) | Click::LibraryBrush(_) | Click::SubTool(_) | Click::Size(_) => {
                            if !self.inline_before_brush(){return;}
                        }
                        Click::History(_) | Click::Slider(Slider::Layer) => {
                            if !self.inline_finish(true){return;}
                        }
                        _=>{}
                    }
                }
                match action {
                    Click::PanelScroll(p) => self.panel_start(p, v),
                    Click::Color(control) => self.color_down(h, control, r, u, v, p),
                    Click::Panel(p) => self.drag = Drag::Panel(p, u, v),
                    Click::PaneMenu(p) => self.pane_action(h, p),
                    Click::Collapse(i) => {
                        self.spaces.current.columns[i].collapsed =
                            !self.spaces.current.columns[i].collapsed;
                        self.workspace_changed()
                    }
                    Click::Width(i) => {
                        self.drag = Drag::Width(i, u, self.spaces.current.columns[i].width)
                    }
                    Click::Height(c, p) => {
                        let regions = self.regions();
                        let mut list = self.spaces.current.columns[c].stack.iter_mut();
                        let mut first = 0;
                        for item in list.by_ref() {
                            if let Some(r) = regions.area(item.pane) {
                                item.weight = (r.bottom - r.top).max(1) as u32;
                            }
                            if item.pane == p {
                                first = item.weight;
                                break;
                            }
                        }
                        let mut second = 0;
                        for item in list {
                            if let Some(r) = regions.area(item.pane) {
                                item.weight = (r.bottom - r.top).max(1) as u32;
                            }
                            if second == 0 {
                                second = item.weight
                            }
                        }
                        if second != 0 {
                            self.drag = Drag::Height(c, p, v, first as i32, second as i32)
                        }
                    }
                    Click::Menu(key) => self.show_menu(h, key, Some((r.left, r.bottom))),
                    Click::Cmd("mask.edit") if !self.work.doc().current().mask => {
                        self.invoke(h, "mask.add")
                    }
                    Click::Cmd("device") if pressed(VK_SHIFT) => self.invoke(h, "device.auto"),
                    Click::Cmd(id) => self.invoke(h, id),
                    Click::LibraryBrush(_) | Click::SubTool(_) => self.start_subtool(r,u,v,action),
                    Click::Tool(Tool::Glaze) => self.activate_glaze_pen(),
                    Click::Tool(tool) => {
                        self.choose_group(tool,matches!(action,Click::Tool(_)));
                        if tool.comic() {
                            self.status = tool.comic_hint(self.work.lang()).into();
                        }
                        self.save_due = true;
                    }
                    Click::Swatch(i) => {
                        self.transparent = false;
                        self.work.color(self.work.prefs.swatches[i]);
                        self.sync_color();
                        self.save_due = true
                    }
                    Click::Layer(i) => {
                        // Committing a new reference can shift all layer indices.
                        let Some(id)=self.work.doc().info(i).map(|l|l.id) else{return;};
                        if self.inline_active()&&!self.inline_finish(true){return;}
                        let Some(i)=self.work.doc().find(id)else{return;};
                        let (ctrl, shift) = (pressed(VK_CONTROL), pressed(VK_SHIFT));
                        if !ctrl && u >= r.left + 32 && u > r.right - 40
                            && self.mask_row_shortcut(i, shift, pressed(VK_MENU))
                        {
                            return;
                        }
                        if (ctrl || shift) && u >= r.left + 32 {
                            self.last_click = None;
                            if !self.work.busy()
                                && self.work.e.select_layer_modified(i, ctrl, shift)
                            {
                                if self.work.preview == Preview::Mask {
                                    self.work.e.invalidate();
                                }
                                let n = self.work.e.selected_layers().len();
                                self.status = format!(
                                    "{}  {n}",
                                    self.work.lang().text(
                                        "選取圖層",
                                        "選択レイヤー",
                                        "Selected layers"
                                    )
                                );
                            }
                            return;
                        }
                        // Keep a multi-selection intact until we know whether
                        // the pointer is clicking a row or dragging the set.
                        if u >= r.left + 32
                            && u <= r.right - 40
                            && self.work.e.layer_selected(i)
                            && self.work.e.selected_layers().len() > 1
                        {
                            self.last_click = None;
                            self.drag = Drag::Layer(i, v);
                            return;
                        }
                        if u < r.left + 32 {
                            self.last_click=None;
                            if !self.work.busy() && self.work.e.toggle_row(i) {
                                self.modified();
                            }
                            return;
                        }
                        if !self.work.choose_layer(i) {
                            return;
                        }
                        if self.work.doc().current().mask && u > r.right - 40 {
                            self.invoke(h, "mask.edit")
                        } else if self
                            .last_click
                            .is_some_and(|(t, idx)| idx == i && t.elapsed().as_millis() < 380)
                        {
                            self.last_click = None;
                            self.invoke(
                                h,
                                if self.work.doc().current().adjustment.is_some() && u < r.left + 94
                                {
                                    "tone.edit"
                                } else if self.work.doc().current().kind == Kind::Lettering {
                                    "comic.edit"
                                } else if self.work.doc().current().kind == Kind::Scene {
                                    "scene.open"
                                } else {
                                    "layer.name"
                                },
                            )
                        } else {
                            self.last_click = Some((Instant::now(), i));
                            self.drag = Drag::Layer(i, v)
                        }
                    }
                    Click::Slider(s) => {
                        if self.painter() && u >= r.right - 41 {
                            if self.work.cleanup_brush_strength().is_some()
                                && matches!(s, Slider::Diameter | Slider::Opacity)
                            {
                                self.local_cleanup_value(h, s == Slider::Diameter);
                                return;
                            }
                            self.invoke(
                                h,
                                match s {
                                    Slider::Layer => "layer.opacity",
                                    Slider::Steady => "brush.stabilize",
                                    Slider::Pressure => "brush.pressure",
                                    Slider::Hard => "brush.hard",
                                    Slider::Spacing => "brush.space",
                                    Slider::Diameter => "brush.size",
                                    Slider::Opacity => "brush.alpha",
                                    Slider::Flow => "brush.flow",
                                },
                            );
                            return;
                        }
                        self.drag = Drag::Slider(s);
                        self.motion(x, y, p)
                    }
                    Click::Hue => {
                        self.drag = Drag::Hue;
                        self.motion(x, y, p)
                    }
                    Click::Sv => {
                        self.drag = Drag::Sv;
                        self.motion(x, y, p)
                    }
                    Click::Wheel => {
                        let wr = self.dock().wheel();
                        let cx = (wr.left + wr.right) / 2;
                        let cy = (wr.top + wr.bottom) / 2;
                        let f = (x - cx as f32).hypot(y - cy as f32)
                            / ((wr.right - wr.left) as f32 * 0.5);
                        if (0.77..=1.04).contains(&f) {
                            self.drag = Drag::Wheel;
                            self.motion(x, y, p)
                        }
                    }
                    Click::Navigator => {
                        self.drag = Drag::Navigator;
                        self.motion(x, y, p)
                    }
                    Click::SampleColor(c) => {
                        self.transparent = false;
                        self.work.color(c);
                        self.sync_color();
                        self.save_due = true
                    }
                    Click::Size(size) => {
                        if self.work.cleanup_brush_strength().is_some() {
                            self.work.brush.diameter = size.clamp(1., 256.);
                        } else if self.work.painting_leftovers() {
                            self.work.prefs.bucket_diameter = size.clamp(1.,2048.);
                        } else {
                            self.work.brush.diameter = size;
                        }
                        self.save_due = true
                    }
                    Click::History(i) => {
                        let before = (
                            self.work.doc().width(),
                            self.work.doc().height(),
                            self.work.doc().page_index(),
                        );
                        let v = self.work.doc().version();
                        let pos = self.history_scroll;
                        self.work.e.history_go(i);
                        self.reconcile(before, v);
                        self.history_scroll = pos
                    }
                }
            }
            return;
        }
        let binding=self.pen_binding(source,eraser);
        if self.start_binding(h,binding,x,y){return;}
        let eraser=eraser||binding==pen_keys::Binding::Erase;
        let space = if !eraser && pressed(VK_SPACE) {
            self.spaces.pen.space_drag(pen_keys::chord::Mods::current(0))
        } else {
            pen_keys::Binding::Native
        };
        if self.start_binding(h, space, x, y) { return; }
        let eraser = eraser || space == pen_keys::Binding::Erase;
        if !eraser && !pressed(VK_SPACE) && self.pending_layer_pick.take() == Some(self.work.doc().id()) {
            self.pick_artwork_layer(h, self.point(x, y, p), true);
            return;
        }
        if self.inline_active() {
            if !eraser && self.inline_bar_click(h,u,v){return;}
            if eraser && !self.inline_before_brush(){return;}
        }
        if !eraser && self.direct_down(x,y) {
            return;
        }
        if !eraser && self.view_down(h, u, v) {
            return;
        }
        if !eraser && (pressed(VK_SPACE) || self.work.tool == Tool::Pan) {
            self.begin_hand_pan(u, v);
            return;
        }
        if !eraser && self.work.tool == Tool::Rotate {
            self.drag = Drag::Rotate(u, v);
            return;
        }
        let event=self.down_packet(source,eraser,x,y,p);
        if !event.valid(){return;}
        let mut sample=event.sample_with(p);
        sample.pressure=self.spaces.calibration.pressure(sample.pressure);
        if sample.x < 0.
            || sample.y < 0.
            || sample.x >= self.work.doc().width() as f32
            || sample.y >= self.work.doc().height() as f32
        {
            if !eraser && !pressed(VK_MENU) && self.vector_can_pick_outside() {
                self.vector_down(sample, false, source, x, y);
            }
            return;
        }
        let alt = pressed(VK_MENU);
        let shift = pressed(VK_SHIFT);
        if !eraser && shift && pressed(VK_CONTROL) && !self.work.tool.selection()
            && self.work.tool != Tool::Bucket
        {
            self.pick_artwork_layer(h, sample, alt);
            return;
        }
        if !eraser && alt && !self.work.tool.selection() {
            self.work.pick(sample.x as usize, sample.y as usize);
            if self.work.status == self.work.sampling_warning() {
                self.status = self.work.status.clone();
                return;
            }
            self.sync_color();
            return;
        }
        if !eraser && self.work.tool == Tool::Move {
            self.begin_move(x, y, source);
            return;
        }
        let mode = match (shift, alt) {
            (true, true) => Some(Combine::Intersect),
            (true, false) => Some(Combine::Add),
            (false, true) => Some(Combine::Subtract),
            _ => None,
        };
        let sample = self.snap_sample(sample, true);
        if !eraser && self.polygon_tap(sample, mode) {
            return;
        }
        if self.vector_down(sample, eraser, source, x, y) {
            return;
        }
        let ctrl = pressed(VK_CONTROL);
        let toggle_sampling = sampling::invert_source(self.work.tool, ctrl, shift, alt);
        let anchor = if shift && !alt && !ctrl {
            self.packet.line.origin(&self.work, self.transparent, eraser)
        } else { None };
        if self.work.begin_with_input(anchor.unwrap_or(sample), eraser, self.transparent, mode, toggle_sampling) {
            if self.status == self.work.overflow_warning() {
                self.status.clear();
            }
            if self.work.is_brushing() {
                self.packet.line.start(sample, eraser, anchor.is_some());
                // Projection is in logical pixels, but 100% corresponds to
                // one physical pixel per document pixel, including Fit.
                let scale = self.scale() * self.dpi as f32 / 96.;
                self.work.e.set_stroke_view_scale(scale);
            }
            self.drag = Drag::Draw;
            self.start_contact(event);
            if anchor.is_none() { self.shape_start(x, y); }
            self.meter.begin(source, p);
            self.mouse_start = (source == Source::Mouse).then(|| (Instant::now(), x, y))
        } else if (sampling::active(self) && self.work.status == self.work.sampling_warning())
            || (self.work.prefs.brush_overflow && self.work.status == self.work.overflow_warning())
        {
            self.status = self.work.status.clone();
        } else {
            self.status = self
                .work
                .lang()
                .text(
                    "請選擇可繪製、未鎖定的可見圖層",
                    "描画可能なレイヤーを選択してください",
                    "Choose a visible, unlocked paint layer",
                )
                .into()
        }
    }
    pub(super) fn motion(&mut self, x: f32, y: f32, p: f32) {
        let (u, v) = (x as i32, y as i32);
        self.hover = Some((u, v));
        match self.drag {
            Drag::Sample=>self.sample_pen(x,y),
            Drag::Consumed|Drag::Subtool(..)=>(),
            Drag::Scene => self.direct_move(x,y),
            Drag::PanelScroll(p, grab, _) => self.panel_motion(p, grab, v),
            Drag::Color(control, bounds) => self.color_motion(control, bounds, u, v, p),
            Drag::Guide(..) => (),
            Drag::Axis(drag) => self.move_axis(drag, x, y, pressed(VK_SHIFT)),
            Drag::Vanishing(drag) => self.move_point(drag, x, y, pressed(VK_SHIFT)),
            Drag::Scrollbar(axis, anchor, before) => {
                self.scroll_drag(axis, anchor, before, [u, v][axis])
            }
            Drag::Vector => self.vector_motion(x, y, p),
            Drag::Liquify => self.liquify_motion(x, y, p),
            Drag::LiquifySlider(size) => self.liquify_slider(size, u),
            Drag::Transform => self.transform_motion(
                x,
                y,
                pressed(VK_SHIFT),
                pressed(VK_CONTROL),
                pressed(VK_MENU),
            ),
            Drag::Panel(_, _, _) => (),
            Drag::Width(i, anchor, before) => {
                let sign = if i < 2 { 1 } else { -1 };
                self.spaces.current.columns[i].width =
                    (before + sign * (u - anchor)).clamp(142, 550);
                self.save_due = true;
            }
            Drag::Height(c, p, anchor, first, second) => {
                let entries = &mut self.spaces.current.columns[c].stack;
                if let Some(i) = entries.iter().position(|e| e.pane == p)
                    && i + 1 < entries.len()
                {
                    let total = first + second;
                    let size = (first + v - anchor).clamp(1, total - 1);
                    entries[i].weight = size as u32;
                    entries[i + 1].weight = (total - size) as u32;
                    self.save_due = true;
                }
            }
            Drag::Draw => {
                self.meter.sample(p);
                if self.coach.is_some() {
                    self.coach_motion(x, y, p);
                    return;
                }
                let Some(sample)=self.move_contact(x,y,p) else{return;};
                let sample = self.snap_sample(sample, false);
                if self.packet.line.motion(sample) { return; }
                self.work.update(sample);
                self.shape_motion(x, y);
                if self.work.tool == Tool::Pick {
                    self.sync_color()
                }
            }
            Drag::Pan(px, py) => {
                self.hand_pan(u.saturating_sub(px), v.saturating_sub(py));
                self.drag = Drag::Pan(u, v)
            }
            Drag::Zoom(ax, ay, previous) => {
                if u != previous {
                    self.zoom_to(ax, ay, drag_zoom(u - previous));
                    self.drag = Drag::Zoom(ax, ay, u);
                }
            }
            Drag::Rotate(px, py) => {
                let (cx, cy) = self.center();
                let from = ((py - cy) as f32).atan2((px - cx) as f32);
                let to = ((v - cy) as f32).atan2((u - cx) as f32);
                self.rotate_view((to - from).to_degrees());
                self.drag = Drag::Rotate(u, v)
            }
            Drag::Slider(s) => {
                let r = self.control_area(s);
                let width = r.right
                    - r.left
                    - if !self.painter() {
                        0
                    } else if s == Slider::Layer {
                        40
                    } else {
                        48
                    };
                let f = ((x - r.left as f32) / width.max(1) as f32).clamp(0., 1.);
                match s {
                    Slider::Diameter if self.work.cleanup_brush_strength().is_some() => {
                        self.work.brush.diameter = 1. + (255. * f * f).round();
                    }
                    Slider::Opacity if self.work.cleanup_brush_strength().is_some() => {
                        self.set_smart_strength((100. * f).round() as u8);
                    }
                    Slider::Diameter => {
                        self.work.brush.diameter = (1. + (511. * f * f).round()).min(512.)
                    }
                    Slider::Opacity => self.work.brush.opacity = (255. * f).round().max(1.) as u8,
                    Slider::Steady => self.work.dynamics.stabilizer = (100. * f).round() * 0.01,
                    Slider::Layer => (),
                    Slider::Flow => self.work.dynamics.flow = f.max(0.01),
                    Slider::Hard => self.work.dynamics.hardness = f,
                    Slider::Pressure => self.work.dynamics.opacity_pressure = f,
                    Slider::Spacing => self.work.dynamics.spacing = f.max(0.01),
                }
                self.save_due = true
            }
            Drag::Navigator => self.move_nav(x, y),
            Drag::Wheel => {
                self.spectrum_ui.lit = None;
                let r = self.dock().wheel();
                let dx = x - (r.left + r.right) as f32 * 0.5;
                let dy = y - (r.top + r.bottom) as f32 * 0.5;
                self.hue = (dy.atan2(dx).to_degrees() + 150.).rem_euclid(360.);
                let [_, s, v] = rgb_hsv(self.work.brush.rgb);
                self.transparent = false;
                self.work.color(hsv_rgb(self.hue, s, v));
                self.save_due = true
            }
            Drag::Hue | Drag::Sv => {
                self.spectrum_ui.lit = None;
                self.transparent = false;
                let [_, mut sat, mut val] = rgb_hsv(self.work.brush.rgb);
                if self.drag == Drag::Hue {
                    let r = self.hue_area();
                    self.hue =
                        359.99 * ((y - r.top as f32) / (r.bottom - r.top - 1) as f32).clamp(0., 1.);
                } else {
                    let r = self.gradient_area();
                    sat = ((x - r.left as f32) / (r.right - r.left - 1) as f32).clamp(0., 1.);
                    val = 1. - ((y - r.top as f32) / (r.bottom - r.top - 1) as f32).clamp(0., 1.);
                }
                self.work.color(hsv_rgb(self.hue, sat, val));
                self.save_due = true
            }
            Drag::Layer(_, _) | Drag::Idle => (),
        }
    }
    pub(super) fn layer_preview(&self) -> u8 {
        if self.drag == Drag::Slider(Slider::Layer)
            && let Some((x, _)) = self.hover
        {
            let r = self.control_area(Slider::Layer);
            let width = r.right - r.left - if self.painter() { 40 } else { 0 };
            return (255. * ((x - r.left) as f32 / width.max(1) as f32).clamp(0., 1.)).round()
                as u8;
        }
        self.work.doc().current().opacity
    }
    pub(super) fn finish(&mut self, cancel: bool) {
        if matches!(self.drag, Drag::Pan(..)) { self.pen_keys.reset_pan(); }
        self.packet.end(cancel);
        let contact = self.packet.line.take();
        let ver = self.work.doc().version();
        if !cancel
            && self.coach.is_none()
            && (matches!(self.drag, Drag::Hue | Drag::Sv | Drag::Wheel)
                || self.drag == Drag::Draw && self.work.tool == Tool::Pick)
        {
            if self.drag == Drag::Draw {
                self.sync_color();
            }
            self.colors.hsv = None;
            self.record_color();
        }
        match self.drag {
            Drag::Sample if !cancel=>self.record_color(),
            Drag::Subtool(index,..) if !cancel=>self.finish_subtool(index),
            Drag::Scene => self.direct_finish(cancel),
            Drag::Color(control, _) => self.finish_color(control, cancel),
            Drag::Guide(_, index) if !cancel => self.finish_guide(index),
            Drag::Axis(drag) => self.finish_axis(drag, cancel),
            Drag::Vanishing(drag) => self.finish_point(drag, cancel),
            Drag::Scrollbar(axis, _, before) if cancel => self.set_axis_pan(axis, before),
            Drag::PanelScroll(p, _, before) if cancel => self.panel_set(p, before),
            Drag::Vector => self.vector_release(cancel),
            Drag::Liquify => self.liquify_release(cancel),
            Drag::Transform => self.transform_release(cancel),
            Drag::Panel(p, x, y) if !cancel => {
                if let Some((u, v)) = self.hover {
                    if (u - x).abs() + (v - y).abs() > 6 {
                        self.drop_panel(p, u, v)
                    } else if p == Pane::Layers {
                        self.history = false
                    } else if !self.hwnd.is_null() && matches!(p, Pane::Info | Pane::SubView) {
                        self.drag = Drag::Idle;
                        unsafe {
                            self.pane_action(self.hwnd, p);
                        }
                    } else if !self.hwnd.is_null() {
                        self.drag = Drag::Idle;
                        unsafe {
                            self.show_menu(
                                self.hwnd,
                                match p {
                                    Pane::Brush | Pane::Properties if self.work.tool.comic() => {
                                        "comic"
                                    }
                                    Pane::Brush if self.work.tool.paints()=>"brush.groups",
                                    Pane::Brush => "tools",
                                    Pane::Properties | Pane::Sizes => "brush",
                                    Pane::Navigator => "view",
                                    Pane::Wheel | Pane::Swatches => "color",
                                    Pane::Layers => "layer",
                                    _ => "color",
                                },
                                None,
                            )
                        }
                    }
                }
            }
            Drag::Width(i, _, w) if cancel => self.spaces.current.columns[i].width = w,
            Drag::Height(c, p, _, first, second) if cancel => {
                let stack = &mut self.spaces.current.columns[c].stack;
                if let Some(i) = stack.iter().position(|v| v.pane == p)
                    && i + 1 < stack.len()
                {
                    stack[i].weight = first as u32;
                    stack[i + 1].weight = second as u32
                }
            }
            Drag::Draw => {
                if self.coach.is_some() {
                    self.finish_coach(cancel);
                } else if cancel {
                    self.discard_shape();
                    self.work.cancel()
                } else if self.work.gesture().is_some_and(|(tool, ..)| tool.comic()) {
                    self.end_comic()
                } else {
                    let before = self.work.doc().version();
                    let endpoint = contact.map(|c| c.resolve(&mut self.work));
                    self.finish_shape_or_stroke();
                    let committed = self.work.doc().version() != before;
                    if committed {
                        self.packet.line.finish(&self.work, self.transparent, endpoint);
                    }
                    if let Some(hint) = self.work.repair_hint() {
                        self.status = if committed {
                            hint
                        } else {
                            self.work.lang().text(
                                "未找到可修正的線段。",
                                "修正できる線分がありません。",
                                "No editable stroke found.",
                            )
                        }
                        .into();
                    }
                    if self.work.e.limit_hit {
                        self.status = migration::tr(self.work.lang(),[
                            "這一筆超出記憶體預算，已取消。可在環境設定調整。",
                            "这一笔超出内存预算，已取消。可在环境设置调整。",
                            "メモリの上限に達したため、この線を取り消しました。環境設定で調整できます。",
                            "Stroke cancelled at the memory limit. Adjust it in Preferences.",
                            "메모리 한도에 도달해 선을 취소했습니다. 환경 설정에서 조정하세요."
                        ]).into()
                    }
                }
            }
            Drag::Slider(Slider::Layer) if !cancel => {
                self.work
                    .e
                    .set_layer_flag(LayerFlag::Opacity(self.layer_preview()));
            }
            Drag::Layer(index, start) if !cancel => {
                if let Some((x, y)) = self.hover
                    && (y - start).abs() > 9
                {
                    self.last_click = None;
                    if let Some((_, Click::Layer(to))) = self
                        .layout()
                        .into_iter()
                        .find(|(r, action)| matches!(action, Click::Layer(_)) && hit(*r, x, y))
                        && index != to
                    {
                        self.work.e.drop_selected_layers(index, to);
                    }
                } else {
                    if self.work.e.selected_layers().len()>1{self.work.choose_layer(index);}
                    if self.work.doc().info(index).is_some_and(|l|l.kind==Kind::Scene)
                        && self.work.doc().active()==index && self.work.e.target()==Target::Pixels
                    { self.inline_edit(); }
                }
            }
            _ => (),
        }
        self.drag = Drag::Idle;
        self.pen_keys.end_binding();
        self.mouse_start = None;
        self.pointer = None;
        if ver != self.work.doc().version() {
            self.modified()
        }
    }
    pub(super) unsafe fn key(&mut self, h: HWND, k: u16) {
        if self.coach.is_some() {
            self.coach_key(k);
            return;
        }
        if self.shapes.reviewing() && self.shape_key(k, true) {
            return;
        }
        if self.liquify_key(h, k) || self.transform_ui.is_some() && self.transform_key(k) {
            return;
        }
        if self.polygon_key(k) {
            return;
        }
        if self.inline_active() && self.drag==Drag::Idle {
            if k==VK_ESCAPE { if !self.cancel_narrative(){self.inline_finish(false);}return; }
            if k==VK_RETURN && !pressed(VK_MENU) { self.inline_before_brush();return; }
        }
        if k == VK_ESCAPE {
            if self.pending_layer_pick.take().is_some() {
                self.status.clear();
                return;
            }
            if self.drag==Drag::Idle && (self.cancel_photo() || self.cancel_narrative()){return;}
            if self.drag == Drag::Idle && self.clear_vector_selection() { return; }
            if self.drag == Drag::Idle {
                if self.work.line_repair().is_some() || self.work.cleanup_brush_strength().is_some() {
                    self.work.cancel();
                    self.status.clear();
                } else if self.focus {
                    self.focus = false
                } else {
                    self.work.e.deselect()
                }
            } else {
                self.finish(true)
            }
            self.tablet_down = false;
            ReleaseCapture();
            return;
        }
        if self.drag != Drag::Idle {
            return;
        }
        if k==VK_RETURN && !pressed(VK_MENU) && self.narrative_key(h) {return;}
        let Some(chord) = key_name(k, pressed(VK_CONTROL), pressed(VK_SHIFT), pressed(VK_MENU)) else {
            return;
        };
        if let Some(cmd) = self.work.prefs.shortcut(&chord) {
            self.invoke_shortcut(h, &chord, &cmd)
        } else if self.liquify.is_none() && chord == "C" {
            self.transparent = !self.transparent;
        }
    }
}

pub(super) fn drag_zoom(dx: i32) -> f32 {
    (dx as f32 / 144.).clamp(-8., 8.).exp2()
}



// The setup pad and the editor must share the same canonical key names.
pub(super) fn key_name(k: u16, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
    let mut chord = String::new();
    if ctrl {
        chord.push_str("CTRL+")
    }
    if shift {
        chord.push_str("SHIFT+")
    }
    if alt {
        chord.push_str("ALT+")
    }
    match k {
        VK_0..=VK_9 | VK_A..=VK_Z => chord.push(k as u8 as char),
        VK_F1..=VK_F24 => chord.push_str(&format!("F{}", k - VK_F1 + 1)),
        VK_LEFT => chord.push_str("LEFT"),
        VK_RIGHT => chord.push_str("RIGHT"),
        VK_UP => chord.push_str("UP"),
        VK_DOWN => chord.push_str("DOWN"),
        VK_NUMPAD1..=VK_NUMPAD9 => chord.push_str(&format!("NUM{}", k - VK_NUMPAD0)),
        VK_OEM_4 => chord.push('['),
        VK_OEM_6 => chord.push(']'),
        VK_DELETE => chord.push_str("DELETE"),
        VK_BACK => chord.push_str("BACKSPACE"),
        VK_TAB => chord.push_str("TAB"),
        VK_OEM_3 => chord.push('`'),
        VK_NUMPAD0 => chord.push('0'),
        VK_ADD if ctrl => chord.push_str("NUM+"),
        VK_SUBTRACT if ctrl => chord.push_str("NUM-"),
        VK_ADD | VK_OEM_PLUS => chord.push('+'),
        VK_SUBTRACT | VK_OEM_MINUS => chord.push('-'),
        _ => return None,
    }
    Some(chord)
}
