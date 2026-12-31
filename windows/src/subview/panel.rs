use super::*;
use crate::icons::icon;
use crate::paint::{
    dark::{ACTIVE, DIM, INK, SELECT},
    fill, label,
};
use Action::*;

const MATTE: u32 = 0x282a2d;
const TOOL: u32 = 0x383a3e;
const HOT: u32 = 0x4a4e53;

fn body(p: RECT) -> RECT {
    rect(
        p.left + 5,
        p.top + 25,
        (p.right - p.left - 10).max(1),
        (p.bottom - p.top - 31).max(1),
    )
}
fn expanded(r: RECT) -> bool {
    r.bottom - r.top >= 120
}
pub(crate) fn view_area(p: RECT) -> RECT {
    let mut r = body(p);
    r.bottom -= if expanded(r) { 46 } else { 23 };
    r.top += 24;
    r
}
impl App {
    pub(crate) fn subview_elements(&self, panel: RECT, v: &mut Vec<Element>) {
        let r = body(panel);
        let x = r.left;
        let w = r.right - r.left;
        let mut button = |area, action| v.push((area, Click::Color(action)));
        let u = (w / 6).clamp(15, 26);
        let header = |left, width| rect(left, r.top, width, 21);
        let load = if self.colors.subview.job.is_some() {
            Control::SubView(Cancel)
        } else {
            Control::Load
        };
        if self.colors.reference.is_none() {
            button(header(x, w), load);
        } else {
            button(header(x, u - 2), load);
            button(header(x + u, u - 2), Control::SubView(Prev));
            button(header(x + 2 * u, w - 4 * u - 2), Control::SubView(List));
            button(header(r.right - 2 * u, u - 2), Control::SubView(Next));
            button(header(r.right - u, u), Control::Remove);
        }
        button(view_area(panel), Control::View);
        let mut row = |y, actions: [Control; 5]| {
            for (col, action) in actions.into_iter().enumerate() {
                let mut b = colors_panel::cell(rect(x, y, w, 21), col as i32, 0, 5, 1);
                if col < 4 {
                    b.right -= 2;
                }
                button(b, action);
            }
        };
        if expanded(r) {
            row(
                r.bottom - 44,
                [Left, Upright, Right, FlipX, FlipY].map(Control::SubView),
            );
        }
        row(
            r.bottom - 21,
            [
                Control::Pan,
                Control::Sample,
                Control::Zoom(false),
                Control::Zoom(true),
                Control::Fit,
            ],
        );
    }

