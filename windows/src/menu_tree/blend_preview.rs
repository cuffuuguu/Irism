//! The popup never borrows App from a nested window message. A private copy of
//! the visible document supplies hover frames. The ordinary selected menu item
//! is the only command that can reach the real Studio and its history.
use super::*;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Blend(Blend),
    Through,
}

fn command(item: &Item) -> Option<Mode> {
    if !item.enabled {
        return None;
    }
    if item.key == "blend.through" {
        return Some(Mode::Through);
    }
    let i = item.key.strip_prefix("blend.")?.parse::<usize>().ok()?;
    Blend::ALL.get(i).copied().map(Mode::Blend)
}

fn selection(items: &[Item], w: WPARAM) -> Option<Mode> {
    // Submenu notifications contain a row position, not a command ID.
    let flags = (w >> 16) as u32;
    if flags & (MF_POPUP | MF_SEPARATOR | MF_GRAYED | MF_DISABLED | MF_SYSMENU) != 0 {
        return None;
    }
    command(items.get((w & 0xffff).checked_sub(1)?)?)
}

struct Source {
    doc: Snapshot,
    rows: Vec<usize>,
    preview: Preview,
    helpers: bool,
    checkers: bool,
    dividers: bool,
    protection: bool,
    mask_overlay: bool,
}

impl Source {
    fn capture(studio: &Studio) -> Option<Self> {
        if studio.busy() || studio.e.quick_mask() {
            return None;
        }
        let doc = studio.e.snapshot()?;
        let mut rows = studio.e.selected_layers();
        let active = rows.iter().position(|&i| i == doc.active())?;
        rows.swap(0, active);
        Some(Self {
            doc,
            rows,
            preview: studio.preview,
            helpers: studio.helpers,
            checkers: studio.checkers,
            dividers: studio.flats.dividers,
            protection: studio.flats.protection,
            mask_overlay: studio.mask_area_visible(),
        })
    }

    fn render(&self, mode: Mode, pixels: &mut Vec<u8>) -> bool {
        // Copy-on-write tiles are shared. Always start from the original state,
        // including group pass-through modes and the exact layer selection.
        let mut engine = Engine::from_snapshot(self.doc.clone());
        if !engine.select_layer_rows(&self.rows) {
            return false;
        }
        let changed = match mode {
            Mode::Blend(blend) => engine.set_layer_flag(LayerFlag::Blend(blend)),
            Mode::Through => engine.enable_pass_through(),
        };
        if !changed {
            return false;
        }
        let mut scratch = Studio::new(engine);
        scratch.helpers = self.helpers;
        scratch.checkers = self.checkers;
        scratch.preview = self.preview;
        scratch.flats.dividers = self.dividers;
        scratch.flats.protection = self.protection;
        if self.mask_overlay {
            let _ = scratch.action("mask.overlay", "");
        }
        let len = self.doc.width() * self.doc.height() * 4;
        if pixels
            .try_reserve_exact(len.saturating_sub(pixels.len()))
            .is_err()
        {
            return false;
        }
        pixels.resize(len, 0);
        scratch.render(pixels, true).is_ok()
    }
}

#[derive(Clone, Copy)]
struct View {
    projection: view::Projection,
    density: f32,
    transformed: bool,
    desk: u32,
}

impl View {
    fn area(&self) -> RECT {
        let scale = |v: i32| (v as f32 * self.density).round() as i32;
        let a = self.projection.area;
        RECT {
            left: scale(a.left),
            top: scale(a.top),
            right: scale(a.right),
            bottom: scale(a.bottom),
        }
    }

    fn rotate(&self, pixels: &[u8], dest: &mut Vec<u32>) -> bool {
        if !self.transformed {
            return true;
        }
        let a = self.area();
        let (w, h) = ((a.right - a.left) as usize, (a.bottom - a.top) as usize);
        let Some(len) = w.checked_mul(h) else {
            return false;
        };
        if w == 0
            || h == 0
            || dest
                .try_reserve_exact(len.saturating_sub(dest.len()))
                .is_err()
        {
            return false;
        }
        dest.resize(len, 0);
        let at = |x: i32, y: i32| {
            self.projection.unproject(
                (x as f32 + 0.5) / self.density,
                (y as f32 + 0.5) / self.density,
            )
        };
        let p = at(a.left, a.top);
        let q = at(a.right, a.top);
        let r = at(a.left, a.bottom);
        DisplayView {
            pixels,
            preview: None,
            size: self.projection.size.map(|v| v as usize),
            origin: p,
            step_x: [(q[0] - p[0]) / w as f32, (q[1] - p[1]) / w as f32],
            step_y: [(r[0] - p[0]) / h as f32, (r[1] - p[1]) / h as f32],
            desk: self.desk,
        }
        .rasterize(dest, w);
        true
    }

    unsafe fn present(&self, dc: HDC, result: &Image) {
        let a = self.area();
        if self.transformed {
            paint::dib(
                dc,
                a,
                a.right - a.left,
                a.bottom - a.top,
                result.rotated.as_ptr().cast(),
                false,
            );
        } else {
            let frame = self.projection.frame(self.density);
            let [w, h] = self.projection.size.map(|v| v as i32);
            let (cw, ch) = (frame.right - frame.left, frame.bottom - frame.top);
            let smooth = cw < w || ch < h || (cw < 5 * w && (cw % w != 0 || ch % h != 0));
            paint::dib(dc, frame, w, h, result.pixels.as_ptr().cast(), smooth);
        }
    }
}

#[derive(Default)]
struct Image {
    pixels: Vec<u8>,
    rotated: Vec<u32>,
}

struct Worker {
    request: Sender<(Mode, Image)>,
    ready: Receiver<(Mode, Image, bool)>,
}

