//! Imported master curve. Keep 16-bit coordinates authoritative; the five
//! existing slider values are a projection, not a second editable copy.
use super::*;
pub(super) mod channels;
use crate::migration::tr;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

const NODE: i32 = 165;
const X: i32 = 166;
const Y: i32 = 167;
pub(super) const POINTER: u32 = WM_APP + 519;
pub(super) const NUDGE: u32 = WM_APP + 520;
type Point = [u16; 2];

pub(super) fn add_graph(t: &mut Template, l: Lang) {
    let label = tr(
        l,
        [
            "拖曳總曲線節點",
            "拖动总曲线节点",
            "合成カーブの制御点をドラッグ",
            "Drag master curve points",
            "합성 곡선 제어점 드래그",
        ],
    );
    // SS_NOTIFY lets the owner-drawn static receive hit tests and pointer messages.
    t.item(
        STATIC,
        GRAPH,
        OWNER_DRAW | WS_TABSTOP | 0x0100,
        [10, 123, 142, 111],
        label,
    );
}

pub(super) fn add_fields(t: &mut Template, l: Lang) {
    t.label(
        [162, 158, 86, 14],
        tr(
            l,
            [
                "控制點 · 16 位",
                "控制点 · 16 位",
                "制御点 · 16 bit",
                "Point · 16 bit",
                "제어점 · 16비트",
            ],
        ),
    );
    t.combo(NODE, [248, 155, 124, 129]);
    t.label(
        [162, 181, 48, 14],
        tr(l, ["輸入 X", "输入 X", "入力 X", "Input X", "입력 X"]),
    );
    t.edit(X, [210, 178, 51, 16]);
    t.label(
        [268, 181, 52, 14],
        tr(l, ["輸出 Y", "输出 Y", "出力 Y", "Output Y", "출력 Y"]),
    );
    t.edit(Y, [321, 178, 51, 16]);
}

#[derive(Clone, Copy)]
struct Graph {
    left: i32,
    bottom: i32,
    width: i32,
    height: i32,
    radius: i32,
}
impl Graph {
    fn new(r: RECT) -> Self {
        let radius = ((r.right - r.left) / 54).clamp(4, 12);
        let pad = radius + 4;
        Self {
            left: r.left + pad,
            bottom: r.bottom - pad,
            width: (r.right - r.left - 2 * pad).max(1),
            height: (r.bottom - r.top - 2 * pad).max(1),
            radius,
        }
    }
    fn position(self, [x, y]: Point) -> [i32; 2] {
        let scale =
            |n: u16, length: i32| (f64::from(n) * f64::from(length) / 65535.).round() as i32;
        [
            self.left + scale(x, self.width),
            self.bottom - scale(y, self.height),
        ]
    }
}

#[derive(Clone, Copy)]
struct Drag {
    origin: [i32; 2],
    original: Point,
}

pub(super) struct Nodes {
    original: Vec<Point>,
    bank: Option<RgbCurves>,
    initial_bank: Option<RgbCurves>,
    pub(super) channel: usize,
    inserted: bool,
    points: Vec<Point>,
    selected: usize,
    drag: Option<Drag>,
    pub(super) redraw_pending: bool,
}

impl Nodes {
    pub(super) fn new(nodes: Vec<Point>) -> Option<Self> {
        if !(1..=32).contains(&nodes.len()) || nodes.windows(2).any(|pair| pair[1][0] <= pair[0][0])
        {
            return None;
        }
        Some(Self {
            selected: nodes.len() / 2,
            bank: None,
            initial_bank: None,
            channel: 0,
            inserted: false,
            original: nodes.clone(),
            points: nodes,
            drag: None,
            redraw_pending: false,
        })
    }

    fn range(&self) -> (u16, u16) {
        let lo = self
            .selected
            .checked_sub(1)
            .map_or(0, |i| self.points[i][0] + 1);
        let hi = self
            .points
            .get(self.selected + 1)
            .map_or(65535, |p| p[0] - 1);
        (lo, hi)
    }

    fn nearest(&self, g: Graph, at: [i32; 2]) -> Option<usize> {
        let radius2 = i64::from(g.radius * 3).pow(2);
        self.points
            .iter()
            .enumerate()
            .filter_map(|(i, &pt)| {
                let [x, y] = g.position(pt);
                let distance = i64::from(x - at[0]).pow(2) + i64::from(y - at[1]).pow(2);
                (distance <= radius2).then_some((distance, i != self.selected, i))
            })
            .min()
            .map(|(_, _, i)| i)
    }

