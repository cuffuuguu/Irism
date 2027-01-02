//! Per-session Apple palette. Changing tools or auditioning colours never writes a canvas tile.
use crate::{
    Engine, Rgb, Snapshot,
    spectrum::{ColourSpace, from_lch, lock_lightness, max_chroma, to_lch},
    spectrum_disc::{Disc, Hit},
    spectrum_map::{ColourCluster, distribution_cancellable},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

fn pack([r, g, b]: Rgb) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

#[derive(Clone, Copy)]
struct Pick {
    working: Rgb,
    display: Rgb,
    base: Rgb,
    hue: f32,
}
#[derive(Clone, Copy)]
enum Part {
    Rim,
    Field,
    Light,
    Point,
}
#[derive(Clone, Copy)]
struct Gesture {
    before: Pick,
    lch: [f32; 3],
    part: Part,
    side: i32,
}

struct Job {
    handle: thread::JoinHandle<Option<Vec<ColourCluster>>>,
    stop: Arc<AtomicBool>,
}
impl Drop for Wheel {
    fn drop(&mut self) {
        self.invalidate();
    }
}
pub(super) struct Wheel {
    pub(super) space: ColourSpace,
    pick: Pick,
    pub(super) lock: Option<Rgb>,
    #[cfg(feature="experimental-workspace")]
    pub(super) ink:super::ink::Palette,
    harmony: u8,
    dots: bool,
    gesture: Option<Gesture>,
    frame: Vec<u8>,
    samples: Vec<ColourCluster>,
    version: Option<(usize, u64)>,
    job: Option<Job>,
    settled: bool,
}

impl Wheel {
    #[cfg(feature = "experimental-workspace")]
    pub(super) fn change_space(&mut self, doc: &Snapshot) {
        let base = self.display_base();
        self.space = ColourSpace::new(doc);
        self.pick.working = self.space.to_working(self.pick.display);
        self.pick.base = self.space.to_working(base);
        self.gesture = None;
        self.frame.clear();
        self.samples.clear();
        self.version = None;
        self.job = None;
        self.settled = false;
    }
    #[cfg(feature = "experimental-workspace")]
    pub(super) fn display_base(&self) -> Rgb {
        self.space.to_display(self.pick.base)
    }
    #[cfg(feature = "experimental-workspace")]
    pub(super) fn suggest(&mut self, display: Rgb) -> bool {
        let base = self.pick.base;
        if self.gesture.is_some() || !self.select(display, None) {
            return false;
        }
        self.pick.base = base;
        self.remember();
        true
    }

    pub(super) fn new(doc: &Snapshot) -> Self {
        let space = ColourSpace::new(doc);
        let working = [32, 51, 72];
        let display = space.to_display(working);
        Self {
            space,
            pick: Pick {
                working,
                display,
                base: working,
                hue: to_lch(display)[2],
            },
            lock: None,
            #[cfg(feature="experimental-workspace")]
            ink: Default::default(),
            harmony: 3,
            dots: true,
            gesture: None,
            frame: vec![],
            samples: vec![],
            version: None,
            job: None,
            settled: false,
        }
    }
    fn lch(&self) -> [f32; 3] {
        let [mut l, c, _] = to_lch(self.pick.display);
        if let Some(anchor) = self.lock {
            l = to_lch(anchor)[0];
        } else if let Some(g) = self.gesture
            && matches!(g.part, Part::Rim | Part::Field)
        {
            l = g.lch[0];
        }
        [l, c, self.pick.hue]
    }
    fn disc(&self, side: i32) -> Disc<'_> {
        Disc {
            size: side,
            lch: self.lch(),
            harmony: self.harmony,
            clusters: if self.dots { &self.samples } else { &[] },
        }
    }
    fn chips(&self) -> [Rgb; 5] {
        #[cfg(feature="experimental-workspace")]
        let tuning = self.ink.tuning;
        #[cfg(not(feature="experimental-workspace"))]
        let tuning=crate::GlazeTuning::default();
        crate::spectrum::glaze_strip(self.space.to_display(self.pick.base),tuning)
    }
    pub(super) fn value(&self, k: u32) -> u32 {
        match k {
            0 => pack(self.pick.working),
            1 => pack(self.pick.display),
            2 => (self.lch()[0] * 1000.).round() as u32,
            3 => self.lock.is_some() as u32,
            4 => self.harmony as u32,
            5 => self.dots as u32,
            6 => self.space.is_supported() as u32,
            7 => self.samples.len() as u32,
            10..=14 => pack(self.chips()[(k - 10) as usize]),
            20..=36 => {
                let [_, c, h] = self.lch();
                pack(from_lch((k - 20) as f32 / 16., c, h))
            }
            _ => 0,
        }
    }
    pub(super) fn constrained(&self, display:Rgb)->Rgb {
        #[cfg(feature="experimental-workspace")]
        if self.ink.axes.active(){return self.ink.axes.apply(display,self.lock,self.pick.hue);}
        self.lock.map_or(display,|anchor|lock_lightness(display,anchor))
    }
    fn remember(&mut self){
        #[cfg(feature="experimental-workspace")]
        if self.ink.record{crate::spectrum::record_colour(&mut self.ink.history,self.pick.display);}
    }
    #[cfg(feature="experimental-workspace")]
    pub(super) fn idle(&self)->bool{self.gesture.is_none()}
    #[cfg(feature="experimental-workspace")]
    pub(super) fn direction(&self)->f32{self.pick.hue}
    fn select(&mut self, display:Rgb,angle:Option<f32>)->bool{
        let rgb=self.constrained(display);
        #[cfg(feature="experimental-workspace")]
        let angle=self.ink.axes.hue.or(angle);
        self.assign(rgb,angle)
    }
    fn assign(&mut self,rgb:Rgb,angle:Option<f32>)->bool{
        let Some(working) = self.space.try_to_working(rgb) else {
            return false;
        };
        let display = self.space.to_display(working);
        let hue = angle.unwrap_or_else(|| {
            if display[0] == display[1] && display[1] == display[2] {
                self.pick.hue
            } else {
                to_lch(display)[2]
            }
        });
        self.pick = Pick {
            working,
            display,
            base: working,
            hue,
        };
        true
    }
    pub(super) fn set(&mut self, k: u32, v: u32) -> bool {
        if self.gesture.is_some() || !self.space.is_supported() {
            return false;
        }
        match k {
            0 if v <= 0xffffff => {
                if !self.select([(v >> 16) as u8, (v >> 8) as u8, v as u8], None){return false;}
                self.remember();
            }
            5 if v <=0xffffff =>{
                let [_,r,g,b]=v.to_be_bytes();
                return self.assign([r,g,b],None);
            }
            1 if v <= 1 => {
                self.lock = (v == 1).then_some(self.pick.display);
                if self.lock.is_some() {
                    self.pick.base = self.pick.working;
                }
            }
            2 if v <= 5 => self.harmony = v as u8,
            3 if v <= 1 => {
                self.dots = v == 1;
                if !self.dots {
                    self.invalidate();
                }
            }
            4 if v < 5 => {
                let base = self.pick.base;
                if v == 2 {
                    // Keep the original working RGB, even outside the sRGB preview gamut.
                    let display = self.space.to_display(base);
                    self.pick = Pick {
                        working: base,
                        display,
                        base,
                        hue: to_lch(display)[2],
                    };
                } else {
                    if !self.select(self.chips()[v as usize], None) {
                        return false;
                    }
                    self.pick.base = base;
                }
                self.remember();
            }
            _ => return false,
        }
        true
    }
    pub(super) fn event(&mut self, phase: u32, side: u32, x: f32, y: f32) -> bool {
        if phase == 2 || phase == 3 {
            let Some(g) = self.gesture.take() else {
                return false;
            };
            if phase == 3 {
                self.pick = g.before;
            }else{self.remember();}
            return true;
        }
        if !self.space.is_supported()
            || !x.is_finite()
            || !y.is_finite()
            || !(32..=768).contains(&side)
        {
            return false;
        }
        if phase == 0 || phase == 4 {
            if self.gesture.is_some() {
                return false;
            }
            let hit = if phase == 4 {
                if self.lock.is_some() {
                    return false;
                }
                None
            } else {
                let Some(hit) = self.disc(side as i32).hit(x * side as f32, y * side as f32) else {
                    return false;
                };
                Some(hit)
            };
            let part = match hit {
                None => Part::Light,
                Some(Hit::Hue(_)) => Part::Rim,
                Some(Hit::Field { .. }) => Part::Field,
                _ => Part::Point,
            };
            let lch = self.lch();
            self.gesture = Some(Gesture {
                before: self.pick,
                lch,
                part,
                side: side as i32,
            });
            match hit {
                Some(Hit::Cluster(rgb)) => return self.select(rgb, None),
                Some(Hit::Harmony(h)) => return self.select(from_lch(lch[0], lch[1], h), Some(h)),
                _ => {}
            }
        } else if phase != 1 {
            return false;
        }
        let Some(g) = self.gesture else { return false };
        let [l, c, h] = g.lch;
        match g.part {
            Part::Point => true,
            Part::Light => self.select(from_lch(x.clamp(0., 1.), c, h), Some(h)),
            Part::Rim | Part::Field => {
                let d = Disc {
                    size: g.side,
                    lch: g.lch,
                    harmony: 0,
                    clusters: &[],
                };
                let side = g.side as f32;
                let (h, c) = match d.drag(x * side, y * side, matches!(g.part, Part::Rim)) {
                    Hit::Hue(a) => (a, c),
                    Hit::Field { hue, ratio } => (hue, ratio * max_chroma(l, hue)),
                    _ => return false,
                };
                self.select(from_lch(l, c, h), Some(h))
            }
        }
    }
    pub(super) fn render(&mut self, n: u32) -> *const u8 {
        if !(32..=768).contains(&n) || !self.space.is_supported() {
            return std::ptr::null();
        }
        let mut frame = std::mem::take(&mut self.frame);
        self.disc(n as i32).draw([31, 33, 38], |bytes| {
            frame.resize(bytes.len(), 0);
            frame.copy_from_slice(bytes);
        });
        self.frame = frame;
        self.frame.as_ptr()
    }
    #[cfg(feature = "experimental-workspace")]
    pub(super) fn trim(&mut self) {
        self.invalidate();
        self.frame = Vec::new();
        self.samples = Vec::new();
    }
    fn invalidate(&mut self) {
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Relaxed);
        }
        self.samples.clear();
        self.version = None;
        self.settled = false;
    }
    pub(super) fn poll(&mut self, e: &Engine) -> bool {
        let key = (e.doc().page_index(), e.doc().version());
        if self.version != Some(key) {
            self.invalidate();
            self.version = Some(key);
        }
        if let Some(job) = &self.job {
            if !job.handle.is_finished() {
                return false;
            }
            let job = self.job.take().unwrap();
            if !job.stop.load(Ordering::Relaxed) {
                // The worker owns only its immutable snapshot, never the session.
                self.samples = job.handle.join().ok().flatten().unwrap_or_default();
                self.settled = true;
            }
        }
        if !self.dots || self.settled || !self.space.is_supported() {
            return true;
        }
        let Some(doc) = e.snapshot() else {
            return false;
        };
        let selection = e.selection().cloned();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        match thread::Builder::new()
            .name("palette".into())
            .spawn(move || distribution_cancellable(&doc, selection.as_ref(), &flag))
        {
            Ok(handle) => {
                self.job = Some(Job { handle, stop });
                false
            }
            Err(_) => {
                self.settled = true;
                true
            }
        }
    }
}
