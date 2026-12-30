use super::*;

const UNDO: i32 = 38120;
const REDO: i32 = 38121;
const ERASE: i32 = 38122;
const SIZE: i32 = 38123;
const GUIDE: i32 = 38124;
const FIT: i32 = 38125;

fn form(l: Lang, header: &str, diameter: f32) -> Form {
    let mut f = Form::new(
        l.text("跨頁作畫", "見開き描画", "Paint across spread"),
        460,
        298,
    );
    f.label(-1, [8, 7, 444, 13], header);
    f.button(UNDO, [8, 23, 48, 17], l.text("復原", "元に戻す", "Undo"));
    f.button(REDO, [60, 23, 48, 17], l.text("重做", "やり直す", "Redo"));
    f.control(
        0x80,
        ERASE,
        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        [116, 24, 67, 15],
        l.text("橡皮擦", "消しゴム", "Eraser"),
    );
    f.edit(SIZE, [186, 23, 40, 17], &diameter.to_string());
    f.label(-1, [230, 26, 20, 13], "px");
    f.control(
        0x80,
        GUIDE,
        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        [252, 24, 107, 15],
        l.text("顯示中縫", "綴じ目を表示", "Show seam"),
    );
    f.button(
        FIT,
        [367, 23, 85, 17],
        l.text("全頁檢視", "全体表示", "Fit spread"),
    );
    f.label(
        -1,
        [8, 257, 444, 13],
        l.text(
            "滾輪縮放。原圖層受保護，拆頁時筆跡會新增至最上層。",
            "ホイールで拡大縮小。元のレイヤーを保持し、分割時に描画を最上部に追加します。",
            "Wheel to zoom. Original layers are protected. Splitting adds new paint on top.",
        ),
    );
    f.button(
        IDOK,
        [275, 273, 111, 18],
        l.text("拆頁並套用", "分割して適用", "Split and apply"),
    );
    f.button(
        IDCANCEL,
        [391, 273, 61, 18],
        l.text("取消", "キャンセル", "Cancel"),
    );
    f
}
struct Pad<'a> {
    l: Lang,
    source: &'a mut Engine,
    spread: SpreadCanvas,
    brush: Brush,
    dynamics: Dynamics,
    pixels: Vec<u8>,
    drag: Option<u32>,
    zoom: f32,
    focus: [f32; 2],
}
impl App {
    pub(crate) unsafe fn draw_spread(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        let d = self.work.doc();
        let unpaired=l.text("請從頁面管理開啟一組內頁中的任一頁。封面單頁及落單末頁無法合併。","ページ管理で見開きの本文を開いてください。単独の表紙や最終ページは結合できません。","Open either sheet of a paired spread in Manage pages. Single covers and unpaired last pages cannot be joined.");
        if d.book_spread(d.page_index()).unwrap().slots.contains(&None) {
            return Err(unpaired.into());
        }
        let Some(v) = dialogs::prompt(
            h,
            l,
            l.text(
                "內側出血 mm（無出血填 0）",
                "内側の塗り足し mm（なしは 0）",
                "Inner bleed in mm (0 for none)",
            ),
            &self.delivery_bleed_mm().to_string(),
        ) else {
            return Ok(());
        };
        let bad = l.text(
            "請檢查出血值、兩頁等高及合併畫布上限。",
            "塗り足し、左右の高さ、結合サイズの上限を確認してください。",
            "Check bleed, matching heights and combined canvas limits.",
        );
        let mm = v
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x >= 0.)
            .ok_or_else(|| bad.to_string())?;
        let bleed = (mm * d.settings().dpi as f64 / 25.4).round() as usize;
        let spread = self.work.e.join_spread(bleed).map_err(|e| {
            match e {
                SpreadError::Unpaired => unpaired,
                SpreadError::Dimensions => bad,
                SpreadError::Busy => l.text(
                    "請先結束編輯或快速遮罩。",
                    "編集またはクイックマスクを終了してください。",
                    "Finish editing or exit Quick Mask first.",
                ),
                SpreadError::Limit => l.text(
                    "圖層已滿。",
                    "レイヤー数の上限です。",
                    "Layer limit reached.",
                ),
            }
            .to_owned()
        })?;
        let [a, b] = spread.pages().map(|i| d.book_number(i).unwrap());
        let w = spread.doc().width();
        let height = spread.doc().height();
        let header = format!(
            "{}  {a}  │  {b}   ·   {w} × {height} px   ·   {} {bleed} px",
            l.text("左右頁", "左右ページ", "Left / right"),
            l.text("內側出血", "内側の塗り足し", "Inner bleed")
        );
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(w * height * 4)
            .map_err(|e| e.to_string())?;
        pixels.resize(w * height * 4, 255);
        let dark = self.painter();
        let brush = self.work.brush;
        let mut panel = Pad {
            l,
            spread,
            brush,
            dynamics: self.work.dynamics,
            source: &mut self.work.e,
            pixels,
            drag: None,
            zoom: 1.,
            focus: [0.5; 2],
        };
        form(l, &header, brush.diameter).show(h, dark, &mut panel)?;
        Ok(())
    }
}

