//! Shared tab rectangles for pointer, tablet, hover and GDI in both themes.
use super::*;
use crate::paint::{fill, label};

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub(crate) enum TabButton {
    Select(usize),
    Close(usize),
    List,
}

impl App {
    fn tab_strip(&self) -> RECT {
        let height = if self.painter() { 19 } else { 22 };
        rect(
            self.left() + 2,
            self.top() - height,
            (self.right() - self.left() - 4).max(0),
            height,
        )
    }

    fn document_buttons(&self) -> Vec<(RECT, TabButton)> {
        let mut buttons = Vec::new();
        if self.home.active || self.focus || !self.flow.tabs && self.tab_count() == 1 {
            return buttons;
        }
        let r = self.tab_strip();
        let h = r.bottom - r.top;
        let available = r.right - r.left - 24;
        if available < 40 {
            return buttons;
        }
        let n = self.tab_count();
        let visible = n.min((available / 116).max(1) as usize);
        let active = self.documents.active;
        let first = active.saturating_sub(visible / 2).min(n - visible);
        let width = (available / visible as i32).min(if n == 1 { 305 } else { 220 });
        for i in first..first + visible {
            let x = r.left + (i - first) as i32 * width;
            buttons.push((rect(x, r.top, width - 21, h), TabButton::Select(i)));
            buttons.push((rect(x + width - 21, r.top, 20, h), TabButton::Close(i)));
        }
        buttons.push((rect(r.right - 22, r.top, 22, h), TabButton::List));
        buttons
    }

    pub(crate) fn document_hit(&self, x: i32, y: i32) -> Option<(RECT, TabButton)> {
        if self.focus || !hit(self.tab_strip(), x, y) {
            return None;
        }
        self.document_buttons()
            .into_iter()
            .find(|(r, _)| hit(*r, x, y))
    }

    pub(crate) unsafe fn click_document(&mut self, h: HWND, x: i32, y: i32) -> bool {
        let Some((r, button)) = self.document_hit(x, y) else {
            return false;
        };
        match button {
            TabButton::Select(i) => self.invoke(h, &format!("tab.select.{i}")),
            TabButton::Close(i) => self.invoke(h, &format!("tab.close.{i}")),
            TabButton::List => self.show_menu(h, "documents", Some((r.left, r.bottom))),
        }
        true
    }

    pub(crate) unsafe fn paint_documents(&self, dc: HDC) {
        if !self.flow.tabs && self.tab_count() == 1 {
            return;
        }
        let dark = self.painter();
        let (bg, idle, active, hover, text, dim, accent) = if dark {
            (
                0x323335, 0x3c3d40, 0x4a4b4d, 0x56585c, 0xe3e4e6, 0xb4b6bc, 0x849ac9,
            )
        } else {
            (
                0xdde0e7, 0xeceef4, 0xfafafd, 0xe7e9f0, 0x22283a, 0x646d82, 0x554fd0,
            )
        };
        fill(dc, self.tab_strip(), bg);
        for (r, button) in self.document_buttons() {
            let over = self.hover.is_some_and(|(x, y)| hit(r, x, y));
            let selected = matches!(button, TabButton::Select(i) | TabButton::Close(i) if i == self.documents.active);
            fill(
                dc,
                r,
                if over {
                    hover
                } else if selected {
                    active
                } else {
                    idle
                },
            );
            if selected {
                fill(dc, rect(r.left, r.top, r.right - r.left, 1), accent);
            }
            match button {
                TabButton::Select(i) => {
                    let (name, dirty) = self.tab_info(i);
                    let mut title = format!("{}{name}", if dirty { "* " } else { "" });
                    if selected {
                        title.push_str(&format!(
                            "    {:.1}%",
                            self.scale() * self.dpi as f32 / 0.96
                        ));
                        if self.tab_count() == 1 {
                            let d = self.work.doc();
                            title.push_str(&format!("   ({} × {})", d.width(), d.height()));
                        }
                    }
                    label(
                        dc,
                        rect(r.left + 6, r.top, r.right - r.left - 10, r.bottom - r.top),
                        &title,
                        if selected || over { text } else { dim },
                        12,
                        false,
                        true,
                    );
                }
                TabButton::Close(_) => {
                    label(dc, r, "×", if over { text } else { dim }, 15, false, true)
                }
                TabButton::List => label(dc, r, "▾", text, 14, false, true),
            }
        }
    }
}
