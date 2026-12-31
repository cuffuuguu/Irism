//! Irism gradient map. Only the dialog owns the draft stop list. Accepting
//! commits opacity, stops and interpolation as one undoable layer edit.
use super::*;
use crate::migration::tr;

const PRESET: i32 = 170;
const HEX: i32 = 171;
const PICK: i32 = 172;
const POSITION: i32 = 173;
const POS_BAR: i32 = 174;
const ADD: i32 = 175;
const REMOVE: i32 = 176;
const FLIP: i32 = 177;
const SMOOTH: i32 = 178;
const STOP: i32 = 210;

pub(super) fn swatch(id: i32) -> bool {
    (STOP..STOP + GradientMap::LIMIT as i32).contains(&id)
}

fn presets(l: Lang) -> [(&'static str, GradientMap); 5] {
    let ramp = |values: &[(u8, Rgb)]| GradientMap::new(values, false).unwrap();
    [
        (
            tr(l, ["夕暮", "黄昏", "夕暮れ", "Dusk", "노을"]),
            GradientMap::DEFAULT,
        ),
        (
            tr(l, ["月光", "月光", "月明かり", "Moonlight", "달빛"]),
            ramp(&[
                (0, [11, 15, 40]),
                (96, [50, 74, 130]),
                (190, [135, 185, 212]),
                (255, [252, 246, 220]),
            ]),
        ),
        (
            tr(l, ["琥珀", "琥珀", "琥珀", "Amber", "호박색"]),
            ramp(&[
                (0, [33, 19, 32]),
                (85, [114, 57, 42]),
                (160, [216, 138, 74]),
                (212, [246, 207, 115]),
                (255, [255, 252, 234]),
            ]),
        ),
        (
            tr(l, ["青瓷", "青瓷", "青磁", "Celadon", "청자"]),
            ramp(&[
                (0, [14, 43, 49]),
                (122, [74, 154, 144]),
                (255, [255, 241, 209]),
            ]),
        ),
        (
            tr(l, ["黑白", "黑白", "モノクロ", "Black and white", "흑백"]),
            ramp(&[(0, [0; 3]), (255, [255; 3])]),
        ),
    ]
}

pub(super) fn fields(t: &mut Template, l: Lang) {
    t.item(
        STATIC,
        GRAPH,
        OWNER_DRAW | WS_TABSTOP | 0x0100,
        [10, 149, 142, 32],
        tr(
            l,
            [
                "在色帶上新增或拖曳色標",
                "在色带上添加或拖动色标",
                "グラデーションの分岐点を追加・移動",
                "Add or drag gradient stops",
                "그라데이션 색상 추가 및 이동",
            ],
        ),
    );
    t.label(
        [162, 36, 64, 15],
        tr(
            l,
            ["漸層", "渐变", "グラデーション", "Gradient", "그라데이션"],
        ),
    );
    t.combo(PRESET, [229, 33, 143, 124]);
    for i in 0..GradientMap::LIMIT {
        t.item(
            0x80,
            STOP + i as i32,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            [162 + 26 * (i as u16 % 8), 57 + 22 * (i as u16 / 8), 25, 20],
            "",
        );
    }
    t.label(
        [162, 107, 61, 14],
        tr(
            l,
            [
                "色碼 HEX",
                "色值 HEX",
                "カラー HEX",
                "Hex colour",
                "색상 HEX",
            ],
        ),
    );
    t.edit(HEX, [229, 104, 70, 16]);
    t.button(
        PICK,
        [303, 103, 69, 18],
        tr(l, ["選色…", "选色…", "色を選択…", "Pick…", "색상 선택…"]),
    );
    t.label(
        [162, 132, 65, 14],
        tr(
            l,
            [
                "位置 0–255",
                "位置 0–255",
                "位置 0–255",
                "Position 0–255",
                "위치 0–255",
            ],
        ),
    );
    t.item(
        0x84,
        POS_BAR,
        WS_TABSTOP | SBS_HORZ as u32,
        [229, 132, 99, 12],
        "",
    );
    t.edit(POSITION, [334, 129, 38, 16]);
    t.button(
        ADD,
        [162, 153, 67, 19],
        tr(
            l,
            ["新增色標", "添加色标", "色を追加", "Add stop", "색상 추가"],
        ),
    );
    t.button(
        REMOVE,
        [233, 153, 67, 19],
        tr(
            l,
            ["移除色標", "移除色标", "色を削除", "Remove", "색상 삭제"],
        ),
    );
    t.button(
        FLIP,
        [304, 153, 68, 19],
        tr(l, ["反轉", "反转", "反転", "Reverse", "반전"]),
    );
    t.check(
        SMOOTH,
        [162, 178, 210, 16],
        tr(
            l,
            [
                "平滑過渡",
                "平滑过渡",
                "滑らかに補間",
                "Smooth transitions",
                "부드러운 전환",
            ],
        ),
    );
}

fn colorref([r, g, b]: Rgb) -> u32 {
    u32::from_le_bytes([r, g, b, 0])
}
fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}
fn parse(raw: &str) -> Option<Rgb> {
    let s = raw.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    if s.len() != 6 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

pub(super) struct Editor {
    initial: GradientMap,
    pub(super) map: GradientMap,
    selected: usize,
    drag: Option<(GradientMap, usize)>,
    lang: Lang,
}

impl Editor {
    pub(super) fn new(map: GradientMap, lang: Lang) -> Self {
        Self {
            initial: map,
            map,
            selected: map.stops().len() / 2,
            drag: None,
            lang,
        }
    }
    fn limits(&self) -> Option<(u8, u8)> {
        let stops = self.map.stops();
        let i = self.selected;
        if i == 0 || i + 1 >= stops.len() {
            return None;
        }
        Some((stops[i - 1].0 + 1, stops[i + 1].0 - 1))
    }
    pub(super) fn note(&self, l: Lang) -> String {
        if let Some((a, b)) = self.limits() {
            let label = tr(
                l,
                [
                    "可移動範圍",
                    "可移动范围",
                    "移動できる範囲",
                    "Position range",
                    "이동 범위",
                ],
            );
            format!("{label}  {a} – {b}")
        } else {
            tr(
                l,
                [
                    "端點可換色，位置固定。",
                    "端点可换色，位置固定。",
                    "両端は色のみ変更できます。",
                    "End stops have a fixed position.",
                    "양 끝은 색상만 바꿀 수 있습니다.",
                ],
            )
            .into()
        }
    }
    fn add_slot(&self) -> Option<(usize, u8)> {
        let stops = self.map.stops();
        if stops.len() == GradientMap::LIMIT {
            return None;
        }
        // Prefer the interval right of the selected stop. If full, split
        // the widest remaining interval rather than introducing a duplicate.
        let (i, pair) = stops
            .windows(2)
            .enumerate()
            .filter(|(_, p)| p[1].0 - p[0].0 > 1)
            .max_by_key(|(i, p)| (*i == self.selected, p[1].0 - p[0].0))?;
        Some((i + 1, pair[0].0 + (pair[1].0 - pair[0].0) / 2))
    }
    unsafe fn invalidate(&self, h: HWND) {
        for id in (STOP..STOP + GradientMap::LIMIT as i32).chain([GRAPH]) {
            let child = GetDlgItem(h, id);
            if !child.is_null() {
                InvalidateRect(child, null_mut(), 0);
            }
        }
    }
    pub(super) unsafe fn load(&mut self, h: HWND, map: GradientMap) {
        self.map = map;
        self.selected = map.stops().len() / 2;
        self.sync(h);
    }
    unsafe fn sync(&self, h: HWND) {
        let stops = self.map.stops();
        let (pos, c) = stops[self.selected];
        for i in 0..GradientMap::LIMIT {
            let child = GetDlgItem(h, STOP + i as i32);
            if let Some((x, rgb)) = stops.get(i) {
                set_text(h, STOP + i as i32, &format!("{} · {}", hex(*rgb), x));
                ShowWindow(child, SW_SHOWNA);
            } else {
                ShowWindow(child, SW_HIDE);
            }
        }
        set_text(h, HEX, &hex(c));
        set_text(h, POSITION, &pos.to_string());
        check(h, SMOOTH, self.map.smooth());
        let interior = self.limits().is_some();
        for id in [POSITION, POS_BAR, REMOVE] {
            EnableWindow(GetDlgItem(h, id), i32::from(interior));
        }
        EnableWindow(GetDlgItem(h, ADD), i32::from(self.add_slot().is_some()));
        SendDlgItemMessageW(h, POS_BAR, SBM_SETRANGE, 0, 255);
        SendDlgItemMessageW(h, POS_BAR, SBM_SETPOS, pos as usize, 1);
        self.show_preset(h);
        self.invalidate(h);
    }
    unsafe fn show_preset(&self, h: HWND) {
        let slot = presets(self.lang)
            .iter()
            .position(|(_, m)| *m == self.map)
            .map_or(0, |i| i + 1);
        SendDlgItemMessageW(h, PRESET, CB_SETCURSEL, slot, 0);
    }
    pub(super) unsafe fn reset(&mut self, h: HWND) {
        self.drag = None;
        windows_sys::Win32::UI::Shell::SetWindowSubclass(
            GetDlgItem(h, GRAPH),
            Some(curve::graph_proc),
            GRAPH as usize,
            REMOVE as usize,
        );
        self.map = self.initial;
        self.selected = self.map.stops().len() / 2;
        let mut names = vec![tr(
            self.lang,
            ["自訂", "自定义", "カスタム", "Custom", "사용자 지정"],
        )];
        names.extend(presets(self.lang).map(|p| p.0));
        SendDlgItemMessageW(h, PRESET, CB_RESETCONTENT, 0, 0);
        combo(h, PRESET, &names, 0);
        self.sync(h);
    }
    pub(super) unsafe fn read(&mut self, h: HWND, l: Lang) -> bool {
        let Some(rgb) = parse(&control_text(h, HEX)) else {
            set_text(
                h,
                NOTE,
                tr(
                    l,
                    [
                        "請輸入六位色碼，例如 #FFCC88。",
                        "请输入六位色值，例如 #FFCC88。",
                        "6桁の色を入力してください（例 #FFCC88）。",
                        "Enter a hex colour such as #FFCC88.",
                        "#FFCC88처럼 여섯 자리를 입력하세요.",
                    ],
                ),
            );
            return false;
        };
        let updated = control_text(h, POSITION)
            .trim()
            .parse::<u8>()
            .ok()
            .and_then(|v| self.map.replace(self.selected, v, rgb));
        let Some(map) = updated else {
            set_text(h, NOTE, &self.note(l));
            return false;
        };
        self.map = map.with_smoothing(checked(h, SMOOTH));
        SendDlgItemMessageW(
            h,
            POS_BAR,
            SBM_SETPOS,
            self.map.stops()[self.selected].0 as usize,
            1,
        );
        self.show_preset(h);
        set_text(
            h,
            STOP + self.selected as i32,
            &format!("{} · {}", hex(rgb), self.map.stops()[self.selected].0),
        );
        self.invalidate(h);
        true
    }
    unsafe fn pick(&mut self, h: HWND) {
        let (pos, color) = self.map.stops()[self.selected];
        let mut palette = [0xffffff; 16];
        for (v, (_, c)) in palette.iter_mut().zip(self.map.stops()) {
            *v = colorref(*c);
        }
        let mut dlg = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: h,
            rgbResult: colorref(color),
            lpCustColors: palette.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN,
            ..Default::default()
        };
        if ChooseColorW(&mut dlg) != 0 {
            let [r, g, b, _] = dlg.rgbResult.to_le_bytes();
            self.map = self.map.replace(self.selected, pos, [r, g, b]).unwrap();
        }
    }
    pub(super) unsafe fn draw(&self, d: &DRAWITEMSTRUCT) -> bool {
        let dc = d.hDC;
        let r = d.rcItem;
        let id = d.CtlID as i32;
        if swatch(id) {
            let i = (id - STOP) as usize;
            if let Some((pos, c)) = self.map.stops().get(i).copied() {
                SetDCBrushColor(
                    dc,
                    if i == self.selected {
                        0x65dfff
                    } else {
                        0x323232
                    },
                );
                FillRect(dc, &r, GetStockObject(DC_BRUSH));
                let mut inner = r;
                InflateRect(&mut inner, -3, -3);
                SetDCBrushColor(dc, colorref(c));
                FillRect(dc, &inner, GetStockObject(DC_BRUSH));
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, if grey(c) > 135 { 0 } else { 0xffffff });
                let mut label = wide(&pos.to_string());
                DrawTextW(
                    dc,
                    label.as_mut_ptr(),
                    -1,
                    &mut inner,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                if d.itemState & 0x10 != 0 {
                    DrawFocusRect(dc, &inner);
                }
            }
            return true;
        }
        if id != GRAPH {
            return false;
        }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        SetDCBrushColor(dc, 0x00373737);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        let ramp = self.map.ramp();
        SelectObject(dc, GetStockObject(DC_PEN));
        for x in 0..w {
            let i = (x * 255 / (w - 1).max(1)) as usize;
            SetDCPenColor(dc, colorref(ramp[i]));
            MoveToEx(dc, r.left + x, r.top, null_mut());
            LineTo(dc, r.left + x, r.bottom - h / 4);
        }
        for (i, (v, _)) in self.map.stops().iter().enumerate() {
            let x = r.left + i32::from(*v) * (w - 1) / 255;
            SetDCPenColor(
                dc,
                if i == self.selected {
                    0x65dfff
                } else {
                    0xffffff
                },
            );
            for n in 0..(h / 4).max(1) {
                let y = r.bottom - h / 4 + n;
                MoveToEx(dc, (x - n / 2).max(r.left), y, null_mut());
                LineTo(dc, (x + n / 2 + 1).min(r.right), y);
            }
        }
        true
    }
}

