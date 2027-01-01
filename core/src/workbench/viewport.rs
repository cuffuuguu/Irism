//! Canvas coordinates use a top-left origin with clockwise rotation. The
//! zoom anchor is a document point, never a previously rounded screen delta.
#![cfg(any(feature = "experimental-workspace", test))]
use super::input::{self, Binding, Modifier, WheelAction, WheelEvent};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Viewport {
    width: f64,
    height: f64,
    vw: f64,
    vh: f64,
    scale: f64,
    cx: f64,
    cy: f64,
    angle: f64,
    flip: f64,
    fit: f64,
    focus_x: f64,
    focus_y: f64,
    span: f64,
    initial: f64,
    start_angle: f64,
    desktop: f64,
    u: f64,
    v: f64,
    left: f64,
    top: f64,
}
const _: () = assert!(size_of::<Viewport>() == 20 * size_of::<f64>());

impl Viewport {
    fn inverse(&self, x: f64, y: f64) -> [f64; 2] {
        let (s, c) = self.angle.to_radians().sin_cos();
        let (x, y) = (x - self.cx, y - self.cy);
        let sign = if self.flip != 0. { -1. } else { 1. };
        [
            self.width / 2. + sign * (x * c + y * s) / self.scale,
            self.height / 2. + (y * c - x * s) / self.scale,
        ]
    }
    fn place(&mut self, [x, y]: [f64; 2], [px, py]: [f64; 2], scale: f64, angle: f64) {
        self.scale = if self.desktop != 0. {
            scale.clamp(self.fit * 0.1, self.fit * 64.)
        } else {
            scale.clamp((self.fit * 0.25).min(1.), (self.fit * 4.).max(32.))
        };
        self.angle = angle.rem_euclid(360.);
        if self.angle > 180. {
            self.angle -= 360.
        }
        let (s, c) = self.angle.to_radians().sin_cos();
        let dx = (px - self.width / 2.) * self.scale * if self.flip != 0. { -1. } else { 1. };
        let dy = (py - self.height / 2.) * self.scale;
        self.cx = x - dx * c + dy * s;
        self.cy = y - dx * s - dy * c;
        if self.desktop == 0. {
            let keep = |center: f64, screen: f64, half: f64| {
                let min = (screen * 0.1).min(half) - half;
                center.clamp(min, screen - min)
            };
            self.cx = keep(
                self.cx,
                self.vw,
                (c.abs() * self.width + s.abs() * self.height) * self.scale / 2.,
            );
            self.cy = keep(
                self.cy,
                self.vh,
                (s.abs() * self.width + c.abs() * self.height) * self.scale / 2.,
            );
        }
        self.left = self.cx - self.width * self.scale / 2.;
        self.top = self.cy - self.height * self.scale / 2.;
    }
    fn home(&mut self) {
        self.flip = 0.;
        self.span = 0.;
        self.place(
            [self.vw / 2., self.vh / 2.],
            [self.width / 2., self.height / 2.],
            self.fit,
            0.,
        );
    }
    fn resize(&mut self, w: f64, h: f64) {
        let initial = self.fit <= 0. || self.scale <= 0.;
        let center = if initial {
            [self.width / 2., self.height / 2.]
        } else {
            self.inverse(self.vw / 2., self.vh / 2.)
        };
        let ratio = if initial { 1. } else { self.scale / self.fit };
        self.vw = w;
        self.vh = h;
        self.span = 0.;
        self.fit = if self.desktop != 0. {
            ((w - 48.) / self.width)
                .min((h - 48.) / self.height)
                .max(0.0001)
        } else {
            0.96 * (w / self.width).min(h / self.height)
        };
        if initial || (ratio <= 1. && self.angle == 0. && self.flip == 0.) {
            self.home()
        } else {
            self.place([w / 2., h / 2.], center, self.fit * ratio, self.angle)
        }
    }

