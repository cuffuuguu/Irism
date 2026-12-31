//! Pixel coordinates throughout. The floating preview never touches the live engine.
use super::*;
use paint::{dib, fill};
use publishing::{Form, Panel, caption, enable, value};
const W: i32 = 301;
const H: i32 = 302;
const X: i32 = 303;
const Y: i32 = 304;
const DPI: i32 = 305;
const LOCK: i32 = 306;
const FILTER: i32 = 307;
const SUMMARY: i32 = 308;
const RESET: i32 = 309;
const RATIO: i32 = 310;
const PIXELS: i32 = 311;
const ANCHOR: i32 = 320;

#[derive(Clone, Copy, PartialEq, Debug)]
struct Frame {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
impl Frame {
    fn valid(self) -> bool {
        self.w > 0
            && self.h > 0
            && self.w <= MAX_DIM as i32
            && self.h <= MAX_DIM as i32
            && self.w as i64 * self.h as i64 <= MAX_PIXELS as i64
            && self.x.unsigned_abs() <= MAX_DIM as u32
            && self.y.unsigned_abs() <= MAX_DIM as u32
    }
    fn at(self, idx: i32) -> (i32, i32) {
        (
            self.x + self.w * (idx % 3) / 2,
            self.y + self.h * (idx / 3) / 2,
        )
    }
    fn aligned(self, base: Frame, idx: i32) -> Self {
        Self {
            x: (base.w - self.w) * (idx % 3) / 2,
            y: (base.h - self.h) * (idx / 3) / 2,
            ..self
        }
    }
}
#[derive(Clone, Copy)]
struct Projection {
    ox: f64,
    oy: f64,
    z: f64,
}
impl Projection {
    fn new(r: RECT, f: Frame, b: Frame) -> Self {
        let x0 = f.x.min(0);
        let y0 = f.y.min(0);
        let w = (f.x + f.w).max(b.w) - x0;
        let h = (f.y + f.h).max(b.h) - y0;
        let z =
            0.78 * ((r.right - r.left) as f64 / w as f64).min((r.bottom - r.top) as f64 / h as f64);
        Self {
            ox: (r.left + r.right) as f64 / 2. - (x0 as f64 + w as f64 / 2.) * z,
            oy: (r.top + r.bottom) as f64 / 2. - (y0 as f64 + h as f64 / 2.) * z,
            z,
        }
    }
    fn pt(self, (x, y): (i32, i32)) -> (i32, i32) {
        (
            (self.ox + x as f64 * self.z).round() as i32,
            (self.oy + y as f64 * self.z).round() as i32,
        )
    }
}
#[derive(Clone, Copy)]
struct Grip {
    start: (i32, i32),
    id: i32,
    frame: Frame,
    map: Projection,
}
struct Resize {
    l: Lang,
    scale: bool,
    base: Frame,
    frame: Frame,
    dpi: u16,
    base_dpi: u16,
    lock: bool,
    filter: TransformFilter,
    fixed: bool,
    anchor: i32,
    drag: Option<Grip>,
    img: (usize, usize, Vec<u8>),
    valid: bool,
}
impl Resize {
    fn new(d: &Snapshot, l: Lang, scale: bool) -> Self {
        let base = Frame {
            x: 0,
            y: 0,
            w: d.width() as i32,
            h: d.height() as i32,
        };
        let mut img = d.framing_preview(1072);
        let _ = spectrum::ColourSpace::new(d).paint_display(&mut img.2);
        Self {
            l,
            scale,
            base,
            frame: base,
            base_dpi: d.settings().dpi,
            dpi: d.settings().dpi,
            lock: scale,
            filter: TransformFilter::Bilinear,
            fixed: false,
            anchor: 4,
            drag: None,
            img,
            valid: true,
        }
    }
    fn title(&self) -> &'static str {
        if self.scale {
            self.l.text(
                "變更影像解析度",
                "画像解像度を変更",
                "Change image resolution",
            )
        } else {
            self.l.text(
                "變更畫布尺寸",
                "キャンバスサイズを変更",
                "Change canvas size",
            )
        }
    }
    fn form(&self) -> Form {
        let l = self.l;
        let mut f = Form::new(self.title(), 440, 263);
        f.label(
            350,
            [289, 10, 143, 14],
            &format!(
                "{}  ×  {} px   ·   {} dpi",
                self.base.w, self.base.h, self.base_dpi
            ),
        );
        for (id, y, t) in [
            (W, 29, l.text("寬度", "幅", "Width")),
            (H, 51, l.text("高度", "高さ", "Height")),
        ] {
            f.label(id + 100, [289, y + 2, 48, 14], t);
            f.edit(id, [340, y, 65, 17], "");
            f.label(id + 110, [410, y + 2, 20, 14], "px");
        }
        f.button(LOCK, [289, 73, 141, 18], "");
        if self.scale {
            f.label(
                354,
                [289, 98, 50, 14],
                l.text("倍率 %", "倍率 %", "Scale %"),
            );
            f.edit(RATIO, [340, 95, 88, 17], "");
            f.label(355, [289, 120, 48, 14], "DPI");
            f.edit(DPI, [340, 117, 88, 17], "");
            f.button(PIXELS, [289, 139, 141, 18], "");
            f.control(
                0x85,
                FILTER,
                WS_GROUP | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                [289, 161, 141, 96],
                "",
            );
        } else {
            f.label(
                356,
                [289, 99, 68, 16],
                l.text("基準點", "基準位置", "Anchor"),
            );
            for i in 0..9 {
                f.button(
                    ANCHOR + i,
                    [356 + (i % 3 * 24) as u16, 94 + (i / 3 * 18) as u16, 23, 17],
                    "",
                );
            }
            f.label(
                357,
                [289, 155, 50, 14],
                l.text("位移 X", "移動 X", "Offset X"),
            );
            f.edit(X, [340, 152, 88, 17], "");
            f.label(
                358,
                [289, 176, 50, 14],
                l.text("位移 Y", "移動 Y", "Offset Y"),
            );
            f.edit(Y, [340, 173, 88, 17], "");
        }
        f.label(SUMMARY, [289, 195, 141, 33], "");
        f.label(
            359,
            [9, 235, 273, 25],
            if self.scale {
                l.text(
                    "拖曳邊框縮放影像，按住 Shift 保持比例。",
                    "枠をドラッグして拡大縮小。Shift で比率固定。",
                    "Drag a handle to resize. Shift preserves aspect.",
                )
            } else {
                l.text(
                    "拖曳邊角調整畫布，框內拖曳移動範圍。暗區將裁去。",
                    "枠でサイズ変更、内側で移動。暗い部分は切り取られます。",
                    "Drag edges or corners. Drag inside to move. Shaded areas will be cropped.",
                )
            },
        );
        f.button(
            RESET,
            [289, 233, 42, 20],
            l.text("重置", "リセット", "Reset"),
        );
        f.button(
            IDCANCEL,
            [335, 233, 45, 20],
            l.text("取消", "取消", "Cancel"),
        );
        f.button(IDOK, [384, 233, 46, 20], l.text("確定", "決定", "OK"));
        f
    }
    fn ratio(&self, f: &mut Frame, by_height: bool) {
        if by_height {
            f.w = (f.h as f64 * self.base.w as f64 / self.base.h as f64)
                .round()
                .max(1.) as i32
        } else {
            f.h = (f.w as f64 * self.base.h as f64 / self.base.w as f64)
                .round()
                .max(1.) as i32
        }
    }
    fn input(&mut self, id: i32, v: i32) {
        let b = self.base;
        let mut f = self.frame;
        match id {
            W | H if (1..=MAX_DIM as i32).contains(&v) => {
                if id == W {
                    f.w = v
                } else {
                    f.h = v
                }
                if self.lock {
                    self.ratio(&mut f, id == H);
                }
                f = f.aligned(b, self.anchor);
            }
            X | Y if v.unsigned_abs() <= MAX_DIM as u32 => {
                if id == X {
                    f.x = -v
                } else {
                    f.y = -v
                }
            }
            DPI if (1..=9600).contains(&v) => {
                self.dpi = v as u16;
                if !self.fixed {
                    let t = v as f64 / self.base_dpi.max(1) as f64;
                    f.w = (b.w as f64 * t).round().max(1.) as i32;
                    f.h = (b.h as f64 * t).round().max(1.) as i32;
                    if !f.valid() {
                        self.valid = false;
                        return;
                    }
                    f = f.aligned(b, 4);
                }
            }
            RATIO if (1..=100000).contains(&v) => {
                f.w = (b.w as f64 * v as f64 / 100.).round().max(1.) as i32;
                self.ratio(&mut f, false);
                if !f.valid() {
                    self.valid = false;
                    return;
                }
                f = f.aligned(b, 4);
            }
            _ => {
                self.valid = false;
                return;
            }
        }
        self.valid = f.valid();
        if self.valid {
            self.frame = f;
        }
    }
    fn map(&self, r: RECT) -> Projection {
        self.drag
            .map_or_else(|| Projection::new(r, self.frame, self.base), |g| g.map)
    }
    fn locate(&self, r: RECT, pt: (i32, i32)) -> Option<i32> {
        if !hit(r, pt.0, pt.1) || self.fixed {
            return None;
        }
        let m = self.map(r);
        let pad = ((r.right - r.left) / 52).clamp(8, 32);
        let mut best = None;
        let mut best_d = 2 * pad * pad + 1;
        for i in 0..9 {
            if i == 4 {
                continue;
            }
            let (x, y) = m.pt(self.frame.at(i));
            let (dx, dy) = (pt.0 - x, pt.1 - y);
            if dx.abs() <= pad && dy.abs() <= pad && dx * dx + dy * dy < best_d {
                best = Some(i);
                best_d = dx * dx + dy * dy;
            }
        }
        let (x, y) = m.pt(self.frame.at(0));
        let (u, v) = m.pt(self.frame.at(8));
        best.or_else(|| {
            (!self.scale && (x..u).contains(&pt.0) && (y..v).contains(&pt.1)).then_some(4)
        })
    }
    fn slide(&mut self, pt: (i32, i32), shift: bool) {
        let Some(g) = self.drag else { return };
        let mut f = g.frame;
        let (dx, dy) = (
            ((pt.0 - g.start.0) as f64 / g.map.z)
                .round()
                .clamp(-300000., 300000.) as i32,
            ((pt.1 - g.start.1) as f64 / g.map.z)
                .round()
                .clamp(-300000., 300000.) as i32,
        );
        if g.id == 4 {
            f.x += dx;
            f.y += dy;
        } else {
            let (kx, ky) = (g.id % 3 - 1, g.id / 3 - 1);
            f.w = (f.w + kx * dx).max(1);
            f.h = (f.h + ky * dy).max(1);
            if self.lock || shift {
                let vertical = kx == 0
                    || ky != 0
                        && (dy as i64 * g.frame.w as i64).abs()
                            > (dx as i64 * g.frame.h as i64).abs();
                self.ratio(&mut f, vertical);
            }
            if !f.valid() {
                return;
            }
            f.x += (g.frame.w - f.w) * (1 - kx) / 2;
            f.y += (g.frame.h - f.h) * (1 - ky) / 2;
        }
        if f.valid() {
            self.frame = f;
            self.valid = true;
        }
    }
    fn args(&self) -> String {
        let f = self.frame;
        if self.scale {
            format!("{} {} {} {}", f.w, f.h, self.filter as u8, self.dpi)
        } else {
            format!("{} {} {} {}", f.w, f.h, -f.x, -f.y)
        }
    }
    fn changed(&self) -> bool {
        self.valid
            && (self.dpi != self.base_dpi
                || self.frame.w != self.base.w
                || self.frame.h != self.base.h
                || !self.scale && self.frame != self.base)
    }
}
unsafe fn area(h: HWND) -> RECT {
    let mut r = RECT {
        left: 8,
        top: 8,
        right: 280,
        bottom: 226,
    };
    MapDialogRect(h, &mut r);
    r
}
impl Resize {
    unsafe fn sync(&self, h: HWND, editing: i32) {
        let f = self.frame;
        for (id, v) in [
            (W, f.w),
            (H, f.h),
            (X, -f.x),
            (Y, -f.y),
            (DPI, self.dpi as i32),
            (
                RATIO,
                (f.w as f64 * 100. / self.base.w as f64).round() as i32,
            ),
        ] {
            if id != editing && !GetDlgItem(h, id).is_null() {
                caption(h, id, &v.to_string());
            }
        }
        let l = self.l;
        let option = |on: bool, t: &str| format!("{}  {t}", if on { "✓" } else { "○" });
        caption(
            h,
            LOCK,
            &option(
                self.lock,
                l.text("保持長寬比", "縦横比を固定", "Keep aspect ratio"),
            ),
        );
        if self.scale {
            caption(
                h,
                PIXELS,
                &option(
                    self.fixed,
                    l.text("固定圖元數", "ピクセル数を固定", "Keep pixel count"),
                ),
            );
            let index = TransformFilter::ALL
                .iter()
                .position(|&f| f == self.filter)
                .unwrap();
            SendDlgItemMessageW(h, FILTER, CB_SETCURSEL, index, 0);
            for k in [W, H, LOCK, RATIO, FILTER] {
                enable(h, k, !self.fixed);
            }
        } else {
            for i in 0..9 {
                caption(h, ANCHOR + i, if self.anchor == i { "●" } else { "·" });
            }
        }
        let cropped = !self.scale
            && (f.x > 0 || f.y > 0 || f.x + f.w < self.base.w || f.y + f.h < self.base.h);
        let s = if !self.valid {
            l.text(
                "請檢查尺寸、位移或解析度。",
                "数値を確認してください。",
                "Check dimensions, offset and DPI.",
            )
            .into()
        } else {
            format!(
                "{} × {} px\n{}",
                f.w,
                f.h,
                if cropped {
                    l.text(
                        "框外內容將裁去",
                        "枠の外を切り取ります",
                        "Outside area will be cropped",
                    )
                } else {
                    ""
                }
            )
        };
        caption(h, SUMMARY, &s);
        enable(h, IDOK, self.changed());
        InvalidateRect(h, &area(h), 0);
    }
    unsafe fn draw(&self, dc: HDC, r: RECT) {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            return;
        }
        let m = self.map(r);
        let f = self.frame;
        let a = if self.scale { f } else { self.base };
        let (iw, ih, src) = &self.img;
        let mut buf = vec![0x202125u32; w as usize * h as usize];
        let check = (w / 54).max(5);
        for row in 0..h {
            let y = (row as f64 + r.top as f64 + 0.5 - m.oy) / m.z;
            let v = (y - a.y as f64) / a.h as f64;
            for col in 0..w {
                let x = (col as f64 + r.left as f64 + 0.5 - m.ox) / m.z;
                let u = (x - a.x as f64) / a.w as f64;
                let inside = x >= f.x as f64
                    && x < (f.x + f.w) as f64
                    && y >= f.y as f64
                    && y < (f.y + f.h) as f64;
                let picture = (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v);
                if !inside && !picture {
                    continue;
                }
                let bg = if (col / check + row / check) % 2 == 0 {
                    229u32
                } else {
                    191
                };
                let pixel = if picture {
                    let idx = 4 * ((v * *ih as f64) as usize * *iw + (u * *iw as f64) as usize);
                    let alpha = src[idx + 3] as u32;
                    let c =
                        |k: usize| (alpha * src[idx + k] as u32 + bg * (255 - alpha) + 127) / 255;
                    c(0) << 16 | c(1) << 8 | c(2)
                } else {
                    bg * 0x010101
                };
                buf[(row * w + col) as usize] = if inside {
                    pixel
                } else {
                    (pixel & 0xfcfcfc) >> 2
                };
            }
        }
        let save = SaveDC(dc);
        IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
        dib(dc, r, w, h, buf.as_ptr().cast(), false);
        let (x, y) = m.pt(f.at(0));
        let (u, v) = m.pt(f.at(8));
        let border = 0x67dce0;
        for line in [
            rect(x, y, u - x, 2),
            rect(x, v - 1, u - x, 2),
            rect(x, y, 2, v - y),
            rect(u - 1, y, 2, v - y),
        ] {
            fill(dc, line, border);
        }
        let k = (w / 96).clamp(4, 14);
        if !self.fixed {
            for i in 0..9 {
                if i == 4 {
                    continue;
                }
                let (x, y) = m.pt(f.at(i));
                fill(
                    dc,
                    rect(x - k - 1, y - k - 1, 2 * k + 2, 2 * k + 2),
                    0x162a30,
                );
                fill(
                    dc,
                    rect(x - k, y - k, 2 * k, 2 * k),
                    if self.drag.is_some_and(|g| g.id == i) {
                        border
                    } else {
                        0xffffff
                    },
                );
            }
        }
        RestoreDC(dc, save);
    }
}
impl Panel for Resize {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, l: isize) -> isize {
        let id = (w & 65535) as i32;
        let pt = (l as i16 as i32, (l >> 16) as i16 as i32);
        match m {
            WM_INITDIALOG => {
                if self.scale {
                    for method in TransformFilter::ALL {
                        SendDlgItemMessageW(
                            h,
                            FILTER,
                            CB_ADDSTRING,
                            0,
                            wide(method.label(self.l)).as_ptr() as isize,
                        );
                    }
                }
                self.sync(h, 0);
                return 1;
            }
            WM_COMMAND if id == FILTER && w >> 16 == CBN_SELCHANGE as usize => {
                let index = SendDlgItemMessageW(h, FILTER, CB_GETCURSEL, 0, 0) as usize;
                if let Some(&method) = TransformFilter::ALL.get(index) {
                    self.filter = method;
                    self.sync(h, 0);
                }
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                self.draw(dc, area(h));
                EndPaint(h, &ps);
            }
            WM_LBUTTONDOWN => {
                let r = area(h);
                if let Some(i) = self.locate(r, pt) {
                    self.drag = Some(Grip {
                        start: pt,
                        id: i,
                        frame: self.frame,
                        map: self.map(r),
                    });
                    SetCapture(h);
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONUP if self.drag.is_some() => {
                self.slide(pt, pressed(VK_SHIFT));
                if m == WM_LBUTTONUP {
                    self.drag = None;
                    ReleaseCapture();
                }
                self.sync(h, 0);
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                if let Some(g) = self.drag.take() {
                    self.frame = g.frame;
                    self.sync(h, 0);
                }
            }
            WM_SETCURSOR => {
                let mut p = POINT::default();
                GetCursorPos(&mut p);
                ScreenToClient(h, &mut p);
                if let Some(i) = self
                    .drag
                    .map(|g| g.id)
                    .or_else(|| self.locate(area(h), (p.x, p.y)))
                {
                    let c = match i {
                        0 | 8 => IDC_SIZENWSE,
                        2 | 6 => IDC_SIZENESW,
                        1 | 7 => IDC_SIZENS,
                        3 | 5 => IDC_SIZEWE,
                        _ => IDC_SIZEALL,
                    };
                    SetCursor(LoadCursorW(null_mut(), c));
                    return 1;
                }
                return 0;
            }
            WM_COMMAND
                if w >> 16 == EN_CHANGE as usize && matches!(id, W | H | X | Y | DPI | RATIO) =>
            {
                let v = value(h, id);
                if let Ok(n) = v.trim().parse::<i32>() {
                    self.input(id, n);
                } else {
                    self.valid = false;
                }
                self.sync(h, id);
            }
            WM_COMMAND if w >> 16 == 0 => {
                match id {
                    IDOK => {
                        if self.changed() {
                            EndDialog(h, 1);
                        }
                        return 1;
                    }
                    IDCANCEL => {
                        EndDialog(h, 0);
                        return 1;
                    }
                    LOCK => self.lock ^= true,
                    PIXELS => {
                        self.fixed ^= true;
                        if self.fixed {
                            self.frame = self.base;
                        } else {
                            self.input(DPI, self.dpi as i32);
                        }
                    }
                    RESET => {
                        self.frame = self.base;
                        self.anchor = 4;
                        self.dpi = self.base_dpi;
                        self.valid = true;
                        self.lock = self.scale;
                        self.fixed = false;
                        self.filter = TransformFilter::Bilinear;
                    }
                    n if (ANCHOR..ANCHOR + 9).contains(&n) => {
                        self.anchor = n - ANCHOR;
                        self.frame = self.frame.aligned(self.base, self.anchor);
                    }
                    _ => return 0,
                }
                self.valid = self.frame.valid();
                self.sync(h, 0)
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            _ => return 0,
        }
        1
    }
}
impl App {
    pub(super) unsafe fn change_frame(&mut self, h: HWND, id: &str) -> Result<(), String> {
        let l = self.work.lang();
        if self.work.busy() || self.work.e.quick_mask() {
            return Err(l
                .text(
                    "請先結束目前的操作。",
                    "操作を終了してください。",
                    "Finish the current operation first.",
                )
                .into());
        }
        let mut dialog = Resize::new(self.work.doc(), l, id == "canvas.scale");
        if dialog.form().show(h, true, &mut dialog)? == 1 && dialog.changed() {
            let args = dialog.args();
            if !self.work.action(id, &args)? {
                return Err(l
                    .text(
                        "無法套用尺寸，請檢查畫稿大小。",
                        "サイズを変更できません。",
                        "Unable to apply these dimensions.",
                    )
                    .into());
            }
            self.flow.record(id, &args);
        }
        Ok(())
    }
}