unsafe fn area(h: HWND) -> RECT {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    rect(
        r.right * 8 / 460,
        r.bottom * 44 / 298,
        r.right * 444 / 460,
        r.bottom * 209 / 298,
    )
}
fn hit(r: RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}
impl Pad<'_> {
    fn paper(&self, r: RECT) -> RECT {
        let w = self.spread.doc().width() as f32;
        let h = self.spread.doc().height() as f32;
        let scale = self.zoom * ((r.right - r.left) as f32 / w).min((r.bottom - r.top) as f32 / h);
        let [x, y] = self.focus;
        let (a, b) = (
            (w * scale).round().max(1.) as i32,
            (h * scale).round().max(1.) as i32,
        );
        rect(
            (r.left + r.right) / 2 - (a as f32 * x).round() as i32,
            (r.top + r.bottom) / 2 - (b as f32 * y).round() as i32,
            a,
            b,
        )
    }
    unsafe fn redraw(&self, h: HWND) {
        InvalidateRect(h, &area(h), 0);
        enable(h, UNDO, self.spread.can_undo());
        enable(h, REDO, self.spread.can_redo());
        enable(h, IDOK, self.spread.can_undo());
    }
    unsafe fn paint(&mut self, h: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let r = area(h);
        let paper = self.paper(r);
        let saved = SaveDC(dc);
        IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
        SetDCBrushColor(dc, 0x282624);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        self.spread.render(&mut self.pixels);
        let w = self.spread.doc().width() as i32;
        paint::dib(
            dc,
            paper,
            w,
            self.spread.doc().height() as i32,
            self.pixels.as_ptr().cast(),
            true,
        );
        if SendDlgItemMessageW(h, GUIDE, BM_GETCHECK, 0, 0) != 0 {
            let x = paper.left
                + ((paper.right - paper.left) as i64 * self.spread.seam() as i64 / w as i64) as i32;
            SetDCBrushColor(dc, 0xcf7822);
            for y in (paper.top.max(r.top)..paper.bottom.min(r.bottom)).step_by(8) {
                FillRect(dc, &rect(x, y, 1, 4), GetStockObject(DC_BRUSH));
            }
        }
        if saved != 0 {
            RestoreDC(dc, saved);
        }
        EndPaint(h, &ps);
    }
    unsafe fn input(&mut self, h: HWND, m: u32, id: u32, pt: POINT, force: f32, erase: bool) {
        let r = area(h);
        let paper = self.paper(r);
        let p = Sample::new(
            (pt.x - paper.left) as f32 * self.spread.doc().width() as f32
                / (paper.right - paper.left) as f32,
            (pt.y - paper.top) as f32 * self.spread.doc().height() as f32
                / (paper.bottom - paper.top) as f32,
            force,
        );
        if m == WM_LBUTTONDOWN || m == WM_POINTERDOWN {
            if self.drag.is_some() || !hit(r, pt) || !hit(paper, pt) {
                return;
            }
            let mut b = self.brush;
            b.diameter = value(h, SIZE)
                .parse::<f32>()
                .ok()
                .filter(|n| *n > 0. && *n <= 2048.)
                .unwrap_or(b.diameter);
            if erase || SendDlgItemMessageW(h, ERASE, BM_GETCHECK, 0, 0) != 0 {
                b.tip = Tip::Eraser;
            } else if b.tip == Tip::Eraser {
                b.tip = Tip::Ink;
            }
            if self.spread.begin(b, self.dynamics, p) {
                self.drag = Some(id);
                if id == 0 {
                    SetCapture(h);
                }
            }
        } else if self.drag == Some(id) {
            if matches!(m, WM_LBUTTONUP | WM_POINTERUP) {
                if id == 0 {
                    self.spread.push(p);
                }
                self.spread.end();
                self.drag = None;
                if id == 0 {
                    ReleaseCapture();
                }
            } else {
                self.spread.push(p);
            }
        } else {
            return;
        }
        self.redraw(h);
    }
    unsafe fn close(&self, h: HWND) {
        if !self.spread.can_undo()
            || msg(
                h,
                self.l.text(
                    "捨棄跨頁筆跡？",
                    "見開きの描画を破棄しますか？",
                    "Discard spread painting?",
                ),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
            ) == IDYES
        {
            EndDialog(h, 0);
        }
    }
}
impl Panel for Pad<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                SendDlgItemMessageW(h, GUIDE, BM_SETCHECK, 1, 0);
                SendDlgItemMessageW(
                    h,
                    ERASE,
                    BM_SETCHECK,
                    usize::from(self.brush.tip == Tip::Eraser),
                    0,
                );
                self.redraw(h);
            }
            WM_PAINT => self.paint(h),
            WM_CLOSE => self.close(h),
            WM_COMMAND if self.drag.is_none() => {
                match w as u16 as i32 {
                    IDOK => {
                        if self.source.split_spread(
                            &self.spread,
                            self.l.text("跨頁筆跡", "見開き描画", "Spread paint"),
                        ) {
                            EndDialog(h, 1);
                        } else {
                            msg(
                                h,
                                self.l.text(
                                    "未拆頁，請確認筆跡及文件容量。",
                                    "分割できません。描画と容量を確認してください。",
                                    "Not applied. Check for visible strokes and document limits.",
                                ),
                                MB_ICONWARNING,
                            );
                        }
                        return 1;
                    }
                    IDCANCEL => {
                        self.close(h);
                        return 1;
                    }
                    UNDO => {
                        self.spread.undo();
                    }
                    REDO => {
                        self.spread.redo();
                    }
                    FIT => {
                        self.zoom = 1.;
                        self.focus = [0.5; 2];
                    }
                    GUIDE => {}
                    _ => return 0,
                }
                self.redraw(h);
            }
            WM_MOUSEWHEEL if self.drag.is_none() => {
                let mut pt = POINT {
                    x: p as i16 as i32,
                    y: (p >> 16) as i16 as i32,
                };
                ScreenToClient(h, &mut pt);
                let r = area(h);
                if !hit(r, pt) {
                    return 0;
                }
                let old = self.paper(r);
                self.zoom =
                    (self.zoom * 1.25_f32.powf((w >> 16) as i16 as f32 / 120.)).clamp(1., 16.);
                let new = self.paper(r);
                let adjust = |pos: i32, mid: i32, lo: i32, hi: i32, size: i32| {
                    ((pos - lo) as f32 / (hi - lo) as f32 - (pos - mid) as f32 / size as f32)
                        .clamp(0., 1.)
                };
                self.focus = if self.zoom == 1. {
                    [0.5; 2]
                } else {
                    [
                        adjust(
                            pt.x,
                            (r.left + r.right) / 2,
                            old.left,
                            old.right,
                            new.right - new.left,
                        ),
                        adjust(
                            pt.y,
                            (r.top + r.bottom) / 2,
                            old.top,
                            old.bottom,
                            new.bottom - new.top,
                        ),
                    ]
                };
                self.redraw(h);
            }
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => self.input(
                h,
                m,
                0,
                POINT {
                    x: p as i16 as i32,
                    y: (p >> 16) as i16 as i32,
                },
                1.,
                false,
            ),
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => {
                let id = w as u16 as u32;
                let mut packet = POINTER_PEN_INFO::default();
                if GetPointerPenInfo(id, &mut packet) == 0 {
                    return 0;
                }
                if packet.pointerInfo.pointerFlags & POINTER_FLAG_CANCELED != 0 {
                    if self.drag == Some(id) {
                        self.spread.cancel();
                        self.drag = None;
                        self.redraw(h);
                    }
                } else {
                    if m != WM_POINTERDOWN && self.drag == Some(id) {
                        let mut n = packet.pointerInfo.historyCount.clamp(1, 256);
                        if n > 1 {
                            let mut packets = vec![packet; n as usize];
                            if GetPointerPenInfoHistory(id, &mut n, packets.as_mut_ptr()) != 0 {
                                for prior in packets.iter().take(n as usize).skip(1).rev() {
                                    if prior.pointerInfo.pointerFlags & POINTER_FLAG_INCONTACT == 0
                                    {
                                        continue;
                                    }
                                    let mut pt = prior.pointerInfo.ptPixelLocation;
                                    ScreenToClient(h, &mut pt);
                                    let (_, pressure) = pen::ink_sample(
                                        prior.penMask & PEN_MASK_PRESSURE != 0,
                                        prior.pressure,
                                    );
                                    self.input(h, WM_POINTERUPDATE, id, pt, pressure, false);
                                }
                            }
                        }
                    }
                    let mut pt = packet.pointerInfo.ptPixelLocation;
                    ScreenToClient(h, &mut pt);
                    let (_, pressure) =
                        pen::ink_sample(packet.penMask & PEN_MASK_PRESSURE != 0, packet.pressure);
                    self.input(
                        h,
                        m,
                        id,
                        pt,
                        pressure,
                        packet.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0,
                    );
                }
            }
            WM_CANCELMODE | WM_CAPTURECHANGED | WM_POINTERCAPTURECHANGED if self.drag.is_some() => {
                self.spread.cancel();
                self.drag = None;
                self.redraw(h);
            }
            _ => return 0,
        }
        1
    }
}

