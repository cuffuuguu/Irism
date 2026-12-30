use super::*;
impl App {
    pub(super) unsafe fn mouse_hover(&mut self, h: HWND, x: i32, y: i32) {
        if !h.is_null() {
            tooltips::hover(h, x, y)
        }
        if self.coach.is_some() {
            return;
        }
        let old = self.hover;
        self.hover = Some((x, y));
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
            if self.click_document(h, u, v) {
                return;
            }
            if let Some((r, action)) = self.layout().into_iter().find(|(r, _)| hit(*r, u, v)) {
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
                    Click::LibraryBrush(id) => {self.select_tip(id);}
                    Click::Tool(tool) | Click::SubTool(tool) => {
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
                        let (ctrl, shift) = (pressed(VK_CONTROL), pressed(VK_SHIFT));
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
                        self.work.brush.diameter = size;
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
        if self.direct_down(x,y) {
            return;
        }
        if self.view_down(h, u, v) {
            return;
        }
        if pressed(VK_SPACE) || self.work.tool == Tool::Pan {
            self.drag = Drag::Pan(u, v);
            return;
        }
        if self.work.tool == Tool::Rotate {
            self.drag = Drag::Rotate(u, v);
            return;
        }
        let sample = self.point(x, y, p);
        if sample.x < 0.
            || sample.y < 0.
            || sample.x >= self.work.doc().width() as f32
            || sample.y >= self.work.doc().height() as f32
        {
            return;
        }
        let alt = pressed(VK_MENU);
        let shift = pressed(VK_SHIFT);
        if alt && !self.work.tool.selection() {
            self.work.pick(sample.x as usize, sample.y as usize);
            self.sync_color();
            return;
        }
        if self.work.tool == Tool::Move {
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
        if self.vector_down(sample, eraser, source, x, y) {
            return;
        }
        if self.work.begin(
            sample,
            eraser || self.transparent && self.work.tool.paints(),
            mode,
        ) {
            self.drag = Drag::Draw;
            self.shape_start(x, y);
            self.meter.begin(source, p);
            self.mouse_start = (source == Source::Mouse).then(|| (Instant::now(), x, y))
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
                let sample = self.snap_sample(self.point(x, y, p), false);
                self.work.update(sample);
                self.shape_motion(x, y);
                if self.work.tool == Tool::Pick {
                    self.sync_color()
                }
            }
            Drag::Pan(px, py) => {
                self.pan.0 += u - px;
                self.pan.1 += v - py;
                self.drag = Drag::Pan(u, v)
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
                    self.finish_shape_or_stroke();
                    let committed = self.work.doc().version() != before;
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
                        self.status = self
                            .work
                            .lang()
                            .text(
                                "超過圖塊上限，本筆已取消。",
                                "タイル上限のため、この線を取り消しました。",
                                "Tile limit reached. Stroke cancelled.",
                            )
                            .into()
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
                } else if self.work.e.selected_layers().len() > 1 {
                    self.work.choose_layer(index);
                }
            }
            _ => (),
        }
        self.drag = Drag::Idle;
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
        if k == VK_ESCAPE {
            if self.drag==Drag::Idle && (self.cancel_photo() || self.cancel_narrative()){return;}
            if self.drag == Drag::Idle {
                if self.work.line_repair().is_some() {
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
        let mut chord = String::new();
        if pressed(VK_CONTROL) {
            chord.push_str("CTRL+")
        }
        if pressed(VK_SHIFT) {
            chord.push_str("SHIFT+")
        }
        if pressed(VK_MENU) {
            chord.push_str("ALT+")
        }
        match k {
            VK_0..=VK_9 | VK_A..=VK_Z => chord.push(k as u8 as char),
            VK_F1..=VK_F12 => chord.push_str(&format!("F{}", k - VK_F1 + 1)),
            VK_OEM_4 => chord.push('['),
            VK_OEM_6 => chord.push(']'),
            VK_DELETE => chord.push_str("DELETE"),
            VK_BACK => chord.push_str("BACKSPACE"),
            VK_TAB => chord.push_str("TAB"),
            VK_OEM_3 => chord.push('`'),
            VK_NUMPAD0 => chord.push('0'),
            VK_ADD if pressed(VK_CONTROL) => chord.push_str("NUM+"),
            VK_SUBTRACT if pressed(VK_CONTROL) => chord.push_str("NUM-"),
            VK_ADD | VK_OEM_PLUS => chord.push('+'),
            VK_SUBTRACT | VK_OEM_MINUS => chord.push('-'),
            _ => return,
        }
        if let Some(cmd) = self.work.prefs.shortcut(&chord) {
            self.invoke(h, &cmd)
        } else if self.liquify.is_none() && chord == "C" {
            self.transparent = !self.transparent;
        }
    }
}
