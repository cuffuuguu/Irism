//! Optional pause at the end of a pen stroke. While a suggestion is visible
//! normal input continues into the same native stroke, including pressure.
use super::*;

#[derive(Default)]
pub(super) struct ShapeAssist {
    pause: Option<Pause>,
    preview: Option<Review>,
}
struct Pause {
    x: f32,
    y: f32,
    since: u64,
    attempted: bool,
}
struct Review {
    fit: Box<FittedStroke>,
    space: bool,
    original: bool,
    regular: bool,
    presented: bool,
}
impl ShapeAssist {
    pub(super) fn reviewing(&self) -> bool {
        self.preview.is_some()
    }
}
impl Review {
    fn new(fit: FittedStroke) -> Self {
        Self {
            fit: Box::new(fit),
            space: false,
            original: false,
            regular: false,
            presented: false,
        }
    }
    fn showing_original(&self) -> bool {
        self.space || self.original
    }
}

const HOLD_MS: u64 = 600;
impl App {
    pub(super) fn shape_start(&mut self, x: f32, y: f32) {
        self.shapes.pause = if self.work.prefs.hold_to_shape
            && self.work.is_brushing()
            && !self.work.e.quick_mask()
        {
            Some(Pause {
                x,
                y,
                since: self.clock.elapsed().as_millis() as u64,
                attempted: false,
            })
        } else {
            None
        };
    }
    pub(super) fn shape_motion(&mut self, x: f32, y: f32) {
        let Some(pause) = &self.shapes.pause else {
            return;
        };
        // A fixed anchor tolerates pen jitter and pressure-only packets, but
        // slow deliberate drawing still moves far enough to restart the wait.
        if (x - pause.x).hypot(y - pause.y) > 3.5 {
            if self.shapes.reviewing() {
                self.discard_shape();
                if !self.hwnd.is_null() {
                    unsafe {
                        InvalidateRect(self.hwnd, null_mut(), 0);
                    }
                }
            }
            self.shape_start(x, y);
        }
    }
    pub(super) fn shape_tick(&mut self, now: u64, shift: bool) -> bool {
        let Some(p) = self.shapes.pause.as_mut() else {
            return false;
        };
        if self.drag != Drag::Draw || p.attempted || now.saturating_sub(p.since) < HOLD_MS {
            return false;
        }
        p.attempted = true;
        if self.work.prefs.hold_to_shape
            && self.work.is_brushing()
            && let Some(fit) = self.work.fit_stroke(shift)
        {
            self.shapes.preview = Some(Review::new(fit));
            return true;
        }
        false
    }

    pub(super) fn render_stroke_preview(&mut self) -> std::io::Result<usize> {
        if self
            .shapes
            .preview
            .as_ref()
            .is_some_and(|r| !r.fit.valid(&self.work))
        {
            self.discard_shape();
        }
        if let Some(r) = self.shapes.preview.as_mut()
            && !r.showing_original()
        {
            let result = r.fit.render(&mut self.work, &mut self.screen, true);
            // A pen-up before the first preview frame keeps the hand drawing.
            r.presented = result.is_ok();
            result
        } else {
            self.work.render(&mut self.screen, true)
        }
    }
    pub(super) fn discard_shape(&mut self) {
        self.shapes.pause = None;
        if let Some(r) = self.shapes.preview.take() {
            r.fit.invalidate(&mut self.work);
        }
    }
    pub(super) fn finish_shape_or_stroke(&mut self) {
        self.shapes.pause = None;
        if let Some(r) = self.shapes.preview.take() {
            if r.fit.live() && r.presented && !r.showing_original() {
                r.fit.apply(&mut self.work);
            } else {
                r.fit.invalidate(&mut self.work);
            }
        }
        if self.work.busy() {
            self.work.finish();
        }
    }
    fn apply_review(&mut self) {
        if let Some(r) = self.shapes.preview.take()
            && r.fit.apply(&mut self.work)
        {
            self.modified();
            self.status = self
                .work
                .lang()
                .text(
                    "已修形　復原可取回原筆跡",
                    "補正しました。取り消しで元の線に戻ります",
                    "Shape applied · Undo restores the original stroke",
                )
                .into();
        }
    }