    fn moved(&self, [x, y]: Point, dx: i32, dy: i32) -> Point {
        let (min, max) = self.range();
        [
            i32::from(x)
                .saturating_add(dx)
                .clamp(i32::from(min), i32::from(max)) as u16,
            i32::from(y).saturating_add(dy).clamp(0, 65535) as u16,
        ]
    }

    fn dragged(&self, g: Graph, at: [i32; 2]) -> Option<Point> {
        let drag = self.drag?;
        // Relative deltas avoid snapping an untouched axis to a display pixel.
        let step = |delta: i32, length: i32| {
            (f64::from(delta) * 65535. / f64::from(length)).round() as i32
        };
        let dx = step(at[0] - drag.origin[0], g.width);
        let dy = step(drag.origin[1] - at[1], g.height);
        Some(self.moved(drag.original, dx, dy))
    }

    pub(super) fn note(&self, l: Lang, invalid: bool) -> String {
        let hint = if invalid {
            tr(
                l,
                [
                    "請輸入範圍內的整數。",
                    "请输入范围内的整数。",
                    "範囲内の整数を入力してください。",
                    "Enter whole numbers in range.",
                    "범위 내 정수를 입력하세요.",
                ],
            )
        } else if self.points.len() == 1 {
            tr(
                l,
                [
                    "單一控制點由 Y 決定固定輸出。",
                    "单一控制点由 Y 决定固定输出。",
                    "1 点のときは Y が固定出力になります。",
                    "A single point sets a constant output Y.",
                    "제어점이 하나면 출력 Y가 고정됩니다.",
                ],
            )
        } else {
            tr(
                l,
                [
                    "拖曳控制點，方向鍵微調。",
                    "拖动控制点，方向键微调。",
                    "点をドラッグ。矢印キーで微調整。",
                    "Drag a point. Arrow keys fine-tune.",
                    "점을 끌고 방향키로 미세 조정하세요.",
                ],
            )
        };
        let (lo, hi) = self.range();
        format!("{hint}\r\nX  {lo}–{hi}     Y  0–65535")
    }

    pub(super) unsafe fn init(&self, h: HWND) {
        for i in 1..=self.points.len() {
            let label = wide(&format!("{i}  /  {}", self.points.len()));
            SendDlgItemMessageW(h, NODE, CB_ADDSTRING, 0, label.as_ptr() as isize);
        }
        SetWindowSubclass(GetDlgItem(h, GRAPH), Some(graph_proc), GRAPH as usize, 0);
    }

    unsafe fn show(&self, h: HWND) {
        let [x, y] = self.points[self.selected];
        SendDlgItemMessageW(h, NODE, CB_SETCURSEL, self.selected, 0);
        set_text(h, X, &x.to_string());
        set_text(h, Y, &y.to_string());
        InvalidateRect(GetDlgItem(h, GRAPH), null_mut(), 0);
    }
    unsafe fn input(&self, h: HWND) -> Option<Point> {
        let x = control_text(h, X).trim().parse::<u16>().ok()?;
        let y = control_text(h, Y).trim().parse::<u16>().ok()?;
        let (lo, hi) = self.range();
        (lo..=hi).contains(&x).then_some([x, y])
    }
    pub(super) unsafe fn fields_match(&self, h: HWND) -> bool {
        self.input(h) == Some(self.points[self.selected])
    }

