//! The same rectangles drive hit tests and the native overlay at any DPI.
use super::*;
use crate::paint::{boxy, label, line};

struct Strip {
    card: RECT,
    summary: Option<RECT>,
    buttons: Vec<(RECT, &'static str)>,
}

impl App {
    fn liquify_strip(&self) -> Strip {
        let area = self.view_area();
        let width = (area.right - area.left - 12).clamp(182, 442);
        let x = (area.left + area.right - width) / 2;
        let show_summary = self.liquify.as_ref().is_some_and(|ui| {
            ui.session.channel_counts() != [1, 0]
                || self.work.doc().current().mask
                || ui.session.limit_hit()
        });
        let h = if show_summary { 114 } else { 92 };
        let y = if self.liquify.as_ref().is_some_and(|v| v.bottom) {
            area.bottom - h - 7
        } else {
            area.top + 7
        };
        let inner = width - 12;
        let mut buttons = vec![];
        let mut row = |index: i32, items: &[(&'static str, i32)]| {
            let mut x0 = x + 6;
            let mut total = 0;
            for &(id, pct) in items {
                total += pct;
                let right = x + 6 + inner * total / 100;
                buttons.push((rect(x0, y + 6 + index * 28, right - x0 - 2, 24), id));
                x0 = right;
            }
        };
        row(
            0,
            &[
                ("menu.liquify", 42),
                ("liquify.pressure", 26),
                ("liquify.before", 23),
                ("liquify.move", 9),
            ],
        );
        row(1, &[("size", 50), ("power", 50)]);
        row(
            2,
            &[
                ("undo", 11),
                ("redo", 11),
                ("liquify.reset", 28),
                ("liquify.cancel", 25),
                ("liquify.apply", 25),
            ],
        );
        Strip {
            card: rect(x, y, width, h),
            summary: show_summary.then(|| rect(x + 6, y + 88, inner - 2, 21)),
            buttons,
        }
    }
    pub(super) fn liquify_hit(&self, x: i32, y: i32) -> Option<(RECT, &'static str)> {
        let strip = self.liquify_strip();
        hit(strip.card, x, y).then(|| {
            strip
                .buttons
                .into_iter()
                .find(|(r, _)| hit(*r, x, y))
                .unwrap_or((strip.card, ""))
        })
    }
    pub(crate) fn liquify_cursor(&self, x: i32, y: i32) -> bool {
        hit(self.view_area(), x, y)
            && (self.drag == Drag::Liquify
                || self.drag == Drag::Idle
                    && self.liquify_hit(x, y).is_none()
                    && !pressed(VK_SPACE))
    }
    pub(crate) fn liquify_slider(&mut self, size: bool, x: i32) {
        let key = if size { "size" } else { "power" };
        let Some((r, _)) = self
            .liquify_strip()
            .buttons
            .into_iter()
            .find(|(_, k)| *k == key)
        else {
            return;
        };
        let t = ((x - r.left - 6) as f32 / (r.right - r.left - 12).max(1) as f32).clamp(0., 1.);
        if size {
            self.liquify_brush.diameter = (6. + 1018. * t * t).round();
        } else {
            self.liquify_brush.strength = (100. * t).round().max(1.) * 0.01;
        }
    }
    pub(crate) unsafe fn liquify_overlay(&self, dc: HDC) {
        let Some(ui) = &self.liquify else { return };
        let strip = self.liquify_strip();
        let l = self.work.lang();
        let dark = self.painter();
        let (panel, button, text, disabled, track, accent) = if dark {
            (0x2c2d30, 0x47484c, 0xf1f2f4, 0x929399, 0x636569, 0x45769d)
        } else {
            (0xe5e6f2, 0xffffff, 0x242740, 0x898b99, 0xbbbed1, 0x524abd)
        };
        let r = strip.card;
        boxy(
            dc,
            rect(
                r.left - 1,
                r.top - 1,
                r.right - r.left + 2,
                r.bottom - r.top + 2,
            ),
            if dark { 0x18191d } else { 0xa6a7b7 },
            9,
        );
        boxy(dc, r, panel, 8);
        if let Some(area) = strip.summary {
            let limited = ui.session.limit_hit();
            let content = if limited {
                scope::limit(l).to_string()
            } else {
                scope::summary(l, ui.session.channel_counts())
            };
            let color = if !limited {
                text
            } else if dark {
                0xffb98d
            } else {
                0x9a3321
            };
            label(dc, area, &content, color, 12, false, true);
        }
        let b = self.liquify_brush;
        for (r, id) in strip.buttons {
            if matches!(id, "size" | "power") {
                let size = id == "size";
                let short = r.right - r.left < 136;
                let (name, t) = if size {
                    let name = if short {
                        ""
                    } else {
                        l.text("筆徑　", "サイズ　", "Size  ")
                    };
                    (
                        format!("{name}{:.0} px", b.diameter),
                        ((b.diameter - 6.) / 1018.).sqrt(),
                    )
                } else {
                    let name = if short {
                        ""
                    } else {
                        l.text("力度　", "強さ　", "Strength  ")
                    };
                    (format!("{name}{:.0}%", 100. * b.strength), b.strength)
                };
                let left = r.left + 6;
                let end = r.right - 6;
                let y = r.bottom - 4;
                let tip = left + ((end - left) as f32 * t).round() as i32;
                line(dc, left, y, end, y, track, 3);
                line(dc, left, y, tip, y, if dark { 0x71bbef } else { accent }, 3);
                boxy(
                    dc,
                    rect(tip - 4, y - 4, 8, 8),
                    if dark { 0xfbfcff } else { accent },
                    8,
                );
                label(
                    dc,
                    rect(r.left, r.top - 1, r.right - r.left, 17),
                    &name,
                    text,
                    12,
                    false,
                    true,
                );
                continue;
            }
            let active = match id {
                "liquify.pressure" => b.pressure,
                "liquify.before" => ui.before,
                "liquify.apply" => !ui.session.limit_hit(),
                _ => false,
            };
            let enabled = match id {
                "undo" => ui.session.can_undo(),
                "redo" => ui.session.can_redo(),
                "liquify.reset" => ui.session.changed(),
                "liquify.apply" => !ui.session.limit_hit(),
                _ => true,
            };
            let value = match id {
                "undo" => "↶".to_owned(),
                "redo" => "↷".to_owned(),
                "liquify.move" => {
                    if ui.bottom {
                        "↑".to_owned()
                    } else {
                        "↓".to_owned()
                    }
                }
                "menu.liquify" => {
                    if r.right - r.left < 131 {
                        format!("{} ▾", title(b.mode, l))
                    } else {
                        format!(
                            "{} · {} ▾",
                            l.text("液化", "ゆがみ", "Liquify"),
                            title(b.mode, l)
                        )
                    }
                }
                _ => label_for(id, l).to_owned(),
            };
            let color = if active {
                0xffffff
            } else if enabled {
                text
            } else {
                disabled
            };
            boxy(dc, r, if active { accent } else { button }, 5);
            label(
                dc,
                r,
                &value,
                color,
                if matches!(id, "undo" | "redo") {
                    19
                } else {
                    13
                },
                active,
                true,
            );
        }
    }
}
