//! In-canvas liquify. During the session, the document stays available for
//! recovery snapshots and the paint host displays only the disposable preview.
use super::*;
use LiquifyMode::*;
mod scope;
mod strip;

pub(super) struct LiquifyUi {
    session: LiquifySession,
    before: bool,
    bottom: bool,
    motion: Instant,
    anchor: (f32, f32),
}

const MODES: [(LiquifyMode, &str); 6] = [
    (Push, "liquify.push"),
    (Expand, "liquify.expand"),
    (Pinch, "liquify.pinch"),
    (Clockwise, "liquify.clockwise"),
    (CounterClockwise, "liquify.counter"),
    (Restore, "liquify.restore"),
];
fn title(mode: LiquifyMode, l: Lang) -> &'static str {
    match mode {
        Push => l.text("拖移", "移動", "Push"),
        Expand => l.text("膨脹", "膨張", "Expand"),
        Pinch => l.text("縮小", "収縮", "Pinch"),
        Clockwise => l.text("順時針扭轉", "右回転", "Twirl ↻"),
        CounterClockwise => l.text("逆時針扭轉", "左回転", "Twirl ↺"),
        Restore => l.text("局部還原", "部分復元", "Restore"),
    }
}
fn label_for(cmd: &str, l: Lang) -> &'static str {
    match cmd {
        "liquify.pressure" => l.text("筆壓", "筆圧", "Pressure"),
        "liquify.before" => l.text("原圖", "元画像", "Before"),
        "liquify.reset" => l.text("全部還原", "すべて復元", "Reset all"),
        "liquify.apply" => l.text("套用", "確定", "Apply"),
        "liquify.cancel" => l.text("取消", "取消", "Cancel"),
        "liquify.values" => l.text(
            "設定筆徑與力度…",
            "サイズと強さを設定…",
            "Set size and strength…",
        ),
        "undo" => l.text("復原上一筆", "一筆戻す", "Undo stroke"),
        "redo" => l.text("重做上一筆", "一筆進む", "Redo stroke"),
        _ => "",
    }
}
impl App {
    pub(super) fn liquify_menus(&self, menus: &mut Vec<Menu>) {
        let l = self.work.lang();
        for m in menus
            .iter_mut()
            .filter(|m| matches!(m.key.as_str(), "edit" | "fx.warp"))
        {
            m.add(
                "liquify.open",
                l.text("液化筆…", "ゆがみペン…", "Liquify brush…"),
            )
            .divider = true;
            if self.work.prefs.shortcut("CTRL+SHIFT+X").is_none() {
                m.items.last_mut().unwrap().shortcut = "Ctrl+Shift+X".into();
            }
        }
        if let Some(ui) = &self.liquify {
            let mut m = Menu::new("liquify", l.text("液化筆", "ゆがみペン", "Liquify brush"));
            for (i, (mode, id)) in MODES.iter().copied().enumerate() {
                m.mark(id, title(mode, l), self.liquify_brush.mode == mode)
                    .shortcut = (i + 1).to_string();
            }
            for (id, shortcut, checked, enabled, divider) in [
                ("liquify.values", "", false, true, true),
                (
                    "liquify.pressure",
                    "P",
                    self.liquify_brush.pressure,
                    true,
                    false,
                ),
                ("liquify.before", "B", ui.before, true, false),
                ("undo", "Ctrl+Z", false, ui.session.can_undo(), true),
                ("redo", "Ctrl+Y", false, ui.session.can_redo(), false),
                ("liquify.reset", "", false, ui.session.changed(), false),
                (
                    "liquify.apply",
                    "Enter",
                    false,
                    !ui.session.limit_hit(),
                    true,
                ),
                ("liquify.cancel", "Esc", false, true, false),
            ] {
                let item = m.mark(id, label_for(id, l), checked);
                item.shortcut = shortcut.into();
                item.divider = divider;
                item.enabled = enabled;
            }
            menus.push(m);
        }
    }

    fn liquify_notice(&mut self) {
        let l = self.work.lang();
        let keys = l.text(
            "液化筆　1–6 模式　[ ] 筆徑　Alt 還原　B 原圖　Enter 套用　Esc 取消",
            "ゆがみペン　1–6 モード　[ ] サイズ　Alt 復元　B 元画像　Enter 確定　Esc 取消",
            "Liquify · 1–6 mode · [ ] size · Alt restore · B before · Enter apply · Esc cancel",
        );
        self.status = if let Some(ui) = &self.liquify {
            format!(
                "{}  ·  {keys}",
                scope::summary(l, ui.session.channel_counts())
            )
        } else {
            keys.into()
        };
    }