    pub(super) unsafe fn draw(&self, d: &DRAWITEMSTRUCT, ramp: &[u8; 256]) {
        let dc = d.hDC;
        let g = Graph::new(d.rcItem);
        let top = g.bottom - g.height;
        let right = g.left + g.width;
        SelectObject(dc, GetStockObject(DC_PEN));
        SetDCPenColor(dc, 0x00555555);
        for i in 0..=4 {
            let x = g.left + g.width * i / 4;
            let y = top + g.height * i / 4;
            MoveToEx(dc, x, top, null_mut());
            LineTo(dc, x, g.bottom);
            MoveToEx(dc, g.left, y, null_mut());
            LineTo(dc, right, y);
        }
        SetDCPenColor(dc, 0x00707070);
        MoveToEx(dc, g.left, g.bottom, null_mut());
        LineTo(dc, right, top);
        let [sx, sy] = g.position(self.points[self.selected]);
        SetDCPenColor(dc, 0x007a6952);
        MoveToEx(dc, sx, top, null_mut());
        LineTo(dc, sx, g.bottom);
        MoveToEx(dc, g.left, sy, null_mut());
        LineTo(dc, right, sy);
        SetDCPenColor(
            dc,
            [0x00f2d59f, 0x006570ff, 0x008ddd84, 0x00ffa267][self.channel],
        );
        for (i, &v) in ramp.iter().enumerate() {
            let [x, y] = g.position([i as u16 * 257, u16::from(v) * 257]);
            if i == 0 {
                MoveToEx(dc, x, y, null_mut());
            } else {
                LineTo(dc, x, y);
            }
        }
        SelectObject(dc, GetStockObject(DC_BRUSH));
        for i in (0..self.points.len())
            .filter(|&i| i != self.selected)
            .chain(std::iter::once(self.selected))
        {
            let active = i == self.selected;
            let [x, y] = g.position(self.points[i]);
            let r = g.radius + i32::from(active) * 2;
            SetDCPenColor(dc, if active { 0x00ffffff } else { 0x00141617 });
            SetDCBrushColor(dc, if active { 0x0066b8ff } else { 0x00f2d59f });
            Ellipse(dc, x - r, y - r, x + r + 1, y + r + 1);
        }
        if GetFocus() == d.hwndItem {
            DrawFocusRect(dc, &d.rcItem);
        }
    }
}

pub(super) unsafe extern "system" fn graph_proc(
    child: HWND,
    m: u32,
    w: WPARAM,
    p: LPARAM,
    id: usize,
    delete_command: usize,
) -> LRESULT {
    let parent = GetParent(child);
    match m {
        WM_NCHITTEST => return HTCLIENT as isize,
        WM_GETDLGCODE => return DLGC_WANTARROWS as isize,
        WM_SETFOCUS | WM_KILLFOCUS => {
            InvalidateRect(child, null_mut(), 0);
        }
        WM_RBUTTONDOWN => {
            SendMessageW(parent, POINTER, m as usize, p);
            return 0;
        }
        WM_KEYDOWN if w as u16 == VK_DELETE => {
            SendMessageW(
                parent,
                WM_COMMAND,
                if delete_command == 0 {
                    channels::DELETE as usize
                } else {
                    delete_command
                },
                0,
            );
            return 0;
        }
        WM_LBUTTONDOWN => {
            SetFocus(child);
            SetCapture(child);
            SendMessageW(parent, POINTER, m as usize, p);
            return 0;
        }
        WM_MOUSEMOVE | WM_LBUTTONUP if GetCapture() == child => {
            SendMessageW(parent, POINTER, m as usize, p);
            if m == WM_LBUTTONUP {
                ReleaseCapture();
            }
            return 0;
        }
        WM_CANCELMODE | WM_CAPTURECHANGED => {
            SendMessageW(parent, POINTER, m as usize, 0);
            if m == WM_CANCELMODE && GetCapture() == child {
                ReleaseCapture();
            }
            return 0;
        }
        WM_KEYDOWN if matches!(w as u16, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) => {
            SendMessageW(
                parent,
                NUDGE,
                w,
                if GetKeyState(VK_SHIFT as i32) < 0 {
                    257
                } else {
                    1
                },
            );
            return 0;
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(child, Some(graph_proc), id);
        }
        _ => {}
    }
    DefSubclassProc(child, m, w, p)
}

/// Fit sparse peaks into the same graph area as the transfer curve.
pub(super) unsafe fn histogram(d: &DRAWITEMSTRUCT, bins: &[u32; 256], padded: bool) {
    let high = bins.iter().copied().max().unwrap_or(0);
    if high == 0 {
        return;
    }
    let (left, bottom, width, height) = if padded {
        let graph = Graph::new(d.rcItem);
        (graph.left, graph.bottom, graph.width + 1, graph.height)
    } else {
        let r = d.rcItem;
        (r.left, r.bottom - 1, r.right - r.left, r.bottom - r.top - 2)
    };
    if width <= 0 || height <= 0 {
        return;
    }
    let previous = SelectObject(d.hDC, GetStockObject(DC_PEN));
    SetDCPenColor(d.hDC, 0x856e59);
    for x in 0..width {
        let first = (x * 256 / width) as usize;
        let end = (((x + 1) * 256 + width - 1) / width) as usize;
        let n = bins[first..end].iter().copied().max().unwrap_or(0);
        if n == 0 {
            continue;
        }
        let span = (((n as f32 / high as f32).sqrt() * height as f32).round() as i32).max(1);
        MoveToEx(d.hDC, left + x, bottom, null_mut());
        LineTo(d.hDC, left + x, bottom - span);
    }
    SelectObject(d.hDC, previous);
}

