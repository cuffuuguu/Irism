//! The same registered camera gate drives display, picking and IK.
use super::{Draft, Editor, Joint, Scene, SceneEdit, Snapshot, inline::Backdrop};
use crate::reference::Quality;

#[derive(Clone, Copy)]
pub(super) struct Viewport {
    image: [usize; 2],
    paper: [f32; 4],
    origin: [f32; 2],
    extent: [f32; 2],
    gate: [usize; 2],
}

impl Viewport {
    // The host renders this texture into its already transformed canvas
    // rectangle. Keep the whole target normalized to the page, including
    // fractional aspect-ratio rounding and a pre-existing crop.
    fn canvas(scene: &Scene, size: [usize; 2], image: [usize; 2], moving: bool) -> Self {
        let mut view = Self::new(scene, size, image, moving);
        let (_, [l, t, r, b]) = scene.projection_gate(size);
        let kx = image[0] as f64 / size[0] as f64;
        let ky = image[1] as f64 / size[1] as f64;
        view.paper = [0., 0., image[0] as f32, image[1] as f32];
        view.origin = [(l * kx) as f32, (t * ky) as f32];
        view.extent = [((r - l) * kx) as f32, ((b - t) * ky) as f32];
        view
    }
    fn new(scene: &Scene, size: [usize; 2], image: [usize; 2], moving: bool) -> Self {
        let [w, h] = image;
        let [pw, ph] = size;
        let fit = (w as f64 / pw as f64).min(h as f64 / ph as f64);
        let x = (w as f64 - pw as f64 * fit) * 0.5;
        let y = (h as f64 - ph as f64 * fit) * 0.5;
        let ([gw, gh], [l, t, r, b]) = scene.projection_gate(size);
        let edge = if moving { w.max(h).min(320) } else { w.max(h) };
        let factor = edge as f64 / gw.max(gh) as f64;
        Self {
            image,
            paper: [
                x as f32,
                y as f32,
                (w as f64 - x) as f32,
                (h as f64 - y) as f32,
            ],
            origin: [(x + l * fit) as f32, (y + t * fit) as f32],
            extent: [((r - l) * fit) as f32, ((b - t) * fit) as f32],
            gate: [
                (gw as f64 * factor).round().max(1.) as usize,
                (gh as f64 * factor).round().max(1.) as usize,
            ],
        }
    }
    fn inside(self, [x, y]: [f32; 2]) -> bool {
        let [l, t, r, b] = self.paper;
        x >= l && x < r && y >= t && y < b
    }
    fn position(self, scene: &Scene, actor: usize, joint: Joint) -> Option<[f32; 3]> {
        let [w, h] = self.gate;
        let [u, v, depth] = scene
            .camera
            .project(scene.joint_world(actor, joint)?, w, h)?;
        if u < 0. || v < 0. || u >= w as f32 || v >= h as f32 {
            return None;
        }
        let x = self.origin[0] + self.extent[0] * u / w as f32;
        let y = self.origin[1] + self.extent[1] * v / h as f32;
        self.inside([x, y]).then_some([x, y, depth])
    }
    fn radius(self) -> f32 {
        (self.image[0].min(self.image[1]) as f32 * 0.009).clamp(2., 6.)
    }
    fn find(self, d: &Draft, point: [f32; 2]) -> Option<(usize, usize)> {
        let mut best = self.radius() * 4.;
        let mut found = None;
        for i in 0..d.scene.figures.len() {
            for (j, joint) in Joint::ALL.into_iter().enumerate() {
                let Some([x, y, _]) = self.position(&d.scene, i, joint) else {
                    continue;
                };
                let dist = (x - point[0] * self.image[0] as f32)
                    .hypot(y - point[1] * self.image[1] as f32);
                if dist < best || (dist == best && i == d.actor && j == d.joint) {
                    best = dist;
                    found = Some((i, j));
                }
            }
        }
        found
    }
    fn draw(self, pixels: &[u8], out: &mut [u8], backdrop: Option<&Backdrop>) {
        let [w, _] = self.image;
        let [gw, gh] = self.gate;
        for (k, p) in out.chunks_exact_mut(4).enumerate() {
            let x = (k % w) as f32 + 0.5;
            let y = (k / w) as f32 + 0.5;
            if !self.inside([x, y]) {
                p.copy_from_slice(&[31, 33, 37, 255]);
                continue;
            }
            let u = (x - self.origin[0]) / self.extent[0];
            let v = (y - self.origin[1]) / self.extent[1];
            if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
                if let Some(bg) = backdrop {
                    p[..3].copy_from_slice(&bg.pixels[4 * k..4 * k + 3]);
                    p[3] = 255;
                } else {
                    p.copy_from_slice(&[78, 81, 86, 255]);
                }
                continue;
            }
            let i = ((u * gw as f32) as usize).min(gw - 1);
            let j = ((v * gh as f32) as usize).min(gh - 1);
            let start = (j * gw + i) * 4;
            if let Some(bg) = backdrop {
                let amount = crate::mul(bg.pixels[4 * k + 3], pixels[start + 3]);
                for c in 0..3 {
                    p[c] = crate::mix(bg.pixels[4 * k + c], pixels[start + c], amount);
                }
                p[3] = 255;
            } else {
                p.copy_from_slice(&pixels[start..start + 4]);
            }
        }
    }
    fn handles(self, d: &Draft, out: &mut [u8]) {
        let [w, h] = self.image;
        // Paint the selected handle last so a wrist near the palm stays legible.
        let mut dot = |i: usize, j: usize, active: bool| {
            let joint = Joint::ALL[j];
            let Some([cx, cy, _]) = self.position(&d.scene, i, joint) else {
                return;
            };
            let locked = d.scene.locks.pose || d.scene.figures[i].joint_locked(joint);
            let color = if locked {
                [140, 144, 156]
            } else if active {
                [255, 188, 78]
            } else if i == d.actor {
                [92, 227, 217]
            } else {
                [235, 240, 244]
            };
            let radius = self.radius()
                * if active {
                    1.55
                } else if i == d.actor {
                    1.
                } else {
                    0.8
                };
            for y in (cy - radius - 1.) as usize..((cy + radius + 2.) as usize).min(h) {
                for x in (cx - radius - 1.) as usize..((cx + radius + 2.) as usize).min(w) {
                    let dist = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                    let cover = (radius + 0.5 - dist).clamp(0., 1.);
                    let face = (radius - 0.75 - dist).clamp(0., 1.);
                    for c in 0..3 {
                        let p = &mut out[4 * (y * w + x) + c];
                        *p = (*p as f32 * (1. - cover)
                            + cover * (25. + (color[c] as f32 - 25.) * face))
                            .round() as u8;
                    }
                }
            }
        };
        for i in 0..d.scene.figures.len() {
            for j in 0..Joint::ALL.len() {
                if (i, j) != (d.actor, d.joint) {
                    dot(i, j, false)
                }
            }
        }
        if d.actor < d.scene.figures.len() && d.joint < Joint::ALL.len() {
            dot(d.actor, d.joint, true)
        }
    }
}

