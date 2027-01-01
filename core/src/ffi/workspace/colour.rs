//! Colour controls for the experimental mobile and desktop workspace.
use super::{Session, pack, rgb};
use crate::{
    Engine, Lang, Rgb, RgbCurves, Selection, ToneAdjustment, TonePreview, hsv_rgb, rgb_hsv,
    spectrum::{from_lch, lock_lightness, max_chroma, to_lch},
    spectrum_disc::{Disc, Hit},
};
use std::cell::{Cell, RefCell};

const BG: Rgb = [31, 33, 38];
const RGB: ToneAdjustment = ToneAdjustment::RgbCurves;

pub(super) struct State {
    mode: u32,
    size: Cell<[usize; 2]>,
    pick: Option<Pick>,
    previous: Option<Rgb>,
    pending: Option<WheelDrag>,
    editor: Option<Box<Editor>>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            mode: 3,
            size: Cell::new([256, 256]),
            pick: None,
            previous: None,
            pending: None,
            editor: None,
        }
    }
}
#[derive(Clone, Copy)]
struct Pick {
    display: Rgb,
    // Remember hue even when saturation is zero, and saturation at black.
    hsv: [f32; 3],
    lch: [f32; 3],
    hsl: [f32; 3],
}
impl Pick {
    fn new(display: Rgb) -> Self {
        let hsv = rgb_hsv(display);
        let [h, s, v] = hsv;
        let l = v * (1. - s * 0.5);
        let sat = if l <= 0. || l >= 1. {
            0.
        } else {
            (v - l) / l.min(1. - l)
        };
        Self {
            display,
            hsv,
            lch: to_lch(display),
            hsl: [h, sat, l],
        }
    }
    fn from_channels(mode: u32, values: [f32; 3]) -> Self {
        let [a, b, c] = values;
        let mut p = Self::new(match mode {
            1 => hsl_rgb(a, b, c),
            2 => values.map(|v| v as u8),
            3 => from_lch(a, b, c),
            _ => hsv_rgb(a, b, c),
        });
        match mode {
            0 => {
                p.hsv = values;
                p.hsl[0] = a;
            }
            1 => {
                p.hsl = values;
                p.hsv[0] = a;
            }
            3 => {
                p.lch = [a, b.min(max_chroma(a, c)), c];
            }
            _ => {}
        }
        p
    }
    fn current(s: &Session) -> Self {
        let st = &s.workspace.colour;
        let original = rgb(s.wheel.value(1));
        st.pending
            .map(|g| g.after)
            .or(st.pick.filter(|p| p.display == original))
            .unwrap_or_else(|| Self::new(original))
    }
    fn channels(self, mode: u32) -> [f32; 3] {
        match mode {
            1 => self.hsl,
            2 => self.display.map(f32::from),
            3 => self.lch,
            _ => self.hsv,
        }
    }
    fn apply(mut self, s: &mut Session) -> bool {
        let previous = rgb(s.wheel.value(1));
        if !s.wheel.set(0, pack(self.display)) {
            return false;
        }
        let actual = rgb(s.wheel.value(1));
        if self.display != actual {
            self = Self::new(actual)
        }
        if previous != actual {
            s.workspace.colour.previous = Some(previous);
        }
        s.workspace.colour.pick = Some(self);
        true
    }
}

fn scale(mode: u32) -> [f32; 3] {
    match mode {
        2 => [1.; 3],
        3 => [100., 1000., 1.],
        _ => [1., 100., 100.],
    }
}
fn max(mode: u32) -> [u32; 3] {
    match mode {
        2 => [255; 3],
        3 => [100, 400, 359],
        _ => [359, 100, 100],
    }
}

#[derive(Clone, Copy)]
struct WheelDrag {
    before: Pick,
    after: Pick,
    rim: bool,
    fixed: bool,
}

