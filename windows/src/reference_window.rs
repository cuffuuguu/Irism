//! The observer owns its camera and transient previews. The page owns the
//! authoritative composition camera, rig, props, lights and component locks.
use super::*;
use irism_core::reference::*;
use std::time::Duration;
// Keep the document enum stable. Language-only combinations are not menu presets.
pub(crate) fn pose_choices()->Vec<Pose>{Pose::ALL.into_iter().filter(|&p|p!=Pose::DrawCut).collect()}
fn arm_choices()->Vec<Gesture3>{Gesture3::ALL.into_iter().filter(|&g|g!=Gesture3::DrawCut).collect()}
#[test]
fn public_pose_lists_omit_internal_combinations() {
    assert!(!pose_choices().contains(&Pose::DrawCut));
    assert!(!arm_choices().contains(&Gesture3::DrawCut));
    assert!(arm_choices().contains(&Gesture3::Strike));
    assert!(arm_choices().contains(&Gesture3::Counter));
}
mod actions;
mod direct;
mod closet;
mod assets;
mod face_ui;
mod limb_ui;
#[path = "light_fit.rs"]
mod fit_ui;
mod model;
mod panel;
mod pattern_ui;
mod view_history;
use panel::*;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Camera,
    Pose,
    Face,
    Clothes,
    Props,
    Light,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Handle {
    Orbit,
    Pan,
    Joint(usize, Joint),
    Body(usize),
    Prop(usize),
    Light,
    Slider(&'static str),
}
struct Motion {
    kind: Handle,
    start: (i32, i32),
    camera: Camera,
    edit: Option<SceneEdit>,
    version: u64,
    depth_only: bool,
    moved: bool,
    fine_limb: Option<(usize, usize)>,
    amount: f32,
}
struct Session {
    fit: Option<fit_ui::Scores>,
    text: String,
    slides: Vec<Scene>,
    update: Option<SceneAdjustment>,
    inferred:Vec<SceneEdit>,
    index: usize,
    description: String,
    freedom: String,
    warnings: String,
    notes: String,
    thumbs: Vec<Picture>,
}
impl Session {
    fn info(&self, l: Lang) -> String {
        let mut fields = vec![
            self.text.clone(),
            self.description.clone(),
            self.freedom.clone(),
            self.warnings.clone(),
            self.notes.clone(),
        ];
        if self.fit.is_none() {
            fields.push(l.text("可按「修改文字」補上人物數量、動作、視角或主光方向後再比較。","「文章を修正」で人数、動作、視点や主光の方向を指定して再比較できます。","Use Edit text to specify a count, action, direction or key light, then compare again.").into());
        }
        fields.retain(|v| !v.is_empty());
        fields.join("\n\n")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Binding {
    doc: u128,
    page: usize,
    id: u32,
}
impl Binding {
    fn new(doc: &Snapshot, id: u32) -> Self {
        Self {
            doc: doc.id(),
            page: doc.page_index(),
            id,
        }
    }
    fn matches(self, s: &Snapshot) -> bool {
        self.doc == s.id() && self.page == s.page_index()
    }
}
#[derive(Clone, PartialEq)]
struct Request {
    scene: Scene,
    camera: Camera,
    values: ValueMode,
    w: usize,
    h: usize,
}
struct Picture {
    req: Request,
    w: usize,
    h: usize,
    bgra: Vec<u8>,
    stats: ValueStats,
    fine: bool,
}
impl Picture {
    fn resolution(w: usize, h: usize, limit: usize) -> (usize, usize) {
        let scale = (limit as f64 / w.max(h).max(1) as f64)
            .min((3_150_000. / (w as f64 * h as f64).max(1.)).sqrt())
            .min(1.25);
        (
            (w as f64 * scale).round().max(1.) as usize,
            (h as f64 * scale).round().max(1.) as usize,
        )
    }
    fn make(req: Request, quality: Quality, limit: usize) -> Self {
        let (w, h) = Self::resolution(req.w, req.h, limit);
        let mut bgra = req
            .scene
            .render_mode(req.camera, w, h, quality, ValueMode::Color);
        let stats = ValueStats::from_rgba(&bgra);
        req.values.apply(&mut bgra);
        for p in bgra.as_chunks_mut::<4>().0 {
            p.swap(0, 2)
        }
        Self {
            req,
            w,
            h,
            bgra,
            stats,
            fine: quality != Quality::Drag,
        }
    }
    unsafe fn show(&self, dc: HDC, r: RECT) {
        if self.bgra.len() == self.w * self.h * 4 {
            paint::dib(
                dc,
                r,
                self.w as i32,
                self.h as i32,
                self.bgra.as_ptr().cast(),
                true,
            )
        }
    }
}

#[derive(Default)]
pub(super) struct Observer {
    direct: direct::Direct,
    views: Option<view_history::History>,
    pattern: pattern_ui::Group,
    face: face_ui::State,
    fit: fit_ui::Search,
    hwnd: HWND,
    binding: Option<Binding>,
    study: Option<Session>,
    camera: Camera,
    tab: Tab,
    values: ValueMode,
    figure: usize,
    limb: Option<usize>,
    prop: usize,
    gesture: Option<Motion>,
    hot: Option<&'static str>,
    image: Option<Picture>,
    fine: Option<thread::JoinHandle<Picture>>,
    canvas: Option<thread::JoinHandle<(u64, Option<Vec<u8>>)>>,
    requested: Option<SceneEdit>,
    serial: u64,
    live: Option<Vec<u8>>,
    version: Option<(u128, u64, usize, bool, Lang)>,
    compact: bool,
    last_input: Option<Instant>,
}
impl Observer {
    pub(crate) fn active_actor(&self,doc:&Snapshot,id:u32)->usize{
        if self.linked(doc)==Some(id){self.figure}else{0}
    }
    fn linked(&self, doc: &Snapshot) -> Option<u32> {
        self.binding
            .filter(|key| key.matches(doc) && doc.scene(key.id).is_some())
            .map(|key| key.id)
    }
    fn scene(&self, doc: &Snapshot) -> Option<Scene> {
        if let Some(b) = self.study.as_ref() {
            return b.slides.get(b.index).cloned();
        }
        let mut scene = doc.scene(self.linked(doc)?)?.clone();
        if let Some(edit) = self.gesture.as_ref().and_then(|g| g.edit) {
            scene.apply(edit);
        }
        Some(scene)
    }
    fn choose(&mut self, doc: &Snapshot, id: u32) {
        self.limb = None;
        self.views = None;
        self.fit = Default::default();
        let binding = Binding::new(doc, id);
        if self.binding != Some(binding) || self.study.is_some() {
            self.camera = doc.scene(id).map_or(Camera::default(), |s| s.camera);
            self.tab = Tab::Camera;
            self.face = Default::default();
            self.pattern = Default::default();
            self.figure = 0;
            self.prop = 0;
        }
        self.binding = Some(binding);
        self.study = None;
        self.image = None;
        self.gesture = None;
        self.live = None;
        self.requested = None;
    }
    unsafe fn start(&mut self, owner: HWND, l: Lang, dark: bool) -> Result<(), String> {
        let title = wide(l.text(
            "3D 參考　·　Irism",
            "3D 参照　·　Irism",
            "3D reference  ·  Irism",
        ));
        if self.hwnd.is_null() || IsWindow(self.hwnd) == 0 {
            let name = wide("Irism.Reference.Observer");
            let module = GetModuleHandleW(null_mut());
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(observer_proc),
                hInstance: module,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: name.as_ptr(),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let d = GetDpiForWindow(owner).max(96) as i32;
            let mut main = RECT::default();
            GetWindowRect(owner, &mut main);
            let mut bounds = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(
                MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST),
                &mut bounds,
            );
            let work = bounds.rcWork;
            let w = (637 * d / 96).min((work.right - work.left).max(470));
            let h = (764 * d / 96).min((work.bottom - work.top - 26).max(432));
            let x = (main.right - w - 18 * d / 96).max(work.left);
            let y = (main.top + 53 * d / 96).min(work.bottom - h).max(work.top);
            self.hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                name.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                x,
                y,
                w,
                h,
                owner,
                null_mut(),
                module,
                null_mut(),
            );
            if self.hwnd.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
        }
        SetWindowTextW(self.hwnd, title.as_ptr());
        apply_frame_theme(self.hwnd, dark);
        rescue(self.hwnd);
        if !cfg!(test) {
            ShowWindow(
                self.hwnd,
                if IsIconic(self.hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            SetForegroundWindow(self.hwnd);
        }
        SetTimer(self.hwnd, 3, 31, None);
        InvalidateRect(self.hwnd, null_mut(), 0);
        Ok(())
    }
    fn request(&mut self, req: Request) {
        if self.image.as_ref().is_none_or(|img| img.req != req) {
            self.image = Some(Picture::make(req, Quality::Drag, 416));
            self.last_input = Some(Instant::now());
        }
    }
    fn refresh_canvas(&mut self, doc: &Snapshot) {
        if self.canvas.is_some() || doc.width() * doc.height() > 8_388_608 {
            return;
        }
        let Some(id) = self.linked(doc) else { return };
        let Some(edit) = self.gesture.as_ref().and_then(|m| m.edit) else {
            return;
        };
        if self.requested == Some(edit) {
            return;
        }
        self.requested = Some(edit);
        let serial = self.serial;
        let copy = doc.clone();
        self.canvas = Some(thread::spawn(move || {
            (serial, copy.scene_preview_bgra(id, edit))
        }));
    }
}
unsafe fn rescue(h: HWND) {
    let mut r = RECT::default();
    if GetWindowRect(h, &mut r) == 0 || IsIconic(h) != 0 {
        return;
    }
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m) == 0 {
        return;
    }
    let area = m.rcWork;
    let w = (r.right - r.left).min(area.right - area.left);
    let hgt = (r.bottom - r.top).min(area.bottom - area.top);
    let x = r.left.clamp(area.left, area.right - w);
    let y = r.top.clamp(area.top, area.bottom - hgt);
    if x != r.left || y != r.top || w != r.right - r.left || hgt != r.bottom - r.top {
        SetWindowPos(h, null_mut(), x, y, w, hgt, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}
impl App {
    pub(super) unsafe fn hide_home_reference(&self) {
        if !self.observer.hwnd.is_null() {
            PostMessageW(self.observer.hwnd, WM_CLOSE, 0, 0);
        }
    }
    pub(super) unsafe fn scene_text(
        &mut self,
        owner: HWND,
        id: &str,
        text: &str,
    ) -> Result<(), String> {
        let l = self.work.lang();
        let dark = self.painter();
        let edit = id == "scene.modify";
        if matches!(id, "scene.modify" | "scene.compose") && !self.work.prefs.assists {
            return Err(l
                .text(
                    "請先在設定中啟用創作輔助。",
                    "設定で制作支援を有効にしてください。",
                    "Enable drawing aids in settings first.",
                )
                .into());
        }
        let doc = self.work.doc();
        let target = if owner == self.observer.hwnd && !owner.is_null() {
            self.observer.linked(doc)
        } else if doc.current().kind == Kind::Scene {
            Some(doc.current().id)
        } else {
            self.observer.linked(doc)
        }
        .or_else(|| doc.reference_id());
        let missing = l.text(
            "請先建立或選擇一個 3D 參考圖層。",
            "3D 参照レイヤーを作成または選択してください。",
            "Create or choose a 3D reference layer first.",
        );
        match id {
            "scene.import" | "scene.replace" => {
                if !self.choose_scene_asset(owner, target, id == "scene.replace")? {
                    return Ok(());
                }
            }
            "scene.open" => self.observer.choose(doc, target.ok_or(missing)?),
            "scene.new" => {
                self.insert_reference(Scene::default())?;
                self.observer.tab = Tab::Pose;
            }
            _ => {
                if edit {
                    let id = target.ok_or(missing)?;
                    if !doc.find(id).is_some_and(|i| doc.editable(i)) {
                        return Err(l
                            .text(
                                "請先顯示 3D 圖層並解除圖層鎖定。",
                                "3D レイヤーを表示しロックを解除してください。",
                                "Show and unlock the 3D layer first.",
                            )
                            .into());
                    }
                }
                let label = if edit {
                    l.text(
                        "試試「動態效果更大一點」或「透視更誇張一點」",
                        "「動きをもっと大きく」「パースをもっと強く」など",
                        "Try “make the movement more dynamic” or “exaggerate the perspective”",
                    )
                } else {
                    l.text(
                        "輸入構圖條件，先比較再加入圖層",
                        "構図の条件を入力して比較",
                        "Describe a scene to compare framing and light",
                    )
                };
                let mut value=if text.is_empty(){
                    if edit{l.text("透視更誇張一點","パースをもっと強く","exaggerate the perspective")}
                    else{doc.scene(target.unwrap_or_default()).map(|s|s.description.as_str()).filter(|t|!t.is_empty()).unwrap_or_else(||l.text(
                        "雨夜，一個人坐在候車亭的長椅上等末班車，雙手捧杯",
                        "雨の夜、一人がバス停のベンチに座って最終バスを待っている。両手でカップを持つ。",
                        "Rainy night, one person sitting on a bench at a bus stop waiting for the last bus, holding a cup in both hands."
                    ))}
                }else{text}.to_string();
                let mut ask = text.is_empty();
                loop {
                    if ask {
                        let Some(v) = dialogs::prompt(owner, l, label, &value) else {
                            return Ok(());
                        };
                        value = v;
                    }
                    let mut views = None;
                    let outcome = if edit {
                        let old = doc.scene(target.unwrap()).ok_or(missing)?;
                        interpret_edit(old, &value)
                            .map(|mut change| {
                                let inferred=crate::pose_bridge::bundled().map(|dir|crate::pose_bridge::v5::refine(&dir,&mut change.preview,&value,&[change.edit])).unwrap_or_default();
                                let summary = change.summary(l);
                                Session {
                                    fit: None,
                                    text: value.clone(),
                                    slides: vec![change.preview.clone()],
                                    update: Some(change),inferred,
                                    index: 0,
                                    description: summary.lines().next().unwrap_or("").into(),
                                    freedom: summary.lines().nth(1).unwrap_or("").into(),
                                    warnings: summary
                                        .lines()
                                        .skip(2)
                                        .collect::<Vec<_>>()
                                        .join(" · "),
                                    notes: summary,
                                    thumbs: vec![],
                                }
                            })
                            .map_err(|e| e.message(l))
                    } else {
                        crate::pose_bridge::v5::parse(&value)
                            .map(|study| {
                                let (history, first) = view_history::History::start(
                                    value.clone(),
                                    study,
                                    l,
                                    self.work.prefs.automatic_ideas,
                                );
                                views = Some(history);
                                first
                            })
                            .map_err(|e| e.message(l))
                    };
                    match outcome {
                        Ok(mut session) => {
                            if let Some(id) = target {
                                self.observer.choose(doc, id)
                            }
                            session.refresh_thumbnails(doc);
                            self.observer.views = views;
                            self.observer.camera = session.slides[0].camera;
                            self.observer.study = Some(session);
                            self.observer.compact = false;
                            break;
                        }
                        Err(reason) => {
                            if msg(owner, reason, MB_RETRYCANCEL | MB_ICONINFORMATION) != IDRETRY {
                                return Ok(());
                            }
                            ask = true
                        }
                    }
                }
            }
        }
        self.observer.version = Some((
            self.work.doc().id(),
            self.work.doc().version(),
            self.work.doc().page_index(),
            dark,
            l,
        ));
        self.observer.start(self.hwnd, l, dark)
    }
    fn insert_reference(&mut self, mut s: Scene) -> Result<(), String> {
        if !s.description.is_empty() {s.begin_character_study();}
        let l = self.work.lang();
        let name = format!("3D · {}", s.brief(l));
        let tab = if s.figures.is_empty() {
            Tab::Props
        } else {
            Tab::Pose
        };
        let id = self.work.e.add_scene(&name, s, 128).ok_or_else(|| {
            l.text(
                "無法建立參考圖層，請檢查圖層與文件大小。",
                "参照レイヤーを作成できません。サイズとレイヤー数を確認してください。",
                "Cannot add reference. Check document and layer limits.",
            )
        })?;
        self.observer.choose(self.work.doc(), id);
        self.observer.tab = tab;
        self.observer.values = if self.work.doc().scene(id).is_some_and(|s| s.monochrome) {
            ValueMode::Gray
        } else {
            ValueMode::Color
        };
        self.observer.compact = false;
        Ok(())
    }

    pub(super) fn reference_screen(&self) -> &[u8] {
        if self.drag==Drag::Scene && let Some(pixels)=self.observer.direct.preview.as_deref()
            && pixels.len()==self.screen.len(){return pixels;}
        self.observer
            .live
            .as_ref()
            .filter(|v| {
                v.len() == self.screen.len()
                    && self.work.helpers
                    && self.work.preview == Preview::Normal
                    && !self.work.e.is_drawing()
                    && self.observer.linked(self.work.doc()).is_some()
                    && self
                        .observer
                        .gesture
                        .as_ref()
                        .is_some_and(|g| g.version == self.work.doc().version())
            })
            .unwrap_or(&self.screen)
    }
    unsafe fn observer_pulse(&mut self, h: HWND) {
        self.poll_light_fit(h);
        let doc = self.work.doc();
        let v = (
            doc.id(),
            doc.version(),
            doc.page_index(),
            self.painter(),
            self.work.lang(),
        );
        let o = &mut self.observer;
        let mut redraw = false;
        if o.version != Some(v) {
            if o.version.is_none_or(|old| old.3 != v.3) {
                apply_frame_theme(h, v.3)
            }
            if o.version.is_none_or(|old| old.4 != v.4) {
                SetWindowTextW(
                    h,
                    wide(v.4.text(
                        "3D 參考　·　Irism",
                        "3D 参照　·　Irism",
                        "3D reference  ·  Irism",
                    ))
                    .as_ptr(),
                );
            }
            if o.version.is_some_and(|old| old.0 != v.0 || old.2 != v.2) {
                o.study = None;
                o.views = None;
                o.image = None;
                if let Some(id) = doc.reference_id() {
                    o.choose(doc, id)
                }
            }
            if o.gesture
                .as_ref()
                .is_some_and(|g| g.version != doc.version())
            {
                o.gesture = None;
                o.live = None;
                if GetCapture() == h {
                    ReleaseCapture();
                }
                InvalidateRect(self.hwnd, null_mut(), 0);
            }
            o.version = Some(v);
            redraw = true
        }
        if o.canvas.as_ref().is_some_and(|w| w.is_finished())
            && let Ok((serial, pixels)) = o.canvas.take().unwrap().join()
            && o.gesture.is_some()
            && o.serial == serial
        {
            o.live = pixels;
            InvalidateRect(self.hwnd, null_mut(), 0);
        }
        o.refresh_canvas(doc);
        if o.fine.as_ref().is_some_and(|w| w.is_finished())
            && let Ok(img) = o.fine.take().unwrap().join()
            && o.image.as_ref().is_some_and(|quick| quick.req == img.req)
        {
            o.image = Some(img);
            redraw = true;
        }
        if o.fine.is_none()
            && o.gesture.is_none()
            && !self.work.e.is_drawing()
            && o.last_input
                .is_some_and(|time| time.elapsed() > Duration::from_millis(130))
            && let Some(img) = o.image.as_ref().filter(|img| !img.fine)
        {
            let req = img.req.clone();
            o.fine = Some(thread::spawn(move || {
                Picture::make(req, Quality::Fine, 2304)
            }));
        }
        if redraw {
            InvalidateRect(h, null_mut(), 0);
        }
    }
    unsafe fn observer_down(&mut self, h: HWND, x: i32, y: i32, pan: bool) {
        if self.observer.gesture.is_some() || self.work.busy() || self.transform_ui.is_some() {
            return;
        }
        let panel = Panel::build(self, h);
        if let Some(b) = panel.buttons.iter().find(|b| hit(b.r, x, y)) {
            if b.enabled && !pan {
                self.observer.hot = None;
                if adjustable(b.id) {
                    self.start_observer_motion(h, Handle::Slider(b.id), x, y);
                    return;
                }
                if let Err(err) = self.observer_action(h, b.id) {
                    msg(h, &err, MB_ICONINFORMATION);
                }
            }
            return;
        }
        if !hit(panel.view, x, y) || self.observer.study.is_some() {
            return;
        }
        let Some(scene) = self.observer.scene(self.work.doc()) else {
            return;
        };
        let o = &mut self.observer;
        let mut kind = if pan || pressed(VK_SPACE) {
            Handle::Pan
        } else {
            Handle::Orbit
        };
        if kind == Handle::Orbit
            && !panel.compact
            && o.linked(self.work.doc())
                .and_then(|id| self.work.doc().find(id))
                .is_some_and(|i| self.work.doc().editable(i))
        {
            let mut closest = 144.;
            for (point, handle) in limb_ui::observer_handles(&scene, o) {
                if let Some((px, py)) = project(o.camera, point, panel.view) {
                    let d = (px as f32 - x as f32).powi(2) + (py as f32 - y as f32).powi(2);
                    if d <= closest {
                        closest = d;
                        kind = handle
                    }
                }
            }
            if o.tab == Tab::Light && !scene.locks.light {
                kind = Handle::Light
            }
        }
        match kind {
            Handle::Joint(i, _) | Handle::Body(i) => o.figure = i,
            Handle::Prop(i) => o.prop = i,
            _ => {}
        }
        self.start_observer_motion(h, kind, x, y);
    }
    unsafe fn start_observer_motion(&mut self, h: HWND, kind: Handle, x: i32, y: i32) {
        let o = &mut self.observer;
        o.serial = o.serial.wrapping_add(1);
        o.requested = None;
        o.gesture = Some(Motion {
            kind,
            start: (x, y),
            camera: o.camera,
            edit: None,
            version: self.work.doc().version(),
            depth_only: pressed(VK_SHIFT),
            moved: false,
            fine_limb: limb_ui::selection(o),
            amount: 0.,
        });
        if !cfg!(test) {
            SetCapture(h);
        }
    }
    unsafe fn observer_move(&mut self, h: HWND, x: i32, y: i32) {
        let panel = Panel::build(self, h);
        let r = panel.view;
        let (w, hgt) = (r.right - r.left, r.bottom - r.top);
        let doc = self.work.doc();
        let o = &mut self.observer;
        let id = o.linked(doc);
        let Some(g) = o.gesture.as_mut() else {
            let hot = panel
                .buttons
                .iter()
                .find(|b| (b.enabled || matches!(b.id,"grid"|"seat_guides")) && hit(b.r, x, y))
                .map(|b| b.id);
            if o.hot != hot {
                o.hot = hot;
                InvalidateRect(h, null_mut(), 0);
            }
            return;
        };
        if w <= 0 || hgt <= 0 || g.version != doc.version() {
            return;
        }
        let dx = (x - g.start.0) as f32;
        let dy = (y - g.start.1) as f32;
        if dx.abs().max(dy.abs()) > 3. {
            g.moved = true
        }
        let mut cam = g.camera;
        let Some(id) = id else { return };
        let Some(s) = doc.scene(id) else { return };
        let delta = |p: Vec3| {
            let depth = cam
                .project(p, w as usize, hgt as usize)
                .map_or(cam.distance, |v| v[2])
                .clamp(0.15, 20.);
            if g.depth_only {
                (cam.eye() - cam.focus).normalize_or_zero() * dy * depth * 0.0019
            } else {
                cam.drag_delta(dx, dy, depth, w as usize, hgt as usize)
            }
        };
        let edit = match g.kind {
            Handle::Slider(key) => {
                if !g.moved {
                    return;
                }
                let amount = (dx - dy * 0.35) * if g.depth_only { 0.001 } else { 0.005 };
                match key {
                    key if limb_ui::slider(key) => {
                        let Some((actor, part)) = g.fine_limb else { return };
                        let amount = amount.clamp(-1.0, 1.0);
                        g.amount = amount;
                        if amount.abs() < 1e-5 {
                            g.edit = None;
                            o.live = None;
                            o.requested = None;
                            o.serial = o.serial.wrapping_add(1);
                            InvalidateRect(h, null_mut(), 0);
                            InvalidateRect(self.hwnd, null_mut(), 0);
                            return;
                        }
                        limb_ui::adjust(s,actor,part,key,amount)
                    }
                    key if pattern_ui::index(key).is_some() => {
                        s.figures.get(o.figure).and_then(|f| {
                            let i = pattern_ui::index(key)?;
                            let mut g = f.garment;
                            if !pattern_ui::available(g, i) {
                                return None;
                            }
                            g.cut[i] = (g.cut[i] + amount * 2.).clamp(-1., 1.);
                            Some(SceneEdit::Garment(o.figure, g))
                        })
                    }
                    key if face_ui::index(key).is_some() => s.figures.get(o.figure).map(|f| {
                        let i = face_ui::index(key).unwrap();
                        let mut face = f.face;
                        face[i] = (face[i] + amount * 2.).clamp(-1., 1.);
                        SceneEdit::Face(o.figure, face)
                    }),
                    "lens" => {
                        cam.fov = (cam.fov + amount * 58.).clamp(12., 105.);
                        o.camera = cam;
                        None
                    }
                    "roll" => {
                        cam.roll = (cam.roll + amount * 135.).clamp(-360., 360.);
                        o.camera = cam;
                        None
                    }
                    "gaze" => s.figures.get(o.figure).map(|f| {
                        SceneEdit::Gaze(o.figure, (f.gaze + amount * 130.).clamp(-95., 95.))
                    }),
                    "bust" => s
                        .figures
                        .get(o.figure)
                        .filter(|f| f.base == BodyBase::Female)
                        .map(|f| SceneEdit::Bust(o.figure, (f.bust + amount).clamp(0., 1.))),
                    "looseness" | "hem" | "stiffness" | "thickness" | "wind" => {
                        s.figures.get(o.figure).map(|f| {
                            let mut g = f.garment;
                            match key {
                                "looseness" => g.looseness = (g.looseness + amount).clamp(0., 1.),
                                "hem" => g.length = (g.length + amount).clamp(0., 1.),
                                "stiffness" => g.stiffness = (g.stiffness + amount).clamp(0., 1.),
                                "thickness" => g.thickness = (g.thickness + amount).clamp(0., 1.),
                                _ => g.wind = (g.wind + amount * 2.).clamp(-1., 1.),
                            }
                            SceneEdit::Garment(o.figure, g)
                        })
                    }
                    "yaw" => s.figures.get(o.figure).map(|f| {
                        SceneEdit::Figure(
                            o.figure,
                            f.position,
                            (f.yaw + amount * 216.).rem_euclid(360.),
                            f.scale,
                        )
                    }),
                    "rotate" => s.props.get(o.prop).map(|p| {
                        SceneEdit::Prop(
                            o.prop,
                            p.position,
                            p.scale,
                            (p.yaw + amount * 216.).rem_euclid(360.),
                        )
                    }),
                    "scale" => s.props.get(o.prop).map(|p| {
                        SceneEdit::Prop(
                            o.prop,
                            p.position,
                            (p.scale * amount.exp()).clamp(Vec3::splat(0.02), Vec3::splat(16.)),
                            p.yaw,
                        )
                    }),
                    _ => {
                        let mut lamp = s.light;
                        match key {
                            "intensity" => lamp.power = (lamp.power + amount * 2.4).clamp(0., 8.),
                            "ambient" => {
                                lamp.ambient = (lamp.ambient + amount * 0.95).clamp(0., 2.)
                            }
                            "warmth" => lamp.warmth = (lamp.warmth + amount * 1.5).clamp(-1., 1.),
                            "cone" => lamp.cone = (lamp.cone + amount * 94.).clamp(8., 120.),
                            _ => return,
                        }
                        Some(SceneEdit::Light(lamp))
                    }
                }
            }
            Handle::Orbit => {
                cam.orbit(-dx * 0.389, dy * 0.321);
                o.camera = cam;
                None
            }
            Handle::Pan => {
                cam.pan_pixels(dx, dy, w as usize, hgt as usize);
                o.camera = cam;
                None
            }
            Handle::Joint(i, j) => {
                if !g.moved {return;}
                let Some(f) = s.figures.get(i) else { return };
                let p = f.world(f.joint(j));
                let target = f.local(p + delta(p));
                let target = if !g.depth_only && matches!(j,Joint::HandR|Joint::HandL|Joint::WristR|Joint::WristL) {
                    f.arm_drag_target(j,f.local(cam.eye()),target)
                } else {target};
                Some(SceneEdit::Joint(i, j, target))
            }
            Handle::Body(i) => {
                let Some(f) = s.figures.get(i) else { return };
                Some(SceneEdit::Figure(
                    i,
                    f.position + delta(f.world(f.joint(Joint::Pelvis))),
                    f.yaw,
                    f.scale,
                ))
            }
            Handle::Prop(i) => {
                let Some(p) = s.props.get(i) else { return };
                Some(SceneEdit::Prop(
                    i,
                    p.position + delta(p.handle()),
                    p.scale,
                    p.yaw,
                ))
            }
            Handle::Light => {
                let mut l = s.light;
                l.position += delta(l.aim);
                Some(SceneEdit::Light(l))
            }
        };
        if let Some(edit) = edit {
            let mut check = s.clone();
            g.edit = check.apply(edit).then_some(edit);
            if g.edit.is_none() {
                o.live = None;
                o.requested = None;
                InvalidateRect(self.hwnd, null_mut(), 0);
            }
            o.refresh_canvas(doc)
        }
        InvalidateRect(h, null_mut(), 0);
    }
    unsafe fn observer_finish(&mut self, cancel: bool) {
        let Some(mut g) = self.observer.gesture.take() else {
            return;
        };
        self.observer.live = None;
        let cancel = cancel || self.work.doc().version() != g.version
            || g.fine_limb != limb_ui::selection(&self.observer);
        if !cancel && !g.moved && let Handle::Slider(key)=g.kind && limb_ui::slider(key) {
            let panel=Panel::build(self,self.observer.hwnd);
            g.edit=limb_ui::nudge(self,&g,key,&panel);
        }
        if cancel {
            self.observer.camera = g.camera
        } else if let Some(edit) = g.edit
            && self.work.doc().version() == g.version
            && let Some(id) = self.observer.linked(self.work.doc())
            && self.work.e.edit_scene(id, edit)
        {
            self.modified();
        }
        if GetCapture() == self.observer.hwnd {
            ReleaseCapture();
        }
        if !cancel
            && !g.moved
            && let Handle::Slider(key) = g.kind
            && !limb_ui::slider(key)
            && let Err(err) = self.observer_action(self.observer.hwnd, key)
        {
            msg(self.observer.hwnd, &err, MB_ICONINFORMATION);
        }
        if g.edit.is_some() {
            InvalidateRect(self.hwnd, null_mut(), 0);
            self.paint_palettes();
        }
        InvalidateRect(self.observer.hwnd, null_mut(), 0);
    }
}
unsafe extern "system" fn observer_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_ERASEBKGND {
        return 1;
    }
    if m == WM_GETMINMAXINFO {
        let mm = &mut *(l as *mut MINMAXINFO);
        let d = GetDpiForWindow(h).max(96) as i32;
        mm.ptMinTrackSize = POINT {
            x: 279 * d / 96,
            y: 253 * d / 96,
        };
        return 0;
    }
    if m == WM_DPICHANGED {
        let r = &*(l as *const RECT);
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
    if m == WM_DISPLAYCHANGE {
        rescue(h);
        return 0;
    }
    let handled = STATE.with(|state| {
        let Ok(mut state) = state.try_borrow_mut() else {
            return None;
        };
        let a = state.as_mut()?;
        if h != a.observer.hwnd {
            return None;
        }
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let x = l as i16 as i32 * 96 / dpi;
        let y = (l >> 16) as i16 as i32 * 96 / dpi;
        match m {
            WM_CLOSE => {
                a.observer_finish(true);
                a.observer.limb = None;
                a.observer.views = None;
                a.observer.fit = Default::default();
                KillTimer(h, 3);
                ShowWindow(h, SW_HIDE);
                if let Some(fit) = a.observer.study.take().and_then(|b| b.fit) {
                    a.observer.camera = fit.observer_camera;
                }
                a.observer.image = None;
                return Some(0);
            }
            WM_TIMER => {
                if IsIconic(h) == 0 {
                    a.observer_pulse(h)
                }
                return Some(0);
            }
            WM_PAINT => {
                draw_panel(a, h);
                return Some(0);
            }
            WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN => {
                a.observer_down(h, x, y, m != WM_LBUTTONDOWN)
            }
            WM_MOUSEMOVE => {
                a.observer_move(h, x, y);
                return Some(0);
            }
            WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP => {
                if GetCapture() == h {
                    a.observer_move(h, x, y);
                    a.observer_finish(false)
                }
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => a.observer_finish(true),
            WM_MOUSEWHEEL if a.observer.study.is_none() && a.observer.gesture.is_none() => a
                .observer
                .camera
                .zoom(0.876_f32.powf((w >> 16) as i16 as f32 / 120.)),
            WM_KEYDOWN => match w as u16 {
                VK_ESCAPE if a.observer.gesture.is_some() => a.observer_finish(true),
                VK_ESCAPE if a.observer.study.is_some() => {
                    let _ = a.observer_action(h, "cancel");
                }
                VK_ESCAPE if a.observer.limb.is_some() => a.observer.limb=None,
                VK_ESCAPE => {
                    PostMessageW(h, WM_CLOSE, 0, 0);
                }
                VK_RETURN if a.observer.study.is_some() => {
                    if let Err(e) = a.observer_action(h, "accept") {
                        msg(h, &e, MB_ICONINFORMATION);
                    }
                }
                VK_Z if pressed(VK_CONTROL) => a.invoke(a.hwnd, "undo"),
                VK_Y if pressed(VK_CONTROL) => a.invoke(a.hwnd, "redo"),
                VK_HOME => {
                    let _ = a.observer_action(h, "reset");
                }
                _ => return None,
            },
            WM_SIZE => {}
            _ => return None,
        }
        InvalidateRect(h, null_mut(), 0);
        Some(0)
    });
    handled.unwrap_or_else(|| DefWindowProcW(h, m, w, l))
}