    pub(super) unsafe fn liquify_command(&mut self, h: HWND, id: &str) -> bool {
        if self.transform_ui.is_some() {
            return false;
        }
        if self.liquify.is_none() {
            if id != "liquify.open" {
                return false;
            }
            match self.work.try_liquify() {
                Ok(session) => {
                    self.liquify = Some(Box::new(LiquifyUi {
                        session,
                        before: false,
                        bottom: false,
                        motion: Instant::now(),
                        anchor: (0., 0.),
                    }));
                    self.liquify_notice();
                }
                Err(issue) => self.status = scope::reason(&self.work, issue),
            }
            return true;
        }
        let lang = self.work.lang();
        if let Some((mode, _)) = MODES.iter().find(|(_, cmd)| *cmd == id) {
            self.liquify_brush.mode = *mode;
            self.liquify_before(false);
            self.liquify_notice();
            return true;
        }
        let brush = &mut self.liquify_brush;
        match id {
            "liquify.apply" | "liquify.cancel" => {
                self.liquify_end(id == "liquify.apply");
            }
            "liquify.open" | "menu.liquify" => {
                if !h.is_null() {
                    self.show_menu(h, "liquify", None)
                }
            }
            "liquify.pressure" => brush.pressure = !brush.pressure,
            "liquify.before" => self.liquify_before(!self.liquify.as_ref().unwrap().before),
            "liquify.move" => {
                let ui = self.liquify.as_mut().unwrap();
                ui.bottom = !ui.bottom;
            }
            "liquify.reset" | "undo" | "redo" => {
                self.liquify_before(false);
                let s = &mut self.liquify.as_mut().unwrap().session;
                match id {
                    "undo" => s.undo(),
                    "redo" => s.redo(),
                    _ => s.reset(),
                }
            }
            "liquify.values" => {
                let text = lang.text(
                    "筆徑 6–1024 px、力度 1–100 %",
                    "サイズ 6–1024 px、強さ 1–100 %",
                    "Size 6–1024 px, strength 1–100 %",
                );
                let value = format!("{:.0}  {:.0}", brush.diameter, brush.strength * 100.);
                if let Some(v) = dialogs::prompt(h, lang, text, &value) {
                    if let Some([diameter, power]) = numbers::<2>(&v)
                        && (6.0..=1024.).contains(&diameter)
                        && (1.0..=100.).contains(&power)
                    {
                        brush.diameter = diameter;
                        brush.strength = power / 100.;
                    } else {
                        self.status = text.into();
                    }
                }
            }
            "brush.more" | "brush.less" => {
                let factor = if id == "brush.more" { 1.15 } else { 1. / 1.15 };
                brush.diameter = (brush.diameter * factor).round().clamp(6., 1024.);
            }
            "view.fit" | "view.actual" | "view.in" | "view.out" | "view.focus" | "file.exit" => {
                return false;
            }
            _ => self.liquify_notice(),
        }
        true
    }

    fn liquify_before(&mut self, before: bool) {
        if let Some(ui) = self.liquify.as_mut()
            && ui.before != before
        {
            ui.before = before;
            if before {
                self.work.e.invalidate()
            } else {
                ui.session.invalidate()
            }
        }
    }

    fn liquify_end(&mut self, apply: bool) -> bool {
        let Some(ui) = self.liquify.as_mut() else {
            return true;
        };
        let l = self.work.lang();
        let old = self.work.doc().version();
        if apply && !ui.session.apply(&mut self.work) {
            if ui.session.limit_hit() || self.work.e.limit_hit {
                self.status = scope::limit(l).into();
                return false;
            }
            self.status=l.text("無法套用液化，原稿未變更。請確認圖層與選區或按 Esc 取消。",
                "ゆがみを確定できません。レイヤーと選択範囲を確認するか、Esc で終了してください。",
                "Cannot apply liquify. Check the layer and selection or press Esc to cancel.").into();
            return false;
        }
        self.liquify = None;
        self.work.e.invalidate();
        self.status = if self.work.doc().version() != old {
            self.modified();
            l.text("已套用液化", "ゆがみを確定しました", "Liquify applied")
        } else if apply {
            l.text("沒有變更", "変更なし", "No changes")
        } else {
            l.text(
                "已取消液化",
                "ゆがみをキャンセルしました",
                "Liquify cancelled",
            )
        }
        .into();
        true
    }

    pub(super) unsafe fn close_liquify(&mut self, h: HWND) -> bool {
        if !self.liquify.as_ref().is_some_and(|v| v.session.changed()) {
            return self.liquify_end(false);
        }
        match msg(
            h,
            self.work.lang().text(
                "關閉前套用液化？",
                "閉じる前にゆがみを確定しますか？",
                "Apply liquify before closing?",
            ),
            MB_YESNOCANCEL | MB_ICONQUESTION,
        ) {
            IDYES => self.liquify_end(true),
            IDNO => self.liquify_end(false),
            _ => false,
        }
    }