impl Worker {
    fn launch(source: Source, view: View) -> Option<Self> {
        let (request, jobs) = mpsc::channel::<(Mode, Image)>();
        let (results, ready) = mpsc::channel();
        thread::Builder::new()
            .name("Irism blend preview".to_string())
            .spawn(move || {
                while let Ok((mode, mut image)) = jobs.recv() {
                    let ok = source.render(mode, &mut image.pixels)
                        && view.rotate(&image.pixels, &mut image.rotated);
                    if results.send((mode, image, ok)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { request, ready })
    }
}

// Only one in-flight image and one latest requested mode, even while scrubbing
// quickly through the whole list. No UI handles cross to the worker.
struct Popup<'a> {
    items: &'a [Item],
    view: View,
    clean: HDC,
    source: Option<Source>,
    worker: Option<Worker>,
    buffer: Option<Image>,
    wanted: Option<Mode>,
    painted: Option<Mode>,
}

impl Popup<'_> {
    unsafe fn blit(&self, h: HWND, frame: Option<&Image>) {
        if h.is_null() || self.clean.is_null() {
            return;
        }
        let dc = GetDC(h);
        if dc.is_null() {
            return;
        }
        let saved = SaveDC(dc);
        if saved != 0 {
            SetMapMode(dc, MM_TEXT);
            let a = self.view.area();
            IntersectClipRect(dc, a.left, a.top, a.right, a.bottom);
            if let Some(image) = frame {
                self.view.present(dc, image);
            } else {
                BitBlt(
                    dc,
                    a.left,
                    a.top,
                    a.right - a.left,
                    a.bottom - a.top,
                    self.clean,
                    a.left,
                    a.top,
                    SRCCOPY,
                );
            }
            RestoreDC(dc, saved);
        }
        ReleaseDC(h, dc);
    }

    unsafe fn restore(&mut self, h: HWND) {
        if self.painted.take().is_some() {
            self.blit(h, None);
        }
    }

    unsafe fn hover(&mut self, h: HWND, mode: Option<Mode>) {
        if self.wanted == mode {
            return;
        }
        self.wanted = mode;
        if mode.is_none() {
            self.restore(h);
            return;
        }
        if let Some(source) = self.source.take() {
            self.worker = Worker::launch(source, self.view);
        }
        self.submit();
    }

    fn submit(&mut self) {
        if self.painted == self.wanted {
            return;
        }
        if let (Some(mode), Some(worker)) = (self.wanted, self.worker.as_ref())
            && let Some(buffer) = self.buffer.take()
        {
            let _ = worker.request.send((mode, buffer));
        }
    }

    unsafe fn poll(&mut self, h: HWND) {
        if self.buffer.is_some() {
            return;
        }
        let Some(worker) = &self.worker else { return };
        match worker.ready.try_recv() {
            Ok((mode, image, ok)) => {
                self.buffer = Some(image);
                if self.wanted != Some(mode) {
                    self.submit();
                } else if ok {
                    self.blit(h, self.buffer.as_ref());
                    self.painted = Some(mode);
                } else {
                    // Hovering the current mode should show the unmodified frame.
                    self.restore(h);
                }
            }
            Err(TryRecvError::Disconnected) => self.restore(h),
            Err(TryRecvError::Empty) => {}
        }
    }
}

unsafe extern "system" fn dispatch(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    if msg == WM_MENUSELECT || (msg == WM_TIMER && w == id) {
        let popup = &*(data as *const RefCell<Popup<'_>>);
        if let Ok(mut state) = popup.try_borrow_mut() {
            if msg == WM_MENUSELECT {
                let mode = selection(state.items, w);
                state.hover(h, mode);
            } else {
                state.poll(h);
            }
        }
        return 0;
    }
    DefSubclassProc(h, msg, w, l)
}

pub(super) unsafe fn track(a: &App, h: HWND, menu: HMENU, pos: POINT, items: &[Item]) -> i32 {
    let fallback = || crate::menu_skin::track(h, menu, pos);
    if h.is_null()
        || a.home.active
        || a.transform_ui.is_some()
        || a.liquify.is_some()
        || a.coach.is_some()
        || !items.iter().any(|i| command(i).is_some())
    {
        return fallback();
    }
    let Some(frame) = a.tip.frame.as_ref() else {
        return fallback();
    };
    let Some(source) = Source::capture(&a.work) else {
        return fallback();
    };
    let view = View {
        projection: a.projection(),
        density: a.dpi as f32 / 96.,
        transformed: a.work.angle != 0. || a.work.mirror_x || a.work.view.mirror_y,
        desk: if a.painter() { 0x4a4b4d } else { 0xdde0e7 },
    };
    let area = view.area();
    if area.left < 0
        || area.top < 0
        || area.right > frame.w
        || area.bottom > frame.h
        || area.left >= area.right
        || area.top >= area.bottom
    {
        return fallback();
    }
    let popup = RefCell::new(Popup {
        items,
        view,
        clean: frame.dc,
        source: Some(source),
        worker: None,
        buffer: Some(Image::default()),
        wanted: None,
        painted: None,
    });
    let id = (&raw const popup) as usize;
    if SetWindowSubclass(h, Some(dispatch), id, id) == 0 {
        return fallback();
    }
    if SetTimer(h, id, 16, None) == 0 {
        RemoveWindowSubclass(h, Some(dispatch), id);
        return fallback();
    }
    let choice = crate::menu_skin::track_hover(h, menu, pos);
    KillTimer(h, id);
    RemoveWindowSubclass(h, Some(dispatch), id);
    popup.borrow_mut().restore(h);
    InvalidateRect(h, &area, 0);
    choice
}
