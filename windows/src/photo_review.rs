//! An offline selection dialog. It owns a bounded display bitmap, not the
//! source file. Only an explicit confirmation returns indices to the caller.
use super::*;
use crate::publishing::{self, Form, Panel};
use irism_core::reference::PhotoPose;
use windows_sys::Win32::UI::{
    Controls::{DRAWITEMSTRUCT, WM_MOUSELEAVE},
    Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
};
#[cfg(test)]
mod tests;

const PREVIEW: i32 = 35700;
const STATUS: i32 = PREVIEW + 1;
const ALL: i32 = PREVIEW + 2;
const CLEAR: i32 = PREVIEW + 3;
const REPLACE: i32 = PREVIEW + 4;
const PERSON: i32 = PREVIEW + 5;
const AT: u32 = WM_APP + 217;
const HOVER: u32 = WM_APP + 218;
const LEAVE: u32 = WM_APP + 219;
const LIMIT: usize = 6;
const ACTIVE: u32 = 0x6DE7F6;
const CHECK: u32 = 0xFFB052;
const BORDER: u32 = 0x162432;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub selected: Vec<usize>,
    pub replace: bool,
}

fn tr(l: Lang, s: [&'static str; 5]) -> &'static str {
    s[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}
fn invalid(l: Lang) -> String {
    tr(
        l,
        [
            "無法預覽照片或姿勢。請使用能看見肩膀與髖部的照片。",
            "无法预览照片或姿势。请使用能看见肩膀与髋部的照片。",
            "画像やポーズを表示できません。肩と腰が見える写真をお試しください。",
            "Cannot preview these poses. Try a photo with visible shoulders and hips.",
            "자세를 미리 볼 수 없어요. 어깨와 골반이 보이는 사진을 사용하세요.",
        ],
    )
    .to_owned()
}

fn form(l: Lang, people: &[PhotoPose], existing: bool, short: bool) -> Form {
    let (width, height) = if short { (392u16, 235u16) } else { (458, 282) };
    let mut f = Form::new(
        tr(
            l,
            [
                "照片姿勢",
                "照片姿势",
                "写真のポーズ",
                "Poses from photo",
                "사진 포즈",
            ],
        ),
        width,
        height,
    );
    let side = width - 129;
    f.label(-1,[10,8,width-20,13],tr(l,[
        "點選照片中的人物或按數字鍵，可複選。橘色標記的關節請手動確認。",
        "点击照片中的人物或按数字键，可多选。请手动确认橙色标记的关节。",
        "写真の人物をクリック、または数字キーで複数選択。オレンジの関節は要確認です。",
        "Click people or use number keys to select multiple poses. Check joints marked in orange.",
        "사진 속 인물이나 숫자 키로 여러 명을 선택하세요. 주황색 관절은 확인이 필요해요."
    ]));
    // SS_OWNERDRAW | SS_NOTIFY. The actual photo's pixel rectangle is
    // shared by painting and picking; letterbox bars are not targets.
    f.control(0x82, PREVIEW, 0x010d, [10, 24, side - 19, height - 76], "");
    f.label(STATUS, [side, 25, 119, 14], "");
    f.button(
        ALL,
        [side, 42, 57, 18],
        tr(l, ["全選", "全选", "全選択", "Select all", "모두 선택"]),
    );
    f.button(
        CLEAR,
        [side + 62, 42, 57, 18],
        tr(
            l,
            ["清除選取", "清除选择", "選択解除", "Clear", "선택 해제"],
        ),
    );
    for (i, p) in people.iter().enumerate() {
        let label = format!(
            "{}   ·   {:.0}%    {}  {}",
            i + 1,
            p.score * 100.,
            tr(l, ["待確認", "待确认", "要確認", "Check", "확인"]),
            p.uncertain()
        );
        f.control(
            0x80,
            PERSON + i as i32,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [side, 65 + i as u16 * 19, 119, 17],
            &label,
        );
    }
    if existing {
        f.label(
            -1,
            [side, height - 48, 119, 14],
            tr(
                l,
                [
                    "選一人可套用至現有人偶",
                    "选一人可应用于现有人偶",
                    "1 人で選択中の人形に適用可",
                    "Select one to update a figure",
                    "한 명만 기존 인물에 적용 가능",
                ],
            ),
        );
    }
    f.label(
        -1,
        [10, height - 48, side - 14, 22],
        tr(
            l,
            [
                "照片只在本機分析，不會上傳。前後深度為估計值。",
                "照片只在本机分析，不会上传。前后深度为估计值。",
                "端末内で処理し、写真は送信しません。奥行きは推定値です。",
                "Local processing only. No photo uploads. Depth is estimated.",
                "사진은 기기에서만 처리되며 업로드되지 않아요. 깊이는 추정치입니다.",
            ],
        ),
    );
    f.button(
        IDCANCEL,
        [10, height - 27, 63, 19],
        tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
    );
    if existing {
        f.button(
            REPLACE,
            [width - 262, height - 27, 128, 19],
            tr(
                l,
                [
                    "套用至選取的人偶",
                    "应用于所选人偶",
                    "選択中の人形に適用",
                    "Apply to selected figure",
                    "선택한 인물에 적용",
                ],
            ),
        );
    }
    f.button(
        IDOK,
        [width - 129, height - 27, 119, 19],
        tr(
            l,
            [
                "新增 3D 參考圖層",
                "新建 3D 参考图层",
                "3D 参照レイヤーを追加",
                "Add 3D reference layer",
                "3D 참조 레이어 추가",
            ],
        ),
    );
    f
}

struct Bitmap {
    size: [usize; 2],
    pixels: Vec<[u8; 4]>,
}
impl Bitmap {
    fn new(rgb: &[u8], size: [usize; 2]) -> Option<Self> {
        let [w, h] = size;
        if w == 0 || h == 0 || w.checked_mul(h)?.checked_mul(3)? != rgb.len() {
            return None;
        }
        let scale = (3072. / w.max(h) as f64).min(1.);
        let [dw, dh] = size.map(|n| (n as f64 * scale).round().max(1.) as usize);
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(dw * dh).ok()?;
        for y in 0..dh {
            let row = (y * h / dh) * w;
            for x in 0..dw {
                let i = (row + x * w / dw) * 3;
                pixels.push([rgb[i + 2], rgb[i + 1], rgb[i], 255]);
            }
        }
        Some(Self {
            size: [dw, dh],
            pixels,
        })
    }
    fn image(&self, r: RECT) -> RECT {
        let [w, h] = self.size;
        let scale =
            ((r.right - r.left) as f64 / w as f64).min((r.bottom - r.top) as f64 / h as f64);
        let (width, height) = (
            (w as f64 * scale).round().max(1.) as i32,
            (h as f64 * scale).round().max(1.) as i32,
        );
        rect(
            (r.left + r.right - width) / 2,
            (r.top + r.bottom - height) / 2,
            width,
            height,
        )
    }
}

type Pt = (i32, i32);
const BONES: &[(usize, usize)] = &[
    (7, 0),
    (0, 8),
    (7, 11),
    (8, 12),
    (11, 12),
    (11, 23),
    (12, 24),
    (23, 24),
    (11, 13),
    (13, 15),
    (15, 17),
    (15, 19),
    (15, 21),
    (12, 14),
    (14, 16),
    (16, 18),
    (16, 20),
    (16, 22),
    (23, 25),
    (25, 27),
    (27, 29),
    (29, 31),
    (27, 31),
    (24, 26),
    (26, 28),
    (28, 30),
    (30, 32),
    (28, 32),
];

fn point(r: RECT, p: [f32; 5]) -> Option<Pt> {
    let [x, y, ..] = p;
    if !(0.0..=1.).contains(&x) || !(0.0..=1.).contains(&y) {
        return None;
    }
    Some((
        r.left + ((r.right - r.left - 1) as f32 * x).round() as i32,
        r.top + ((r.bottom - r.top - 1) as f32 * y).round() as i32,
    ))
}
fn uncertain(person: &PhotoPose, i: usize) -> bool {
    let [_, _, _, visibility, presence] = person.points[i];
    visibility < 0.5 || presence < 0.5 || person.world[i].iter().any(|v| v.abs() > 2.)
}
fn distance(p: Pt, a: Pt, b: Pt) -> f32 {
    let (x, y) = ((p.0 - a.0) as f32, (p.1 - a.1) as f32);
    let (u, v) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
    let t = ((x * u + y * v) / (u * u + v * v).max(1.)).clamp(0., 1.);
    (x - t * u).hypot(y - t * v)
}
fn mid(a: Pt, b: Pt) -> Pt {
    ((a.0 + b.0) / 2, (a.1 + b.1) / 2)
}
struct Trace {
    points: [Option<Pt>; 33],
    badge: RECT,
    shoulders: Pt,
    hips: Pt,
    torso_radius: f32,
}
impl Trace {
    fn new(p: &PhotoPose, r: RECT, u: i32) -> Self {
        let points = p.points.map(|v| point(r, v));
        let pos = |i: usize| points[i].unwrap_or((r.left, r.top));
        let shoulders = mid(pos(11), pos(12));
        let hips = mid(pos(23), pos(24));
        let torso_radius =
            distance(pos(11), pos(12), pos(12)).max(distance(pos(23), pos(24), pos(24))) * 0.53;
        let (cx, cy) = mid(shoulders, mid(shoulders, hips));
        let span = 22 * u;
        let bx = (cx - span / 2).clamp(r.left, (r.right - span).max(r.left));
        let by = (cy - span / 2).clamp(r.top, (r.bottom - span).max(r.top));
        Self {
            points,
            badge: rect(bx, by, span, span),
            shoulders,
            hips,
            torso_radius,
        }
    }
    fn cost(&self, pt: Pt, u: i32) -> Option<f32> {
        if hit(self.badge, pt.0, pt.1) {
            return Some(-1.);
        }
        let torso = distance(pt, self.shoulders, self.hips);
        let near = BONES
            .iter()
            .filter_map(|&(a, b)| Some(distance(pt, self.points[a]?, self.points[b]?)))
            .fold(f32::INFINITY, f32::min);
        if near <= ((u * 13) as f32).max(self.torso_radius * 0.35) {
            return Some(near);
        }
        (torso <= self.torso_radius).then_some(torso)
    }
    unsafe fn draw(&self, dc: HDC, p: &PhotoPose, index: usize, u: i32, selected: bool, hot: bool) {
        let color = if selected { ACTIVE } else { 0xb5bec9 };
        let line = if selected || hot { 3 * u } else { u };
        for &(a, b) in BONES {
            if let (Some((x, y)), Some((v, w))) = (self.points[a], self.points[b]) {
                let ink = if uncertain(p, a) || uncertain(p, b) {
                    CHECK
                } else {
                    color
                };
                paint::line(dc, x, y, v, w, BORDER, line + 2 * u);
                paint::line(dc, x, y, v, w, ink, line);
            }
        }
        for (i, pt) in self.points.iter().enumerate() {
            let Some((x, y)) = *pt else {
                continue;
            };
            let low = uncertain(p, i);
            let radius = if low || matches!(i,0|11..=16|23..=28) {
                4 * u
            } else {
                2 * u
            };
            let b = rect(x - radius, y - radius, radius * 2 + 1, radius * 2 + 1);
            paint::boxy(dc, b, if low { CHECK } else { color }, 2 * radius + 1);
            paint::ring(dc, b, BORDER, u);
        }
        paint::boxy(
            dc,
            self.badge,
            if selected { ACTIVE } else { BORDER },
            8 * u,
        );
        if hot {
            paint::ring(dc, self.badge, 0xffffff, 2 * u);
        }
        paint::label(
            dc,
            self.badge,
            &(index + 1).to_string(),
            if selected { BORDER } else { 0xffffff },
            14 * u,
            true,
            true,
        );
    }
}

struct Review<'a> {
    lang: Lang,
    photo: Bitmap,
    people: &'a [PhotoPose],
    enabled: Vec<bool>,
    existing: bool,
    hot: Option<usize>,
    pressed: Option<usize>,
}
impl<'a> Review<'a> {
    fn new(
        l: Lang,
        rgb: &[u8],
        size: [usize; 2],
        people: &'a [PhotoPose],
        existing: bool,
    ) -> Result<Self, String> {
        if people.is_empty() || people.len() > LIMIT || !people.iter().all(PhotoPose::valid) {
            return Err(invalid(l));
        }
        let photo = Bitmap::new(rgb, size).ok_or_else(|| invalid(l))?;
        Ok(Self {
            lang: l,
            photo,
            people,
            enabled: (0..people.len()).map(|i| !existing || i == 0).collect(),
            existing,
            hot: None,
            pressed: None,
        })
    }
    fn choice(&self, action: i32) -> Option<Choice> {
        let selected: Vec<_> = self
            .enabled
            .iter()
            .enumerate()
            .filter_map(|(i, &b)| b.then_some(i))
            .collect();
        let replace = match action {
            IDOK if !selected.is_empty() => false,
            REPLACE if self.existing && selected.len() == 1 => true,
            _ => return None,
        };
        Some(Choice { selected, replace })
    }
    fn pick(&self, r: RECT, pt: Pt, u: i32) -> Option<usize> {
        let gate = self.photo.image(r);
        if !hit(gate, pt.0, pt.1) {
            return None;
        }
        self.people
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let trace = Trace::new(p, gate, u);
                Some((i, trace.cost(pt, u)?))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    unsafe fn draw(&self, dc: HDC, r: RECT, u: i32) {
        let saved = SaveDC(dc);
        let gate = self.photo.image(r);
        paint::fill(dc, r, 0x23262a);
        paint::dib(
            dc,
            gate,
            self.photo.size[0] as _,
            self.photo.size[1] as _,
            self.photo.pixels.as_ptr().cast(),
            true,
        );
        IntersectClipRect(dc, gate.left, gate.top, gate.right, gate.bottom);
        SetBkMode(dc, TRANSPARENT as i32);
        for selected in [false, true] {
            for (i, p) in self.people.iter().enumerate() {
                if self.enabled[i] == selected {
                    Trace::new(p, gate, u).draw(dc, p, i, u, selected, self.hot == Some(i));
                }
            }
        }
        RestoreDC(dc, saved);
    }
    unsafe fn refresh(&self, h: HWND) {
        let count = self.enabled.iter().filter(|&&v| v).count();
        let text = tr(self.lang, ["已選", "已选", "選択中", "Selected", "선택"]);
        publishing::caption(
            h,
            STATUS,
            &format!("{text}   {count} / {}", self.people.len()),
        );
        for (i, &on) in self.enabled.iter().enumerate() {
            SendDlgItemMessageW(h, PERSON + i as i32, BM_SETCHECK, on as usize, 0);
        }
        publishing::enable(h, IDOK, count > 0);
        if self.existing {
            publishing::enable(h, REPLACE, count == 1);
        }
        publishing::enable(h, CLEAR, count > 0);
        publishing::enable(h, ALL, count < self.people.len());
        InvalidateRect(GetDlgItem(h, PREVIEW), null_mut(), 0);
    }
}
fn units(dpi: u32) -> i32 {
    ((dpi.clamp(96, 384) + 48) / 96) as i32
}
unsafe extern "system" fn input(
    h: HWND,
    m: u32,
    w: WPARAM,
    p: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if m == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(input), id);
    }
    if id == PREVIEW as usize {
        match m {
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
                SendMessageW(GetParent(h), HOVER, 0, p);
            }
            WM_MOUSELEAVE => {
                SendMessageW(GetParent(h), LEAVE, 0, 0);
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                SendMessageW(GetParent(h), AT, 0, p);
                return 0;
            }
            WM_LBUTTONUP => {
                if GetCapture() == h {
                    SendMessageW(GetParent(h), AT, 1, p);
                    ReleaseCapture();
                }
                return 0;
            }
            _ => (),
        }
    }
    if m == WM_KEYDOWN && !pressed(VK_MENU) && p & (1 << 30) == 0 {
        let key = w as u16;
        let cmd = match key {
            VK_1..=VK_6 => Some(PERSON + (key - VK_1) as i32),
            VK_NUMPAD1..=VK_NUMPAD6 => Some(PERSON + (key - VK_NUMPAD1) as i32),
            VK_A if pressed(VK_CONTROL) => Some(ALL),
            _ => None,
        };
        if let Some(id) = cmd {
            SendMessageW(GetParent(h), WM_COMMAND, id as _, 0);
            return 0;
        }
    }
    DefSubclassProc(h, m, w, p)
}
impl Panel for Review<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                for id in [PREVIEW, ALL, CLEAR, IDCANCEL, IDOK, REPLACE]
                    .into_iter()
                    .chain(PERSON..PERSON + self.people.len() as i32)
                {
                    let c = GetDlgItem(h, id);
                    if !c.is_null() {
                        SetWindowSubclass(c, Some(input), id as usize, 0);
                    }
                }
                self.refresh(h);
            }
            WM_DRAWITEM if w == PREVIEW as usize && p != 0 => {
                let item = &*(p as *const DRAWITEMSTRUCT);
                self.draw(item.hDC, item.rcItem, units(GetDpiForWindow(h)));
            }
            HOVER | AT | LEAVE => {
                let c = GetDlgItem(h, PREVIEW);
                let mut r = RECT::default();
                GetClientRect(c, &mut r);
                let pt = (p as i16 as i32, (p >> 16) as i16 as i32);
                let next = if m == LEAVE {
                    None
                } else {
                    self.pick(r, pt, units(GetDpiForWindow(h)))
                };
                if self.hot != next {
                    self.hot = next;
                    InvalidateRect(c, null_mut(), 0);
                }
                if m == AT {
                    if w == 0 {
                        self.pressed = next;
                    } else if let Some(i) = self.pressed.take()
                        && Some(i) == next
                    {
                        self.enabled[i] = !self.enabled[i];
                        self.refresh(h);
                    }
                }
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND if w >> 16 == 0 => {
                let id = w as i32;
                match id {
                    IDCANCEL => {
                        EndDialog(h, 0);
                        return 1;
                    }
                    IDOK | REPLACE => {
                        if self.choice(id).is_some() {
                            EndDialog(h, id as isize);
                        }
                        return 1;
                    }
                    ALL => self.enabled.fill(true),
                    CLEAR => self.enabled.fill(false),
                    key if (PERSON..PERSON + self.people.len() as i32).contains(&key) => {
                        let i = (key - PERSON) as usize;
                        self.enabled[i] = !self.enabled[i];
                    }
                    _ => return 0,
                }
                self.refresh(h);
            }
            _ => return 0,
        }
        1
    }
}
pub(crate) unsafe fn choose(
    h: HWND,
    l: Lang,
    photo: &[u8],
    size: [usize; 2],
    people: &[PhotoPose],
    existing: bool,
) -> Result<Option<Choice>, String> {
    let mut panel = Review::new(l, photo, size, people, existing)?;
    let mut display = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let small = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut display) == 0
        || {
            let dpi = GetDpiForWindow(h).max(96) as i32;
            let r = display.rcWork;
            (r.bottom - r.top) * 96 / dpi < 685 || (r.right - r.left) * 96 / dpi < 950
        };
    let answer = form(l, people, existing, small).show(h, true, &mut panel)?;
    Ok(panel.choice(answer as i32))
}

#[cfg(test)]
pub(crate) unsafe fn draw_preview(
    dc: HDC,
    r: RECT,
    photo: &[u8],
    size: [usize; 2],
    people: &[PhotoPose],
    selected: &[usize],
) -> Result<(), String> {
    let mut panel = Review::new(Lang::Zh, photo, size, people, false)?;
    for (i, on) in panel.enabled.iter_mut().enumerate() {
        *on = selected.contains(&i);
    }
    panel.draw(
        dc,
        r,
        units(((r.bottom - r.top).max(1) as u32 / 4).min(384)),
    );
    Ok(())
}