impl ToneEditor {
    // Imported curves can expose 32 master points but only five coarse
    // sliders. Label those sliders with the actual 1-based point numbers.
    pub(super) fn quick_caption(&self, l: Lang, i: usize) -> Option<String> {
        let nodes = self.curve.as_ref()?;
        let LayerEffect::Tone(ToneAdjustment::ClipCurves(quick, n), _) = &self.effect else {
            return None;
        };
        if i >= *n as usize {
            return None;
        }
        let point = nodes.points.iter().position(|p| p[0] == quick[i][0])? + 1;
        let label = tr(l, ["點", "点", "点", "Point", "제어점"]);
        Some(format!("{label} {point} · Y / 255"))
    }

    pub(super) fn commit(&self, e: &mut Engine, l: Lang) -> bool {
        if let Some(curves) = self.curve.as_ref().and_then(Nodes::rgb) {
            return e.apply_rgb_curves(curves, l, self.opacity, self.edit);
        }
        if self.edit
            && let Some(nodes) = &self.curve
        {
            if nodes.points == nodes.original && self.opacity == self.original_opacity {
                return false;
            }
            return e.edit_clip_curve_nodes_with_opacity(&nodes.points, self.opacity);
        }
        match self.effect {
            LayerEffect::Tone(op, _) => e.apply_tone_settings(op, l, self.opacity, self.edit),
            LayerEffect::Glaze(op, _) => e.apply_glaze_settings(op, self.opacity),
        }
    }

    pub(super) unsafe fn reset_nodes(&mut self, h: HWND) {
        if let (Some(nodes), LayerEffect::Tone(ToneAdjustment::RgbCurves, preview)) =
            (&mut self.curve, &mut self.effect)
            && let Some(original) = nodes.initial_bank.clone()
        {
            nodes.load_bank(h, original, preview);
            return;
        }
        if let (Some(nodes), LayerEffect::Tone(op, preview)) = (&mut self.curve, &mut self.effect)
            && let Some(original) = preview.set_clip_curve_nodes(&nodes.original)
        {
            nodes.drag = None;
            nodes.points.clone_from(&nodes.original);
            *op = original;
            nodes.show(h);
        }
    }

    // After changing a quick slider refresh both the numeric fields and
    // the graph, while keeping every intervening point at full precision.
    pub(super) unsafe fn sync_quick_nodes(&mut self, h: HWND) {
        if let (Some(nodes), LayerEffect::Tone(op, preview)) = (&mut self.curve, &self.effect)
            && let Some(points) = preview.clip_curve_nodes_for(*op)
            && points != nodes.points
        {
            if let Some(i) = points
                .iter()
                .zip(&nodes.points)
                .position(|(new, old)| new != old)
            {
                nodes.selected = i;
            }
            nodes.points = points;
            nodes.show(h);
        }
    }

    unsafe fn change_point(&mut self, h: HWND, l: Lang, p: Point, typed: bool) {
        let (Some(nodes), LayerEffect::Tone(op, preview)) = (&mut self.curve, &mut self.effect)
        else {
            return;
        };
        if let Some(curves) = nodes.bank.as_mut() {
            if curves.move_point(nodes.channel, nodes.selected, p) {
                nodes.sync_bank(h, l, preview, false, typed);
            }
            return;
        }
        if nodes.points[nodes.selected] != p {
            let mut candidate = nodes.points.clone();
            candidate[nodes.selected] = p;
            let Some(value) = preview.set_clip_curve_nodes(&candidate) else {
                set_text(h, NOTE, &nodes.note(l, true));
                return;
            };
            *op = value;
            nodes.points = candidate;
            // Do not overwrite the opacity field or the user's partially
            // typed 16-bit entry. Reset uses the original control defaults.
            for (i, c) in value.controls(l).iter().enumerate() {
                SendDlgItemMessageW(h, BAR + i as i32, SBM_SETPOS, (c.value - c.min) as usize, 1);
                set_text(h, VALUE + i as i32, &c.value.to_string());
            }
            if !typed {
                nodes.show(h);
            }
            InvalidateRect(GetDlgItem(h, GRAPH), null_mut(), 0);
            if !nodes.redraw_pending {
                nodes.redraw_pending = SetTimer(h, 1, 32, None) != 0;
            }
        }
        set_text(h, NOTE, &nodes.note(l, false));
    }