    pub(crate) unsafe fn paint_subview(&self, dc: HDC, r: RECT, control: Control, over: bool) {
        let l = self.work.lang();
        let Some(deck) = &self.colors.reference else {
            let loading = self.colors.subview.job.is_some();
            if control == Control::View {
                fill(dc, r, MATTE);
                let title = if loading {
                    super::loading(l)
                } else {
                    tr(
                        l,
                        [
                            "拖入圖片或按此加入",
                            "拖入图片或点击添加",
                            "ドロップまたはクリック",
                            "Drop images or click",
                            "끌어 놓거나 클릭",
                        ],
                    )
                };
                if r.bottom - r.top > 86 {
                    let mut top = r;
                    top.bottom -= 29;
                    icon(
                        dc,
                        top,
                        "file.open",
                        if over { ACTIVE } else { DIM },
                        MATTE,
                        27,
                    );
                    let mut bottom = r;
                    bottom.top += 29;
                    label(dc, bottom, title, DIM, 12, false, true);
                } else {
                    label(dc, r, title, DIM, 11, false, true);
                }
            } else {
                let enabled = matches!(control, Control::Load | Control::SubView(Cancel));
                fill(dc, r, if enabled && over { HOT } else { TOOL });
                if enabled {
                    label(dc, r, tooltip(l, control).0, INK, 12, false, true);
                }
            }
            return;
        };
        let pic = deck.current();
        let view = pic.view;
        if control == Control::View {
            deck.draw(dc, r);
            return;
        }
        let w = r.right - r.left;
        let enabled = deck.pages.len() > 1 || !matches!(control, Control::SubView(Prev | Next));
        let active = match control {
            Control::SubView(FlipX) => view.flip[0],
            Control::SubView(FlipY) => view.flip[1],
            _ => false,
        };
        let bg = if active {
            SELECT
        } else if over && enabled {
            HOT
        } else {
            TOOL
        };
        let ink = if active {
            ACTIVE
        } else if enabled {
            INK
        } else {
            0x848890
        };
        fill(dc, r, bg);
        let glyph = |id: &str| icon(dc, r, id, ink, bg, 16);
        let text = |s: &str, n: i32| label(dc, r, s, ink, n, false, true);
        match control {
            Control::Load => glyph("file.open"),
            Control::Remove => glyph("layer.remove"),
            Control::SubView(Prev) => text("‹", 20),
            Control::SubView(Next) => text("›", 20),
            Control::SubView(Cancel) => text("×", 18),
            Control::SubView(List) => {
                let count = format!("{}/{}", deck.index + 1, deck.pages.len());
                let area = view_area(self.dock().area(Pane::SubView));
                let mut points = [
                    POINT {
                        x: area.left,
                        y: area.top,
                    },
                    POINT {
                        x: area.right,
                        y: area.top,
                    },
                ];
                LPtoDP(dc, points.as_mut_ptr(), 2);
                let zoom = pic.project(area).scale * (points[1].x - points[0].x) as f32
                    / (area.right - area.left).max(1) as f32;
                let title = if w >= 160 {
                    format!("{count}  ·  {:.0}%  ·  {}", zoom * 100., pic.name)
                } else if w >= 105 {
                    format!("{count}   {:.0}%", zoom * 100.)
                } else {
                    count
                };
                let mut title_area = r;
                if w >= 48 {
                    title_area.right -= 14;
                    icon(dc, rect(r.right - 15, r.top, 15, 21), "arrow", ink, bg, 14);
                }
                label(
                    dc,
                    title_area,
                    &title,
                    ink,
                    if w < 65 { 10 } else { 12 },
                    false,
                    true,
                );
            }
            Control::SubView(Left) => text("−5°", 12),
            Control::SubView(Right) => text("+5°", 12),
            Control::SubView(Upright) => {
                text(&format!("{}°", view.angle), if w < 38 { 10 } else { 12 })
            }
            Control::SubView(FlipX) => glyph("view.flip"),
            Control::SubView(FlipY) => text("↕", 18),
            _ => {}
        }
    }

    pub(super) unsafe fn subview_menu(&mut self, h: HWND) {
        let Some(deck) = self.colors.reference.as_ref() else {
            return;
        };
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let l = self.work.lang();
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let view = deck.current().view;
        let controls = [Earlier, Later, Left, Right, Upright, FlipX, FlipY, Reset];
        for (i, k) in controls.iter().copied().enumerate() {
            if i == 2 || i == 7 {
                AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
            }
            let flag = match k {
                Earlier if deck.index == 0 => MF_GRAYED,
                Later if deck.index + 1 == deck.pages.len() => MF_GRAYED,
                FlipX if view.flip[0] => MF_CHECKED,
                FlipY if view.flip[1] => MF_CHECKED,
                _ => MF_STRING,
            };
            AppendMenuW(
                menu,
                flag,
                i + 1,
                wide(tooltip(l, Control::SubView(k)).0).as_ptr(),
            );
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
        for (i, image) in deck.pages.iter().enumerate() {
            let mark = if i == deck.index { MF_CHECKED } else { 0 };
            let name: String = image
                .name
                .chars()
                .filter(|c| !c.is_control())
                .take(65)
                .collect();
            let title = format!("{}   {}", i + 1, name.replace('&', "&&"));
            AppendMenuW(menu, MF_STRING | mark, 100 + i, wide(&title).as_ptr());
        }
        let owner = self.aux[Pane::SubView as usize];
        let item = menu_skin::track(if owner.is_null() { h } else { owner }, menu, cursor);
        if item >= 100 {
            if let Some(deck) = &mut self.colors.reference {
                deck.select((item - 100) as usize);
            }
        } else if item > 0
            && let Some(k) = controls.get(item as usize - 1)
        {
            self.subview_action(h, Control::SubView(*k));
        }
    }
}