    pub(super) fn shape_command(&mut self, id: &str) -> bool {
        if self.transform_ui.is_some() {
            return false;
        }
        if self.shapes.reviewing() {
            if matches!(id, "undo" | "stroke.fit") {
                self.discard_shape();
            }
            return true;
        }
        let l = self.work.lang();
        match id {
            "stroke.hold" => {
                self.work.prefs.hold_to_shape = !self.work.prefs.hold_to_shape;
                self.save_due = true;
                self.status = if self.work.prefs.hold_to_shape {
                    l.text(
                        "畫完停筆 0.6 秒，抬筆套用修形",
                        "描いたまま 0.6 秒停止し、ペンを離して補正",
                        "Hold still for 0.6 s, then lift to apply",
                    )
                } else {
                    l.text(
                        "已關閉長按修形",
                        "長押し補正はオフです",
                        "Hold to shape off",
                    )
                }
                .into();
            }
            "stroke.fit" => {
                if let Some(fit) = self.work.fit_stroke(false) {
                    self.shapes.preview = Some(Review::new(fit));
                } else {
                    self.status = l
                        .text(
                            "無法可靠修形。請在點陣圖層以單筆畫直線或封閉圖形",
                            "補正できません。ラスターに一筆で直線か閉じた図形を描いてください",
                            "No reliable fit. Draw a single line or closed shape on a paint layer.",
                        )
                        .into();
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn shape_key(&mut self, key: u16, pressed_now: bool) -> bool {
        let Some(r) = self.shapes.preview.as_mut() else {
            return false;
        };
        match key {
            VK_ESCAPE if pressed_now => self.discard_shape(),
            VK_RETURN if pressed_now && !r.fit.live() => self.apply_review(),
            VK_Z if pressed_now && pressed(VK_CONTROL) => self.discard_shape(),
            VK_SHIFT => {
                let regular = pressed_now || r.regular;
                if regular != r.fit.regular() && r.fit.constrain(&mut self.work, regular) {
                    r.presented = false;
                }
            }
            VK_SPACE if r.space != pressed_now => {
                r.space = pressed_now;
                r.fit.invalidate(&mut self.work);
            }
            _ => {}
        }
        true
    }

    fn shape_panel(&self, live: bool) -> (RECT, [RECT; 4]) {
        let area = self.projection().area;
        let w = (area.right - area.left - 12).clamp(120, 418);
        let h = if live { 49 } else { 60 };
        let x = (area.left + area.right - w) / 2;
        let y = if live
            && self
                .hover
                .is_some_and(|(_, v)| v > (area.top + area.bottom) / 2)
        {
            area.top + 9
        } else {
            area.bottom - h - 9
        };
        let part = (w - 8) / 4;
        let buttons = std::array::from_fn(|i| rect(x + 4 + i as i32 * part, y + 28, part - 2, 27));
        (rect(x, y, w, h), buttons)
    }
    pub(super) fn shape_click(&mut self, x: i32, y: i32) {
        let (card, buttons) = self.shape_panel(false);
        let Some(r) = self.shapes.preview.as_mut() else {
            return;
        };
        if r.fit.live() {
            return;
        }
        match buttons.iter().position(|&b| hit(b, x, y)) {
            Some(0) => {
                r.regular = !r.regular;
                if !r.fit.constrain(&mut self.work, r.regular) {
                    r.regular = !r.regular;
                }
            }
            Some(1) => {
                r.original = !r.original;
                r.fit.invalidate(&mut self.work);
            }
            Some(2) => self.discard_shape(),
            Some(3) => self.apply_review(),
            _ if !hit(card, x, y) => self.discard_shape(),
            _ => {}
        }
    }

    pub(super) unsafe fn shape_overlay(&self, dc: HDC) {
        use paint::{boxy, label};
        let Some(r) = self.shapes.preview.as_ref() else {
            return;
        };
        let live = r.fit.live();
        let (card, buttons) = self.shape_panel(live);
        let dark = self.painter();
        let (panel, field, ink, accent, on_accent) = if dark {
            (0x323335, 0x4c4d50, 0xe6e7eb, 0x72cfde, 0x202b32)
        } else {
            (0xf2f3f8, 0xe1e4ee, 0x22283a, 0x554fd0, 0xffffff)
        };
        let l = self.work.lang();
        let kind = if r.showing_original() {
            l.text("原筆跡", "元の線", "Original")
        } else {
            r.fit.kind().title(l)
        };
        let caption = if live {
            format!(
                "{}   ·   {}",
                kind,
                l.text(
                    "抬筆套用　Esc 保留原筆跡",
                    "離して確定　Esc で元の線",
                    "Lift to apply · Esc keeps original"
                )
            )
        } else {
            format!(
                "{}   ·   {}",
                kind,
                l.text(
                    "Enter 確定　Esc 取消",
                    "Enter 確定　Esc 取消",
                    "Enter applies · Esc cancels"
                )
            )
        };
        let width = card.right - card.left;
        boxy(
            dc,
            rect(
                card.left - 1,
                card.top - 1,
                width + 2,
                card.bottom - card.top + 2,
            ),
            0x25272a,
            7,
        );
        boxy(dc, card, panel, 6);
        label(
            dc,
            rect(card.left + 4, card.top + 1, width - 8, 26),
            &caption,
            ink,
            12,
            true,
            true,
        );
        let regular = match r.fit.kind() {
            FitKind::Line => "15°",
            FitKind::Ellipse | FitKind::Circle => FitKind::Circle.title(l),
            FitKind::Triangle | FitKind::Equilateral => {
                l.text("正三角形", "正三角形", "Equilateral")
            }
            _ => FitKind::Square.title(l),
        };
        if live {
            let hint = format!(
                "Shift {}    ·    {}",
                regular,
                l.text(
                    "空白鍵比對　續畫取消",
                    "Space で比較　続けて描くと解除",
                    "Space compares · Draw on to cancel"
                )
            );
            label(
                dc,
                rect(card.left + 4, card.top + 23, width - 8, 23),
                &hint,
                ink,
                12,
                false,
                true,
            );
        } else {
            let names = [
                regular,
                l.text("原筆跡", "元の線", "Original"),
                l.text("取消", "取消", "Cancel"),
                l.text("確定", "確定", "Apply"),
            ];
            let selected = [r.fit.regular(), r.showing_original(), false, true];
            for (i, b) in buttons.into_iter().enumerate() {
                boxy(dc, b, if selected[i] { accent } else { field }, 4);
                label(
                    dc,
                    b,
                    names[i],
                    if selected[i] { on_accent } else { ink },
                    12,
                    i == 3,
                    true,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line() -> App {
        let mut a =
            App::init(std::env::temp_dir().join(format!("irism-shape-{}", blank().doc().id())));
        a.work = Studio::new(Engine::new(256, 256, 1).unwrap());
        a.screen.resize(256 * 256 * 4, 255);
        assert!(!a.work.prefs.hold_to_shape);
        assert!(a.shape_command("stroke.hold"));
        let p = |i: usize| {
            let t = i as f32 / 80.;
            Sample::new(
                26. + 190. * t,
                60. + 31. * t + 3.7 * (std::f32::consts::TAU * 2. * t).sin(),
                0.5 + 0.4 * t,
            )
        };
        assert!(a.work.begin(p(0), false, None));
        a.drag = Drag::Draw;
        a.shape_start(26., 60.);
        for i in 1..=80 {
            let q = p(i);
            a.work.update(q);
            a.shape_motion(q.x, q.y);
        }
        a
    }

    #[test]
    fn pause_needs_a_rendered_preview_and_resuming_the_line_keeps_the_original() {
        for resume in [false, true] {
            let mut a = line();
            let p = a.shapes.pause.as_ref().unwrap();
            let (start, x, y) = (p.since, p.x, p.y);
            assert!(!a.shape_tick(start + HOLD_MS - 1, false));
            assert!(a.shape_tick(start + HOLD_MS, false));
            if resume {
                a.render_stroke_preview().unwrap();
                a.shape_motion(x + 8., y);
                assert!(!a.shapes.reviewing());
            }
            let original = a.work.doc().rgba(false);
            a.finish(false);
            assert_eq!(a.work.doc().rgba(false), original);
            assert_eq!(a.work.e.history_position(), (1, 1));
        }
    }

    #[test]
    fn hold_and_shortcut_allow_comparison_and_commit() {
        for live in [false, true] {
            let mut a = line();
            let original = a.work.doc().rgba(false);
            if live {
                assert!(a.shape_tick(u64::MAX, false));
            } else {
                a.finish(false);
                let id = a.work.prefs.shortcut("CTRL+SHIFT+H").unwrap();
                assert_eq!(id, "stroke.fit");
                unsafe {
                    a.invoke(null_mut(), &id);
                }
            }
            assert!(a.shapes.reviewing());
            assert!(a.shape_key(VK_SPACE, true));
            a.render_stroke_preview().unwrap();
            let before = a.screen.clone();
            assert!(a.shape_key(VK_SPACE, false));
            a.render_stroke_preview().unwrap();
            assert_ne!(a.screen, before);
            if live {
                a.finish(false);
            } else {
                assert!(a.shape_key(VK_RETURN, true));
            }
            assert!(!a.shapes.reviewing());
            assert_eq!(a.work.e.history_position(), (2, 2));
            assert!(a.work.e.undo());
            assert_eq!(a.work.doc().rgba(false), original);
        }
    }
}