#[test]
fn hidden_spread_mouse_stroke_and_history() {
    let mut e = Engine::new(80, 64, 1).unwrap();
    assert!(e.add_page(false));
    assert!(e.add_page(false));
    let spread = e.join_spread(0).unwrap();
    let mut pad = Pad {
        l: Lang::Zh,
        source: &mut e,
        spread,
        brush: Brush::default(),
        dynamics: Dynamics::default(),
        pixels: vec![255; 160 * 64 * 4],
        drag: None,
        zoom: 1.,
        focus: [0.5; 2],
    };
    unsafe {
        test_form(form(Lang::Zh, "2 | 3", 16.), &mut pad, true, |h, ctx| {
            let r = area(h);
            let point = |dx: i32| {
                (((r.bottom + r.top) / 2) as isize) << 16 | (((r.left + r.right) / 2 + dx) as isize)
            };
            SendMessageW(h, WM_LBUTTONDOWN, 0, point(-80));
            SendMessageW(h, WM_MOUSEMOVE, 0, point(50));
            SendMessageW(h, WM_LBUTTONUP, 0, point(80));
            assert!(ctx.panel.borrow().spread.can_undo());
            SendMessageW(h, WM_COMMAND, UNDO as usize, 0);
            assert!(ctx.panel.borrow().spread.can_redo());
            SendMessageW(h, WM_COMMAND, REDO as usize, 0);
            assert!(ctx.panel.borrow().spread.can_undo());
        });
    }
    assert!(pad.source.split_spread(&pad.spread, "Spread"));
    assert_eq!(pad.source.doc().sheet(1).unwrap().layer_count(), 2);
    assert_eq!(pad.source.doc().sheet(2).unwrap().layer_count(), 2);
}