impl ToneEditor {
    pub(super) unsafe fn gradient_scroll(&self, h: HWND, w: WPARAM, bar: HWND) -> bool {
        if GetDlgCtrlID(bar) != POS_BAR {
            return false;
        }
        let Some(g) = &self.gradient else {
            return false;
        };
        let Some((a, b)) = g.limits() else {
            return true;
        };
        let current = g.map.stops()[g.selected].0 as i32;
        let value = match w as u16 as i32 {
            SB_LINELEFT => current - 1,
            SB_LINERIGHT => current + 1,
            SB_PAGELEFT => current - 16,
            SB_PAGERIGHT => current + 16,
            SB_LEFT => 0,
            SB_RIGHT => 255,
            SB_THUMBTRACK | SB_THUMBPOSITION => ((w >> 16) & 0xffff) as i32,
            _ => return true,
        }
        .clamp(i32::from(a), i32::from(b));
        set_text(h, POSITION, &value.to_string());
        true
    }

    pub(super) unsafe fn gradient_command(&mut self, h: HWND, l: Lang, id: i32, code: u32) -> bool {
        let Some(g) = &mut self.gradient else {
            return false;
        };
        if id == PRESET && code == CBN_SELCHANGE {
            if let Some(i) = index(h, PRESET).checked_sub(1)
                && let Some((_, map)) = presets(l).get(i)
            {
                g.map = *map;
                g.selected = map.stops().len() / 2;
            }
            g.sync(h);
        } else if code == BN_CLICKED && (swatch(id) || matches!(id, PICK | ADD | REMOVE | FLIP)) {
            if !g.read(h, l) {
                return true;
            }
            match id {
                PICK => g.pick(h),
                ADD => {
                    if let Some((idx, x)) = g.add_slot() {
                        let colour = g.map.ramp()[x as usize];
                        g.map = g.map.insert(x, colour).unwrap();
                        g.selected = idx;
                    }
                }
                REMOVE => {
                    if let Some(new) = g.map.remove(g.selected) {
                        g.map = new;
                        g.selected = g.selected.min(new.stops().len() - 1);
                    }
                }
                FLIP => {
                    g.map = g.map.reverse();
                    g.selected = g.map.stops().len() - 1 - g.selected;
                }
                _ => {
                    let i = (id - STOP) as usize;
                    if i < g.map.stops().len() {
                        g.selected = i;
                    }
                }
            }
            g.sync(h);
        } else if !(matches!(id, HEX | POSITION) && code == EN_CHANGE
            || id == SMOOTH && code == BN_CLICKED)
        {
            return false;
        }
        if self.read(h, l) {
            SetTimer(h, 1, 35, None);
        }
        true
    }
}

