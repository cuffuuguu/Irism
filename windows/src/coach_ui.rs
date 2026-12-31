//! A temporary, native practice surface in the main window. Keeping pen
//! input on this HWND preserves WinTab/Ink arbitration, tilt and calibration.
use super::*;
use irism_core::coach::*;
use irism_core::spectrum::{ColourSpace, glaze_candidates, to_lch};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod view;
mod colour_lesson;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Nothing,
    Draw,
    Channel(usize),
    Close,
    Tab(bool),
    Hide,
    Phrase,
    Stage,
    Material,
    Edge,
    Suggest,
    Offer(usize),
    Teach,
    Lesson,
    Palette,
    Analyse,
    Sample,
    TakeSample(Rgb),
    Lock,
    Hex,
    Reference(bool),
    Chip(Rgb),
    CompareNearby,
    TrialTint(usize),
    Guess,
    Pad(bool),
    Tool,
    Size,
    Alpha,
    Glaze,
    Undo,
    Redo,
    Reset,
    Preview(Preview),
    Original,
    Accept(bool, bool),
}

#[derive(Default)]
struct Picture {
    w: usize,
    h: usize,
    bgra: Vec<u8>,
}
impl Picture {
    // Apply the same view to both comparison thumbnails. Only display pixels
    // are filtered. The eyedropper and all measurements stay in document RGB.
    fn from(
        w: usize,
        h: usize,
        mut pixels: Vec<u8>,
        mode: Preview,
        display: Option<&DisplayTransform>,
    ) -> Self {
        if let Some(pipe) = display {
            let _ = pipe.paint(&mut pixels);
        }
        for p in pixels.as_chunks_mut::<4>().0 {
            let c = [p[0], p[1], p[2]];
            let [r, g, b] = match mode {
                Preview::Greyscale => [grey(c); 3],
                Preview::Saturation => [(rgb_hsv(c)[1] * 255.).round() as u8; 3],
                Preview::Temperature => {
                    let t = warmth(c);
                    [(128 + t) as u8, (132 - t.abs() / 3) as u8, (128 - t) as u8]
                }
                _ => c,
            };
            *p = [b, g, r, 255];
        }
        Self { w, h, bgra: pixels }
    }
}