    pub(super) unsafe fn liquify_key(&mut self, h: HWND, k: u16) -> bool {
        if self.liquify.is_none() {
            if k == VK_X
                && self.drag == Drag::Idle
                && pressed(VK_CONTROL)
                && pressed(VK_SHIFT)
                && !pressed(VK_MENU)
                && self.work.prefs.shortcut("CTRL+SHIFT+X").is_none()
            {
                self.invoke(h, "liquify.open");
                return true;
            }
            return false;
        }
        if matches!(k, VK_RETURN | VK_ESCAPE) {
            if self.drag != Drag::Idle {
                self.finish(k == VK_ESCAPE)
            }
            self.liquify_end(k == VK_RETURN);
            self.tablet_down = false;
            ReleaseCapture();
            return true;
        }
        if self.drag != Drag::Idle {
            return true;
        }
        if pressed(VK_CONTROL) {
            return false;
        }
        let command = match k {
            VK_1..=VK_6 => MODES[(k - VK_1) as usize].1,
            VK_B => "liquify.before",
            VK_P => "liquify.pressure",
            VK_OEM_4 => "brush.less",
            VK_OEM_6 => "brush.more",
            _ => return false,
        };
        self.invoke(h, command);
        true
    }

    pub(super) unsafe fn liquify_down(
        &mut self,
        h: HWND,
        x: f32,
        y: f32,
        p: f32,
        eraser: bool,
        source: Source,
    ) {
        let (u, v) = (x as i32, y as i32);
        if !hit(self.view_area(), u, v) {
            self.liquify_notice();
            return;
        }
        if pressed(VK_SPACE) {
            self.drag = Drag::Pan(u, v);
            return;
        }
        if let Some((r, command)) = self.liquify_hit(u, v) {
            match command {
                "menu.liquify" => {
                    if !h.is_null() {
                        self.show_menu(h, "liquify", Some((r.left, r.bottom)))
                    }
                }
                "size" | "power" => {
                    self.drag = Drag::LiquifySlider(command == "size");
                    self.liquify_slider(command == "size", u);
                }
                "" => (),
                _ => self.invoke(h, command),
            }
            return;
        }
        let mut brush = self.liquify_brush;
        if eraser || pressed(VK_MENU) {
            brush.mode = Restore
        }
        self.liquify_before(false);
        let sample = self.point(x, y, p.clamp(0., 1.).powf(self.work.prefs.gamma));
        let ui = self.liquify.as_mut().unwrap();
        if ui.session.begin(brush, sample) {
            self.drag = Drag::Liquify;
            self.meter.begin(source, p);
            self.mouse_start = (source == Source::Mouse).then(|| (Instant::now(), x, y));
            ui.motion = Instant::now();
            ui.anchor = (x, y);
        }
    }
    pub(super) fn liquify_motion(&mut self, x: f32, y: f32, p: f32) {
        self.meter.sample(p);
        let sample = self.point(x, y, p.clamp(0., 1.).powf(self.work.prefs.gamma));
        if let Some(ui) = self.liquify.as_mut() {
            ui.session.update(sample);
            if (x - ui.anchor.0).hypot(y - ui.anchor.1) > 1.5 {
                ui.motion = Instant::now();
                ui.anchor = (x, y);
            }
        }
    }
    pub(super) fn liquify_dirty_bounds(&self) -> Option<[usize; 4]> {
        self.liquify.as_ref().and_then(|s| s.session.dirty_bounds())
    }
    pub(super) fn liquify_hold(&mut self) -> bool {
        self.drag == Drag::Liquify
            && self
                .liquify
                .as_mut()
                .is_some_and(|s| s.motion.elapsed().as_millis() >= 150 && s.session.hold())
    }
    pub(super) fn liquify_release(&mut self, cancel: bool) {
        if let Some(ui) = self.liquify.as_mut() {
            ui.session.end(cancel)
        }
    }

    pub(super) fn liquify_or_live_render(&mut self) -> std::io::Result<usize> {
        if let Some(ui) = self.liquify.as_mut() {
            if !ui.session.matches(&self.work) {
                self.liquify_end(false);
                self.status = scope::stale(self.work.lang()).into();
            } else if !ui.before {
                let limited = ui.session.limit_hit();
                let result = ui.session.render(&mut self.screen, true);
                if result.is_err() {
                    ui.session.invalidate()
                } else if ui.session.limit_hit() {
                    self.status = scope::limit(self.work.lang()).into();
                } else if limited {
                    self.liquify_notice();
                }
                return result;
            }
        }
        self.render_stroke_preview()
    }
}
