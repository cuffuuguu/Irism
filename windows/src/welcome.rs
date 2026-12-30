//! A document-free home. Recent items are strings from the local history;
//! no artwork, metadata probes or thumbnail decodes run as the window opens.
use super::*;
use paint::{boxy, fill, label};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;

#[derive(Default)]
pub(super) struct Home {
    pub(super) active: bool,
    pub(super) first_visit: bool,
    focus: usize,
    hot: Option<usize>,
    armed: Option<usize>,
    first: usize,
}

const ACTIONS: [&str; 5] = [
    "file.new",
    "file.open",
    migration::COMMAND,
    "menu.recovery",
    "menu.preferences",
];
const RECENT: usize = ACTIONS.len();
fn tr(lang: Lang, s: [&'static str; 5]) -> &'static str {
    s[match lang {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}
fn action_name(lang: Lang, i: usize) -> &'static str {
    match i {
        0 => tr(
            lang,
            [
                "新建作品",
                "新建作品",
                "新規作成",
                "New document",
                "새 작품",
            ],
        ),
        1 => tr(
            lang,
            [
                "開啟檔案",
                "打开文件",
                "ファイルを開く",
                "Open file",
                "파일 열기",
            ],
        ),
        2 => tr(
            lang,
            [
                "匯入 CSP 筆刷與設定",
                "导入 CSP 笔刷与设置",
                "CSP のブラシと設定を読み込む",
                "Import CSP brushes and settings",
                "CSP 브러시와 설정 가져오기",
            ],
        ),
        3 => tr(
            lang,
            [
                "開啟復原副本",
                "打开恢复副本",
                "復元用のコピーを開く",
                "Recover a document",
                "복구 사본 열기",
            ],
        ),
        _ => tr(
            lang,
            [
                "環境設定",
                "环境设置",
                "環境設定",
                "Preferences",
                "환경 설정",
            ],
        ),
    }
}

struct Layout {
    x: i32,
    y: i32,
    width: i32,
    rows: usize,
}
impl Layout {
    fn new(w: i32, h: i32) -> Self {
        let width = (w - 92).clamp(655, 1060);
        let rows = ((h - 200) / 46).clamp(5, 12) as usize;
        Self {
            x: (w - width) / 2,
            y: ((h - rows as i32 * 46 - 115) / 3).max(18),
            width,
            rows,
        }
    }
    fn button(&self, i: usize, first: usize) -> RECT {
        if i < RECENT {
            rect(
                self.x,
                self.y + 94 + i as i32 * 53 + if i >= 2 { 18 } else { 0 },
                276,
                45,
            )
        } else {
            rect(
                self.x + 336,
                self.y + 94 + (i - RECENT - first) as i32 * 46,
                self.width - 336,
                44,
            )
        }
    }
}
impl App {
    fn home_layout(&self) -> Layout {
        Layout::new(self.w, self.h)
    }
    fn home_rows(&self) -> impl Iterator<Item = (usize, RECT)> {
        let layout = self.home_layout();
        let first = self
            .home
            .first
            .min(self.documents.recent.len().saturating_sub(layout.rows));
        (0..RECENT)
            .chain(RECENT + first..RECENT + (first + layout.rows).min(self.documents.recent.len()))
            .map(move |i| (i, layout.button(i, first)))
    }
    fn home_hit(&self, l: LPARAM) -> Option<usize> {
        let (x, y) = self.xy(l);
        self.home_rows()
            .find(|(_, b)| hit(*b, x, y))
            .map(|(i, _)| i)
    }
    fn home_focus(&mut self, index: usize) {
        self.home.focus = index.min(RECENT + self.documents.recent.len() - 1);
        if self.home.focus >= RECENT {
            let row = self.home.focus - RECENT;
            self.home.first = self
                .home
                .first
                .clamp((row + 1).saturating_sub(self.home_layout().rows), row);
        }
        self.home.hot = None;
    }
    unsafe fn home_activate(&mut self, h: HWND, index: usize) {
        self.home_focus(index);
        self.home.armed = None;
        let key = ACTIONS
            .get(index)
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("recent.open.{}", index - RECENT));
        if key == migration::COMMAND && self.home.first_visit {
            self.home.first_visit = false;
            let dir = self.session.parent().unwrap_or(Path::new("")).to_owned();
            migration::welcome(self, h, &dir, false);
            self.reload_subtools();
        } else if let Some(menu) = key.strip_prefix("menu.") {
            let b = self.home_layout().button(index, 0);
            self.show_menu(h, menu, Some((b.left, b.bottom)));
        } else {
            self.invoke(h, &key);
        }
        if !self.home.active {
            self.sync_palettes();
        }
        InvalidateRect(h, null_mut(), 0);
    }
    pub(super) unsafe fn home_message(
        &mut self,
        h: HWND,
        m: u32,
        w: WPARAM,
        l: LPARAM,
    ) -> Option<LRESULT> {
        match m {
            WM_PAINT => self.paint_home(h),
            WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
                SetCursor(LoadCursorW(
                    null_mut(),
                    if self.home.hot.is_some() {
                        IDC_HAND
                    } else {
                        IDC_ARROW
                    },
                ));
                return Some(1);
            }
            WM_TIMER => {
                if self.save_due {
                    self.remember();
                }
                self.poll_subtools();
            }
            WM_MOUSEMOVE => {
                let hot = self.home_hit(l);
                if self.home.hot != hot {
                    self.home.hot = hot;
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                    InvalidateRect(h, null_mut(), 0);
                }
            }
            WM_MOUSELEAVE | WM_CANCELMODE | WM_CAPTURECHANGED => {
                self.home.hot = None;
                self.home.armed = None;
                InvalidateRect(h, null_mut(), 0);
            }
            WM_LBUTTONDOWN => {
                self.home.armed = self.home_hit(l);
                if let Some(i) = self.home.armed {
                    self.home_focus(i);
                    SetCapture(h);
                    InvalidateRect(h, null_mut(), 0);
                }
            }
            WM_LBUTTONUP => {
                let armed = self.home.armed.take();
                if GetCapture() == h {
                    ReleaseCapture();
                }
                if let Some(i) = armed
                    && self.home_hit(l) == Some(i)
                {
                    self.home_activate(h, i);
                }
            }
            WM_MOUSEWHEEL => {
                let delta = (w >> 16) as i16;
                let max = self
                    .documents
                    .recent
                    .len()
                    .saturating_sub(self.home_layout().rows);
                self.home.first = self
                    .home
                    .first
                    .saturating_add_signed(-delta.signum() as isize)
                    .min(max);
                self.home.hot = None;
                InvalidateRect(h, null_mut(), 0);
            }
            WM_KEYDOWN => {
                let key = w as u16;
                let len = RECENT + self.documents.recent.len();
                let pos = self.home.focus;
                if pressed(VK_CONTROL) {
                    if l & (1 << 30) != 0 {
                        return Some(0);
                    }
                    match key {
                        VK_N => self.home_activate(h, 0),
                        VK_O => self.home_activate(h, 1),
                        VK_K => self.home_activate(h, 4),
                        VK_Q => {
                            PostMessageW(h, WM_CLOSE, 0, 0);
                        }
                        _ => (),
                    }
                } else {
                    match key {
                        VK_UP | VK_TAB if key == VK_UP || pressed(VK_SHIFT) => {
                            self.home_focus((pos + len - 1) % len)
                        }
                        VK_TAB | VK_DOWN => self.home_focus((pos + 1) % len),
                        VK_RIGHT if len > RECENT => self.home_focus(RECENT + self.home.first),
                        VK_LEFT | VK_HOME => self.home_focus(0),
                        VK_END => self.home_focus(len - 1),
                        VK_RETURN | VK_SPACE if l & (1 << 30) == 0 => self.home_activate(h, pos),
                        _ => (),
                    }
                }
                InvalidateRect(h, null_mut(), 0);
            }
            tablet::PACKET => {
                if let Some(tab) = &self.tablet {
                    let _ = tab.read(w, l);
                }
            }
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_SYSKEYDOWN => {
                // DefWindowProc promotes the primary pen to a single mouse
                // click on Home, and retains the system window shortcuts.
                return Some(DefWindowProcW(h, m, w, l));
            }
            WM_RBUTTONDOWN
            | WM_MBUTTONDOWN
            | WM_MBUTTONUP
            | WM_KEYUP
            | WM_SYSKEYUP
            | tablet::PROXIMITY => (),
            _ => return None,
        }
        Some(0)
    }
    unsafe fn paint_home(&mut self, h: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let screen = BeginPaint(h, &mut ps);
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        if self.tip.frame.as_ref().is_none_or(|f| f.w != r.right || f.h != r.bottom) {
            self.tip.frame = pointer_preview::Frame::allocate(screen, r.right, r.bottom);
        }
        self.tip.old = None;
        let dc = self.tip.frame.as_ref().map_or(screen, |f| f.dc);
        let state = SaveDC(dc);
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExtEx(dc, 96, 96, null_mut());
        SetViewportExtEx(dc, self.dpi, self.dpi, null_mut());
        SetBkMode(dc, TRANSPARENT as i32);
        self.draw_home(dc);
        RestoreDC(dc, state);
        if self.tip.frame.is_some() {
            BitBlt(screen, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
        }
        EndPaint(h, &ps);
    }
    unsafe fn draw_home(&self, dc: HDC) {
        let l = self.work.lang();
        let dark = self.painter();
        crate::menu_skin::set_theme(dark);
        let (base, ink, soft, rule, panel, over, accent, contrast) = if dark {
            (
                0x242629, 0xf1f3f6, 0xabb4c0, 0x3d4146, 0x323539, 0x414951, 0x86d8ed, 0x182a36,
            )
        } else {
            (
                0xf6f7fa, 0x172236, 0x536375, 0xd8dee7, 0xe8edf3, 0xd5e4f3, 0x235791, 0xffffff,
            )
        };
        fill(dc, rect(0, 0, self.w + 2, self.h + 2), base);
        let layout = self.home_layout();
        let (x, y) = (layout.x, layout.y);
        let mark = LoadIconW(
            GetModuleHandleW(null_mut()),
            std::ptr::without_provenance::<u16>(1),
        );
        DrawIconEx(dc, x, y + 4, mark, 48, 48, 0, null_mut(), DI_NORMAL);
        label(dc, rect(x + 63, y, 200, 54), "Irism", ink, 34, true, false);
        let rx = x + 336;
        let rw = layout.width - 336;
        let count = self.documents.recent.len();
        let title = tr(
            l,
            [
                "最近使用的檔案",
                "最近使用的文件",
                "最近使ったファイル",
                "Recent files",
                "최근 파일",
            ],
        );
        label(
            dc,
            rect(rx, y + 16, rw - 105, 36),
            title,
            ink,
            20,
            true,
            false,
        );
        if count > layout.rows {
            let start = self.home.first.min(count - layout.rows);
            label(
                dc,
                rect(rx + rw - 96, y + 16, 96, 36),
                &format!("{}–{} / {}", start + 1, start + layout.rows, count),
                soft,
                13,
                false,
                true,
            );
        }
        fill(dc, rect(x, y + 71, layout.width, 1), rule);
        if count == 0 {
            label(
                dc,
                rect(rx, y + 102, rw, 32),
                tr(
                    l,
                    [
                        "開啟或儲存的作品將顯示在這裡。",
                        "打开或保存的作品将显示在这里。",
                        "開いた作品や保存した作品がここに表示されます。",
                        "Documents you open or save will appear here.",
                        "열거나 저장한 작품이 여기에 표시됩니다.",
                    ],
                ),
                soft,
                15,
                false,
                false,
            );
            label(
                dc,
                rect(rx, y + 144, rw, 28),
                "IRSP    ·    CLIP    ·    PSD    ·    Procreate    ·    PNG",
                soft,
                12,
                false,
                false,
            );
        }
        for (i, b) in self.home_rows() {
            let hot = self.home.hot == Some(i);
            let selected = self.home.focus == i;
            let bg = if i == 0 {
                accent
            } else if hot || selected {
                over
            } else if i < RECENT {
                panel
            } else {
                base
            };
            let fg = if i == 0 { contrast } else { ink };
            boxy(dc, b, bg, 8);
            if selected || hot {
                fill(
                    dc,
                    rect(b.left + 3, b.top + 10, 3, 24),
                    if i == 0 { contrast } else { accent },
                );
            }
            if i < RECENT {
                let key = ["Ctrl+N", "Ctrl+O", "", "", "Ctrl+K"][i];
                let icon = [
                    "file.new",
                    "file.open",
                    "brush.library",
                    "copy",
                    "brush.options",
                ][i];
                icons::icon(dc, rect(x + 9, b.top + 7, 30, 30), icon, fg, bg, 20);
                label(
                    dc,
                    rect(x + 44, b.top, if key.is_empty() { 222 } else { 155 }, 45),
                    action_name(l, i),
                    fg,
                    14,
                    true,
                    false,
                );
                label(
                    dc,
                    rect(b.right - 70, b.top, 64, 45),
                    key,
                    if i == 0 { contrast } else { soft },
                    13,
                    false,
                    true,
                );
            } else {
                let path = &self.documents.recent[i - RECENT];
                let title = path.file_name().unwrap_or_default().to_string_lossy();
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_uppercase();
                label(
                    dc,
                    rect(rx + 14, b.top, rw - 120, 44),
                    &title,
                    fg,
                    15,
                    false,
                    false,
                );
                label(
                    dc,
                    rect(b.right - 101, b.top, 98, 44),
                    &ext,
                    soft,
                    12,
                    true,
                    true,
                );
                fill(dc, rect(rx, b.bottom, rw, 1), rule);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_keyboard_and_pen_targets_agree_across_themes_scales_and_languages() {
        let mut a = App::init_workspace(
            std::env::temp_dir().join(format!("irism-home-{}", blank().doc().id())),
            Engine::new(1, 1, 1).unwrap(),
        );
        a.prepare_launch();
        assert!(a.home.active);
        assert_eq!(a.home_rows().count(), RECENT);
        for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
            for i in 0..RECENT {
                assert!(!action_name(l, i).is_empty());
            }
        }
        // There is no file access when laying out a recent-file row.
        a.documents.recent = (0..12)
            .map(|n| PathBuf::from(format!("work-{n}.irsp")))
            .collect();
        for (w, h) in [(860, 570), (1150, 760), (1920, 1040)] {
            a.w = w;
            a.h = h;
            for dpi in [96, 144, 192] {
                a.dpi = dpi;
                for dark in [true, false] {
                    a.work.prefs.painter = dark;
                    for i in 0..RECENT + a.documents.recent.len() {
                        a.home_focus(i);
                        let (_, r) = a.home_rows().find(|(k, _)| *k == i).unwrap();
                        assert!(r.left >= 0 && r.right <= w && r.top >= 0 && r.bottom <= h);
                        let x = (r.left + r.right) * dpi / 192;
                        let y = (r.top + r.bottom) * dpi / 192;
                        assert_eq!(a.home_hit((x | y << 16) as isize), Some(i));
                    }
                }
            }
        }
    }
}
