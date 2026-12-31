//! Live viewport for correction layers. No App alias or GDI handle enters a
//! background job. At most one frame runs and one latest request is pending.
use super::*;
use crate::migration::tr;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender, TryRecvError},
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

const COMPARE: i32 = 280;
pub(super) const HOLD: u32 = WM_APP + 523;
pub(super) const EXPOSE: u32 = WM_APP + 524;
const OWNER_HOOK: usize = 0x49525443;

// An exposed strip of the canvas can repaint while the dialog is being
// moved. Post back to the dialog after normal painting; no App borrow or
// worker request is needed to show the completed frame again.
unsafe extern "system" fn owner_hook(
    owner: HWND,
    msg: u32,
    w: WPARAM,
    p: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(owner, Some(owner_hook), id);
    }
    let result = DefSubclassProc(owner, msg, w, p);
    if msg == WM_PAINT && IsWindow(data as HWND) != 0 {
        PostMessageW(data as HWND, EXPOSE, 0, 0);
    }
    result
}
pub(super) const POLL: usize = 41;
pub(super) fn button(t: &mut Template, l: Lang, y: u16) {
    t.button(
        COMPARE,
        [212, y, 160, 18],
        tr(
            l,
            [
                "按住比較原圖",
                "按住对比原图",
                "押している間は元の画像を表示",
                "Hold to compare original",
                "길게 눌러 원본 비교",
            ],
        ),
    );
}

unsafe extern "system" fn compare_button(
    h: HWND,
    m: u32,
    w: WPARAM,
    p: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match m {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetCapture(h);
            SetFocus(h);
            SendMessageW(GetParent(h), HOLD, 1, 0);
            return 0;
        }
        WM_KEYDOWN if w == VK_SPACE as usize => {
            SendMessageW(GetParent(h), HOLD, 1, 0);
            return 0;
        }
        WM_KEYUP if w == VK_SPACE as usize => {
            SendMessageW(GetParent(h), HOLD, 0, 0);
            return 0;
        }
        WM_CAPTURECHANGED | WM_CANCELMODE | WM_LBUTTONUP | WM_KILLFOCUS => {
            SendMessageW(GetParent(h), HOLD, 0, 0);
            if GetCapture() == h {
                ReleaseCapture();
            }
            if m == WM_LBUTTONUP {
                return 0;
            }
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(compare_button), id);
        }
        _ => {}
    }
    DefSubclassProc(h, m, w, p)
}

#[derive(Clone, PartialEq, Eq)]
struct Request {
    op: ToneAdjustment,
    opacity: u8,
    rgb: Option<RgbCurves>,
    clip: Option<Vec<[u16; 2]>>,
}

#[derive(Clone, Copy)]
struct Mapping {
    region: [usize; 4],
    output: [usize; 2],
    start: [f32; 2],
    dx: [f32; 2],
    dy: [f32; 2],
    desk: u32,
}
impl Mapping {
    fn new(proj: view::Projection, density: f32, desk: u32) -> Option<(Self, RECT)> {
        let scale = |n: i32| (n as f32 * density).round() as i32;
        let r = proj.area;
        let area = RECT {
            left: scale(r.left),
            top: scale(r.top),
            right: scale(r.right),
            bottom: scale(r.bottom),
        };
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        if w <= 0 || h <= 0 || w > 16384 || h > 16384 || w as i64 * h as i64 > 32_000_000 {
            return None;
        }
        let [[x, y], [r, b]] = proj.visible_bounds();
        if x >= r || y >= b {
            return None;
        }
        let region = [
            x.floor() as usize,
            y.floor() as usize,
            r.ceil() as usize,
            b.ceil() as usize,
        ];
        let ratio = (1_400_000. / (w as f32 * h as f32)).sqrt().min(1.);
        let output = [w, h].map(|n| ((n as f32 * ratio) as usize).max(1));
        let step = [w as f32 / output[0] as f32, h as f32 / output[1] as f32];
        let at = |sx: f32, sy: f32| {
            let p = proj.unproject(
                (area.left as f32 + sx * step[0]) / density,
                (area.top as f32 + sy * step[1]) / density,
            );
            std::array::from_fn(|i| (p[i] - region[i] as f32) / (region[i + 2] - region[i]) as f32)
        };
        let start: [f32; 2] = at(0.5, 0.5);
        let a = at(output[0] as f32 + 0.5, 0.5);
        let b = at(0.5, output[1] as f32 + 0.5);
        let dx = std::array::from_fn(|i| (a[i] - start[i]) / output[0] as f32);
        let dy = std::array::from_fn(|i| (b[i] - start[i]) / output[1] as f32);
        Some((
            Self {
                region,
                output,
                start,
                dx,
                dy,
                desk,
            },
            area,
        ))
    }
    fn transform(&self, pixels: &[u8], size: [usize; 2], dest: &mut Vec<u32>) {
        let [w, h] = self.output;
        let mul = |p: [f32; 2]| std::array::from_fn(|i| p[i] * size[i] as f32);
        dest.resize(w * h, 0);
        DisplayView {
            pixels,
            preview: None,
            size,
            origin: mul(self.start),
            step_x: mul(self.dx),
            step_y: mul(self.dy),
            desk: self.desk,
        }
        .rasterize(dest, w);
    }
}