pub(super) struct Panel {
    language: Lang,
    allowed: bool,
    colour: bool,
    hints: Aids,
    req: Request,
    current: Option<usize>,
    swatches: [BrushSwatch; 4],
    lesson: Lesson,
    guessed: bool,
    picker: Picker,
    space: ColourSpace,
    compare_nearby: bool,
    trial_tints: [Rgb; 5],
    active_tint: usize,
    key: Option<Rgb>,
    bounce: Option<Rgb>,
    sample: bool,
    pad: Studio,
    alternate: Option<Engine>,
    art: bool,
    want_art: bool,
    study: Option<Study>,
    worker: Option<thread::JoinHandle<Option<Study>>>,
    stop: Arc<AtomicBool>,
    failed: bool,
    action: Action,
    start: RECT,
    original: bool,
    screen: Vec<u8>,
    baseline: Picture,
    before: Picture,
    after: Picture,
    reading: Option<Reading>,
    display: Option<DisplayTransform>,
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl Panel {
    pub(super) fn plot_interval_ms(&self) -> Option<u32> {
        if !matches!(self.action, Action::Draw) { return None; }
        self.pad.e.hold_interval_ms()
    }
    pub(super) fn plot_hold(&mut self, ms: u32) -> bool {
        matches!(self.action, Action::Draw) && self.pad.e.hold_brush(ms)
    }
    fn new(work: &Studio, colour: bool) -> Self {
        let mut panel = Self {
            language: work.lang(),
            allowed: work.prefs.assists,
            colour,
            hints: Aids::default(),
            req: Request::default(),
            current: None,
            swatches: Default::default(),
            lesson: Lesson::default(),
            guessed: false,
            picker: Picker::new(work.brush.rgb),
            space: ColourSpace::new(work.doc()),
            compare_nearby: false,
            trial_tints: [work.brush.rgb; 5],
            active_tint: 2,
            key: None,
            bounce: None,
            sample: false,
            pad: blank_pad(work),
            alternate: None,
            art: false,
            want_art: colour,
            study: None,
            worker: None,
            stop: Arc::default(),
            failed: false,
            action: Action::Nothing,
            start: RECT::default(),
            original: false,
            screen: vec![],
            baseline: Picture::default(),
            before: Picture::default(),
            after: Picture::default(),
            reading: None,
            display: work.doc().display_transform(false).ok().flatten(),
        };
        panel.refresh_tints();
        panel.rebuild();
        if colour {
            panel.load(work);
        }
        panel
    }

    fn load(&mut self, work: &Studio) {
        if self.study.is_some() || self.worker.is_some() {
            return;
        }
        self.failed = false;
        let Some(doc) = work.e.snapshot() else {
            self.failed = true;
            return;
        };
        let sel = work.e.selection().cloned();
        let stop = self.stop.clone();
        self.worker = thread::Builder::new()
            .name("irism-study".into())
            .spawn(move || Study::capture(&doc, sel.as_ref(), &stop))
            .ok();
        self.failed = self.worker.is_none();
        if self.failed {
            self.want_art = false;
        }
    }

    fn poll(&mut self) -> bool {
        if !self.worker.as_ref().is_some_and(|j| j.is_finished()) || self.action != Action::Nothing
        {
            return false;
        }
        self.study = self.worker.take().unwrap().join().ok().flatten();
        let Some(study) = &self.study else {
            self.want_art = false;
            self.failed = true;
            return true;
        };
        self.alternate = Some(study.pad(&self.pad).e);
        if self.want_art {
            self.switch(true);
        }
        true
    }

    fn switch(&mut self, art: bool) {
        self.want_art = art;
        if art == self.art {
            return;
        }
        if let Some(other) = &mut self.alternate {
            std::mem::swap(&mut self.pad.e, other);
            self.art = art;
            self.original = false;
            self.pad.e.invalidate();
            self.rebuild();
        }
    }

    fn picture(&self, w: usize, h: usize, rgba: &[u8]) -> Picture {
        Picture::from(w, h, rgba.to_vec(), self.pad.preview, self.display.as_ref())
    }

    fn rebuild(&mut self) {
        self.screen
            .resize(self.pad.doc().width() * self.pad.doc().height() * 4, 255);
        if let Some(study) = self.study.as_ref().filter(|_| self.art) {
            self.baseline =
                self.picture(study.crop.width(), study.crop.height(), study.crop.rgba());
            self.before = self.picture(study.page.width(), study.page.height(), study.page.rgba());
        } else {
            self.before = Picture::default();
            self.baseline = Picture::default();
        }
        self.update_comparison();
    }

    fn update_comparison(&mut self) {
        let Some(study) = self.study.as_ref().filter(|_| self.art) else {
            self.reading = None;
            self.after = Picture::default();
            return;
        };
        let doc = self.pad.doc();
        let mut trial = vec![0; doc.width() * doc.height() * 4];
        // Use a fresh renderer so that comparing a trial cannot consume the
        // dirty tiles required by Studio::render for the active pad.
        Engine::from_snapshot(doc.clone()).render(&mut trial, false);
        self.reading = self
            .hints
            .analysis
            .then(|| study.read_trial(&trial))
            .flatten();
        if let Some(after) = study.after(&trial) {
            self.after = self.picture(after.width(), after.height(), after.rgba());
        }
    }

    fn change_colour(&mut self) {
        self.pad.brush.rgb = self.pick_colour(self.picker);
        self.refresh_tints();
        self.guessed = true;
        self.sample = false;
    }

    fn change_channel(&mut self, x: f32, i: usize) {
        let q = ((x - self.start.left as f32)
            / (self.start.right - self.start.left - 1).max(1) as f32)
            .clamp(0., 1.);
        self.picker.hsv[i] = if i == 0 { q * 359.99 } else { q };
        self.change_colour();
    }

    fn point(&self, mut pos: Sample) -> Sample {
        let r = self.start;
        pos.x = (pos.x - r.left as f32) * self.pad.doc().width() as f32
            / (r.right - r.left).max(1) as f32;
        pos.y = (pos.y - r.top as f32) * self.pad.doc().height() as f32
            / (r.bottom - r.top).max(1) as f32;
        pos
    }

    fn press(&mut self, w: i32, h: i32, pos: Sample, eraser: bool, alt: bool) -> bool {
        let Some((action, r)) = self.locate(w, h, pos.x as i32, pos.y as i32) else {
            return false;
        };
        self.start = r;
        match action {
            Action::Draw => {
                let p = self.point(pos);
                if self.sample || alt {
                    let (x, y) = (p.x as usize, p.y as usize);
                    let mut sampled = self.pad.brush.rgb;
                    if self.original
                        && let Some(study) = &self.study
                    {
                        let offset = (y * study.crop.width() + x) * 4;
                        if let Some(c) = study.crop.rgba().get(offset..offset + 3) {
                            sampled = [c[0], c[1], c[2]];
                        }
                    } else {
                        let doc = self.pad.doc();
                        let rgba = doc.eyedropper(x, y, usize::MAX);
                        let a = u32::from(rgba[3]);
                        sampled = std::array::from_fn(|i| {
                            ((u32::from(rgba[i]) * a
                                + u32::from(doc.settings().paper[i]) * (255 - a)
                                + 127)
                                / 255) as u8
                        });
                    }
                    // Keep this action cancellable until WinTab has had a
                    // chance to replace a duplicate emulated mouse press.
                    self.action = Action::TakeSample(sampled);
                    return true;
                }
                if self.original {
                    return false;
                }
                let started = match (&self.study, self.art) {
                    (Some(study), true) => study.begin_trial(&mut self.pad, p, eraser),
                    _ => self.pad.begin(p, eraser, None),
                };
                if !started {
                    return false;
                }
            }
            Action::Channel(i) => self.change_channel(pos.x, i),
            _ => (),
        }
        self.action = action;
        true
    }

    fn motion(&mut self, pos: Sample) {
        match self.action {
            Action::Draw => self.pad.update(self.point(pos)),
            Action::Channel(i) => self.change_channel(pos.x, i),
            _ => (),
        }
    }

    fn release(&mut self, cancel: bool, hover: Option<(i32, i32)>) -> Action {
        let action = std::mem::replace(&mut self.action, Action::Nothing);
        if action == Action::Draw {
            if cancel {
                self.pad.cancel();
            } else if self.pad.finish() {
                self.update_comparison();
            }
        } else if !cancel && hover.is_some_and(|(x, y)| hit(self.start, x, y)) {
            return action;
        }
        Action::Nothing
    }

    unsafe fn activate(&mut self, hw: HWND, work: &Studio, action: Action) {
        let l = self.language;
        let p = &mut self.pad;
        match action {
            Action::Hide => {
                self.hints = Aids::default();
                self.current = None;
                self.compare_nearby = false;
            }
            Action::Tab(colour) => {
                self.colour = colour;
                self.sample = false;
                if colour {
                    self.switch(true);
                    self.load(work);
                }
            }
            Action::Phrase => {
                if let Some(text) = dialogs::prompt(
                    hw,
                    l,
                    l.text(
                        "想畫出什麼效果？例如蓬鬆感、細緻光澤",
                        "描きたい効果は？ 例 ふんわり、光沢",
                        "Desired effect, e.g. fluffy volume or a crisp glint",
                    ),
                    &self.req.phrase,
                ) {
                    self.req.phrase = text.trim().chars().take(180).collect();
                    self.current = None;
                }
            }
            Action::Stage => {
                self.req.stage = select(hw, Stage::ALL, self.req.stage, |v| v.title(l));
                self.current = None;
            }
            Action::Material => {
                self.req.material = select(hw, Material::ALL, self.req.material, |v| v.title(l));
                self.current = None;
            }
            Action::Edge => {
                self.req.edge = select(hw, Edge::ALL, self.req.edge, |v| v.title(l));
                self.current = None;
            }
            Action::Suggest => {
                self.hints.brushes = false;
                self.current = None;
            }
            Action::Offer(i) if self.hints.brushes => {
                if let Some(s) = &self.study
                    && let Some(offer) = s.recommend(&self.req).offers.get(i)
                {
                    offer.try_on(p);
                    self.current = Some(i);
                    self.original = false;
                    self.sample = false;
                }
            }
            Action::Teach if self.allowed => self.hints.lesson = !self.hints.lesson,
            Action::Lesson => self.lesson = select(hw, &Lesson::ALL, self.lesson, |v| v.title(l)),
            Action::Palette if self.allowed => self.hints.palette = !self.hints.palette,
            Action::Analyse if self.allowed => {
                self.hints.analysis = !self.hints.analysis;
                self.update_comparison();
            }
            Action::Sample => self.sample = !self.sample,
            Action::Lock => {
                self.picker = if self.picker.anchor.is_some() {
                    Picker::new(p.brush.rgb)
                } else {
                    Picker { anchor: Some(p.brush.rgb), ..self.picker }
                };
                self.refresh_tints();
            }
            Action::CompareNearby if self.allowed && self.hints.lesson => {
                self.compare_nearby = !self.compare_nearby;
            }
            Action::TrialTint(i) if self.allowed && self.hints.lesson
                && self.lesson == Lesson::Glaze && self.guessed && self.space.is_supported() => {
                if let Some(&tint) = self.trial_tints.get(i) {
                    // Keep the five choices centred on the original pick so
                    // trying the next chip does not compound hue or rounding.
                    p.brush.rgb = tint;
                    self.picker.choose(tint);
                    self.active_tint = i;
                    self.sample = false;
                }
            }
            Action::Guess => self.guessed = true,
            Action::Hex => {
                if let Some(text) = dialogs::prompt(
                    hw,
                    l,
                    l.text("試色 HEX", "試す色 HEX", "Trial HEX"),
                    &hex_color(p.brush.rgb),
                ) {
                    if let Some(c) = rgb_hex(&text) {
                        self.picker.choose(c);
                        self.change_colour();
                    } else {
                        msg(
                            hw,
                            l.text(
                                "請輸入六位 HEX 色碼。",
                                "6 桁の HEX で入力してください。",
                                "Enter six HEX digits.",
                            ),
                            MB_ICONWARNING,
                        );
                    }
                }
            }
            Action::Reference(light) => {
                let item = if light {
                    &mut self.key
                } else {
                    &mut self.bounce
                };
                *item = if item.is_none() {
                    Some(p.brush.rgb)
                } else {
                    None
                };
            }
            Action::Chip(c) | Action::TakeSample(c) => {
                self.picker.choose(c);
                self.change_colour();
            }
            Action::Pad(art) => {
                self.switch(art);
                if art {
                    self.load(work);
                }
            }
            Action::Tool => {
                let mut menu = Menu::new("trial-brush", "");
                menu.add(
                    "current",
                    l.text("畫布上的筆刷", "キャンバスのブラシ", "Current canvas brush"),
                );
                for (i, t) in Tool::BRUSHES.into_iter().enumerate() {
                    menu.mark(t.code(), t.title(l), t == p.tool).divider = i == 0;
                }
                for (i, fav) in p.prefs.favorites.iter().enumerate() {
                    menu.add(
                        &format!("favorite.{i}"),
                        &format!("★  {}  ·  {} px", fav.name, fav.size),
                    )
                    .divider = i == 0;
                }
                if let Some(item) = dialogs::popup(hw, &menu, None) {
                    if item.key == "current" {
                        accept_brush(p, &blank_pad(work));
                    } else if let Some(tool) =
                        Tool::BRUSHES.into_iter().find(|t| t.code() == item.key)
                    {
                        p.choose(tool);
                    } else {
                        let _ = p.action(&item.key, "");
                    }
                    self.current = None;
                    self.sample = false;
                    self.original = false;
                }
            }
            Action::Glaze => {
                p.choose(Tool::Glaze);
                self.current = None;
                self.sample = false;
                self.original = false;
            }
            Action::Size | Action::Alpha => {
                let size = action == Action::Size;
                let title = if size {
                    l.text(
                        "筆刷尺寸 0.25–2048 px",
                        "ブラシサイズ 0.25–2048 px",
                        "Size 0.25–2048 px",
                    )
                } else {
                    l.text("不透明度 1–100%", "不透明度 1–100%", "Opacity 1–100%")
                };
                let before = if size {
                    p.brush.diameter
                } else {
                    (p.brush.opacity as f32 / 2.55).round().max(1.)
                };
                if let Some(text) = dialogs::prompt(hw, l, title, &before.to_string()) {
                    if let Ok(v) = text.trim().parse::<f32>()
                        && v.is_finite()
                    {
                        if size {
                            p.brush.diameter = v.clamp(0.25, 2048.)
                        } else {
                            p.brush.opacity = (v.clamp(1., 100.) * 2.55).round() as u8
                        }
                    } else {
                        msg(hw, title, MB_ICONWARNING);
                    }
                }
            }
            Action::Undo | Action::Redo => {
                if action == Action::Undo {
                    p.e.undo();
                } else {
                    p.e.redo();
                }
                self.original = false;
                self.update_comparison();
            }
            Action::Reset => {
                p.e = if let Some(s) = self.study.as_ref().filter(|_| self.art) {
                    s.pad(p).e
                } else {
                    blank_pad(p).e
                };
                self.original = false;
                self.update_comparison();
            }
            Action::Preview(mode) => {
                if p.preview_mode(mode).is_ok() {
                    self.rebuild();
                }
            }
            Action::Original => self.original = !self.original,
            _ => (),
        }
    }
}

unsafe fn select<T: Copy + PartialEq>(
    h: HWND,
    choices: &[T],
    current: T,
    title: impl Fn(T) -> &'static str,
) -> T {
    let mut menu = Menu::new("coach", "");
    for (i, &item) in choices.iter().enumerate() {
        menu.mark(&i.to_string(), title(item), item == current);
    }
    dialogs::popup(h, &menu, None)
        .and_then(|i| i.key.parse::<usize>().ok())
        .and_then(|i| choices.get(i).copied())
        .unwrap_or(current)
}

impl App {
    /// Entry point for a user-initiated handoff from the offline expert.
    pub(super) fn suggest_brushes(&mut self, phrase: &str) {
        if !self.work.prefs.assists || self.work.busy() {
            return;
        }
        self.open_coach(false);
        if let Some(panel) = self.coach.as_mut() {
            panel.req.phrase = phrase.trim().chars().take(180).collect();
            panel.current = None;
            panel.colour = false;
            panel.hints.brushes = true;
            panel.load(&self.work);
        }
    }
    pub(super) fn open_coach(&mut self, colour: bool) {
        if self.work.busy() || self.coach.is_some() || self.transform_ui.is_some() {
            return;
        }
        self.coach = Some(Box::new(Panel::new(&self.work, colour)));
        self.tip.old = None;
        self.tip.position = None;
        self.tip.frame = None;
        self.windows_dirty = true;
    }
    pub(super) fn poll_coach(&mut self) -> bool {
        self.coach.as_mut().is_some_and(|panel| panel.poll())
    }
    fn practice_sample(&self, x: f32, y: f32, p: f32) -> Sample {
        self.local_sample(x,y,p)
    }
    pub(super) fn coach_down(&mut self, x: f32, y: f32, p: f32, eraser: bool, source: Source) {
        let pos = self.practice_sample(x, y, p);
        if let Some(panel) = self.coach.as_mut()
            && panel.press(self.w, self.h, pos, eraser, pressed(VK_MENU))
        {
            if panel.action == Action::Draw {
                // Use the fitted trial pad, independent of the canvas behind it.
                let width = (panel.start.right - panel.start.left) as f32;
                let scale = width * self.dpi as f32 / (96. * panel.pad.doc().width() as f32);
                panel.pad.e.set_stroke_view_scale(scale);
            }
            // Use the same capture and mouse-emulation suppression as a canvas stroke.
            self.drag = Drag::Draw;
            self.meter.begin(source, p);
            self.mouse_start = (source == Source::Mouse).then(|| (Instant::now(), x, y));
        }
    }
    pub(super) fn coach_motion(&mut self, x: f32, y: f32, p: f32) {
        let pos = self.practice_sample(x, y, p);
        if let Some(panel) = self.coach.as_mut() {
            panel.motion(pos);
        }
    }
    pub(super) fn finish_coach(&mut self, cancel: bool) {
        let Some(panel) = self.coach.as_mut() else {
            return;
        };
        let action = panel.release(cancel, self.hover);
        if !self.hwnd.is_null()
            && matches!(
                action,
                Action::Phrase
                    | Action::Stage
                    | Action::Material
                    | Action::Edge
                    | Action::Lesson
                    | Action::Tool
                    | Action::Size
                    | Action::Alpha
                    | Action::Hex
            )
        {
            // Native popups manage their own capture while the stylus is up.
            unsafe {
                if GetCapture() == self.hwnd {
                    ReleaseCapture();
                }
            }
        }
        self.coach_action(action);
    }
    fn coach_action(&mut self, action: Action) {
        let Some(panel) = self.coach.as_mut() else {
            return;
        };
        match action {
            Action::Suggest if !panel.hints.brushes => {
                let phrase = panel.req.phrase.clone();
                self.suggest_brushes(&phrase);
            }
            Action::Close | Action::Accept(_, _) => {
                if let Action::Accept(brush, colour) = action {
                    if brush {
                        accept_brush(&mut self.work, &panel.pad);
                    }
                    let rgb = panel.pad.brush.rgb;
                    if colour {
                        self.work.brush.rgb = self.work.resolve_foreground(rgb);
                        self.sync_color();
                    }
                    self.transparent = false;
                    self.save_due = true;
                }
                self.coach = None;
                self.tip.old = None;
                self.tip.position = None;
                self.tip.frame = None;
                self.windows_dirty = true;
                self.hover = None;
            }
            _ => unsafe {
                panel.activate(self.hwnd, &self.work, action);
            },
        }
    }
    pub(super) unsafe fn coach_key(&mut self, k: u16) {
        if k == VK_ESCAPE {
            if self.drag == Drag::Idle {
                self.coach_action(Action::Close);
            } else {
                self.finish(true);
                self.tablet_down = false;
                ReleaseCapture();
            }
        } else if self.drag == Drag::Idle {
            if pressed(VK_CONTROL) {
                if k == VK_Y || k == VK_Z && pressed(VK_SHIFT) {
                    self.coach_action(Action::Redo);
                } else if k == VK_Z {
                    self.coach_action(Action::Undo);
                }
            } else if let Some(panel) = self.coach.as_mut()
                && matches!(k, VK_OEM_4 | VK_OEM_6)
            {
                let size = &mut panel.pad.brush.diameter;
                *size = (*size * if k == VK_OEM_4 { 0.8 } else { 1.25 }).clamp(0.25, 2048.);
            }
        }
    }
}