pub(super) struct Drag {
    before: Draft,
    view: Viewport,
    start: [f32; 2],
}
impl Drag {
    // Re-evaluate against pointer-down, not the last IK result. Moving out
    // and back to the exact start must not introduce cumulative drift.
    fn update(&self, mode: u32, p: [f32; 2]) -> Option<Draft> {
        let d = &self.before;
        let scene = &d.scene;
        let view = self.view;
        let [w, h] = view.gate;
        let du = (p[0] - self.start[0]) * view.image[0] as f32 / view.extent[0];
        let dv = (p[1] - self.start[1]) * view.image[1] as f32 / view.extent[1];
        let mut c = scene.camera;
        let delta = |depth| {
            scene
                .camera
                .drag_delta(du * w as f32, dv * h as f32, depth, w, h)
        };
        if p == self.start {
            return Some(d.clone());
        }
        let edit = match mode {
            0 => {
                let joint = *Joint::ALL.get(d.joint)?;
                let actor = scene.figures.get(d.actor)?;
                let [_, _, depth] = view.position(scene, d.actor, joint)?;
                let moved = actor.world(actor.joint(joint)) + delta(depth);
                SceneEdit::Joint(d.actor, joint, actor.local(moved))
            }
            1 => {
                c.orbit(-du * 180., dv * 150.);
                SceneEdit::Camera(c)
            }
            2 => {
                c.pan_pixels(du * w as f32, dv * h as f32, w, h);
                SceneEdit::Camera(c)
            }
            3 => {
                let mut lamp = scene.light;
                lamp.position += delta(c.distance) * 1.75;
                SceneEdit::Light(lamp)
            }
            _ => return None,
        };
        let mut next = d.clone();
        next.scene.apply(edit).then_some(next)
    }
}