struct Editor {
    anchor: (u128, usize, u64, u32),
    selection: Option<Selection>,
    edit: bool,
    channel: usize,
    selected: usize,
    view: u32,
    curves: RgbCurves,
    source: RefCell<Option<TonePreview>>,
    drag: Option<(RgbCurves, usize, [u16; 2])>,
}
fn anchor(e: &Engine) -> (u128, usize, u64, u32) {
    let d = e.doc();
    (d.id(), d.page_index(), d.version(), d.current().id)
}
fn editable(e: &Engine) -> bool {
    let d = e.doc();
    d.current().adjustment == Some(RGB)
        && d.editable(d.active())
        && d.rgb_curves(d.active()).is_some()
}
impl Editor {
    fn open(e: &Engine, edit: bool) -> Option<Self> {
        let d = e.doc();
        let curves = if edit {
            if !editable(e) {
                return None;
            }
            d.rgb_curves(d.active())?.clone()
        } else {
            RgbCurves::default()
        };
        let mut result = Self {
            anchor: anchor(e),
            selection: e.selection().cloned(),
            edit,
            channel: 0,
            selected: 0,
            view: 0,
            curves,
            source: RefCell::new(None),
            drag: None,
        };
        result.selected = result.points().len() / 2;
        Some(result)
    }
    fn matches(&self, e: &Engine) -> bool {
        self.anchor == anchor(e) && self.selection.as_ref() == e.selection()
    }
    fn points(&self) -> &[[u16; 2]] {
        self.curves.points(self.channel).unwrap()
    }
    fn move_point(&mut self, mut point: [u16; 2]) {
        let i = self.selected;
        let p = self.points();
        if i > 0 {
            point[0] = point[0].max(p[i - 1][0] + 1)
        }
        if let Some(next) = p.get(i + 1) {
            point[0] = point[0].min(next[0] - 1)
        }
        self.curves.move_point(self.channel, i, point);
    }

