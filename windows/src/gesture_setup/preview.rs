//! Standalone practice picture. No editor, document, history or brush is
//! passed to the pad. Each row starts from the same small landscape.
use super::*;
use paint::{boxy, cr, fill, label};
use style::{ACCENT, CARD, MUTED, TEXT, px};

pub(super) struct Preview {
    pub(super) drag: Option<(i32, i32)>,
    pub(super) active: bool,
    pub(super) tested: bool,
    offset: (i32, i32),
    scale: f32,
    angle: f32,
    layers: usize,
    sampled: u32,
    erased: Vec<(i32, i32, i32, i32)>,
}
impl Default for Preview {
    fn default() -> Self {
        Self {
            drag: None,
            active: false,
            tested: false,
            offset: (0, 0),
            scale: 1.,
            angle: 0.,
            layers: 2,
            sampled: ACCENT,
            erased: vec![],
        }
    }
}
impl Preview {
    pub(super) fn dial_step(&mut self, scale: f32, degrees: f32) {
        self.scale = (self.scale * scale).clamp(0.3, 3.5);
        self.angle += degrees.to_radians();
        self.tested = true;
    }
    pub(super) fn dial_readout(&self) -> String {
        format!("{:.0}%   ·   {:.1}°", self.scale * 100., self.angle.to_degrees() % 360.)
    }
    pub(super) fn key(&mut self, a: Action, delta: i32) {
        self.tested = true;
        match a {
            Action::Undo => self.layers = self.layers.saturating_sub(1),
            Action::Redo => self.layers = (self.layers + 1).min(3),
            Action::Zoom => {
                self.scale = (self.scale * 1.15f32.powf(delta as f32 / 120.)).clamp(0.3, 3.5)
            }
            _ => self.active = true,
        }
    }
    pub(super) fn wheel(&mut self, a: Action, delta: i32, horizontal: bool, pen: &Bindings) {
        self.tested = true;
        match a {
            Action::Zoom => self.scale = (self.scale * pen.wheel_zoom(delta)).clamp(0.3,3.5),
            Action::Rotate => self.angle += pen.ring_rotation(delta as f32 / 8.).to_radians(),
            Action::Pan => {
                let pos = if horizontal {
                    &mut self.offset.0
                } else {
                    &mut self.offset.1
                };
                *pos = (*pos + delta / 4).clamp(-66, 66);
            }
            _ => self.key(a, delta),
        }
    }
    pub(super) unsafe fn begin(&mut self, pad: HWND, a: Action, pt: (i32, i32)) {
        self.tested = true;
        if matches!(a, Action::Undo | Action::Redo) {
            self.key(a, 0);
            return;
        }
        self.drag = Some(pt);
        self.moveto(pad, a, pt);
    }
    pub(super) unsafe fn moveto(&mut self, pad: HWND, a: Action, (x, y): (i32, i32)) {
        let Some((u, v)) = self.drag else {
            return;
        };
        let mut r = RECT::default();
        GetClientRect(pad, &mut r);
        self.drag = Some((x, y));
        match a {
            Action::Pan => {
                let (w, h) = (r.right / 3, r.bottom / 3);
                self.offset.0 = (self.offset.0 + x - u).clamp(-w, w);
                self.offset.1 = (self.offset.1 + y - v).clamp(-h, h);
            }
            Action::Zoom => {
                self.scale = (self.scale
                    * input::drag_zoom((x - u) * 96 / GetDpiForWindow(pad).max(96) as i32))
                .clamp(0.3, 3.5)
            }
            Action::Rotate => {
                let bearing =
                    |x: i32, y: i32| ((y - r.bottom / 2) as f32).atan2((x - r.right / 2) as f32);
                self.angle += bearing(x, y) - bearing(u, v);
            }
            Action::Pick if hit(r, x, y) => {
                let dc = GetDC(pad);
                if !dc.is_null() {
                    let c = GetPixel(dc, x, y);
                    if c != u32::MAX {
                        self.sampled = cr(c);
                    }
                    ReleaseDC(pad, dc);
                }
            }
            Action::Erase if hit(r, x, y) && self.erased.len() < 1024 => {
                if (u, v) != (x, y) || self.erased.last() != Some(&(u, v, x, y)) {
                    self.erased.push((u, v, x, y));
                }
            }
            _ => (),
        }
    }
    pub(super) unsafe fn draw(
        &self,
        h: HWND,
        item: &DRAWITEMSTRUCT,
        l: Lang,
        a: Action,
        waiting: bool,
    ) {
        let r = item.rcItem;
        let dc = item.hDC;
        let saved = SaveDC(dc);
        SetBkMode(dc, TRANSPARENT as _);
        let (cx, cy) = (r.right / 2, r.bottom / 2);
        let radius = px(h, 5);
        fill(dc, r, style::BG);
        boxy(
            dc,
            r,
            if waiting || GetFocus() == item.hwndItem {
                ACCENT
            } else {
                0x51585a
            },
            radius,
        );
        let gap = if waiting { px(h, 1) } else { 1 };
        let mut inset = r;
        InflateRect(&mut inset, -gap, -gap);
        boxy(dc, inset, CARD, radius);
        IntersectClipRect(dc, gap, gap, r.right - gap, r.bottom - gap);
        let s = cy as f32 * self.scale / 55.;
        let (sin, cos) = self.angle.sin_cos();
        let to = |x: f32, y: f32| POINT {
            x: cx + self.offset.0 + (s * (x * cos - y * sin)).round() as i32,
            y: cy + self.offset.1 + (s * (x * sin + y * cos)).round() as i32,
        };
        let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let region = |points: &[(i32, i32)], color| {
            let pts = points
                .iter()
                .map(|&(x, y)| to(x as f32, y as f32))
                .collect::<Vec<_>>();
            SetDCBrushColor(dc, cr(color));
            Polygon(dc, pts.as_ptr(), pts.len() as i32);
        };
        let dot = |p: POINT, radius: i32, color| {
            SetDCBrushColor(dc, cr(color));
            Ellipse(dc, p.x - radius, p.y - radius, p.x + radius, p.y + radius);
        };
        region(&[(-76, -42), (76, -42), (76, 42), (-76, 42)], 0xffcf9c);
        if self.layers >= 1 {
            dot(to(34., -14.), (s * 15.) as i32, 0xff785d);
        }
        region(
            &[
                (-76, 14),
                (-53, -4),
                (-37, 6),
                (-5, -22),
                (32, 9),
                (47, 2),
                (76, 15),
                (76, 42),
                (-76, 42),
            ],
            0x558d90,
        );
        region(
            &[
                (-25, -5),
                (-5, -22),
                (12, -8),
                (0, -13),
                (-5, -8),
                (-9, -13),
            ],
            0xfff4da,
        );
        if self.layers >= 2 {
            region(
                &[
                    (-76, 3),
                    (-46, 16),
                    (-24, 13),
                    (4, 25),
                    (49, 9),
                    (76, 2),
                    (76, 42),
                    (-76, 42),
                ],
                0x244b54,
            );
            region(
                &[(-29, 42), (-3, 30), (9, 26), (4, 28), (-10, 38), (-8, 42)],
                0x8cdee2,
            );
        }
        if self.layers >= 3 {
            for (x, y) in [(-45, -17), (-31, -23), (-34, -12)] {
                region(
                    &[(x - 6, y - 2), (x, y), (x + 5, y - 3), (x, y + 3)],
                    0x243e49,
                );
            }
        }
        if !self.erased.is_empty() {
            let eraser = CreatePen(PS_SOLID, px(h, 8), cr(CARD));
            let prior = SelectObject(dc, eraser);
            for &(u, v, x, y) in &self.erased {
                MoveToEx(dc, u, v, null_mut());
                LineTo(dc, x + i32::from((x, y) == (u, v)), y);
            }
            SelectObject(dc, prior);
            DeleteObject(eraser);
        }
        if a == Action::Pick {
            let p = POINT {
                x: r.right - px(h, 14),
                y: r.bottom - px(h, 14),
            };
            dot(p, px(h, 8), TEXT);
            dot(p, px(h, 7), self.sampled);
        }
        SelectObject(dc, pen);
        SelectObject(dc, brush);
        let tag = rect(px(h, 4), px(h, 4), px(h, 47), px(h, 14));
        boxy(dc, tag, 0x1b2628, radius);
        let text = if waiting {
            tr(l, ["偵測中", "检测中", "検出中", "Listening", "입력 대기"])
        } else if self.tested {
            tr(l, ["已觸發", "已触发", "入力を確認", "Matched", "입력 확인"])
        } else {
            tr(l, ["試用區", "试用区", "練習エリア", "Try here", "연습 영역"])
        };
        label(
            dc,
            tag,
            text,
            if self.tested || waiting {
                ACCENT
            } else {
                MUTED
            },
            px(h, 7),
            true,
            true,
        );
        RestoreDC(dc, saved);
    }
}
