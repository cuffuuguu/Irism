use irism_core::*;
use std::{
    cell::RefCell,
    mem::size_of,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::null_mut,
    thread,
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::Dialogs::*,
        HiDpi::*,
        Input::{KeyboardAndMouse::*, Pointer::*},
        WindowsAndMessaging::*,
    },
};
mod assistance;
mod brush_palette;
mod brush_studio;
mod cleanup;
mod clipboard;
mod coach_ui;
mod colors_panel;
#[cfg(test)]
mod desktop_tests;
mod dialogs;
mod documents;
mod flow;
mod freestyle;
mod menu_skin;
mod menu_tree;
mod printing;
mod pose_bridge;
mod photo_review;
mod photo_pose;
mod migration;
mod updates;
mod protection;
mod showcase;
use documents::{Checkpoint, Documents};
mod float;
mod layer_dialog;
mod publishing;
mod reference_window;
mod workspace;
use workspace::*;
mod dock;
use dock::*;
mod icons;
mod input;
mod layout;
mod lettering;
mod liquify;
mod paint;
mod transform_ui;
use layout::*;
mod pen;
mod pointer_preview;
mod scroll_ui;
mod subtools;
mod stage_brushes;
mod tablet;
mod tooltips;
mod view;
mod welcome;
use pen::{Meter, Mode, Source};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn msg(h: HWND, s: &str, flags: u32) -> i32 {
    MessageBoxW(
        h,
        wide(s).as_ptr(),
        wide("Irism").as_ptr(),
        flags,
    )
}
fn pressed(v: u16) -> bool {
    unsafe { GetKeyState(v as i32) < 0 }
}
unsafe fn apply_frame_theme(h: HWND, dark: bool) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    let on = dark as i32;
    if !h.is_null() {
        DwmSetWindowAttribute(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE as _,
            (&raw const on).cast(),
            4,
        );
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Color(colors_panel::Control, [i32; 4]),
    Panel(Pane, i32, i32),
    Width(usize, i32, i32),
    Height(usize, Pane, i32, i32, i32),
    Idle,
    Scene,
    Draw,
    Transform,
    Liquify,
    LiquifySlider(bool),
    Vector,
    Pan(i32, i32),
    Rotate(i32, i32),
    Guide(usize, Option<usize>),
    Axis(view::AxisDrag),
    Vanishing(view::PointDrag),
    Scrollbar(usize, i32, i32),
    PanelScroll(Pane, i32, usize),
    Slider(Slider),
    Hue,
    Sv,
    Wheel,
    Navigator,
    Layer(usize, i32),
}
struct App {
    home: welcome::Home,
    assistance: assistance::Jobs,
    public_read: Option<protection::ReadJob>,
    tip: pointer_preview::TipCursor,
    flow: flow::FlowBook,
    printer: printing::PrintSettings,
    clipboard_version: u32,
    hwnd: HWND,
    spaces: Workspaces,
    windows_dirty: bool,
    aux: [HWND; Pane::ALL.len()],
    observer: reference_window::Observer,
    colors: colors_panel::PanelState,
    work: Studio,
    coach: Option<Box<coach_ui::Panel>>,
    liquify: Option<Box<liquify::LiquifyUi>>,
    liquify_brush: LiquifyBrush,
    shapes: freestyle::ShapeAssist,
    vector_editor: cleanup::vector::VectorEditor,
    transform_ui: Option<Box<transform_ui::TransformUi>>,
    stage_brushes: stage_brushes::Shelf,
    photo_job: Option<photo_pose::Job>,
    comics: lettering::Defaults,
    origin: Option<(PathBuf, Revision)>,
    hover: Option<(i32, i32)>,
    focus: bool,
    own_palette: bool,
    transparent: bool,
    history: bool,
    history_scroll: usize,
    sub_scroll: usize,
    shelf: subtools::Shelf,
    size_scroll: usize,
    hue: f32,
    tilt: (f32, f32),
    clock: Instant,
    save_due: bool,
    last_click: Option<(Instant, usize)>,
    screen: Vec<u8>,
    w: i32,
    h: i32,
    dpi: i32,
    zoom: f32,
    pan: (i32, i32),
    scroll: usize,
    drag: Drag,
    pointer: Option<u32>,
    tablet: Option<tablet::Tablet>,
    tablet_down: bool,
    input_mode: Mode,
    meter: Meter,
    mouse_start: Option<(Instant, f32, f32)>,
    updates: updates::Updater,
    status: String,
    title: String,
    session: PathBuf,
    documents: Documents,
    checkpoint: Checkpoint,
    manual: Option<u64>,
    last_pen: Option<Instant>,
}
fn blank() -> Engine {
    Engine::new(2048, 2048, 1).unwrap()
}
impl App {
    fn init(dir: PathBuf) -> Self {
        Self::init_workspace(dir, blank())
    }
    fn init_workspace(dir: PathBuf, e: Engine) -> Self {
        let session = dir.join("session.irsp");
        let sz = e.doc().width() * e.doc().height() * 4;
        let scroll = e.doc().active().saturating_sub(2);
        let mut work = Studio::new(e);
        work.set_brush_library(&dir.join("brushes.sqlite3"));
        let spaces = std::fs::read(dir.join("workspace.json"))
            .ok()
            .and_then(|data| Workspaces::from_data(&data))
            .unwrap_or_default();
        if let Ok(data) = std::fs::read(dir.join("preferences.json"))
            && let Some(prefs) = Preferences::parse(&data)
        {
            work.apply_prefs(prefs)
        }
        let l = work.lang();
        let own_palette = !work.prefs.swatch_groups.is_empty();
        let hue = rgb_hsv(work.brush.rgb)[0];
        let status = l
            .text(
                "就緒  ·  空白鍵平移，滾輪縮放",
                "準備完了  ·  Space 移動／ホイール 拡大縮小",
                "Ready  ·  Space to pan, wheel to zoom",
            )
            .to_owned();
        let mut app = Self {
            home: Default::default(),
            assistance: assistance::Jobs::new(&dir),
            public_read: None,
            tip: Default::default(),
            flow: flow::FlowBook::open(&dir),
            printer: printing::PrintSettings::default(),
            clipboard_version: 0,
            hwnd: null_mut(),
            spaces,
            windows_dirty: true,
            aux: [null_mut(); Pane::ALL.len()],
            observer: reference_window::Observer::default(),
            colors: colors_panel::PanelState::default(),
            comics: lettering::Defaults::new(l),
            work,
            coach: None,
            liquify: None,
            liquify_brush: LiquifyBrush::default(),
            shapes: Default::default(),
            vector_editor: Default::default(),
            transform_ui: None,
            updates: updates::Updater::new(&dir),
            stage_brushes: Default::default(),
            photo_job: None,
            hover: None,
            focus: false,
            own_palette,
            transparent: false,
            history: false,
            history_scroll: 0,
            sub_scroll: 0,
            shelf: Default::default(),
            size_scroll: 0,
            origin: None,
            hue,
            tilt: (0., 0.),
            clock: Instant::now(),
            save_due: false,
            last_click: None,
            screen: vec![255; sz],
            w: 1120,
            h: 810,
            dpi: 96,
            zoom: 0.,
            pan: (0, 0),
            scroll,
            drag: Drag::Idle,
            pointer: None,
            tablet: None,
            tablet_down: false,
            input_mode: Mode::Auto,
            meter: Meter::default(),
            mouse_start: None,
            status,
            title: l.text("未命名", "名称未設定", "Untitled").into(),
            session,
            documents: Documents::default(),
            checkpoint: Checkpoint::new(None),
            manual: Some(0),
            last_pen: None,
        };
        app.restore_documents(&dir);
        app.reload_subtools();
        app
    }
    fn pref_path(&self) -> PathBuf {
        self.session.with_file_name("pen-input-v1.txt")
    }
    unsafe fn setup_pen(&mut self, h: HWND) {
        let pref = std::fs::read_to_string(self.pref_path()).ok();
        let desired = Mode::from_config(pref.as_deref());
        self.set_pen(h, desired, false);
    }
    unsafe fn set_pen(&mut self, h: HWND, desired: Mode, persist: bool) {
        if self.drag != Drag::Idle {
            return;
        }
        self.tablet = None;
        self.tablet_down = false;
        self.pointer = None;
        self.mouse_start = None;
        self.last_pen = None;
        self.meter = Meter::default();
        self.input_mode = desired;
        if desired != Mode::Ink {
            self.tablet = tablet::Tablet::new(h).filter(|tab| tab.active(true));
        }
        if self.tablet.is_none() && desired == Mode::WinTab {
            self.status = "WinTab 未連線，使用 Ink。連接繪圖板後按 F6 重試".into();
            // A failed manual switch should not create a driver preference.
            return;
        }
        if persist {
            self.status = if std::fs::write(self.pref_path(), desired.value()).is_ok() {
                format!(
                    "已選用 {}　·　Shift+F6 恢復自動",
                    desired.label(self.tablet.is_some())
                )
            } else {
                "已切換，本次未能記住偏好".into()
            };
        }
    }
    fn modified(&mut self) {
        let (_, total) = self.work.e.history_position();
        self.history_scroll = (total + 1).saturating_sub(self.dock().history_rows);
        self.checkpoint.changed = Instant::now();
        if self.checkpoint.started.elapsed().as_secs() >= 5 {
            self.tick();
        }
        self.status = self
            .work
            .lang()
            .text("自動保存待處理", "保存待ち", "Autosave pending")
            .into();
        self.show_active()
    }
    fn tick(&mut self) -> bool {
        if self.save_due
            && self.drag == Drag::Idle
            && self.checkpoint.changed.elapsed().as_millis() > 1000
        {
            self.remember()
        }
        self.tick_documents()
    }
    // The Wacom mouse emulation can beat the first WinTab message. Undo
    // only an uncommitted, colocated mouse down, never a previous stroke.
    unsafe fn wintab_sample(&mut self, h: HWND, x: f32, y: f32, p: f32, eraser: bool) -> bool {
        if p <= 0. {
            if !self.tablet_down {
                return false;
            }
            self.tablet_down = false;
            self.finish(false);
        } else if self.tablet_down {
            self.motion(x, y, p);
        } else {
            if !self.may_start_tablet(x, y) {
                return false;
            }
            if self.mouse_start.is_some_and(|(started, mx, my)| {
                started.elapsed().as_millis() < 70 && (x - mx).hypot(y - my) < 20.
            }) {
                self.finish(true);
                if !h.is_null() && GetCapture() == h {
                    ReleaseCapture();
                }
            }
            if self.drag != Drag::Idle {
                return false;
            }
            self.tablet_down = true;
            self.down(h, x, y, p, eraser, Source::WinTab);
        }
        self.last_pen = Some(Instant::now());
        true
    }
    fn may_start_tablet(&self, x: f32, y: f32) -> bool {
        x >= 0. && y >= 0. && x < self.w as f32 && y < self.h as f32
    }
    fn xy(&self, l: isize) -> (i32, i32) {
        (
            (l as i16 as i32) * 96 / self.dpi,
            ((l >> 16) as i16 as i32) * 96 / self.dpi,
        )
    }
    fn remember(&mut self) {
        if let Some(dir) = self.session.parent()
            && self.flow.save(dir).is_err()
        {
            self.status = self
                .work
                .lang()
                .text(
                    "工作流程未能儲存。",
                    "ワークフローを保存できませんでした。",
                    "Workflow settings could not be saved.",
                )
                .into();
        }
        if let Ok(data) = serde_json::to_vec_pretty(&self.spaces) {
            let dest = self.session.with_file_name("workspace.json");
            let part = self.session.with_file_name("workspace.json.part");
            if std::fs::write(&part, data).is_ok() {
                let _ = std::fs::rename(part, dest);
            }
        }
        let bytes = self.work.settings_bytes();
        let path = self.session.with_file_name("preferences.json");
        if !bytes.is_empty() && std::fs::write(&path, bytes).is_ok() {
            self.save_due = false
        }
    }
}
thread_local! {static STATE:RefCell<Option<App>>=const{RefCell::new(None)};}
unsafe fn client(hw: HWND, dpi: i32, mut p: POINT) -> (f32, f32) {
    ScreenToClient(hw, &mut p);
    (p.x as f32 * 96. / dpi as f32, p.y as f32 * 96. / dpi as f32)
}
unsafe fn handle(a: &mut App, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if m==WM_TIMER && w==1 && let Some(note)=a.updates.poll(a.work.lang()) {
        a.status=note;
        InvalidateRect(h,null_mut(),0);
    }
    if a.home.active && let Some(result) = a.home_message(h, m, w, l) {
        return Some(result);
    }
    match m {
        subtools::READY => {
            if !a.poll_subtools() { return Some(0); }
        }
        WM_SIZE => {
            a.end_narrative(h,false);
            a.hide_tip(h);
            a.dpi = GetDpiForWindow(h).max(96) as i32;
            a.w = (l & 65535) as i32 * 96 / a.dpi;
            a.h = ((l >> 16) & 65535) as i32 * 96 / a.dpi;
            a.show_active();
        }
        WM_GETMINMAXINFO => {
            let mm = &mut *(l as *mut MINMAXINFO);
            let d = GetDpiForWindow(h).max(96) as i32;
            mm.ptMinTrackSize = POINT {
                x: 880 * d / 96,
                y: 640 * d / 96,
            };
            return Some(0);
        }
        WM_ERASEBKGND => return Some(1),
        WM_PAINT => {
            if a.coach.is_some() {
                a.paint_coach(h);
            } else {
                paint::draw(a, h);
            }
            return Some(0);
        }
        flow::narrative::SEND => {
            if GetParent(l as HWND) == h && GetFocus() == l as HWND {
                a.end_narrative(h,w as u16==VK_RETURN);
                if w==VK_BACK as usize {a.invoke(h,"desk.guide.back");}
            }
        }
        WM_TIMER if w==39 => {
            if a.direct_tick(){InvalidateRect(h,null_mut(),0);}
            return Some(0);
        }
        WM_TIMER => {
            if a.windows_dirty {
                a.sync_palettes();
            }
            let shape = a.shape_tick(a.clock.elapsed().as_millis() as u64, pressed(VK_SHIFT));
            let narrative = a.poll_photo_pose(h) | a.poll_narrative() | a.direct_tick();
            let changed = a.poll_assistance(h) || narrative;
            let changed = a.poll_public_read(h) || changed;
            let changed = a.poll_subtools() || changed;
            let held = a.liquify_hold();
            if !a.tick() && !a.poll_coach() && !changed && !held && !shape {
                return Some(0);
            }
        }
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => {
            let id = w as u32 & 65535;
            let mut pi = POINTER_PEN_INFO::default();
            if GetPointerPenInfo(id, &mut pi) == 0 {
                return None;
            }
            if a.tablet.is_some() {
                return Some(0);
            }
            if a.pointer.is_some_and(|cur| cur != id) {
                return Some(0);
            }
            let info = pi.pointerInfo;
            let (x, y) = client(h, a.dpi, info.ptPixelLocation);
            let inverted = pi.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0;
            a.record_tip(h, x, y, true, inverted);
            a.tilt = (pi.tiltX as f32, pi.tiltY as f32);
            if info.pointerFlags & POINTER_FLAG_CANCELED != 0 {
                a.hide_tip(h);
                a.finish(true)
            } else if m == WM_POINTERUPDATE
                && a.pointer.is_none()
                && info.pointerFlags & POINTER_FLAG_INCONTACT == 0
            {
                if a.drag == Drag::Idle {
                    a.mouse_hover(h, x as i32, y as i32);
                    a.hover_tip(h);
                }
                return Some(0);
            } else if m == WM_POINTERDOWN {
                if a.drag != Drag::Idle {
                    return Some(0);
                }
                let (source, p) = pen::ink_sample(pi.penMask & PEN_MASK_PRESSURE != 0, pi.pressure);
                a.down(h, x, y, p, inverted, source);
                if a.drag != Drag::Idle {
                    a.pointer = Some(id)
                }
            } else if a.pointer == Some(id) {
                let mut count = info.historyCount.clamp(1, 4096);
                let mut list = vec![pi; count as usize];
                if count > 1 && GetPointerPenInfoHistory(id, &mut count, list.as_mut_ptr()) == 0 {
                    list[0] = pi;
                    count = 1
                }
                for p in list.iter().take(count as usize).rev() {
                    if p.pointerInfo.pointerFlags & POINTER_FLAG_INCONTACT == 0 {
                        continue;
                    }
                    a.tilt = (p.tiltX as f32, p.tiltY as f32);
                    let (x, y) = client(h, a.dpi, p.pointerInfo.ptPixelLocation);
                    let (source, force) =
                        pen::ink_sample(p.penMask & PEN_MASK_PRESSURE != 0, p.pressure);
                    if source == Source::InkUnreported
                        && a.meter.source == Source::Ink
                        && matches!(a.drag, Drag::Draw | Drag::Liquify)
                    {
                        a.motion(x, y, a.meter.now);
                    } else {
                        if matches!(a.drag, Drag::Draw | Drag::Liquify)
                            && source == Source::Ink
                            && a.meter.source == Source::InkUnreported
                        {
                            a.meter.source = source;
                        }
                        a.motion(x, y, force);
                    }
                }
                if m == WM_POINTERUP {
                    a.finish(false)
                }
            } else {
                return Some(0);
            }
            a.last_pen = Some(Instant::now())
        }
        tablet::PROXIMITY => {
            if !a.tablet.as_ref().is_some_and(|t| t.matches(w)) {
                return Some(0);
            }
            if l & 0xffff == 0 {
                tooltips::dismiss_all();
                a.hide_tip(h);
            }
            if l & 0xffff == 0 && a.tablet_down {
                a.finish(false);
                a.tablet_down = false;
                a.last_pen = Some(Instant::now());
            } else {
                return Some(0);
            }
        }
        tablet::PACKET => {
            let Some((pt, p, eraser, tilt)) = a.tablet.as_ref().and_then(|t| t.read(w, l)) else {
                return Some(0);
            };
            let (x, y) = client(h, a.dpi, pt);
            a.tilt = tilt;
            a.record_tip(h, x, y, true, eraser);
            if !a.wintab_sample(h, x, y, p, eraser) {
                if a.drag == Drag::Idle && p <= 0. {
                    a.mouse_hover(h, x as i32, y as i32);
                    a.hover_tip(h);
                }
                return Some(0);
            }
        }
        WM_MBUTTONDOWN | WM_MBUTTONUP | WM_MOUSEWHEEL | WM_RBUTTONDOWN if a.coach.is_some() => {
            return Some(0);
        }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_MBUTTONUP => {
            if a.pointer.is_some()
                || a.tablet_down
                || (GetMessageExtraInfo() as usize & 0xffffff00) == 0xff515700
            {
                return Some(0);
            }
            let (x, y) = a.xy(l);
            let mx = l as i16 as f32 * 96. / a.dpi as f32;
            let my = (l >> 16) as i16 as f32 * 96. / a.dpi as f32;
            // A tablet can emit a second mouse move for the same hover. Keep
            // the pen angle, inversion and subpixel position for that event.
            if m == WM_MOUSEMOVE
                && a.drag == Drag::Idle
                && a.tip.last_pen.is_some_and(|t| t.elapsed().as_millis() < 45)
                && a.tip
                    .position
                    .is_some_and(|(px, py)| (px - mx).hypot(py - my) < 3.)
            {
                return Some(0);
            }
            a.record_tip(h, mx, my, false, false);
            a.tilt = (0., 0.);
            match m {
                WM_LBUTTONDOWN | WM_MBUTTONDOWN => {
                    if matches!(
                        a.drag,
                        Drag::Vector | Drag::Transform | Drag::Liquify | Drag::LiquifySlider(_)
                    ) {
                        return Some(0);
                    }
                    if a.last_pen.is_some_and(|t| t.elapsed().as_millis() < 40) {
                        return Some(0);
                    }
                    if m == WM_MBUTTONDOWN {
                        a.drag = Drag::Pan(x, y)
                    } else {
                        a.down(h, mx, my, 1., false, Source::Mouse)
                    }
                    if a.drag != Drag::Idle {
                        SetCapture(h);
                    }
                }
                WM_MOUSEMOVE => {
                    if a.drag == Drag::Idle {
                        a.mouse_hover(h, x, y);
                        a.hover_tip(h);
                        return Some(0);
                    }
                    a.motion(mx, my, 1.)
                }
                _ => {
                    if a.drag != Drag::Idle {
                        a.motion(mx, my, 1.);
                        a.finish(false);
                        ReleaseCapture();
                    }
                }
            }
        }
        WM_MOUSEWHEEL => {
            if a.drag != Drag::Idle {
                return Some(0);
            }
            let (x, y) = client(
                h,
                a.dpi,
                POINT {
                    x: l as i16 as _,
                    y: (l >> 16) as i16 as _,
                },
            );
            a.record_tip(h, x, y, false, false);
            let delta = (w >> 16) as i16 as i32;
            if a.document_hit(x as i32, y as i32).is_some() {
                a.invoke(
                    h,
                    if delta < 0 {
                        "tab.next"
                    } else {
                        "tab.previous"
                    },
                );
            } else if a.painter() && !a.focus && !a.in_view(x as i32, y as i32) {
                a.dock_scroll(x as i32, y as i32, delta);
            } else if x >= a.right() as f32 {
                a.scroll = (a.scroll as i32 + delta.signum() * 2).clamp(
                    0,
                    a.work.e.doc().layer_count().saturating_sub(a.slots()) as i32,
                ) as usize;
            } else {
                a.zoom_to(x as _, y as _, 1.15f32.powf(delta as f32 / 120.))
            }
        }
        WM_KEYDOWN => {
            if w as u16 == VK_ESCAPE && a.drag == Drag::Idle && a.public_read.is_some() {
                a.cancel_public_read();
            } else if w as u16 == VK_ESCAPE && a.drag == Drag::Idle && a.assistance.pending() {
                a.cancel_assistance();
            } else {
                a.key(h, w as u16);
            }
            a.sync_pointer_icon(h);
        }
        WM_KEYUP if a.shapes.reviewing() && matches!(w as u16, VK_SHIFT | VK_SPACE) => {
            a.shape_key(w as u16, false);
            a.sync_pointer_icon(h);
        }
        WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP
            if matches!(w as u16, VK_MENU | VK_SPACE | VK_CONTROL) =>
        {
            a.sync_pointer_icon(h);
            if m == WM_SYSKEYDOWN || m == WM_SYSKEYUP {
                InvalidateRect(h, null_mut(), 0);
                return None;
            }
        }
        WM_SYSKEYDOWN
            if w as u16 == VK_BACK
                || w as u16 == VK_DELETE
                || matches!(w as u16, VK_E | VK_S) && pressed(VK_SHIFT)
                || pressed(VK_CONTROL)
                    && matches!(w as u16, VK_0 | VK_NUMPAD0 | VK_K | VK_Y | VK_E) =>
        {
            a.key(h, w as u16)
        }
        WM_SYSKEYDOWN if pressed(VK_MENU) && a.drag == Drag::Idle && a.coach.is_none() => {
            let k = match w as u16 {
                VK_F => Some("file"),
                VK_E => Some("edit"),
                VK_C => Some("canvas"),
                VK_L => Some("layer"),
                VK_S => Some("select"),
                VK_V => Some("view"),
                VK_I => Some("filter"),
                VK_W => Some("settings"),
                VK_P => Some("pages"),
                _ => None,
            }?;
            a.show_menu(h, k, Some((5, 26)))
        }
        WM_RBUTTONDOWN => {
            if a.shapes.reviewing() {
                return Some(0);
            }
            let (x, y) = a.xy(l);
            if a.drag == Drag::Idle {
                if a.liquify.is_none()
                    && let Some((_, Click::Layer(i))) = a
                        .layout()
                        .into_iter()
                        .find(|(r, c)| matches!(c, Click::Layer(_)) && hit(*r, x, y))
                    && !a.work.e.layer_selected(i)
                {
                    a.work.choose_layer(i);
                }
                a.show_menu(
                    h,
                    if a.liquify.is_some() {
                        "liquify"
                    } else if a.transform_ui.is_some() {
                        "transform"
                    } else if x >= a.layer_left() && y >= a.layer_top() {
                        "layer"
                    } else if a.in_view(x, y) && a.work.doc().current().kind == Kind::Vector {
                        "vector"
                    } else if a.work.tool.comic() {
                        "comic"
                    } else {
                        "brush"
                    },
                    None,
                )
            }
        }
        WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
            if a.sync_pointer_icon(h) {
                return Some(1);
            }
            return None;
        }
        windows_sys::Win32::UI::Controls::WM_MOUSELEAVE => {
            a.hide_tip(h);
            if a.hover.take().is_some() {
                InvalidateRect(h, null_mut(), 0);
            }
            return Some(0);
        }
        WM_POINTERLEAVE if a.tablet.is_none() && a.pointer.is_none() => {
            a.hide_tip(h);
            return Some(0);
        }
        WM_ACTIVATE => {
            let on = w & 65535 != 0;
            if !on {
                a.hide_tip(h);
                a.discard_shape();
                a.finish(
                    a.coach.is_some()
                        || matches!(
                            a.drag,
                            Drag::Vector | Drag::Transform | Drag::Liquify | Drag::LiquifySlider(_)
                        ),
                );
                a.tablet_down = false
            }
            if let Some(ref t) = a.tablet
                && !t.active(on)
                && on
            {
                a.tablet = None;
                a.status = "WinTab 重新連線失敗，暫用 Ink。F6 重試".into();
            }
        }
        WM_POINTERCAPTURECHANGED => {
            if a.pointer == Some(w as u32 & 65535) {
                a.finish(
                    a.coach.is_some()
                        || matches!(
                            a.drag,
                            Drag::Vector | Drag::Transform | Drag::Liquify | Drag::LiquifySlider(_)
                        ),
                )
            }
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            if a.pointer.is_none() && !a.tablet_down {
                a.finish(
                    a.coach.is_some()
                        || matches!(
                            a.drag,
                            Drag::Vector | Drag::Transform | Drag::Liquify | Drag::LiquifySlider(_)
                        ),
                )
            }
        }
        WM_QUERYENDSESSION => {
            a.finish(false);
            return Some(a.flush() as _);
        }
        WM_CLOSE => {
            a.discard_shape();
            a.finish(false);
            if !a.close_liquify(h) || !a.close_transform(h) {
                return Some(0);
            }
            if !a.flush() && !a.save_before_exit(h) {
                msg(
                    h,
                    a.work.lang().text(
                        "未能保存，畫布仍開啟。請另存到可寫入的位置。",
                        "保存できません。各キャンバスを別名で保存してください。",
                        "Your canvases remain open. Save each to a writable location.",
                    ),
                    MB_ICONERROR,
                );
                return Some(0);
            }
            a.remember();
            a.updates.on_clean_exit();
            a.cancel_public_read();
            a.close_palettes();
            a.tablet = None;
            DestroyWindow(h);
            return Some(0);
        }
        _ => return None,
    }
    if a.home.active {
        a.close_palettes();
        InvalidateRect(h, null_mut(), 0);
        return Some(0);
    }
    if a.windows_dirty {
        a.sync_palettes()
    }
    if !a.work.is_brushing() {
        a.paint_palettes()
    }
    if let Some(clip) = a.coach.as_ref().and_then(|panel| panel.live_rect(a.dpi)) {
        InvalidateRect(h, &clip, 0);
    } else if (a.drag == Drag::Liquify || a.drag == Drag::Draw && a.work.is_brushing())
        && a.work.angle == 0.
        && !a.work.mirror_x
        && !a.work.view.mirror_y
        && a.work.preview != Preview::Contrast
        && matches!(m, WM_POINTERUPDATE | WM_MOUSEMOVE | tablet::PACKET)
    {
        a.invalidate_tip(h);
        let damage = if a.drag == Drag::Liquify {
            a.liquify_dirty_bounds()
        } else {
            a.work.e.dirty_bounds()
        };
        if let Some([left, top, right, bottom]) = damage {
            let r = a.projection().frame(a.dpi as f32 / 96.);
            let (x, y, w, height) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
            let sx = |p: usize| x + (p as f64 * w as f64 / a.work.e.doc().width() as f64) as i32;
            let sy =
                |p: usize| y + (p as f64 * height as f64 / a.work.e.doc().height() as f64) as i32;
            let clip = RECT {
                left: sx(left) - 5,
                top: sy(top) - 5,
                right: sx(right) + 5,
                bottom: sy(bottom) + 5,
            };
            InvalidateRect(h, &clip, 0);
        }
        let bar = rect(
            0,
            (a.h - STATUS) * a.dpi / 96,
            330 * a.dpi / 96,
            (STATUS + 1) * a.dpi / 96,
        );
        InvalidateRect(h, &bar, 0);
    } else {
        InvalidateRect(h, null_mut(), 0);
    }
    Some(0)
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(result)=flow::narrative::color(h,m,w,l) {return result;}
    if tooltips::message(h, m, w, l) {
        return 0;
    }
    if m == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if m == WM_DPICHANGED {
        let r = *(l as *const RECT);
        SetWindowPos(
            h,
            null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        return 0;
    }
    let result = STATE.with(|s| {
        let Ok(mut app) = s.try_borrow_mut() else {
            return if m == WM_CLOSE { Some(0) } else { None };
        };
        app.as_mut().and_then(|a| handle(a, h, m, w, l))
    });
    result.unwrap_or_else(|| DefWindowProcW(h, m, w, l))
}
/// Copy the last saved workspace once. A new session never writes into
/// a legacy installation or overwrites a file the artist already opened.
fn migrate_workspace(old: &Path, new: &Path) -> std::io::Result<()> {
    use std::io::{Read, Write};
    if !old.is_dir() || new.join("migration-v1.done").exists() {
        return Ok(());
    }
    for name in [
        "preferences.json",
        "pen-input-v1.txt",
        "workspace.json",
        "session.irsp",
        "session.irsp.bak",
    ] {
        let src = old.join(name);
        let dst = new.join(name);
        if !src.is_file() || dst.try_exists()? {
            continue;
        }
        let file = std::fs::File::open(&src)?;
        let limit = if name.starts_with("session.") {
            LIMIT
        } else {
            1024 * 1024
        };
        if file.metadata()?.len() > limit as u64 {
            continue;
        }
        let mut bytes = Vec::new();
        file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > limit {
            continue;
        }
        let mut handle = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&dst)?;
        handle.write_all(&bytes)?;
        handle.sync_all()?;
    }
    std::fs::write(
        new.join("migration-v1.done"),
        b"Copied. Source folder unchanged.\n",
    )
}
fn import_workspace_prefs(root: &Path, dir: &Path) -> std::io::Result<()> {
    let old = root.join("Irism/Workspace");
    if !old.is_dir() {
        return migrate_workspace(&root.join("Irispectrum/Workspace"), dir);
    }
    let flag = dir.join("m2-preferences.done");
    if flag.exists() {
        return Ok(());
    }
    // M2 and M3 autosaves never share a directory. Keep the legacy originals.
    for name in [
        "pen-input-v1.txt",
        "preferences.json",
        "workspace.json",
        "flows.json",
        "brushes.sqlite3",
    ] {
        let src = old.join(name);
        let dst = dir.join(name);
        if !src.is_file() || dst.try_exists()? {
            continue;
        }
        // Do not clone a brush DB while its writer has a journal open.
        if name == "brushes.sqlite3"
            && ["-wal", "-journal"]
                .iter()
                .any(|s| old.join(format!("{name}{s}")).exists())
        {
            continue;
        }
        let part = dir.join(format!("migration-{name}.part"));
        std::fs::copy(src, &part)?;
        std::fs::rename(part, dst)?;
    }
    std::fs::write(
        flag,
        b"Settings copied only. M2 sessions remain in Workspace.",
    )
}
fn main() {
    if updates::installer_entry(){return;}
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null_mut());
        let smoke = std::env::args().any(|v| v == "--smoke-test");
        let probe = std::env::args().any(|v| v == "--tablet-check");
        // A second, independent workspace can be used while another editor
        // owns the main recovery journal. Never import its open documents.
        let separate = std::env::args_os().any(|v| v == "--separate-workspace") || std::env::current_exe().ok().is_some_and(|p| p.file_stem().is_some_and(|stem|stem.eq_ignore_ascii_case("Irism-Independent")));
        let name = wide(if probe || smoke {
            "IrismStudioDiagnostics"
        } else if separate {
            "IrismStudioIndependent"
        } else {
            "IrismStudioM3"
        });
        let dir = if smoke || probe {
            std::env::current_dir().unwrap().join("target/smoke")
        } else {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
                .join(if separate { "Irism/Workspace-Independent" } else { "Irism/Workspace-M3" })
        };
        if let Err(err) = std::fs::create_dir_all(&dir) {
            msg(null_mut(), &err.to_string(), MB_ICONERROR);
            return;
        }
        let csp_import = std::env::args_os().any(|a| a == "--csp-import");
        if !smoke && !probe {
            let old = FindWindowW(name.as_ptr(), null_mut());
            if !old.is_null() {
                ShowWindow(old, SW_RESTORE);
                SetForegroundWindow(old);
                if csp_import {
                    msg(old,"請先儲存作品並關閉已開啟的 Irism，再啟動 CSP 移轉。\nPlease save and close Irism before starting CSP import.",MB_OK|MB_ICONINFORMATION);
                }
                return;
            }
            if separate {
                if let Some(root) = dir.parent() {
                    let base = root.join("Workspace-M3");
                    for item in ["preferences.json", "pen-input-v1.txt", "workspace.json", "flows.json", "brushes.sqlite3"] {
                        let from=base.join(item);
                        let to=dir.join(item);
                        if from.is_file() && !to.exists() {
                            if item=="brushes.sqlite3" && ["brushes.sqlite3-wal","brushes.sqlite3-journal"].iter().any(|item|base.join(item).exists()) {
                                continue;
                            }
                            if let Err(e)=std::fs::copy(&from,&to) {
                                msg(null_mut(), &format!("{item}\n{e}"), MB_ICONWARNING);
                            }
                        }
                    }
                }
            } else if let Some(root) = dir.parent().and_then(Path::parent)
                && let Err(e) = import_workspace_prefs(root, &dir)
            {
                msg(
                    null_mut(),
                    &format!("舊工作區仍保留。無法複製設定或工作階段。\n{e}"),
                    MB_ICONWARNING,
                );
            }
        }
        if !probe
            && let Ok(exe) = std::env::current_exe()
            && let Some(root) = exe.parent()
        {
            // Only the offset directories are read at launch. Actual cases
            // are loaded on the first composition, never on a pen event.
            let db = irism_core::reference::atlas::Catalog::open(&root.join("knowledge")).ok();
            irism_core::reference::atlas::activate(db);
        }
        let welcome = !smoke && !probe && csp_import;
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            // MAKEINTRESOURCEW(1): the resource identifier is never dereferenced.
            hIcon: LoadIconW(instance, std::ptr::without_provenance::<u16>(1)),
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let dpi = GetDpiForSystem() as i32;
        let w =
            (if smoke { 1780 } else { 1400 } * dpi / 96).min(GetSystemMetrics(SM_CXSCREEN) - 40);
        let h = (if smoke { 1040 } else { 918 } * dpi / 96).min(GetSystemMetrics(SM_CYSCREEN) - 80);
        STATE.with(|s| {
            let app = if smoke || probe {
                App::init(dir.clone())
            } else {
                let first = migration::first(&dir);
                let mut app = App::init_workspace(dir.clone(), Engine::new(1, 1, 1).unwrap());
                app.prepare_launch();
                app.updates.startup(separate);
                app.home.first_visit = first;
                app.assistance.activate();
                app
            };
            *s.borrow_mut() = Some(app);
        });
        let hw = CreateWindowExW(
            0,
            name.as_ptr(),
            wide(if separate { "Irism  ·  Independent" } else { "Irism" }).as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hw.is_null() {
            msg(
                hw,
                &std::io::Error::last_os_error().to_string(),
                MB_ICONERROR,
            );
            return;
        }
        if !smoke {
            STATE.with(|s| s.borrow_mut().as_mut().unwrap().setup_pen(hw));
        }
        STATE.with(|s| s.borrow_mut().as_mut().unwrap().hwnd = hw);
        STATE.with(|s| apply_frame_theme(hw, s.borrow().as_ref().unwrap().painter()));
        if probe {
            let result = STATE.with(|s| {
                let mut state = s.borrow_mut();
                let app = state.as_mut().unwrap();
                if let Some(tab) = app.tablet.as_ref() {
                    let enabled = tab.active(true);
                    format!(
                        "WinTab={enabled} device={} axis={}..{} XY={:?} tilt={:?}",
                        tab.device, tab.low, tab.max, tab.mapping, tab.tilt_range
                    )
                } else {
                    "WinTab unavailable".to_owned()
                }
            });
            STATE.with(|s| s.borrow_mut().as_mut().unwrap().tablet = None);
            std::fs::write(dir.join("tablet-check.txt"), &result).unwrap();
            DestroyWindow(hw);
            if !result.starts_with("WinTab=true") {
                std::process::exit(2)
            }
            return;
        }
        SetTimer(hw, 1, 200, None);
        if smoke {
            smoke_test(hw, &dir)
        } else {
            if let Some(path) = std::env::args_os()
                .nth(1)
                .map(PathBuf::from)
                .filter(|p| p.is_file())
            {
                STATE.with(|s| {
                    let mut state = s.borrow_mut();
                    let app = state.as_mut().unwrap();
                    if let Err(e) = app.open_or_create(hw, "file.open", Some(path)) {
                        msg(hw, &e, MB_ICONERROR);
                    }
                });
            }
            ShowWindow(hw, SW_SHOW);
            UpdateWindow(hw);
            if welcome {
                STATE.with(|s| {
                    let mut state=s.borrow_mut();
                    let app=state.as_mut().unwrap();
                    migration::welcome(app,hw,&dir,csp_import);
                    app.reload_subtools();
                    app.show_active();
                });
                InvalidateRect(hw,null_mut(),0);
            }
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
unsafe fn smoke_test(h: HWND, dir: &Path) {
    std::panic::set_hook(Box::new(|info| {
        let _ = std::fs::write("target/smoke/error.txt", info.to_string());
    }));
    if let Some(db) = irism_core::reference::atlas::current() {
        use irism_core::reference::{explore_scene, interpret_edit};
        let start = Instant::now();
        let text = "三個人在街角擺出不同的姿勢";
        let plan = explore_scene(text, 2026).unwrap();
        let elapsed = start.elapsed();
        let repeat = explore_scene(text, 2026).unwrap();
        assert_eq!(plan.scenes, repeat.scenes);
        let sample = &plan.scenes[0];
        assert_eq!(sample.figures.len(), 3);
        let edit = interpret_edit(sample, "透視更誇張一點").unwrap();
        assert_eq!(edit.preview.figures, sample.figures);
        assert_eq!(edit.preview.light, sample.light);
        let (reads, hits, errors) = db.usage();
        assert!(reads > 0 && errors == 0);
        if let Some(stats) = db.light_stats() {
            assert!(db.light_reads() > 0);
            assert!(db.stats().measured + stats.compressed >= 4u64 << 30);
            std::fs::write(
                dir.join("lighting.txt"),
                format!("{stats:?}, {} light payloads read", db.light_reads()),
            )
            .unwrap();
        }
        let status = format!(
            "{:?}, {reads} reads, {hits} cache hits, {errors} faults, first composition {elapsed:?}, replay and guided camera OK",
            db.stats()
        );
        std::fs::write(dir.join("atlas.txt"), status).unwrap();
    }
    let point = |x: i32, y: i32| -> isize { (x | (y << 16)) as _ };
    let mut client_area = RECT::default();
    GetClientRect(h, &mut client_area);
    SendMessageW(h, WM_SIZE, 0, point(client_area.right, client_area.bottom));
    let (x, y, d) = STATE.with(|s| {
        let mut a = s.borrow_mut();
        let a = a.as_mut().unwrap();
        a.work = Studio::new(blank());
        a.spaces = Workspaces::default();
        a.sync_color();
        a.checkpoint = Checkpoint::new(None);
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        (((r.right - 245 * a.dpi / 96) / 2), r.bottom / 2, a.dpi)
    });
    SendMessageW(h, WM_LBUTTONDOWN, 1, point(x - 50, y));
    SendMessageW(h, WM_MOUSEMOVE, 1, point(x + 40, y + 20));
    SendMessageW(h, WM_LBUTTONUP, 0, point(x + 55, y - 20));
    STATE.with(|s| {
        let mut a = s.borrow_mut();
        let a = a.as_mut().unwrap();
        assert_eq!(a.meter.source, Source::Mouse);
        assert!(a.work.e.can_undo());
        a.work.e.undo();
        assert_eq!(a.work.e.doc().tile_count(), 0);
        a.work.e.redo();
        let x = x as f32 * 96. / d as f32;
        let y = y as f32 * 96. / d as f32;
        a.work.brush.diameter = 48.;
        a.work.brush.rgb = [37, 112, 99];
        a.sync_color();
        a.down(h, x - 100., y + 80., 0.15, false, Source::Ink);
        for i in 1..=160 {
            let f = i as f32 / 160.;
            a.motion(
                x - 100. + f * 200.,
                y + 80. + 30. * (f * std::f32::consts::TAU).sin(),
                f,
            )
        }
        a.finish(false);
        assert!(a.flush());
        let file = a.session.clone();
        assert_eq!(
            a.work.e.doc().encode(),
            Engine::open(&file).unwrap().doc().encode()
        );
        a.work
            .e
            .doc()
            .export(&dir.join("pen-test.png"), true)
            .unwrap();
    });
    let palette = STATE.with(|s| {
        let mut a = s.borrow_mut();
        let a = a.as_mut().unwrap();
        a.spaces.current.float(Pane::Wheel, -60000, -60000);
        a.sync_palettes();
        let tool = a.aux[Pane::Wheel as usize];
        assert!(!tool.is_null());
        let mut area = RECT::default();
        GetWindowRect(tool, &mut area);
        assert!(area.left > -60000 && area.top > -60000);
        tool
    });
    InvalidateRect(palette, null_mut(), 0);
    SendMessageW(palette, WM_PAINT, 0, 0);
    SendMessageW(palette, WM_CLOSE, 0, 0);
    STATE.with(|s| {
        let mut a = s.borrow_mut();
        let a = a.as_mut().unwrap();
        assert!(a.spaces.current.floating.is_empty());
        a.sync_palettes();
        assert!(a.aux.iter().all(|w| w.is_null()));
        a.spaces = Workspaces::default();
        a.flow.cursor = pointer_preview::Style::Shape;
        a.work.brush.diameter = 180.;
        let (x, y, w, height) = a.frame();
        a.tip.position = Some((x as f32 + w as f32 * 0.71, y as f32 + height as f32 * 0.31));
    });
    InvalidateRect(h, null_mut(), 0);
    SendMessageW(h, WM_PAINT, 0, 0);
    SendMessageW(h, WM_CLOSE, 0, 0);
    std::fs::write(
        dir.join("ok.txt"),
        "Win32 input, undo, redo, save, reload, export OK",
    )
    .unwrap();
}
#[cfg(test)]
mod pressure_tests {
    use super::*;
    fn small_page() -> App {
        let dir = std::env::temp_dir().join(format!("irism-pen-{}", blank().doc().id()));
        let mut a = App::init(dir);
        a.work = Studio::new(Engine::new(192, 128, 1).unwrap());
        a.work.prefs.assists = false;
        a.work.choose(Tool::Ink);
        a.work.brush.diameter = 24.;
        a.screen.resize(192 * 128 * 4, 255);
        a
    }

    // handle() invalidates its HWND on return. Target a message-only test
    // window, never a null HWND (which would invalidate the whole desktop).
    struct Sink(HWND);
    impl Sink {
        unsafe fn new() -> Self {
            let h = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null_mut(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            );
            assert!(!h.is_null());
            Self(h)
        }
    }
    impl Drop for Sink {
        fn drop(&mut self) {
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }

    #[test]
    fn pen_focus_loss_finishes_once_and_allows_a_fresh_stroke() {
        let sink = unsafe { Sink::new() };
        for source in [Source::WinTab, Source::Ink] {
            let mut a = small_page();
            // Start after decoding contact so modifiers on the real keyboard
            // cannot turn our synthetic stroke into a pan or eyedropper.
            assert!(a.work.begin(Sample::new(40., 50., 0.4), false, None));
            a.drag = Drag::Draw;
            a.meter.begin(source, 0.4);
            a.tablet_down = source == Source::WinTab;
            a.pointer = (source == Source::Ink).then_some(19);
            a.work.update(Sample::new(65., 55., 0.8));
            unsafe {
                a.set_pen(sink.0, Mode::Ink, false);
                assert_eq!(a.meter.source, source);
                assert!(a.work.is_brushing());
                handle(&mut a, sink.0, WM_ACTIVATE, 0, 0);
                assert!(!a.tablet_down && a.pointer.is_none() && a.drag == Drag::Idle);
                assert!(!a.work.busy());
                assert_eq!(a.work.e.history_position(), (1, 1));
                assert!(!a.wintab_sample(sink.0, 0., 0., 0., false));
                handle(&mut a, sink.0, WM_POINTERCAPTURECHANGED, 19, 0);
                handle(&mut a, sink.0, WM_ACTIVATE, 1, 0);
            }
            assert_eq!(a.work.e.history_position(), (1, 1));
            assert!(a.work.begin(Sample::new(150., 90., 1.), false, None));
            assert!(a.work.finish());
            assert_eq!(a.work.e.history_position(), (2, 2));
            assert_eq!(a.work.doc().pixel(0, 105, 75)[3], 0);
        }
    }

    #[test]
    fn ink_capture_change_only_ends_the_matching_pointer() {
        let mut a = small_page();
        let sink = unsafe { Sink::new() };
        assert!(a.work.begin(Sample::new(32., 36., 0.8), false, None));
        a.drag = Drag::Draw;
        a.pointer = Some(7);
        a.meter.begin(Source::Ink, 0.8);
        unsafe {
            handle(&mut a, sink.0, WM_POINTERCAPTURECHANGED, 8, 0);
            handle(&mut a, sink.0, WM_CAPTURECHANGED, 0, 0);
            assert!(a.work.is_brushing() && a.pointer == Some(7));
            // The upper word carries flags, not part of the pointer ID.
            handle(&mut a, sink.0, WM_POINTERCAPTURECHANGED, 0x10007, 0);
        }
        assert!(a.pointer.is_none() && a.drag == Drag::Idle && !a.work.busy());
        assert_eq!(a.work.e.history_position(), (1, 1));
        assert!(a.work.e.undo());
        assert_eq!(a.work.doc().tile_count(), 0);
    }

    #[test]
    fn pen_inversion_erases_only_the_current_stroke_and_undo_restores_ink() {
        let mut a = small_page();
        let contact = Sample::new(96., 64., 1.);
        let brush = a.work.brush;
        assert!(a.work.begin(contact, false, None));
        assert!(a.work.finish());
        let ink = a.work.doc().pixel(0, 96, 64);
        assert_eq!(ink[3], 255);
        for source in [Source::Ink, Source::WinTab] {
            assert!(a.work.begin(contact, true, None));
            a.drag = Drag::Draw;
            a.meter.begin(source, 1.);
            if source == Source::WinTab {
                a.tablet_down = true;
                assert!(unsafe { a.wintab_sample(null_mut(), 0., 0., 0., true) });
            } else {
                a.pointer = Some(3);
                a.finish(false);
            }
            assert_eq!(a.work.doc().pixel(0, 96, 64)[3], 0);
            assert_eq!(a.work.brush, brush);
            assert_eq!(a.work.tool, Tool::Ink);
            assert!(a.work.e.undo());
            assert_eq!(a.work.doc().pixel(0, 96, 64), ink);
        }
        assert!(a.work.begin(Sample::new(133., 64., 1.), false, None));
        assert!(a.work.finish());
        assert_eq!(a.work.doc().pixel(0, 133, 64), ink);
    }
    #[test]
    fn wintab_stroke_wins_over_mouse_emulation() {
        let dir = std::env::temp_dir().join(format!("m1-sim-{}", blank().doc().id()));
        let mut a = App::init(dir);
        a.work.brush.diameter = 80.;
        let h = null_mut();
        let (x, y, w, hgt) = a.frame();
        let start = x as f32 + w as f32 * 0.3;
        let end = x as f32 + w as f32 * 0.7;
        let cy = y as f32 + hgt as f32 * 0.5;
        unsafe {
            a.down(h, start, cy, 1., false, Source::Mouse);
            assert!(a.wintab_sample(h, start, cy, 0.05, false));
            assert_eq!(a.meter.source, Source::WinTab);
            for j in 1..=80 {
                let t = j as f32 / 80.;
                a.wintab_sample(h, start + t * (end - start), cy, 0.05 + 0.88 * t, false);
            }
            assert!(a.wintab_sample(h, end, cy, 0., false));
        }
        assert!(!a.work.e.is_drawing());
        assert_eq!(a.meter.count, 81);
        let sx = a.point(start, cy, 1.).x as usize;
        let ex = a.point(end, cy, 1.).x as usize;
        assert_eq!(a.work.e.doc().pixel(0, sx, 1044)[3], 0);
        assert_eq!(a.work.e.doc().pixel(0, ex, 1044)[3], 255);
        assert!(a.work.e.undo());
        assert_eq!(a.work.e.doc().tile_count(), 0);
        assert!(!a.work.e.can_undo());
    }
    #[test]
    fn hovering_and_padding_do_not_paint() {
        let dir = std::env::temp_dir().join(format!("m1-sim-{}", blank().doc().id()));
        let mut a = App::init(dir);
        let h = null_mut();
        unsafe {
            assert!(!a.wintab_sample(h, 390., 392., 0., false));
            assert!(!a.wintab_sample(h, -160., 420., 0.82, false));
            assert!(!a.work.e.is_drawing());
            assert!(!a.work.e.can_undo());
            assert!(a.wintab_sample(h, 390., 392., 0.21, false));
            assert!(a.wintab_sample(h, 392., 395., 0.87, false));

            a.finish(true);
            a.tablet_down = false;
            assert!(!a.work.e.can_undo());
            assert_eq!(a.work.e.doc().tile_count(), 0);
        }
    }
}