    fn change(&mut self, op: u32, n: i32) -> bool {
        if self.drag.is_some() {
            return false;
        }
        match (op, n) {
            (1423, 0..=3) => {
                self.channel = n as usize;
                self.selected = self.points().len() / 2
            }
            (1424, _) => {
                if !self.curves.remove(self.channel, self.selected) {
                    return false;
                }
                self.selected = self.selected.min(self.points().len() - 1);
            }
            (1425, _) => {
                self.curves.set(
                    self.channel,
                    RgbCurves::default().points(self.channel).unwrap(),
                );
                self.selected = self.points().len() / 2;
            }
            (1426, _) => {
                self.curves = RgbCurves::default();
                self.selected = self.points().len() / 2;
            }
            (1427, 0..=2) => self.view = n as u32,
            (1428..=1429, 0..=255) => {
                let mut p = self.points()[self.selected];
                p[(op - 1428) as usize] = n as u16 * 257;
                self.move_point(p);
            }
            _ => return false,
        }
        true
    }
    fn gesture(&mut self, phase: u32, x: f32, y: f32) -> bool {
        if phase == 3 {
            let Some((curves, i, _)) = self.drag.take() else {
                return false;
            };
            self.curves = curves;
            self.selected = i;
            return true;
        }
        if self.view != 0 {
            return false;
        }
        let p = [x, 1. - y].map(|v| (v * 65535.).round() as u16);
        if phase == 0 {
            if self.drag.is_some() {
                return false;
            }
            let nearest = self
                .points()
                .iter()
                .enumerate()
                .filter_map(|(i, pt)| {
                    let dist = (pt[0] as f32 - p[0] as f32).hypot(pt[1] as f32 - p[1] as f32);
                    (dist < 3000.).then_some((i, dist))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let prev = (self.curves.clone(), self.selected, p);
            if let Some((i, _)) = nearest {
                self.selected = i;
            } else if let Some(i) = self.curves.insert(self.channel, p) {
                self.selected = i;
            } else {
                return false;
            }
            self.drag = Some(prev);
            return true;
        }
        let Some((curve, _, start)) = &self.drag else {
            return false;
        };
        // A tap selects a point without rounding the 16-bit values. If
        // dragged back to the press position restore the exact original.
        if p == *start {
            if curve.points(self.channel).unwrap().len() == self.points().len() {
                self.curves = curve.clone();
            } else {
                self.move_point(p);
            }
        } else {
            self.move_point(p);
        }
        if phase == 2 {
            self.drag = None;
        }
        true
    }
}
pub(super) fn action(s: &mut Session, op: u32, arg: i32, _text: &str) -> bool {
    if op == 1422 {
        return s.workspace.colour.editor.take().is_some();
    }
    if s.engine.is_drawing()
        || s.engine.quick_mask()
        || s.workspace.busy()
        || s.workspace.colour.pending.is_some()
    {
        return false;
    }
    if let Some(e) = s.workspace.colour.editor.as_mut() {
        if !e.matches(&s.engine) {
            return false;
        }
        if op == 1421 {
            if e.drag.is_some() {
                return false;
            }
            if e.edit && s.engine.doc().rgb_curves(s.engine.doc().active()) == Some(&e.curves) {
                s.workspace.colour.editor = None;
                return true;
            }
            let opacity = if e.edit {
                s.engine.doc().current().opacity
            } else {
                255
            };
            if !s
                .engine
                .apply_rgb_curves(&e.curves, Lang::Zh, opacity, e.edit)
            {
                return false;
            }
            s.workspace.colour.editor = None;
            return true;
        }
        return e.change(op, arg);
    }
    let mode = s.workspace.colour.mode;
    match (op, arg) {
        (1400, 0..=3) => s.workspace.colour.mode = arg as u32,
        (1401..=1403, _) => {
            let i = (op - 1401) as usize;
            if arg < 0 || arg as u32 > max(mode)[i] {
                return false;
            }
            let mut v = Pick::current(s).channels(mode);
            v[i] = arg as f32 / scale(mode)[i];
            return Pick::from_channels(mode, v).apply(s);
        }
        (1404, 0..=1) => return s.wheel.set(1, arg as u32),
        (1420, 0..=1) => {
            let Some(e) = Editor::open(&s.engine, arg == 1) else {
                return false;
            };
            s.workspace.colour.editor = Some(Box::new(e));
        }
        _ => return false,
    }
    true
}
pub(super) fn info(s: &Session, field: u32) -> u32 {
    let st = &s.workspace.colour;
    if let Some(e) = &st.editor {
        return match field {
            1400 => 4,
            1420 => 1,
            1423 => e.channel as u32,
            1427 => e.view,
            1428 | 1429 => (e.points()[e.selected][(field - 1428) as usize] as u32 + 128) / 257,
            1430 => e.points().len() as u32,
            _ => 0,
        };
    }
    match field {
        1400 => st.mode,
        1401..=1403 => {
            let i = (field - 1401) as usize;
            ((Pick::current(s).channels(st.mode)[i] * scale(st.mode)[i]).round() as u32)
                .min(max(st.mode)[i])
        }
        1404 => s.wheel.value(3),
        1421 => u32::from(editable(&s.engine)),
        _ => 0,
    }
}

fn overlay(out: &mut [u8], w: usize, h: usize, x: f32, y: f32, r: f32, colour: Rgb) {
    for py in ((y - r).floor() as usize)..((y + r).ceil() as usize + 1).min(h) {
        for px in ((x - r).floor() as usize)..((x + r).ceil() as usize + 1).min(w) {
            let a = (r + 0.5 - (x - px as f32).hypot(y - py as f32)).clamp(0., 1.);
            for j in 0..3 {
                let c = &mut out[(py * w + px) * 4 + j];
                *c = (*c as f32 * (1. - a) + colour[j] as f32 * a).round() as u8;
            }
        }
    }
}
impl Editor {
    fn preview(&self, s: &Session, out: &mut [u8], w: usize, h: usize) -> bool {
        if !self.matches(&s.engine) {
            return false;
        }
        if self.view != 0 {
            let mut borrowed = self.source.borrow_mut();
            if borrowed.is_none() {
                let count = s.engine.doc().layer_count().max(1);
                let side = ((12_000_000 / count) as f32).sqrt().clamp(48., 384.) as usize;
                *borrowed = TonePreview::new(&s.engine, RGB, self.edit, side);
            }
            let Some(src) = borrowed.as_mut() else {
                return false;
            };
            if !src.set_rgb_curves(&self.curves) {
                return false;
            }
            let mut image = src.render((self.view == 1).then_some(RGB));
            if s.wheel.space.paint_display(&mut image).is_err() {
                return false;
            }
            let (sw, sh) = src.dimensions();
            let ratio = (w as f32 / sw as f32).min(h as f32 / sh as f32);
            let (dw, dh) = (
                (sw as f32 * ratio).round().max(1.) as usize,
                (sh as f32 * ratio).round().max(1.) as usize,
            );
            for y in 0..dh {
                for x in 0..dw {
                    let i = 4 * ((y + (h - dh) / 2) * w + x + (w - dw) / 2);
                    let j = 4 * (y * sh / dh * sw + x * sw / dw);
                    out[i..i + 4].copy_from_slice(&image[j..j + 4]);
                }
            }
            return true;
        }
        let rgb = [
            [92, 227, 209],
            [255, 110, 114],
            [117, 213, 141],
            [107, 165, 255],
        ][self.channel];
        let a = (w - 1) as f32;
        let b = (h - 1) as f32;
        for (i, p) in out.chunks_exact_mut(4).enumerate() {
            let (u, v) = ((i % w) as f32 / a, (i / w) as f32 / b);
            if ((u * 4.).round() - u * 4.).abs() * a < 2.
                || ((v * 4.).round() - v * 4.).abs() * b < 2.
                || (u + v - 1.).abs() * a < 0.8
            {
                p[..3].copy_from_slice(&[66, 74, 86]);
            }
        }
        let ramp = self.curves.ramp(self.channel).unwrap();
        for i in 1..256 {
            let x = (i - 1) as f32 * a / 255.;
            let y = b * (1. - ramp[i - 1] as f32 / 255.);
            let (dx, dy) = (a / 255., (ramp[i - 1] as f32 - ramp[i] as f32) * b / 255.);
            let n = dx.hypot(dy).ceil().max(1.) as usize;
            for j in 0..n {
                let t = j as f32 / n as f32;
                overlay(out, w, h, x + dx * t, y + dy * t, 1.25, rgb);
            }
        }
        for (i, [x, y]) in self.points().iter().enumerate() {
            let (x, y) = (*x as f32 * a / 65535., (1. - *y as f32 / 65535.) * b);
            let r = (a.min(b) * 0.021).clamp(3., 10.);
            overlay(out, w, h, x, y, r + 1., BG);
            overlay(
                out,
                w,
                h,
                x,
                y,
                r,
                if i == self.selected { [255; 3] } else { rgb },
            );
        }
        true
    }
}

fn disc(s: &Session, p: Pick) -> Disc<'static> {
    let [w, h] = s.workspace.colour.size.get();
    Disc {
        size: w.min(h) as i32,
        lch: p.lch,
        harmony: s.wheel.value(4) as u8,
        clusters: &[],
    }
}
fn point(hue: f32) -> [f32; 2] {
    let (sn, cs) = hue.to_radians().sin_cos();
    [0.5 + sn * 0.435, 0.5 - cs * 0.435]
}
// The upper left corner stays clear of either wheel. The underlying chip
// retains the previous pick while the foreground follows a live drag.
fn compare(s: &Session, pick: Pick, out: &mut [u8], w: usize, h: usize) {
    let side = w.min(h) as f32;
    if side < 64. {
        return;
    }
    let state = &s.workspace.colour;
    let previous = if let Some(g) = state.pending {
        g.before.display
    } else if state.pick.is_some_and(|p| p.display == pick.display) {
        state.previous.unwrap_or_else(|| s.wheel.display_base())
    } else {
        s.wheel.display_base()
    };
    for (u, v, c) in [(0.129, 0.073, previous), (0.073, 0.129, pick.display)] {
        let (x, y) = (u * side, v * side);
        let r = side * 0.049;
        overlay(out, w, h, x, y, r + 1., [141, 149, 161]);
        overlay(out, w, h, x, y, r, c);
    }
}
pub(super) fn preview(s: &Session, out: &mut [u8], w: usize, h: usize) -> bool {
    if !(16..=2048).contains(&w) || !(16..=2048).contains(&h) || out.len() != w * h * 4 {
        return false;
    }
    let st = &s.workspace.colour;
    st.size.set([w, h]);
    for p in out.chunks_exact_mut(4) {
        p.copy_from_slice(&[BG[0], BG[1], BG[2], 255]);
    }
    if let Some(e) = &st.editor {
        return e.preview(s, out, w, h);
    }
    let pick = Pick::current(s);
    let n = w.min(h);
    let (left, top) = ((w - n) / 2, (h - n) / 2);
    if st.mode == 3 {
        disc(s, pick).draw(BG, |pixels| {
            for (i, p) in pixels.chunks_exact(4).enumerate() {
                let j = ((i / n + top) * w + left + i % n) * 4;
                out[j..j + 4].copy_from_slice(&[p[2], p[1], p[0], 255]);
            }
        });
        compare(s, pick, out, w, h);
        return true;
    }
    let [hue, sat, v] = if st.mode == 1 { pick.hsl } else { pick.hsv };
    let side = n as f32;
    for y in 0..n {
        let dy = (y as f32 + 0.5) / side - 0.5;
        for x in 0..n {
            let dx = (x as f32 + 0.5) / side - 0.5;
            let r2 = dx * dx + dy * dy;
            let c = if (0.36 * 0.36..=0.51 * 0.51).contains(&r2) && dx.abs().max(dy.abs()) > 0.27 {
                let radius = r2.sqrt();
                let cover = ((radius - 0.3969).min(0.474 - radius) * side + 0.5).clamp(0., 1.);
                if cover <= 0. {
                    continue;
                }
                let rgb = hsv_rgb(dx.atan2(-dy).to_degrees(), 1., 1.);
                std::array::from_fn(|k| {
                    (rgb[k] as f32 * cover + BG[k] as f32 * (1. - cover)).round() as u8
                })
            } else if dx.abs() <= 0.27 && dy.abs() <= 0.27 {
                let (b, c) = (0.5 + dx / 0.54, 0.5 - dy / 0.54);
                if st.mode == 1 {
                    hsl_rgb(hue, b, c)
                } else {
                    hsv_rgb(hue, b, c)
                }
            } else {
                continue;
            };
            let i = 4 * ((top + y) * w + left + x);
            out[i..i + 3].copy_from_slice(&c)
        }
    }
    for [u, v] in [point(hue), [0.23 + sat * 0.54, 0.77 - v * 0.54]] {
        let (x, y) = (left as f32 + u * side, top as f32 + v * side);
        let r = (side * 0.024).max(2.);
        for (radius, col) in [
            (r + 1., BG),
            (r, [255; 3]),
            (r * 0.65, BG),
            (r * 0.45, pick.display),
        ] {
            overlay(out, w, h, x, y, radius, col);
        }
    }
    compare(s, pick, out, w, h);
    true
}
fn hsl_rgb(h: f32, s: f32, l: f32) -> Rgb {
    let v = l + s * l.min(1. - l);
    hsv_rgb(h, if v <= 0. { 0. } else { 2. * (1. - l / v) }, v)
}

pub(super) fn drag(s: &mut Session, phase: u32, x: f32, y: f32) -> bool {
    if phase > 3 {
        return false;
    }
    let st = &mut s.workspace.colour;
    if phase != 3 && (!x.is_finite() || !y.is_finite()) {
        return false;
    }
    if let Some(e) = st.editor.as_mut() {
        return e.gesture(phase, x.clamp(0., 1.), y.clamp(0., 1.));
    }
    if phase == 3 {
        return st.pending.take().is_some();
    }
    if (phase == 0) == st.pending.is_some() || !s.wheel.space.is_supported() {
        return false;
    }
    let [w, h] = st.size.get();
    let mode = st.mode;
    let n = w.min(h);
    let (u, v) = (
        x * w as f32 - ((w - n) / 2) as f32,
        y * h as f32 - ((h - n) / 2) as f32,
    );
    let p = Pick::current(s);
    let mut g = s.workspace.colour.pending.unwrap_or(WheelDrag {
        before: p,
        after: p,
        rim: false,
        fixed: false,
    });
    if !g.fixed {
        if mode == 3 {
            let d = disc(s, g.before);
            let hit = if phase == 0 {
                d.hit(u, v)
            } else {
                Some(d.drag(u, v, g.rim))
            };
            let [l, c, _] = g.before.lch;
            let channels = match hit {
                Some(Hit::Hue(a)) => {
                    g.rim = true;
                    [l, c, a]
                }
                Some(Hit::Harmony(a)) => {
                    g.fixed = true;
                    [l, c, a]
                }
                Some(Hit::Field { hue, ratio }) => [l, ratio * max_chroma(l, hue), hue],
                _ => return false,
            };
            g.after = Pick::from_channels(3, channels);
        } else {
            let (dx, dy) = (u / n as f32 - 0.5, v / n as f32 - 0.5);
            if phase == 0 {
                g.rim = (0.38..=0.5).contains(&dx.hypot(dy));
                if !g.rim && dx.abs().max(dy.abs()) > 0.28 {
                    return false;
                }
            }
            let mut values = if mode == 1 {
                g.before.hsl
            } else {
                g.before.hsv
            };
            if g.rim {
                values[0] = dx.atan2(-dy).to_degrees().rem_euclid(360.);
            } else {
                values[1] = (0.5 + dx / 0.54).clamp(0., 1.);
                values[2] = (0.5 - dy / 0.54).clamp(0., 1.);
            }
            g.after = Pick::from_channels(if mode == 1 { 1 } else { 0 }, values);
        }
        if s.wheel.value(3) == 1 {
            g.after = Pick::new(lock_lightness(g.after.display, g.before.display));
        }
    }
    if phase == 2 {
        s.workspace.colour.pending = None;
        g.after.apply(s)
    } else {
        s.workspace.colour.pending = Some(g);
        true
    }
}