    fn wheel(&mut self, op: u32, [x, y, dx, dy]: [f64; 4]) {
        let touch = op == 11;
        let command = op == 12 || op == 13;
        let mut shift = [0.; 2];
        let mut factor = 1.;
        for (horizontal, delta) in [(true, dx), (false, dy)] {
            if delta == 0. || (command && horizontal) {
                continue;
            }
            let event = WheelEvent {
                horizontal,
                pan_wheels: touch,
                companion: !horizontal && dx != 0. && !command,
                modifier: if command {
                    Modifier::Ctrl
                } else {
                    Modifier::Plain
                },
                ..Default::default()
            };
            let delta_px = delta * if touch { 1. } else { 32. };
            match event.decide() {
                WheelAction::Zoom => {
                    // Reverse wheel zoom only. Trackpad translation and pinch keep their axes.
                    let delta = -delta;
                    factor = if self.desktop == 0. {
                        1.125_f64.powf(delta.clamp(-100., 100.))
                    } else {
                        1. + (delta * if op == 12 { 0.01 } else { 0.12 }).clamp(-0.5, 0.5)
                    }
                }
                WheelAction::PanX => shift[0] += delta_px,
                WheelAction::PanY => shift[1] += delta_px,
                _ => {}
            }
        }
        self.place(
            [x + shift[0], y + shift[1]],
            self.inverse(x, y),
            self.scale * factor,
            self.angle,
        );
    }
    pub(crate) fn step(&mut self, op: u32, args: [f64; 4]) -> bool {
        if !(1.0..=1e7).contains(&self.width)
            || !(1.0..=1e7).contains(&self.height)
            || !args.iter().all(|v| v.abs() <= 1e10)
            || !(self.vw >= 0. && self.vh >= 0.)
            || (op != 0 && !(self.fit > 0. && self.scale > 0. && self.vw > 0. && self.vh > 0.))
        {
            return false;
        }
        let [a, b, c, d] = args;
        let middle = [self.vw / 2., self.vh / 2.];
        let page = [self.width / 2., self.height / 2.];
        match op {
            0 if a > 0. && b > 0. => self.resize(a, b),
            1 => self.home(),
            2 if c > 0. => {
                [self.focus_x, self.focus_y] = self.inverse(a, b);
                self.span = c.max(1.);
                self.initial = self.scale;
                self.start_angle = self.angle;
            }
            3 if c > 0. && self.span > 0. => self.place(
                [a, b],
                [self.focus_x, self.focus_y],
                self.initial * c / self.span,
                self.start_angle + d,
            ),
            4 if a >= 0. => {
                let hold = self.inverse(middle[0], middle[1]);
                if c != 0. {
                    self.flip = 1. - self.flip;
                }
                self.place(
                    middle,
                    hold,
                    if a == 0. { 1. } else { self.scale * a },
                    self.angle + b,
                );
            }
            5 => [self.u, self.v] = self.inverse(a, b),
            6 if c > 0. => self.place([a, b], self.inverse(a, b), self.scale * c, self.angle),
            7 => self.place([self.cx + a, self.cy + b], page, self.scale, self.angle),
            8 => self.place(
                middle,
                [a.clamp(0., 1.) * self.width, b.clamp(0., 1.) * self.height],
                self.scale,
                self.angle,
            ),
            9 => self.place(
                [middle[0] + a, middle[1] + b],
                page,
                self.fit * c,
                self.angle,
            ),
            10..=13 => self.wheel(op, args),
            _ => return false,
        }
        true
    }
}

// Sources: idle, finger, pen/eraser, mouse, pair. Hosts retain pointer IDs.
// Input flags describe observations only. Routing is independent of OS IDs.
const FINGER: u32 = 1;
const PEN: u32 = 2;
const PAIR: u32 = 4;
const CANCEL: u32 = 1;
const BEGIN: u32 = 2;
const MOVE: u32 = 4;
const COMMIT: u32 = 8;
const PAIR_BEGIN: u32 = 16;
const PAIR_END: u32 = 32;
pub(crate) fn route(phase: u32, owner: u32, source: u32, flags: u32) -> u32 {
    let paired = flags & 1 != 0;
    let pen_only = flags & 2 != 0;
    let pan = flags & 4 != 0;
    let navigated = flags & 8 != 0;
    let matches = flags & 16 != 0;
    let cancelled = flags & 32 != 0;
    let lost = flags & 64 != 0;
    if owner > PAIR || phase == 3 || (lost && phase != 4) {
        return CANCEL;
    }
    if phase == 0 || phase == 4 {
        // A new OS contact stream invalidates a previous unfinished one.
        let reset = if phase == 4 { CANCEL } else { 0 };
        let owner = if phase == 4 { 0 } else { owner };
        if source == PEN && matches!(owner, FINGER | PAIR) {
            return CANCEL | BEGIN;
        }
        if source == FINGER && paired && matches!(owner, 0 | FINGER) {
            return CANCEL | PAIR_BEGIN;
        }
        if owner != 0
            || !(1..=3).contains(&source)
            || (source != PEN && navigated && phase != 4)
            || (source == FINGER && pen_only && !pan)
        {
            return reset;
        }
        return reset | BEGIN;
    }
    if owner == 0 {
        return 0;
    }
    if phase == 1 {
        return if owner == PAIR || owner == source {
            MOVE
        } else {
            0
        };
    }
    if phase != 2 || !matches {
        return 0;
    }
    if owner == PAIR {
        PAIR_END
    } else if cancelled {
        CANCEL
    } else {
        COMMIT
    }
}

// 0 current tool, 1 sample, 2 pan, 3 erase, 4 ignore.
// 5..7 selection modifier (add, subtract, intersect).
pub(crate) fn button(side: u32, flags: u32) -> u32 {
    if flags & 1 != 0 {
        return 2;
    }
    let bound = match side {
        0 => Binding::Native,
        1 => Binding::Pick,
        2 => Binding::Pan,
        3 => Binding::Erase,
        _ => Binding::Ignore,
    };
    let mut chosen = input::side_button(bound, false, Binding::Native);
    if chosen == Binding::Native && flags & 2 != 0 {
        chosen = input::pointer_button(Binding::Native, true, Modifier::Plain, false, None)
    }
    if chosen == Binding::Native && flags & 4 != 0 {
        chosen = Binding::Pan
    }
    match chosen {
        Binding::Pick => 1,
        Binding::Pan => 2,
        Binding::Erase => 3,
        Binding::Native if flags & 8 != 0 && flags & 48 != 0 => 4 + ((flags >> 4) & 3),
        Binding::Native if flags & 32 != 0 => 1,
        Binding::Native => 0,
        _ => 4,
    }
}