impl Editor {
    pub(super) fn canvas_preview(&self, d: &Snapshot, out: &mut [u8], w: usize, h: usize) -> bool {
        let Some(canvas) = self.canvas.as_ref() else {
            return false;
        };
        let mut cached = canvas.backdrop.borrow_mut();
        if cached.as_ref().is_none_or(|bg| bg.size != [w, h]) {
            *cached = Backdrop::new(d, self.source, [w, h]);
        }
        let Some(backdrop) = cached.as_ref() else {
            return false;
        };
        let scene = &self.draft.scene;
        let moving = self.drag.is_some();
        let view = Viewport::canvas(scene, self.anchor.size, [w, h], moving);
        let [gw, gh] = view.gate;
        let pixels = scene.render_layer(
            gw,
            gh,
            if moving {
                Quality::Drag
            } else {
                Quality::Preview
            },
        );
        if pixels.len() != gw * gh * 4 {
            return false;
        }
        view.draw(&pixels, out, Some(backdrop));
        if self.handles && self.mode == 0 {
            view.handles(&self.draft, out);
        }
        self.viewport.set(Some(view));
        true
    }
    pub(super) fn preview(&self, out: &mut [u8], w: usize, h: usize) -> bool {
        if !(96..=768).contains(&w) || !(96..=768).contains(&h) || out.len() != 4 * w * h {
            return false;
        }
        let scene = &self.draft.scene;
        let moving = self.drag.is_some();
        let view = Viewport::new(scene, self.anchor.size, [w, h], moving);
        let [gw, gh] = view.gate;
        let quality = if moving {
            Quality::Drag
        } else {
            Quality::Preview
        };
        let pixels = scene.render(scene.camera, gw, gh, quality);
        if pixels.len() != 4 * gw * gh {
            return false;
        }
        view.draw(&pixels, out, None);
        if self.handles && self.mode == 0 {
            view.handles(&self.draft, out)
        }
        self.viewport.set(Some(view));
        true
    }
    pub(super) fn drag(&mut self, phase: u32, p: [f32; 2]) -> bool {
        if phase >= 3 || !p.iter().all(|x| (0.0..=1.).contains(x)) {
            if let Some(drag) = self.drag.take() {
                self.draft = drag.before
            }
            return phase == 3;
        }
        if phase == 0 {
            if self.drag.is_some() {
                return false;
            }
            let Some(view) = self.viewport.get() else {
                return false;
            };
            let point = [p[0] * view.image[0] as f32, p[1] * view.image[1] as f32];
            if !view.inside(point) {
                return false;
            }
            if self.mode == 0 {
                let Some((actor, joint)) = view.find(&self.draft, p) else {
                    return false;
                };
                self.draft.actor = actor;
                self.draft.joint = joint;
            }
            self.last = None;
            self.drag = Some(Drag {
                before: self.draft.clone(),
                view,
                start: p,
            });
            return true;
        }
        let Some(drag) = self.drag.as_ref() else {
            return false;
        };
        if let Some(next) = drag.update(self.mode, p) {
            self.draft = next
        }
        if phase == 2
            && let Some(drag) = self.drag.take()
        {
            self.record(drag.before, 0)
        }
        true
    }
}