struct Worker {
    send: Sender<(Request, Vec<u32>)>,
    received: Receiver<(Request, Vec<u32>)>,
    stop: Arc<AtomicBool>,
    busy: bool,
    last: Option<(Request, Vec<u32>)>,
    pending: Option<Request>,
    spare: Vec<u32>,
}
impl Worker {
    fn new(src: ToneViewSource, mapping: Mapping) -> Option<Self> {
        let (send, jobs) = mpsc::channel::<(Request, Vec<u32>)>();
        let (tx, received) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        thread::Builder::new()
            .name("Irism colour viewport".into())
            .spawn(move || {
                let mut pixels = Vec::new();
                let Some(mut view) = src.prepare(mapping.region, mapping.output, &done) else {
                    return;
                };
                while let Ok((req, mut dst)) = jobs.recv() {
                    if done.load(Ordering::Relaxed) {
                        return;
                    }
                    if !view.render(
                        req.op,
                        req.opacity,
                        req.rgb.as_ref(),
                        req.clip.as_deref(),
                        &mut pixels,
                    ) {
                        return;
                    }
                    if done.load(Ordering::Relaxed) {
                        return;
                    }
                    mapping.transform(&pixels, view.dimensions(), &mut dst);
                    if tx.send((req, dst)).is_err() {
                        return;
                    }
                }
            })
            .ok()?;
        Some(Self {
            send,
            received,
            stop,
            busy: false,
            last: None,
            pending: None,
            spare: Vec::new(),
        })
    }
    fn submit(&mut self) {
        if self.busy {
            return;
        }
        if let Some(req) = self.pending.take()
            && self.last.as_ref().is_none_or(|(r, _)| r != &req)
        {
            self.busy = self
                .send
                .send((req, std::mem::take(&mut self.spare)))
                .is_ok();
        }
    }
    fn request(&mut self, req: Request) {
        self.pending = Some(req);
        self.submit();
    }
    fn next(&mut self) -> Result<bool, ()> {
        if !self.busy {
            return Ok(false);
        }
        match self.received.try_recv() {
            Ok(frame) => {
                if let Some((_, pixels)) = self.last.replace(frame) {
                    self.spare = pixels;
                }
                self.busy = false;
                self.submit();
                Ok(true)
            }
            Err(TryRecvError::Empty) => Ok(false),
            Err(TryRecvError::Disconnected) => {
                self.busy = false;
                Err(())
            }
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub(super) struct Canvas {
    owner: HWND,
    area: RECT,
    output: [usize; 2],
    clean: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    worker: Worker,
    visible: bool,
    painted: bool,
}
impl Canvas {
    unsafe fn new(a: &App, owner: HWND, op: ToneAdjustment, edit: bool) -> Option<Self> {
        if owner.is_null() || a.home.active {
            return None;
        }
        let view = ToneViewSource::capture(&a.work, op, edit)?;
        let (mapping, area) = Mapping::new(
            a.projection(),
            a.dpi as f32 / 96.,
            if a.painter() { 0x4a4b4d } else { 0xdde0e7 },
        )?;
        let w = area.right - area.left;
        let h = area.bottom - area.top;
        let worker = Worker::new(view, mapping)?;
        // Keep our own clean surface. A parent repaint is free to replace
        // the normal backing bitmap without invalidating the comparison.
        let dc = GetDC(owner);
        if dc.is_null() {
            return None;
        }
        let clean = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        let mut old = null_mut();
        if !clean.is_null() && !bitmap.is_null() {
            old = SelectObject(clean, bitmap);
        }
        let src = a
            .tip
            .frame
            .as_ref()
            .filter(|f| area.left >= 0 && area.top >= 0 && f.w >= area.right && f.h >= area.bottom)
            .map_or(dc, |f| f.dc);
        let ok =
            !old.is_null() && BitBlt(clean, 0, 0, w, h, src, area.left, area.top, SRCCOPY) != 0;
        ReleaseDC(owner, dc);
        if !ok {
            if !old.is_null() {
                SelectObject(clean, old);
            }
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !clean.is_null() {
                DeleteDC(clean);
            }
            return None;
        }
        Some(Self {
            owner,
            area,
            output: mapping.output,
            clean,
            bitmap,
            old,
            worker,
            visible: false,
            painted: false,
        })
    }
    unsafe fn present(&mut self) {
        if self.owner.is_null() || (!self.visible && !self.painted) {
            return;
        }
        let dc = GetDC(self.owner);
        if dc.is_null() {
            return;
        }
        self.paint_frame(dc);
        ReleaseDC(self.owner, dc);
    }
    unsafe fn paint_frame(&mut self, dc: HDC) {
        let saved = SaveDC(dc);
        if saved != 0 {
            SetMapMode(dc, MM_TEXT);
            let a = self.area;
            IntersectClipRect(dc, a.left, a.top, a.right, a.bottom);
            if self.visible
                && let Some((_, image)) = &self.worker.last
            {
                paint::dib(
                    dc,
                    a,
                    self.output[0] as i32,
                    self.output[1] as i32,
                    image.as_ptr().cast(),
                    false,
                );
                self.painted = true;
            } else if self.painted {
                BitBlt(
                    dc,
                    a.left,
                    a.top,
                    a.right - a.left,
                    a.bottom - a.top,
                    self.clean,
                    0,
                    0,
                    SRCCOPY,
                );
                self.painted = false;
            }
            RestoreDC(dc, saved);
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            self.visible = false;
            self.present();
            SelectObject(self.clean, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.clean);
            if !self.owner.is_null() {
                RemoveWindowSubclass(self.owner, Some(owner_hook), OWNER_HOOK);
                InvalidateRect(self.owner, &self.area, 0);
            }
        }
    }
}

impl ToneEditor {
    pub(super) unsafe fn bind_live(&mut self, a: &App, owner: HWND) {
        if let LayerEffect::Tone(op, _) = self.effect
            && !matches!(op, ToneAdjustment::Screen(_))
        {
            self.live = Canvas::new(a, owner, op, self.edit);
        }
    }
    pub(super) unsafe fn init_live(&self, h: HWND) {
        if let Some(live) = &self.live {
            SetWindowSubclass(live.owner, Some(owner_hook), OWNER_HOOK, h as usize);
        }
        let control = GetDlgItem(h, COMPARE);
        if !control.is_null() {
            SetWindowSubclass(control, Some(compare_button), COMPARE as usize, 0);
        }
    }
    pub(super) unsafe fn schedule_live(&mut self, h: HWND) {
        let Some(live) = &mut self.live else {
            return;
        };
        let LayerEffect::Tone(op, preview) = &self.effect else {
            return;
        };
        let visible = checked(h, ENABLE) && !self.comparing;
        if live.visible != visible {
            live.visible = visible;
            live.present();
        }
        if visible {
            let req = Request {
                op: *op,
                opacity: self.opacity,
                rgb: self.curve.as_ref().and_then(curve::Nodes::rgb).cloned(),
                clip: preview.clip_curve_nodes_for(*op),
            };
            let was_busy = live.worker.busy;
            live.worker.request(req);
            if !was_busy && live.worker.busy {
                SetTimer(h, POLL, 16, None);
            }
        }
    }
    pub(super) unsafe fn expose_live(&mut self) {
        if let Some(live) = &mut self.live
            && live.visible
        {
            live.present();
        }
    }
    pub(super) unsafe fn poll_live(&mut self, h: HWND) {
        let Some(live) = &mut self.live else {
            return;
        };
        match live.worker.next() {
            Ok(true) => live.present(),
            Ok(false) => {}
            Err(()) => {
                self.live = None;
                KillTimer(h, POLL);
                return;
            }
        }
        if !live.worker.busy {
            KillTimer(h, POLL);
        }
    }
}
