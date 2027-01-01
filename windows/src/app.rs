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
mod subview;
mod spectrum_ui;



mod dialogs;
mod framing;
mod file_drop;
mod documents;
mod flow;
mod freestyle;
mod selection_tools;
mod menu_skin;
mod menu_hints;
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
mod spatial_fill;
mod publishing;
mod reference_window;
mod secondary_view;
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
mod pen_profiles;
mod issue;
mod pen_identity;
mod packet;
mod pen_keys;
mod calibration;
mod sampling;
mod gesture_setup;
mod onboarding;
mod resources;
mod pointer_preview;
mod scroll_ui;
mod canvas_scroll;
mod open_focus;
mod subtools;
mod stage_brushes;
mod tablet;
mod tooltips;
mod shell_files;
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
    Subtool(usize,i32,i32),
    Sample,
    Consumed,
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
    Zoom(i32, i32, i32),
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
    resources:Option<resources::Resources>,
    home: welcome::Home,
    assistance: assistance::Jobs,
    public_read: Option<protection::ReadJob>,
    tip: pointer_preview::TipCursor,
    flow: flow::FlowBook,
    printer: printing::PrintSettings,
    clipboard_version: u32,
    hwnd: HWND,
    pending_open_focus: Option<u128>,
    pan_preview: RefCell<paint::pan::Preview>,
    navigation: paint::view_cache::Navigation,
    reduction: DisplayPyramid,
    spaces: Workspaces,
    windows_dirty: bool,
    aux: [HWND; Pane::ALL.len()],
    observer: reference_window::Observer,
    secondary: secondary_view::Secondary,
    colors: colors_panel::PanelState,
    spectrum_ui: spectrum_ui::Session,
    work: Studio,
    coach: Option<Box<coach_ui::Panel>>,
    liquify: Option<Box<liquify::LiquifyUi>>,
    liquify_brush: LiquifyBrush,
    shapes: freestyle::ShapeAssist,
    polygon: selection_tools::Polygon,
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
    pen_keys:pen_keys::State,
    menu_hints: menu_hints::Hints,
    packet:packet::Input,
    pen_identity:pen_identity::PenIdentity,
    pen_profiles:pen_profiles::Profiles,
    size_scroll: usize,
    hue: f32,
    tilt: (f32, f32),
    twist: Option<f32>,
    clock: Instant,
    save_due: bool,
    last_click: Option<(Instant, usize)>,
    pending_layer_pick: Option<u128>,
    screen: Vec<u8>,
    w: i32,
    h: i32,
    dpi: i32,
    zoom: f32,
    pan: (i32, i32),
    scroll: usize,
    drag: Drag,
    pointer: Option<u32>,
    ink_history: Vec<POINTER_PEN_INFO>,
    tablet: Option<tablet::Tablet>,
    tablet_down: bool,
    pen_reconnect: pen::Reconnect,
    pen_streams: pen::Streams,
    plot_timer: pen::PlotTimer,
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
        Self::init_with_language(dir,e,Lang::Zh)
    }
    fn init_with_language(dir:PathBuf,e:Engine,initial:Lang)->Self{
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
        } else {
            work.prefs.lang=initial;
        }
        let l = work.lang();
        let own_palette = !work.prefs.swatch_groups.is_empty();
        let hue = rgb_hsv(work.brush.rgb)[0];
        let status = l
            .text(
                "就緒  ·  空白鍵平移，滾輪縮放",
                "Space で移動、ホイールで拡大・縮小",
                "Ready  ·  Space to pan, wheel to zoom",
            )
            .to_owned();
        let mut app = Self {
            resources:None,
            home: Default::default(),
            assistance: assistance::Jobs::new(&dir),
            public_read: None,
            tip: Default::default(),
            flow: flow::FlowBook::open(&dir),
            printer: printing::PrintSettings::default(),
            clipboard_version: 0,
            hwnd: null_mut(),
            pending_open_focus: None,
            pan_preview: RefCell::default(),
            navigation:Default::default(),
            reduction:Default::default(),
            spaces,
            windows_dirty: true,
            aux: [null_mut(); Pane::ALL.len()],
            observer: reference_window::Observer::default(),
            secondary: Default::default(),
            colors: colors_panel::PanelState::default(),
            spectrum_ui: Default::default(),
            comics: lettering::Defaults::new(l),
            work,
            coach: None,
            liquify: None,
            liquify_brush: LiquifyBrush::default(),
            shapes: Default::default(),
            polygon: Default::default(),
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
            pen_keys:Default::default(),
            menu_hints:Default::default(),
            packet:Default::default(),
            pen_identity:Default::default(),
            pen_profiles:Default::default(),
            size_scroll: 0,
            origin: None,
            hue,
            tilt: (0., 0.),
            twist: None,
            clock: Instant::now(),
            save_due: false,
            last_click: None,
            pending_layer_pick: None,
            screen: vec![255; sz],
            w: 1120,
            h: 810,
            dpi: 96,
            zoom: 0.,
            pan: (0, 0),
            scroll,
            drag: Drag::Idle,
            pointer: None,
            ink_history: Vec::new(),
            tablet: None,
            tablet_down: false,
            pen_reconnect: pen::Reconnect::default(),
            pen_streams: pen::Streams::default(),
            plot_timer: pen::PlotTimer::default(),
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
        app.recover_brush_settings(&dir);
        app.restore_documents(&dir);
        app.reload_subtools();
        app
    }
    fn pref_path(&self) -> PathBuf {
        self.session.with_file_name("pen-input-v1.txt")
    }
    unsafe fn setup_pen(&mut self, h: HWND) {
        windows_sys::Win32::UI::Controls::RegisterPointerDeviceNotifications(h, 0);
        let pref = std::fs::read_to_string(self.pref_path()).ok();
        let desired = Mode::from_config(pref.as_deref());
        let desired=self.load_pen_profiles(desired);
        self.set_pen(h, desired, false);
    }
    unsafe fn set_pen(&mut self, h: HWND, desired: Mode, persist: bool) {
        if self.drag != Drag::Idle {
            return;
        }
        self.tablet = None;
        self.pen_identity.reset();
        self.tablet_down = false;
        self.pointer = None;
        self.mouse_start = None;
        self.last_pen = None;
        self.tilt = (0., 0.);
        self.twist = None;
        self.pen_reconnect = pen::Reconnect::default();
        self.pen_streams = pen::Streams::default();
        self.pen_keys.restart();
        self.packet = packet::Input::default();
        self.meter = Meter::default();
        self.input_mode = desired;
        if desired != Mode::Ink {
            self.tablet = tablet::Tablet::new(h).filter(|tab| tab.active(true));
        }
        if self.tablet.is_none() && desired == Mode::WinTab {
            self.status = pen::status::unavailable(self.work.lang()).into();
            // A failed manual switch should not create a driver preference.
            return;
        }
        if persist {
            let saved = std::fs::write(self.pref_path(), desired.value()).is_ok();
            self.status = pen::status::switched(self.work.lang(), desired, self.tablet.is_some(), saved);
        }
    }
    fn modified(&mut self) {
        let (_, total) = self.work.e.history_position();
        self.history_scroll = (total + 1).saturating_sub(self.dock().history_rows);
        self.checkpoint.changed = Instant::now();
        self.status = self
            .work
            .lang()
            .text("自動保存待處理", "自動保存待ち", "Autosave pending")
            .into();
        self.tick_documents();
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
    // A promoted mouse down can beat either pen backend. Only cancel a
    // still-pending, colocated mouse stroke. Never undo committed work.
    unsafe fn yield_mouse_to_pen(&mut self, h: HWND, x: f32, y: f32) {
        if self.drag == Drag::Draw
            && self.meter.source == Source::Mouse
            && self.mouse_start.is_some_and(|(started, mx, my)| {
                started.elapsed().as_millis() < 70 && (x - mx).hypot(y - my) < 20.
            })
        {
            self.finish(true);
            if !h.is_null() && GetCapture() == h {
                ReleaseCapture();
            }
        }
    }
    fn finish_lost_pen(&mut self) {
        self.finish(
            self.coach.is_some()
                || matches!(self.drag, Drag::Vector | Drag::Transform | Drag::Liquify | Drag::LiquifySlider(_)),
        );
        self.tablet_down = false;
        self.tilt = (0., 0.);
        self.twist = None;
        self.last_pen = Some(Instant::now());
    }
    fn plot_interval_ms(&self) -> Option<u32> {
        if self.drag != Drag::Draw || self.home.active || self.packet.line.joining() {
            return None;
        }
        if let Some(panel) = &self.coach {
            panel.plot_interval_ms()
        } else {
            self.work.e.hold_interval_ms()
        }
    }
    fn plot_hold(&mut self, ms: u32) -> bool {
        if self.plot_interval_ms().is_none() { return false; }
        if let Some(panel) = &mut self.coach {
            panel.plot_hold(ms)
        } else {
            self.work.e.hold_brush(ms)
        }
    }
    unsafe fn refresh_tablet(&mut self, h: HWND) {
        let now = Instant::now();
        if !self.pen_reconnect.ready(now)
            || self.pen_streams.pending_ink()
            || self.input_mode == Mode::Ink
            || self.pointer.is_some()
            || h.is_null()
            || GetForegroundWindow() != h
        {
            return;
        }
        if self.tablet_down {
            // A removed tablet can leave us without a final zero-pressure
            // packet. Only recover after a topology change and a quiet period.
            if self.last_pen.is_some_and(|t| t.elapsed().as_millis() < 1500) {
                return;
            }
            self.finish_lost_pen();
        }
        if self.drag != Drag::Idle {
            return;
        }
        self.hide_tip(h);
        self.tilt = (0., 0.);
        self.twist = None;
        self.pen_streams = pen::Streams::default();
        self.pen_keys.restart();
        self.packet = packet::Input::default();
        let connected = self.tablet.take().is_some();
        self.tablet = tablet::Tablet::new(h).filter(|t| t.active(true));
        self.pen_reconnect.attempted(now, self.tablet.is_some());
        if connected != self.tablet.is_some() {
            self.status = pen::status::connection(self.work.lang(), self.tablet.is_some()).into();
            InvalidateRect(h, null_mut(), 0);
        }
    }
    unsafe fn ink_motion(&mut self, h: HWND, sample: &POINTER_PEN_INFO) {
        if self.pointer != Some(sample.pointerInfo.pointerId) {
            return;
        }
        if sample.pointerInfo.pointerFlags & (POINTER_FLAG_INCONTACT | POINTER_FLAG_CANCELED)
            != POINTER_FLAG_INCONTACT
        {
            return;
        }
        let (x, y) = self.pen_client(h,sample.pointerInfo.ptPixelLocation,Source::Ink);
        if !self.pen_streams.accept_ink(sample,(x,y)){return;}
        self.packet.ink_mask=sample.penMask;
        self.tilt = pen::ink_tilt(sample.penMask, sample.tiltX, sample.tiltY);
        self.twist = pen::ink_twist(sample.penMask, sample.rotation);
        let reported = sample.penMask & PEN_MASK_PRESSURE != 0;
        let p = if matches!(self.drag, Drag::Draw | Drag::Liquify) {
            self.meter.ink_motion(reported, sample.pressure)
        } else {
            pen::ink_sample(reported, sample.pressure).1
        };
        let now = self.clock.elapsed().as_millis() as u32;
        self.pen_streams.packet_ms =
            Some(self.pen_streams.ink_ms(sample.pointerInfo.dwTime, now, false));
        self.motion(x, y, p);
        self.pen_streams.packet_ms = None;
    }
    unsafe fn ink_samples(&mut self, h: HWND, id: u32, pi: &POINTER_PEN_INFO) {
        let mut count = pi.pointerInfo.historyCount.clamp(1, 4096);
        // No heap allocation on ordinary, uncoalesced updates.
        if count == 1 {
            self.ink_motion(h, pi);
            return;
        }
        let mut list = std::mem::take(&mut self.ink_history);
        list.resize(count as usize, *pi);
        if GetPointerPenInfoHistory(id, &mut count, list.as_mut_ptr()) == 0 || count == 0 {
            self.ink_motion(h, pi);
        } else {
            // Windows may report more entries than the supplied capacity.
            for p in list.iter().take(count as usize).rev() {
                self.ink_motion(h, p);
            }
        }
        self.ink_history = list;
    }

    unsafe fn route_wintab(
        &mut self, h: HWND, (x, y): (f32, f32), pressure: f32, eraser: bool,
        tilt: (f32, f32), twist: Option<f32>, overflow: bool, time: u32, screen:Option<POINT>,
    ) -> bool {
        if !self.pen_win_gate(h,(x,y),pressure,eraser,overflow,time) {
            return false;
        }
        if overflow && self.tablet_down && self.drag == Drag::Draw && self.work.is_brushing() {
            // A dropped lift in an overrun queue must not draw a line through
            // the space between two unrelated contacts.
            self.finish(false);
            self.tablet_down = false;
        }
        if self.tablet_down && pressure <= 0. {
            self.pen_streams.lifted(Source::WinTab, time, (x, y));
        }
        // A late mirrored packet must never change the active profile.
        // Re-project the first accepted point after applying that pen's offset.
        let (x,y)=if let Some(pt)=screen && pressure>0. && !self.tablet_down
            && self.pointer.is_none() && self.drag==Drag::Idle && !self.work.busy() {
            let key=self.tablet.as_ref().and_then(|tab|tab.profile_key.clone());
            self.observe_pen_device(h,Source::WinTab,key);
            self.pen_client(h,pt,Source::WinTab)
        }else{(x,y)};
        self.tilt = tilt;
        self.twist = if self.tablet_down && pressure <= 0. {
            None
        } else {
            twist
        };
        self.record_tip(h, x, y, true, eraser);
        self.wintab_sample(h, x, y, pressure, eraser)
    }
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
            self.yield_mouse_to_pen(h, x, y);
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
        if let Err(error)=self.save_pen_profiles(){self.status=error;}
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
    pen_client_point(p, dpi)
}
fn pen_client_point(p: POINT, dpi: i32) -> (f32, f32) {
    let dpi = if dpi > 0 { dpi as f32 } else { 96. };
    (p.x as f32 * 96. / dpi, p.y as f32 * 96. / dpi)
}
unsafe fn handle(a: &mut App, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if m == WM_TIMER && w == menu_hints::TIMER {
        a.menu_hints.tick(h);
        return Some(0);
    }
    if matches!(m, WM_KILLFOCUS | WM_CANCELMODE) || (m == WM_ACTIVATE && w & 65535 == 0) {
        a.menu_hints.clear(h);
    }
    if matches!(m, WM_KEYDOWN | WM_SYSKEYDOWN) && w as u16 != VK_MENU {
        a.menu_hints.other_key(h);
    }
    if m == WM_TIMER && w == pen_keys::WHEEL_TIMER {
        a.flush_wheel(h,false);
        return Some(0);
    }
    if m==WM_TIMER && w==paint::pan::TIMER {
        a.pan_idle(h);
        return Some(0);
    }
    if a.pen_before_message(h,m,w,l){return Some(0);}
    if m==WM_DROPFILES{
        if !a.drop_to_subview(w) {
            let mut pt=POINT::default();
            let logical=|v:i32|(v as f32 * 96. / a.dpi.max(1) as f32).floor() as i32;
            let brushes=windows_sys::Win32::UI::Shell::DragQueryPoint(w as _,&mut pt)!=0 && a.painter() && !a.home.active && !a.focus
                && a.regions().area(Pane::Brush).is_some_and(|r|hit(r,logical(pt.x),logical(pt.y)));
            let files = file_drop::take(w);
            a.drop_materials(h, &files,brushes);
        }
        InvalidateRect(h,null_mut(),0);
        return Some(0);
    }
    // Device changes can also arrive while Home consumes the timer.
    if m == WM_TIMER && w == 1 {
        shell_files::deliver(a,h);
        a.refresh_tablet(h);
        a.refresh_download_progress(h);
        a.settle_camera(h);
        a.update_resources();
    }
    if (m == WM_DEVICECHANGE && matches!(w as u32, DBT_DEVNODES_CHANGED | DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE))
        || (m == WM_POINTERDEVICECHANGE && w as u32 & (PDC_ARRIVAL | PDC_REMOVAL) != 0)
        || m == tablet::INFO_CHANGE
        || m == WM_DISPLAYCHANGE
    {
        a.pen_reconnect.request(Instant::now(), a.input_mode);
        a.pen_identity.reset();
        return None;
    }
    if m==WM_TIMER && w==1 && let Some(note)=a.updates.poll(a.work.lang()) {
        a.status=note;
        InvalidateRect(h,null_mut(),0);
    }
    if a.home.active && m == WM_PAINT {
        a.dismiss_secondary();
    }
    if a.home.active && let Some(result) = a.home_message(h, m, w, l) {
        return Some(result);
    }
    if matches!(m, WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_POINTERWHEEL | WM_POINTERHWHEEL)
        && a.secondary_wheel(m, w, l)
    {
        return Some(0);
    }
    if a.mouse_binding(h,m,w,l){
        InvalidateRect(h,null_mut(),0);
        return Some(1);
    }
    match m {
        pen_keys::OPEN_QUICK => {
            if a.drag==Drag::Consumed || a.drag==Drag::Idle {
                if a.drag==Drag::Consumed {a.finish(false);}
                if !h.is_null() && GetCapture()==h {ReleaseCapture();}
                if !h.is_null() && GetForegroundWindow()==h && !a.home.active && !a.work.busy(){
                    a.show_menu(h,"quick",None);
                }
            }
            return Some(0);
        }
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
        WM_TIMER if w == pen::PLOT_TIMER => {
            if IsWindowEnabled(h) == 0 || GetForegroundWindow() != h
                || !a.plot_hold(a.clock.elapsed().as_millis() as u32)
            {
                return Some(0);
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
            // Holding a spray brush means continued painting, not a request
            // to turn the preceding path into a fitted shape.
            let shape = a.plot_interval_ms().is_none()
                && a.shape_tick(a.clock.elapsed().as_millis() as u64, pressed(VK_SHIFT));
            let narrative = a.poll_photo_pose(h) | a.poll_narrative() | a.direct_tick();
            let changed = a.poll_assistance(h) || narrative;
            let changed = a.poll_public_read(h) || changed;
            let changed = a.poll_subview() | a.poll_spectrum() | a.poll_subtools() | a.scroll_subtool_drag() | changed;
            let held = a.liquify_hold();
            let documents = a.tick();
            if a.drag == Drag::Idle && !a.work.busy() && IsWindowEnabled(h)!=0 && GetForegroundWindow()==h {
                a.save_notices(h);
            }
            if !documents && !a.poll_coach() && !changed && !held && !shape {
                return Some(0);
            }
        }
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => {
            let id = w as u32 & 65535;
            let mut pi = POINTER_PEN_INFO::default();
            let read=GetPointerPenInfo(id,&mut pi)!=0;
            if a.pen_next_ink(h,id,m,read.then_some(&pi)){return Some(0);}
            if !read {
                // A disappearing pen can leave no details for its final UP.
                if m == WM_POINTERUP && a.pointer == Some(id) {
                    a.hide_tip(h);
                    a.finish_lost_pen();
                    InvalidateRect(h, null_mut(), 0);
                    return Some(0);
                }
                return None;
            }
            if a.tablet_down || (a.tablet.is_some() && a.input_mode == Mode::WinTab) {
                return Some(0);
            }
            if a.pointer.is_some_and(|cur| cur != id) {
                return Some(0);
            }
            let info = pi.pointerInfo;
            if info.pointerFlags & POINTER_FLAG_CANCELED != 0 && a.pointer != Some(id) {
                return Some(0);
            }
            let (mut x,mut y) = a.pen_client(h,info.ptPixelLocation,Source::Ink);
            if m == WM_POINTERDOWN && !a.pen_streams.ink_down(
                a.input_mode, a.tablet.is_some(), a.tablet_down, GetMessageTime() as u32, (x, y),
            ) {
                return Some(0);
            }
            if (m==WM_POINTERDOWN || (m==WM_POINTERUPDATE && pi.penFlags&PEN_FLAG_BARREL!=0))
                && a.drag==Drag::Idle && !a.work.busy() && !a.pen_streams.pending_ink(){
                let key=a.pen_identity.ink(info.sourceDevice).map(str::to_owned);
                a.observe_pen_device(h,Source::Ink,key);
                (x,y)=a.pen_client(h,info.ptPixelLocation,Source::Ink);
            }
            let inverted = pi.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0;
            a.pen_keys.ink_barrel=pi.penFlags & PEN_FLAG_BARREL!=0;
            if a.barrel_hover(h,Source::Ink,x,y,if info.pointerFlags&POINTER_FLAG_INCONTACT!=0{1.}else{0.},inverted){
                InvalidateRect(h,null_mut(),0);
                return Some(0);
            }
            if a.pointer.is_none() && m != WM_POINTERDOWN
                && (m == WM_POINTERUP || info.pointerFlags & POINTER_FLAG_INCONTACT != 0)
            {
                return Some(0);
            }
            a.record_tip(h, x, y, true, inverted);
            a.tilt = pen::ink_tilt(pi.penMask, pi.tiltX, pi.tiltY);
            a.twist = pen::ink_twist(pi.penMask, pi.rotation);
            if info.pointerFlags & POINTER_FLAG_CANCELED != 0 {
                a.pen_streams.lifted(Source::Ink, GetMessageTime() as u32, (x, y));
                a.hide_tip(h);
                a.tilt = (0., 0.);
                a.twist = None;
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
                a.yield_mouse_to_pen(h, x, y);
                if a.drag != Drag::Idle {
                    return Some(0);
                }
                a.packet.ink_mask=pi.penMask;
                a.pen_start_ink(h,&pi,(x,y),inverted);
            } else if a.pointer == Some(id) {
                a.ink_samples(h, id, &pi);
                if m == WM_POINTERUP || info.pointerFlags & POINTER_FLAG_INCONTACT == 0 {
                    a.pen_streams.lifted(Source::Ink, GetMessageTime() as u32, (x, y));
                    a.twist = None;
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
                a.secondary.leave_tablet();
                if a.pen_keys.hover_source==Some(Source::WinTab){a.finish(false);}
                if let Some(t) = &a.tablet {
                    t.reset_cursor();
                }
                a.pen_streams.wintab_left();
                if a.pointer.is_some() {
                    return Some(0);
                }
                tooltips::dismiss_all();
                a.hide_tip(h);
                a.twist = None;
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
            let Some(reading) = a.tablet.as_ref().and_then(|t| t.read_status(w, l)) else {
                return Some(0);
            };
            let (pt, p, eraser, tilt) = reading.data;
            if a.secondary_packet(pt, p, reading.out_of_range) {
                return Some(0);
            }
            a.pen_keys.buttons=reading.buttons;
            if reading.out_of_range {
                a.pen_keys.left(Source::WinTab);
                a.pen_streams.wintab_left();
                if a.pen_keys.hover_source==Some(Source::WinTab){a.finish(false);}
                if a.pointer.is_some() {
                    return Some(0);
                }
                a.hide_tip(h);
                a.twist = None;
                if a.tablet_down {
                    a.finish_lost_pen();
                    InvalidateRect(h, null_mut(), 0);
                }
                return Some(0);
            }
            let time=GetMessageTime()as u32;
            if !a.tablet_down && a.pointer.is_none() && a.drag==Drag::Idle && !a.work.busy()
                && p==0. && reading.buttons&0xfe!=0 && !a.pen_streams.pending_ink() {
                let key=a.tablet.as_ref().and_then(|t|t.profile_key.clone());
                a.observe_pen_device(h,Source::WinTab,key);
            }
            let (x,y)=a.pen_client(h,pt,Source::WinTab);
            if !a.pen_streams.pending_ink() && a.barrel_hover(h,Source::WinTab,x,y,p,eraser){
                InvalidateRect(h,null_mut(),0);
                return Some(0);
            }
            if !a.route_wintab(h, (x, y), p, eraser, tilt, reading.twist, reading.overflow, time, Some(pt)) {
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
            if a.pen_keys.hover_source.is_some()
                || a.pointer.is_some()
                || a.tablet_down
                || pen::promoted_mouse(GetMessageExtraInfo() as usize)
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
            a.twist = None;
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
                        a.begin_hand_pan(x, y)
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
        WM_HSCROLL | WM_VSCROLL if l == 0 && a.drag == Drag::Idle => {
            return a.canvas_scroll_message(h, m, w);
        }
        WM_POINTERWHEEL | WM_POINTERHWHEEL => {
            let mut pi=POINTER_PEN_INFO::default();
            if a.spaces.pen.uses_driver_buttons() ||
                GetPointerPenInfo(w as u16 as u32,&mut pi)==0 ||
                pi.penFlags&(PEN_FLAG_INVERTED|PEN_FLAG_ERASER)!=0 {return None;}
            let (x,y)=client(h,a.dpi,POINT{x:l as i16 as i32,y:(l>>16) as i16 as i32});
            if !a.in_view(x as i32,y as i32){return None;}
            if a.drag!=Drag::Idle {return Some(0);}
            a.pen_keys.observe(Source::Ink,x,y,false);
            // The low word holds a pointer ID, not mouse modifier flags.
            let before=(a.pan,a.zoom,a.work.angle);
            if a.bound_wheel((w>>16) as i16 as i32,m==WM_POINTERHWHEEL,0,x as i32,y as i32){
                if m == WM_POINTERHWHEEL && before.1 == a.zoom && before.2 == a.work.angle {
                    a.pan_companion(h,x as i32,y as i32);
                }
                if a.zoom!=before.1 || a.work.angle!=before.2 {InvalidateRect(h,null_mut(),0);}
                return Some(0);
            }
            if m == WM_POINTERWHEEL && a.coach.is_none() && a.transform_ui.is_none()
                && a.liquify.is_none() && !a.shapes.reviewing() && !a.home.active
            {
                let delta = (w >> 16) as i16 as i32;
                if !a.defer_axis_zoom(h,0,x as i32,y as i32,delta) {
                    a.zoom_to(x as _, y as _, a.spaces.pen.wheel_zoom(delta));
                    InvalidateRect(h,null_mut(),0);
                }
                return Some(0);
            }
            return None;
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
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
            let before=(a.pan,a.zoom,a.work.angle);
            if a.in_view(x as i32,y as i32)&&a.bound_wheel(delta,m==WM_MOUSEHWHEEL,w,x as i32,y as i32){
                if m == WM_MOUSEHWHEEL && before.1 == a.zoom && a.work.angle == before.2 {
                    a.pan_companion(h,x as i32,y as i32);
                }
                if a.zoom!=before.1 || a.work.angle!=before.2 {InvalidateRect(h,null_mut(),0);}
                return Some(0);
            }else if m==WM_MOUSEHWHEEL{return None;}
            else if a.document_hit(x as i32, y as i32).is_some() {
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
                if a.defer_axis_zoom(h,w,x as i32,y as i32,delta) { return Some(0); }
                a.zoom_to(x as _, y as _, a.spaces.pen.wheel_zoom(delta))
            }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN
            if (VK_F13..=VK_F24).contains(&(w as u16))
                && (pressed(VK_MENU) || (m == WM_SYSKEYDOWN && l & (1 << 29) != 0))
                && !pressed(VK_CONTROL) && !pressed(VK_SHIFT)
                && !a.home.active && a.drag == Drag::Idle && a.coach.is_none()
                && a.transform_ui.is_none() && a.liquify.is_none() && !a.shapes.reviewing() =>
        {
            let key = format!("ALT+F{}",w as u16 - VK_F1 + 1);
            if !matches!(w as u16, VK_F13 | VK_F14) && !a.work.prefs.keys.contains_key(&key) {
                return None;
            }
            a.menu_hints.dial();
            if let Some(cmd) = a.work.prefs.keys.get(&key).cloned() {
                if !cmd.is_empty() { a.invoke_shortcut(h,&key,&cmd); }
            } else {
                a.rotate_view(a.spaces.pen.ring_rotation(if w as u16 == VK_F13 { -5. } else { 5. }));
            }
            InvalidateRect(h, null_mut(), 0);
            return Some(0);
        }
        WM_SYSKEYDOWN | WM_KEYDOWN if w as u16 == VK_MENU => {
            if l & (1 << 30) == 0 && !pressed(VK_CONTROL) && !pressed(VK_SHIFT) {
                a.menu_hints.begin(h);
            }
            a.sync_pointer_icon(h);
            return None;
        }
        WM_SYSKEYUP | WM_KEYUP if w as u16 == VK_MENU => {
            let dial = a.menu_hints.clear(h);
            a.sync_pointer_icon(h);
            // The dial already handled the chord. Don't activate the system menu on release.
            return dial.then_some(0);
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
            if matches!(w as u16, VK_SPACE | VK_CONTROL) =>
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
                if a.brush_row_menu(h,x,y) {
                    InvalidateRect(h,null_mut(),0);
                    return Some(0);
                }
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
        WM_POINTERLEAVE if a.pointer.is_none() && !a.tablet_down
            && (a.tablet.is_none() || a.input_mode == Mode::Auto) => {
            if a.pen_keys.hover_source==Some(Source::Ink){a.finish(false);}
            a.hide_tip(h);
            a.tilt = (0., 0.);
            a.twist = None;
            return Some(0);
        }
        WM_ACTIVATE => {
            let on = w & 65535 != 0;
            if !on {
                a.cancel_wheel(h);
                a.hide_tip(h);
                a.tilt = (0., 0.);
                a.twist = None;
                a.pen_streams = pen::Streams::default();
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
            a.activate_tablet(on);
        }
        WM_KILLFOCUS|WM_POINTERLEAVE if a.pen_keys.hover_source.is_some() => {
            a.finish(false);
        }
        WM_POINTERCAPTURECHANGED => {
            if a.pointer == Some(w as u32 & 65535) {
                a.hide_tip(h);
                a.finish_lost_pen();
            }
        }
        WM_CANCELMODE if a.pointer.is_some() || a.tablet_down => {
            a.hide_tip(h);
            a.finish_lost_pen();
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            a.pen_keys.mouse_up=None;
            if a.pointer.is_none() && !a.tablet_down {
                a.finish(
                    a.coach.is_some()
                        || matches!(
                            a.drag,
                            Drag::Vector | Drag::Transform | Drag::Liquify | Drag::LiquifySlider(_) | Drag::Subtool(..)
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
            if !a.wait_for_saves(h,true) { return Some(0); }
            if !a.flush() && !a.save_before_exit(h) {
                msg(
                    h,
                    a.work.lang().text(
                        "未能保存，畫布仍開啟。請另存到可寫入的位置。",
                        "保存できなかったため、キャンバスを開いたままにしています。書き込み可能な場所にそれぞれ別名で保存してください。",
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
    let lasso_motion = a.drawing_lasso()
        && matches!(m, WM_MOUSEMOVE | WM_POINTERUPDATE | tablet::PACKET);
    if !a.work.is_brushing() && !lasso_motion {
        a.paint_palettes()
    }
    if let Some(clip) = a.coach.as_ref().and_then(|panel| panel.live_rect(a.dpi)) {
        InvalidateRect(h, &clip, 0);
    } else if lasso_motion {
        InvalidateRect(h, &a.pan_rect(), 0);
    } else if (a.drag == Drag::Liquify || a.drag == Drag::Draw && a.work.is_brushing())
        && a.work.angle == 0.
        && !a.work.mirror_x
        && !a.work.view.mirror_y
        && a.work.preview != Preview::Contrast
        && (matches!(m, WM_POINTERUPDATE | WM_MOUSEMOVE | tablet::PACKET)
            || m == WM_TIMER && w == pen::PLOT_TIMER)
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
    if m == WM_COPYDATA {return shell_files::receive(l);}
    if m == WM_NCCALCSIZE {
        return canvas_scroll::size_frame(h, w, l);
    }
    if m == WM_PAINT {
        canvas_scroll::sync(h);
    }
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
    let mut reset_focus = false;
    let mut pan_due = false;
    let mut stroke_due = false;
    let result = STATE.with(|s| {
        let Ok(mut app) = s.try_borrow_mut() else {
            return if m == WM_CLOSE { Some(0) } else { None };
        };
        app.as_mut().and_then(|a| {
            let relative = matches!(m, WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_POINTERWHEEL | WM_POINTERHWHEEL)
                || (matches!(m, WM_HSCROLL | WM_VSCROLL) && l == 0 && w as u16 <= 1);
            if matches!(m, WM_KILLFOCUS | WM_CANCELMODE | WM_SIZE | WM_KEYDOWN | WM_COMMAND
                | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_POINTERDOWN)
                || (m == WM_ACTIVATE && w as u16 == 0)
            {
                a.stop_scroll();
            }
            let before = (a.pan, a.zoom, a.work.angle);
            let result = handle(a, h, m, w, l);
            stroke_due = a.stroke_feedback_due(m);
            if relative && result == Some(0) && a.drag == Drag::Idle && !a.home.active {
                if a.pan != before.0 && a.zoom == before.1 && a.work.angle == before.2 {
                    a.queue_scroll(h, before.0, Instant::now());
                }
                pan_due = a.pan_preview.get_mut().due();
            }
            if m == WM_PAINT && a.hwnd == h {
                reset_focus = a.take_open_focus();
            }
            if m != WM_PAINT && m != WM_SETCURSOR {
                let mut interval = a.plot_interval_ms();
                if m == WM_TIMER && interval.is_some()
                    && (IsWindowEnabled(h) == 0 || GetForegroundWindow() != h)
                {
                    interval = None;
                }
                a.plot_timer.sync(h, interval);
            }
            result
        })
    });
    if reset_focus {
        open_focus::refresh(h);
    }
    // WM_PAINT can be starved behind a burst of posted scroll messages.
    if pan_due { UpdateWindow(h); }
    if stroke_due && GetForegroundWindow()==h && IsWindowEnabled(h)!=0 {
        UpdateWindow(h);
    }
    result.unwrap_or_else(|| DefWindowProcW(h, m, w, l))
}

const STABLE_FOLDER: &str = "Irism/Workspace";
const PRODUCT_VERSION: &str = env!("IRISM_PRODUCT_VERSION");
fn is_rc() -> bool { env!("IRISM_RC") != "0" }

fn workspace_id(separate: bool) -> (&'static str, String) {
    if is_rc() {
        let suffix = if separate { "-Independent" } else { "" };
        let class = if separate { concat!("IrismStudioRCIndependent-",env!("IRISM_PRODUCT_VERSION")) } else { concat!("IrismStudioRC-",env!("IRISM_PRODUCT_VERSION")) };
        (class, format!("Irism/Workspace-RC-{PRODUCT_VERSION}{suffix}"))
    } else if separate {
        ("IrismStudioIndependent", "Irism/Workspace-Independent".into())
    } else {
        ("IrismStudio", STABLE_FOLDER.into())
    }
}
fn main() {
    if let Some(code)=shell_files::registration(){std::process::exit(code);}
    if is_rc() {
        if std::env::args_os().any(|v| v == "--irism-apply-release") { return; }
    } else if updates::installer_entry(){return;}
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null_mut());
        let smoke = std::env::args().any(|v| v == "--smoke-test");
        let probe = std::env::args().any(|v| v == "--tablet-check");
        // A second, independent workspace can be used while another editor
        // owns the main recovery journal. Never import its open documents.
        let separate = std::env::args_os().any(|v| v == "--separate-workspace") || std::env::current_exe().ok().is_some_and(|p| p.file_stem().is_some_and(|stem|stem.eq_ignore_ascii_case("Irism-Independent")));
        let (class, folder) = workspace_id(separate);
        let name = wide(if probe || smoke {
            "IrismStudioDiagnostics"
        } else {
            class
        });
        let dir = if smoke || probe {
            std::env::current_dir().unwrap().join("target/smoke")
        } else {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
                .join(folder)
        };
        if let Err(err) = std::fs::create_dir_all(&dir) {
            msg(null_mut(), &err.to_string(), MB_ICONERROR);
            return;
        }
        let csp_import = std::env::args_os().any(|a| a == "--csp-import");
        let initial=onboarding::initial_language(windows_sys::Win32::Globalization::GetUserDefaultUILanguage());
        if !smoke && !probe {
            let old = FindWindowW(name.as_ptr(), null_mut());
            if !old.is_null() {
                ShowWindow(old, SW_RESTORE);
                SetForegroundWindow(old);
                if let Some(path)=std::env::args_os().skip(1).map(PathBuf::from)
                    .find(|p|shell_files::native(p) && p.is_file())
                    && !shell_files::forward(old,&path){
                    msg(old,initial.text("無法將檔案交給已開啟的 Irism，請從檔案選單開啟。","起動中の Irism に渡せませんでした。ファイルメニューから開いてください。","Open the drawing using the File menu in the running Irism window."),MB_ICONINFORMATION);
                }
                if csp_import {
                    msg(old,migration::tr(initial,["請先儲存作品並關閉 Irism，再匯入 CSP 設定。","请先保存作品并关闭 Irism，再导入 CSP 设置。","作品を保存して Irism を終了してから、CSP の設定を読み込んでください。","Save your work and close Irism before importing CSP settings.","작품을 저장하고 Irism을 종료한 후 CSP 설정을 가져오세요."]),MB_OK|MB_ICONINFORMATION);
                }
                return;
            }
            if !is_rc() && separate {
                if let Some(root) = dir.parent() {
                    let base = root.join("Workspace");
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
                let resources=resources::Resources::read(&dir);
                let mut app = App::init_with_language(dir.clone(), Engine::new(1, 1, 1).unwrap(),initial);
                app.resources=Some(resources);
                app.prepare_launch();
                app.update_resources();
                app.updates.startup(separate, is_rc());
                app.home.first_visit = first;
                app.assistance.activate();
                app
            };
            *s.borrow_mut() = Some(app);
        });
        let hw = CreateWindowExW(
            0,
            name.as_ptr(),
            wide(&format!("Irism  {PRODUCT_VERSION}{}", if separate { "  ·  Independent" } else { "" })).as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | canvas_scroll::BARS,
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
        if !smoke && !probe {
            windows_sys::Win32::UI::Shell::DragAcceptFiles(hw,1);
            STATE.with(|s| s.borrow_mut().as_mut().unwrap().setup_pen(hw));
        }
        STATE.with(|s| s.borrow_mut().as_mut().unwrap().hwnd = hw);
        canvas_scroll::sync(hw);
        STATE.with(|s| apply_frame_theme(hw, s.borrow().as_ref().unwrap().painter()));
        if probe {
            // Always probe the driver, independently of the user's Ink preference.
            let result = tablet::diagnostics(hw);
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
                .skip(1)
                .map(PathBuf::from)
                .find(|p| p.is_file())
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
            let force=std::env::args_os().any(|arg|arg=="--onboarding");
            let skip=std::env::args_os().any(|arg|arg=="--skip-onboarding")
                || (!force && (cfg!(debug_assertions) || separate));
            STATE.with(|s| {
                if let Some(a) = s.borrow().as_ref() {
                    crate::menu_skin::set_theme(a.painter(),a.work.lang());
                }
            });
            let guide = !welcome && onboarding::show(&dir, is_rc(), skip, force);
            STATE.with(|s|{
                if let Some(a)=s.borrow_mut().as_mut(){
                    // Start the optional worker before entering either modal page.
                    a.updates.library_start(hw, a.work.lang(), !welcome && !skip && !separate, guide);
                    if guide {
                        if let Err(error) = a.onboard(hw) { a.status = error; }
                        InvalidateRect(hw, null_mut(), 0);
                    }
                }
            });
            if welcome {
                STATE.with(|s| {
                    let mut state=s.borrow_mut();
                    let app=state.as_mut().unwrap();
                    migration::welcome(app,hw,&dir,csp_import);
                    app.show_active();
                });
                InvalidateRect(hw,null_mut(),0);
            }
            // Wait until the migration decision and initial language are
            // known. Generate the starter tips on the catalogue worker.
            STATE.with(|s| {
                if let Some(app) = s.borrow_mut().as_mut() {
                    app.load_subtools(Some(app.work.lang()));
                }
            });
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        STATE.with(|s| { if let Some(a) = s.borrow_mut().as_mut() { a.finish_versions(); } });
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
