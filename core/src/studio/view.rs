//! Display preferences persist on the device. Page coordinates and snapping
//! are local to an open document. Neither belongs to compositing or undo.
use super::*;
mod menus;
mod perspective;
pub use perspective::{PerspectiveRuler, PerspectiveMode, AxisTarget, Lens};
pub(super) use perspective::PerspectiveStroke;
mod symmetry;

// Keep the original nine preferences in place for saved desks and shortcuts.
const ORIGINAL_BUTTONS: usize = 9;
pub const QUICK_COMMANDS: [&str; 16] = [
    "sel.none",
    "sel.invert",
    "cut",
    "copy",
    "clear",
    "fill",
    "transform",
    "mask.add",
    "layer.add",
    "sel.grow",
    "sel.shrink",
    "sel.feather",
    "sel.quick",
    "sel.save",
    "sel.smooth",
    "sel.border",
];
pub const GUIDE_LIMIT: usize = 512;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewPreferences {
    pub scrollbars: bool,
    pub rulers: bool,
    pub border: bool,
    pub launcher: bool,
    pub buttons: [bool; ORIGINAL_BUTTONS],
    pub extra_buttons: [bool; 5],
    pub edge_buttons: [bool; 2],
    pub screen_dpi: f32,
    pub spacing: f32,
    pub divisions: u8,
    pub millimeters: bool,
    pub snap_distance: f32,
}
impl Default for ViewPreferences {
    fn default() -> Self {
        Self {
            scrollbars: true,
            rulers: false,
            border: true,
            launcher: true,
            buttons: [true, true, true, true, true, true, true, false, false],
            extra_buttons: [false; 5],
            edge_buttons: [false; 2],
            screen_dpi: 96.,
            spacing: 100.,
            divisions: 4,
            millimeters: false,
            snap_distance: 6.,
        }
    }
}
impl ViewPreferences {
    pub fn launcher_buttons(&self) -> impl Iterator<Item = bool> + '_ {
        self.buttons.iter().chain(&self.extra_buttons).chain(&self.edge_buttons).copied()
    }

    pub(super) fn valid(&self) -> bool {
        (36.0..=1200.).contains(&self.screen_dpi)
            && (1.0..=300000.).contains(&self.spacing)
            && (1..=64).contains(&self.divisions)
            && (1.0..=32.).contains(&self.snap_distance)
            && self.launcher_buttons().any(|on| on)
    }
    /// Avoid drawing dense moiré bands. Hidden subdivisions are not snap targets.
    pub fn grid_step(&self, scale: f32) -> (f32, i32) {
        let sub = self.spacing / self.divisions as f32;
        if sub * scale >= 6. {
            return (sub, self.divisions.into());
        }
        let mut step = self.spacing;
        while step * scale.max(1e-8) < 6. {
            step *= 2.;
        }
        (step, 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    /// 0 fixes x (a vertical line), 1 fixes y (a horizontal line).
    pub axis: usize,
    pub at: f32,
}

pub struct CanvasAids {
    pub perspective: PerspectiveRuler,
    pub symmetry: Symmetry,
    pub mirror_y: bool,
    pub grid: bool,
    pub origin: [f32; 2],
    pub guides: Vec<Guide>,
    pub show_guides: bool,
    pub lock_guides: bool,
    pub trim: bool,
    pub safety: bool,
    margins_mm: [f32; 3],
    pub webtoon: bool,
    pub webtoon_size: [usize; 2],
    pub snap_grid: bool,
    pub snap_guides: bool,
    pub snap_frame: bool,
    pub snap_canvas: bool,
    pub snap_enabled: bool,
}
impl Default for CanvasAids {
    fn default() -> Self {
        Self {
            perspective: PerspectiveRuler::default(),
            symmetry: Symmetry::default(),
            mirror_y: false,
            grid: false,
            origin: [0., 0.],
            guides: Vec::new(),
            show_guides: true,
            lock_guides: false,
            trim: false,
            safety: false,
            margins_mm: [3., 10., 5.],
            webtoon: false,
            webtoon_size: [800, 1280],
            snap_grid: false,
            snap_guides: false,
            snap_frame: false,
            snap_canvas: false,
            snap_enabled: true,
        }
    }
}
impl CanvasAids {
    pub fn snaps(&self) -> bool {
        self.snap_enabled
            && (self.perspective.enabled
                || self.snap_canvas
                || self.grid && self.snap_grid
                || self.show_guides && self.snap_guides
                || (self.trim || self.safety) && self.snap_frame)
    }
}

impl Studio {
    pub fn px_per_mm(&self) -> f32 {
        self.doc().settings().dpi.max(1) as f32 / 25.4
    }

    pub fn guide_units(&self) -> f32 {
        if self.prefs.view.millimeters {
            self.px_per_mm()
        } else {
            1.
        }
    }

    fn short_edge_mm(&self) -> f32 {
        self.doc().width().min(self.doc().height()) as f32 / self.px_per_mm()
    }

    /// [Bleed outside trim, inner frame from trim, safe area from trim].
    /// A small illustration may be narrower than the default print margins.
    pub fn margins_mm(&self) -> [f32; 3] {
        let margins = self.view.margins_mm;
        let extent = margins[0] + margins[1].max(margins[2]);
        let short = self.short_edge_mm();
        if 2. * extent < short {
            margins
        } else {
            margins.map(|v| v * 0.32 * short / extent)
        }
    }

    pub fn frame_insets(&self) -> [f32; 3] {
        let [bleed, inner, safe] = self.margins_mm();
        [bleed, bleed + inner, bleed + safe].map(|v| v * self.px_per_mm())
    }

    pub fn snap_position(&self, mut p: [f32; 2], scale: f32) -> [f32; 2] {
        let a = &self.view;
        if !a.snaps() || !scale.is_finite() || scale <= 0. {
            return p;
        }
        let prefs = &self.prefs.view;
        let tolerance = prefs.snap_distance / scale;
        let size = [self.doc().width() as f32, self.doc().height() as f32];
        for axis in 0..2 {
            let q = p[axis];
            let mut best = tolerance;
            let mut candidate = |at: f32| {
                let dist = (q - at).abs();
                if dist <= best && (0.0..=size[axis]).contains(&at) {
                    p[axis] = at;
                    best = dist;
                }
            };
            if a.snap_grid && a.grid {
                let (step, _) = prefs.grid_step(scale);
                let origin = a.origin[axis];
                candidate(origin + ((q - origin) / step).round() * step)
            }
            if a.snap_canvas {
                for at in [0., size[axis] * 0.5, size[axis]] {
                    candidate(at)
                }
            }
            if a.snap_frame && (a.trim || a.safety) {
                for (i, inset) in self.frame_insets().into_iter().enumerate() {
                    let visible = if i == 2 { a.safety } else { a.trim };
                    if visible {
                        candidate(inset);
                        candidate(size[axis] - inset)
                    }
                }
            }
            if a.snap_guides && a.show_guides {
                for guide in a.guides.iter().filter(|g| g.axis == axis) {
                    candidate(guide.at)
                }
            }
        }
        p
    }

    pub(super) fn view_action(&mut self, id: &str, arg: &str) -> Option<()> {
        if id.starts_with("view.perspective.") {
            return self.perspective_command(id, arg);
        }
        if id.starts_with("view.sym.") {
            return self.symmetry_command(id, arg);
        }
        let angle = |v: f32| (v + 180.).rem_euclid(360.) - 180.;
        let one = |min: f32, max: f32| {
            let [v] = numbers::<1>(arg)?;
            (min..=max).contains(&v).then_some(v)
        };
        let units = self.guide_units();
        let short = self.short_edge_mm();
        let a = &mut self.view;
        let p = &mut self.prefs.view;
        match id {
            "view.flip_y" => a.mirror_y = !a.mirror_y,
            "view.left" => self.angle = angle(self.angle - 15.),
            "view.right" => self.angle = angle(self.angle + 15.),
            "view.left90" => self.angle = angle(self.angle - 90.),
            "view.right90" => self.angle = angle(self.angle + 90.),
            "view.180" => self.angle = angle(self.angle + 180.),
            "view.screen_dpi" => p.screen_dpi = one(36., 1200.)?,
            "view.scrollbars" => p.scrollbars = !p.scrollbars,
            "view.border" => p.border = !p.border,
            "view.launcher" => p.launcher = !p.launcher,
            "view.quick.reset" => {
                let defaults = ViewPreferences::default();
                p.buttons = defaults.buttons;
                p.extra_buttons = defaults.extra_buttons;
                p.edge_buttons = defaults.edge_buttons;
            }
            s if s.starts_with("view.quick.") => {
                let n = s.strip_prefix("view.quick.")?.parse::<usize>().ok()?;
                let single = p.launcher_buttons().filter(|&on| on).count() == 1;
                let on = p.buttons.iter_mut().chain(&mut p.extra_buttons).chain(&mut p.edge_buttons).nth(n)?;
                if *on && single {
                    return None;
                }
                *on = !*on
            }
            "view.rulers" => p.rulers = !p.rulers,
            "view.grid" => a.grid = !a.grid,
            "view.grid_spacing" => {
                let [spacing, divisions] = numbers::<2>(arg)?;
                if !(1.0..=300000.).contains(&spacing)
                    || !(1.0..=64.).contains(&divisions)
                    || divisions.fract() != 0.
                {
                    return None;
                }
                p.spacing = spacing;
                p.divisions = divisions as u8;
                a.grid = true
            }
            "view.origin" => {
                let origin = numbers::<2>(arg)?.map(|x| x * units);
                if origin.iter().any(|v| v.abs() > MAX_DIM as f32) {
                    return None;
                }
                a.origin = origin;
            }
            "view.origin_zero" => a.origin = [0.; 2],
            "view.origin_center" => {
                a.origin = [
                    self.e.doc().width() as f32 * 0.5,
                    self.e.doc().height() as f32 * 0.5,
                ]
            }
            "view.px" | "view.mm" => p.millimeters = id == "view.mm",
            "view.guides" => a.show_guides = !a.show_guides,
            "view.guide_lock" => a.lock_guides = !a.lock_guides,
            "view.guide_clear" if !a.lock_guides => a.guides.clear(),
            "view.guide_x" | "view.guide_y" if !a.lock_guides && a.guides.len() < GUIDE_LIMIT => {
                let axis = usize::from(id == "view.guide_y");
                let size = [self.e.doc().width(), self.e.doc().height()][axis] as f32;
                let origin = a.origin[axis];
                let relative = one(-origin / units, (size - origin) / units)?;
                let at = (relative * units + origin).clamp(0., size);
                let guide = Guide { axis, at };
                if !a.guides.contains(&guide) {
                    a.guides.push(guide);
                }
                a.show_guides = true;
            }
            "view.trim" => a.trim = !a.trim,
            "view.safety" => a.safety = !a.safety,
            "view.trim_settings" => {
                let [bleed, inner, safe] = numbers::<3>(arg)?;
                if !(0.0..=100.).contains(&bleed)
                    || inner < 0.
                    || safe < 0.
                    || 2. * (bleed + inner.max(safe)) >= short
                {
                    return None;
                }
                a.margins_mm = [bleed, inner, safe];
                a.trim = true;
            }
            "view.webtoon" => a.webtoon = !a.webtoon,
            "view.webtoon_settings" => {
                let size = numbers::<2>(arg)?;
                if size
                    .iter()
                    .any(|v| v.fract() != 0. || !(1.0..=16384.).contains(v))
                {
                    return None;
                }
                a.webtoon_size = size.map(|v| v as usize);
                a.webtoon = true;
            }
            "view.snap" => a.snap_enabled = !a.snap_enabled,
            "view.snap_grid" => {
                a.snap_grid = !a.snap_grid;
                if a.snap_grid {
                    a.grid = true;
                    a.snap_enabled = true
                }
            }
            "view.snap_guides" => {
                a.snap_guides = !a.snap_guides;
                if a.snap_guides {
                    a.show_guides = true;
                    a.snap_enabled = true
                }
            }
            "view.snap_frame" => {
                a.snap_frame = !a.snap_frame;
                if a.snap_frame {
                    a.trim = true;
                    a.snap_enabled = true
                }
            }
            "view.snap_canvas" => {
                a.snap_canvas = !a.snap_canvas;
                a.snap_enabled |= a.snap_canvas
            }
            "view.snap_distance" => p.snap_distance = one(1., 32.)?,
            _ => return None,
        }
        Some(())
    }
}