    pub(super) unsafe fn curve_command(&mut self, h: HWND, l: Lang, id: i32, code: u32) -> bool {
        if self.channel_command(h, l, id, code) {
            return true;
        }
        let Some(nodes) = self.curve.as_ref() else {
            return false;
        };
        if matches!(id, X | Y) && code == EN_CHANGE {
            if let Some(p) = nodes.input(h) {
                self.change_point(h, l, p, true);
            } else {
                set_text(h, NOTE, &nodes.note(l, true));
            }
            return true;
        }
        if id == NODE && code == CBN_SELCHANGE {
            let next = index(h, NODE);
            if next >= nodes.points.len() || !nodes.fields_match(h) {
                SendDlgItemMessageW(h, NODE, CB_SETCURSEL, nodes.selected, 0);
                set_text(h, NOTE, &nodes.note(l, true));
                return true;
            }
            if let Some(nodes) = self.curve.as_mut() {
                nodes.selected = next;
                nodes.drag = None;
                nodes.show(h);
                set_text(h, NOTE, &nodes.note(l, false));
            }
            return true;
        }
        false
    }
    pub(super) unsafe fn curve_event(&mut self, h: HWND, l: Lang, m: u32, w: WPARAM, p: LPARAM) {
        let Some(nodes) = self.curve.as_mut() else {
            return;
        };
        if m == POINTER && matches!(w as u32, WM_CANCELMODE | WM_CAPTURECHANGED) {
            if let Some(drag) = nodes.drag.take() {
                if nodes.inserted {
                    nodes.inserted = false;
                    self.channel_command(h, l, channels::DELETE, BN_CLICKED);
                    return;
                }
                self.change_point(h, l, drag.original, false);
            }
            return;
        }
        if !nodes.fields_match(h) {
            return;
        }
        if m == NUDGE {
            let step = if p == 257 { 257 } else { 1 };
            let (dx, dy) = match w as u16 {
                VK_LEFT => (-step, 0),
                VK_RIGHT => (step, 0),
                VK_UP => (0, step),
                VK_DOWN => (0, -step),
                _ => return,
            };
            let next = nodes.moved(nodes.points[nodes.selected], dx, dy);
            self.change_point(h, l, next, false);
            return;
        }
        let mut rect = RECT::default();
        if GetClientRect(GetDlgItem(h, GRAPH), &mut rect) == 0 {
            return;
        }
        let graph = Graph::new(rect);
        let at = [p as i16 as i32, (p >> 16) as i16 as i32];
        match w as u32 {
            WM_RBUTTONDOWN if nodes.bank.is_some() => {
                if let Some(i) = nodes.nearest(graph, at) {
                    nodes.selected = i;
                    self.channel_command(h, l, channels::DELETE, BN_CLICKED);
                }
            }
            WM_LBUTTONDOWN => {
                nodes.drag = None;
                nodes.inserted = false;
                if let Some(i) = nodes.nearest(graph, at) {
                    nodes.selected = i;
                    nodes.drag = Some(Drag {
                        origin: at,
                        original: nodes.points[i],
                    });
                    nodes.show(h);
                    set_text(h, NOTE, &nodes.note(l, false));
                } else if let Some(curves) = nodes.bank.as_mut()
                    && let LayerEffect::Tone(_, preview) = &mut self.effect
                {
                    let scale = |v: i32, length: i32| {
                        (v.clamp(0, length) as f64 * 65535. / length as f64).round() as u16
                    };
                    let original = [
                        scale(at[0] - graph.left, graph.width),
                        scale(graph.bottom - at[1], graph.height),
                    ];
                    if let Some(i) = curves.insert(nodes.channel, original) {
                        nodes.selected = i;
                        nodes.drag = Some(Drag {
                            origin: at,
                            original,
                        });
                        nodes.inserted = true;
                        nodes.sync_bank(h, l, preview, true, false);
                    }
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                let point = nodes.dragged(graph, at);
                if w as u32 == WM_LBUTTONUP {
                    nodes.drag = None;
                }
                if let Some(next) = point {
                    self.change_point(h, l, next, false);
                }
            }
            _ => {}
        }
    }
}