// Reuse the curve graph's capture/keyboard bridge. A capture loss rolls back
// only this gesture, including a stop inserted by the initial press.
impl ToneEditor {
    pub(super) unsafe fn gradient_pointer(
        &mut self,
        h: HWND,
        l: Lang,
        m: u32,
        w: WPARAM,
        p: LPARAM,
    ) {
        let Some(g) = self.gradient.as_mut() else {
            return;
        };
        let mut r = RECT::default();
        if GetClientRect(GetDlgItem(h, GRAPH), &mut r) == 0 || r.right < 2 {
            return;
        }
        let x = (p as i16 as i32).clamp(0, r.right - 1);
        let pos = ((x * 255 + (r.right - 1) / 2) / (r.right - 1)) as u8;
        if m == curve::NUDGE {
            let delta = match w as u16 {
                VK_LEFT | VK_DOWN => -1,
                VK_RIGHT | VK_UP => 1,
                _ => return,
            } * if p > 1 { 10 } else { 1 };
            if let Some((lo, hi)) = g.limits() {
                let (current, colour) = g.map.stops()[g.selected];
                g.map = g
                    .map
                    .replace(
                        g.selected,
                        current.saturating_add_signed(delta).clamp(lo, hi),
                        colour,
                    )
                    .unwrap();
            }
        } else {
            match w as u32 {
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                    let nearby = g
                        .map
                        .stops()
                        .iter()
                        .enumerate()
                        .map(|(i, s)| (x.abs_diff((i32::from(s.0) * (r.right - 1) + 127) / 255), i))
                        .min()
                        .filter(|v| v.0 <= 6);
                    if w as u32 == WM_RBUTTONDOWN {
                        if let Some((_, i)) = nearby
                            && let Some(map) = g.map.remove(i)
                        {
                            g.map = map;
                            g.selected = i.min(map.stops().len() - 1);
                        } else {
                            return;
                        }
                    } else {
                        g.drag = Some((g.map, g.selected));
                        if let Some((_, i)) = nearby {
                            g.selected = i;
                        } else if let Some(next) = g.map.insert(pos, g.map.ramp()[pos as usize]) {
                            g.map = next;
                            g.selected = next.stops().partition_point(|v| v.0 < pos);
                        } else {
                            g.drag = None;
                            return;
                        }
                    }
                }
                WM_MOUSEMOVE | WM_LBUTTONUP => {
                    if g.drag.is_none() {
                        return;
                    }
                    if w as u32 == WM_LBUTTONUP {
                        g.drag = None;
                    }
                    if let Some((lo, hi)) = g.limits() {
                        let (old, colour) = g.map.stops()[g.selected];
                        let next = pos.clamp(lo, hi);
                        if old == next {
                            return;
                        }
                        g.map = g.map.replace(g.selected, next, colour).unwrap();
                    }
                }
                WM_CANCELMODE | WM_CAPTURECHANGED => {
                    let Some((original, index)) = g.drag.take() else {
                        return;
                    };
                    g.map = original;
                    g.selected = index;
                }
                _ => return,
            }
        }
        g.sync(h);
        if self.read(h, l) {
            SetTimer(h, 1, 32, None);
        }
    }
}
