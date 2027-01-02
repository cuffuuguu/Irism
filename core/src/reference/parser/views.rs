//! Composition cameras use a common reference gate. The selected camera
//! remains editable; secondary observers never affect this calculation.
use super::direction::Direction;
mod lenses;
pub(super) mod readability;
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraFreedom {
    pub direction: bool,
    pub elevation: bool,
    pub distance: bool,
    pub roll: bool,
}
impl From<&Interpretation> for CameraFreedom {
    fn from(study: &Interpretation) -> Self {
        Self {
            direction: study.free_direction,
            elevation: study.free_elevation,
            distance: study.free_distance,
            roll: study.free_roll,
        }
    }
}
fn anchors(scene: &Scene) -> Vec<(Vec3, f32)> {
    let mut samples = Vec::with_capacity(scene.figures.len() * 24);
    for f in &scene.figures {
        for j in Joint::ALL {
            let r = match j {
                Joint::Head => 0.151 * f.head_scale(),
                Joint::HandL | Joint::HandR => 0.104,
                Joint::Chest => 0.146,
                _ => 0.069,
            };
            samples.push((f.world(f[j]), r * f.scale));
        }
    }
    samples
}
/// Solve the distance needed by every point in camera space, accounting
/// for near-side foreshortening, then centre the projected bounds.
pub(super) fn fit(s: &Scene, c: &mut Camera, pad: f32) {
    fit_aspect(s, c, pad, 1.31);
}
fn fit_aspect(s: &Scene, c: &mut Camera, pad: f32, aspect: f32) {
    let mut points = anchors(s);
    if s.seat_guides {
        for f in s.figures.iter().filter(|f| f.pose == Pose::Sit) {
            let seat = f.world(f[Joint::Pelvis]).with_y(0.04 * f.scale);
            for x in [-0.22, 0.22] {
                for z in [-0.22, 0.22] {
                    points.push((seat + vec3(x, 0., z) * f.scale, 0.045 * f.scale));
                }
            }
        }
    }
    if points.is_empty() {
        return;
    }
    let (u, v, axis) = c.basis();
    let k = (c.fov.to_radians() * 0.5).tan() / pad;
    let height_scale = 1f32.min(aspect * 1.4).max(0.01);
    let (x, y) = (k * aspect / height_scale, k / height_scale);
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for &(p, r) in &points {
        lo = lo.min(p - Vec3::splat(r));
        hi = hi.max(p + Vec3::splat(r));
    }
    c.focus = (lo + hi) * 0.5;
    for pass in 0..4 {
        let mut distance = 0.35f32;
        for &(p, r) in &points {
            let d = p - c.focus;
            let depth = d.dot(axis);
            distance = distance
                .max(((d.dot(u).abs() + r) / x).max((d.dot(v).abs() + r) / y) - depth + r * 0.4);
        }
        c.distance = distance.min(44.);
        if pass == 3 {
            break;
        }
        let (mut l, mut r, mut b, mut t) = (
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
        );
        for &(p, radius) in &points {
            let d = p - c.focus;
            let z = (c.distance + axis.dot(d)).max(0.05);
            l = l.min((u.dot(d) - radius) / z);
            r = r.max((u.dot(d) + radius) / z);
            b = b.min((v.dot(d) - radius) / z);
            t = t.max((v.dot(d) + radius) / z);
        }
        c.focus += (u * (l + r) + v * (b + t)) * c.distance * 0.365;
    }
}
impl Scene {
    /// Protect the requested gesture after both the page ratio and the actual
    /// shoulder positions are known. A full-body fit here would erase the
    /// foreground scale contrast the artist asked for.
    pub(super) fn fit_foreground(&mut self, aspect: f32) {
        use Joint::*;
        if self.locks.camera || self.figures.len() != 1 || !aspect.is_finite() || aspect <= 0. {
            return;
        }
        let reference = self.clone();
        let c = self.camera;
        let (right, up, axis) = c.basis();
        let span = (0.5 * c.fov.to_radians()).tan() * 0.94 / (aspect * 1.4).min(1.);
        for _ in 0..3 {
            self.aim_signs(&reference, aspect);
            let f = &self.figures[0];
            let needed = |p: Vec3, radius: f32| {
                let d = f.world(p) - c.focus;
                let r = radius * f.scale;
                let horizontal = (d.dot(right).abs() + r) / (aspect * span);
                let vertical = (d.dot(up).abs() + r) / span;
                horizontal.max(vertical).max(0.04) - d.dot(axis) + 0.25 * r
            };
            let mut distance = needed(f[Head], 0.155 * f.head_scale());
            for (k, (wrist, palm)) in [(WristR, HandR), (WristL, HandL)].into_iter().enumerate() {
                if f.peace[k].is_none() {
                    continue;
                }
                let tip = f[palm] + (f[palm] - f[wrist]).normalize_or_zero() * 0.093;
                distance = distance
                    .max(needed(f[wrist], 0.038))
                    .max(needed(f[palm], 0.069))
                    .max(needed(tip, 0.062));
            }
            if distance <= self.camera.distance + 0.001 {
                break;
            }
            self.camera.distance = distance.min(45.);
        }
        if !self.valid() {
            *self = reference;
        }
    }

    /// Fit an initial shot to the actual page after sampling the bodies.
    /// Existing scenes, crops, intentional close-ups and negative space are
    /// never silently re-framed as the artist edits, switches or reopens them.
    pub fn fit_new_study(&mut self, [w, h]: [usize; 2]) {
        if self.locks.camera
            || w == 0
            || h == 0
            || self.figures.is_empty()
            || !self.props.is_empty()
            || self.registration.is_some()
        {
            return;
        }
        let Ok(plan) = interpret_scene(&self.description) else {
            return;
        };
        let d = plan.plan.framing;
        if (!plan.free_distance && !d.full)
            || d.space != 0.
            || d.close
            || d.waist
            || d.portrait
            || d.cabin
            || d.moon
            || d.shoulder
            || d.tele
        {
            return;
        }
        let near = self.figures.len() == 1
            && self.figures[0].peace.iter().any(Option::is_some)
            && self.camera.distance < self.figures[0].scale * 1.65
            && !d.full;
        if near {
            self.fit_foreground(w as f32 / h as f32);
            return;
        }
        let mut c = self.camera;
        let aspect = w as f32 / h as f32;
        fit_aspect(self, &mut c, 1.13, aspect);
        if d.low {
            c.pitch = ((0.12 - c.focus.y) / c.distance)
                .clamp(-0.88, -0.024)
                .asin()
                .to_degrees();
            fit_aspect(self, &mut c, 1.13, aspect);
        }
        floor(&mut c, 0.055);
        if c.valid() {
            self.camera = c;
        }
    }
    /// A library card has no prompt, saved framing or camera constraints.
    pub(crate) fn frame_motion(&mut self, aspect: f32) {
        let mut camera = self.camera;
        fit_aspect(self, &mut camera, 1.13, aspect);
        self.camera = camera;
    }
}
fn floor(c: &mut Camera, eye: f32) {
    let height = c.eye().y;
    if height < eye {
        c.pitch = ((eye - c.focus.y) / c.distance)
            .clamp(-0.976, 0.976)
            .asin()
            .to_degrees();
    }
}
impl Direction {
    pub(super) fn frame(self, s: &Scene, c: &mut Camera, i: usize, allowed: CameraFreedom) {
        let single = s.figures.len() == 1;
        let lower = self.low;
        let sweep = s.figures.iter().any(|f| f.gesture == Gesture3::DrawCut);
        let kinetic = self.dynamic || self.fight || sweep;
        let yaw = |fallback| if allowed.direction { fallback } else { c.yaw };
        let pitch = |fallback| if allowed.elevation { fallback } else { c.pitch };
        let mut target = *c;
        if self.cabin {
            target.yaw = yaw([180., 166., -169.][i]);
            target.pitch = pitch([5., -1., 10.][i]);
            target.focus = vec3(0., 1.05, 0.03);
            target.distance = [2.12, 1.83, 2.34][i];
            target.fov = [40., 45., 38.][i];
        } else if (self.portrait || self.close || self.moon) && single && !self.full {
            let f = &s.figures[0];
            let head = f.world(f[Joint::Head]);
            let scale = f.scale * f.head_scale();
            let y = if self.moon {
                [0., -3., 4.][i]
            } else if self.portrait {
                [0., -24., 29.][i]
            } else {
                [22., -31., 7.][i]
            };
            target.yaw = yaw(y);
            target.pitch = pitch(if self.moon {
                [-7.5, -10., -3.][i]
            } else if self.portrait {
                0.
            } else {
                [4., 10., -9.][i]
            });
            let (u, v, _) = target.basis();
            let (range, drop) = if self.moon {
                ([0.96, 1.18, 0.795][i], 0.032)
            } else if self.portrait {
                ([0.823, 0.939, 0.779][i], 0.04)
            } else {
                ([1.035, 1.21, 0.87][i], 0.054)
            };
            target.focus =
                head - v * (drop * scale) - u * if self.moon { 0.121 * scale } else { 0. };
            target.fov = if self.wide { [61., 55., 68.][i] } else { 27. };
            // A change of lens keeps the requested portrait framing.
            target.distance = range
                * scale
                * (13.5f32.to_radians().tan() / (target.fov.to_radians() * 0.5).tan());
        } else if kinetic
            || self.rolled
            || self.low
            || self.wide
            || self.street
            || self.varied
            || self.full
            || self.space != 0.
            || s.figures.iter().any(|f| f.pose == Pose::Recline)
        {
            target.yaw = yaw(if self.street {
                if self.corner {
                    [14., -17., 3.][i]
                } else {
                    [9., -13., -3.][i]
                }
            } else if self.fight {
                [18., -26., 5.][i]
            } else if sweep {
                [6., 34., -27.][i]
            } else if single {
                [27., -38., 8.][i]
            } else {
                [21., -9., -26.][i]
            });
            target.pitch = pitch(if self.fight {
                [-10., 24., 6.][i]
            } else if sweep {
                [-11., 32., 18.][i]
            } else if kinetic {
                [-17., 34., -6.][i]
            } else {
                [6., 19., -9.][i]
            });
            target.fov = if kinetic || self.wide {
                [61., 55., 68.][i]
            } else if lower {
                [47., 58., 39.][i]
            } else {
                [39., 44., 34.][i]
            };
            if !self.level && (self.rolled || kinetic) {
                target.roll = if self.rolled {
                    [-17., 13., -22.][i]
                } else if self.fight {
                    [-9., 13., -4.][i]
                } else {
                    [-13., 17., -8.][i]
                };
            }
            let pad = if self.space != 0. {
                1.58
            } else if self.street && self.corner {
                1.19
            } else if self.full {
                1.09
            } else {
                [1.095, 1.2, 1.065][i]
            };
            fit(s, &mut target, pad);
            if lower {
                for _ in 0..3 {
                    target.pitch = (([0.105, 0.176, 0.061][i] - target.focus.y) / target.distance)
                        .clamp(-0.88, -0.02)
                        .asin()
                        .to_degrees();
                    fit(s, &mut target, pad);
                }
            }
        }
        self.lens(s, &mut target, i, c);
        if self.space != 0. {
            target.focus -= target.basis().0
                * (target.distance * (target.fov.to_radians() * 0.5).tan() * 0.475 * self.space);
        }
        if self.level {
            target.roll = 0.;
        }
        floor(&mut target, 0.046);
        if (kinetic || self.varied || self.full)
            && !self.shoulder
            && !self.bird
            && !self.waist
            && !self.cabin
            && !self.street
            && !self.moon
            && !self.portrait
            && !self.close
            && self.space == 0.
        {
            target = readability::clear_view(s, target, allowed, 1.08);
        }
        *c = target;
    }
}

/// Vary only free axes of an existing shot. Sampling depends exclusively on
/// the supplied seed and base scene. The UI supplies entropy on explicit
/// request, and can replay a manually entered seed including zero.
pub fn alternate_views(base: &Scene, allowed: CameraFreedom, batch: u32) -> Vec<Scene> {
    if base.locks.camera
        || !base.valid()
        || !(allowed.direction || allowed.elevation || allowed.distance)
    {
        return vec![];
    }
    let mut expanded =
        languages::normalize(&crate::knowledge::expand_scene(&base.description)).to_lowercase();
    let mut excluded = Vec::new();
    let no_yaw = bans(&mut expanded, YAW, &mut excluded);
    let no_pitch = bans(&mut expanded, PITCH, &mut excluded);
    let no_framing = bans(&mut expanded, FRAMING, &mut excluded);
    let level = Direction::exclusions(&mut expanded, &mut excluded);
    let words = Words::new(expanded);
    let hints = Direction::read(&words, level);
    let read_faces = base.figures.len() > 1 && phrase(&words, blocking::DIVERGE).is_some();
    let foreground = base.figures.len() == 1
        && base.camera.distance < 1.65 * base.figures[0].scale
        && base.figures[0].peace.iter().any(Option::is_some)
        && !hints.full
        && !hints.tele
        && !hints.portrait
        && !hints.close;
    let evidence = atlas::Evidence::new(base);
    let mut entropy = explore::Choice(batch);
    let mut draw = || entropy.draw();
    let mut pool: Vec<(Scene, f32)> = Vec::with_capacity(24);
    for j in 0..48 {
        if pool.len() == 24 {
            break;
        }
        let mut c = base.camera;
        let wide = hints.dynamic || hints.wide || (foreground && base.camera.fov >= 55.);
        if allowed.direction {
            c.yaw = if foreground {
                base.camera.yaw + (draw() - 0.5) * 48.
            } else if hints.cabin {
                180. + (draw() - 0.5) * 22.
            } else if hints.street {
                (draw() - 0.5) * 35.
            } else if hints.moon {
                (draw() - 0.24) * 10.
            } else if hints.portrait || base.figures.len() > 1 {
                (draw() - 0.5) * 81.
            } else {
                ((j as f32 * 47. + draw() * 81.) % 195.) - 86.
            };
        }
        if allowed.elevation {
            c.pitch = if foreground {
                (base.camera.pitch + (draw() - 0.5) * 42.).clamp(-60., 65.)
            } else if hints.cabin || hints.portrait || hints.moon {
                draw() * 17. - 8.5
            } else {
                draw() * 56. - 19.
            };
        }
        if allowed.roll && !hints.level && (wide || base.camera.roll.abs() > 2.) {
            c.roll = (draw() - 0.5) * 33.;
        }
        let angle = (c.yaw + 180.).rem_euclid(360.) - 180.;
        let category = if angle.abs() < 18. {
            0.
        } else if angle.abs() < 69. {
            42.
        } else if angle.abs() < 112. {
            90.
        } else {
            180.
        };
        if no_yaw.contains(&category) {
            continue;
        }
        if allowed.distance {
            let factor = 0.83 + 0.47 * draw();
            let before = (base.camera.fov.to_radians() / 2.).tan();
            c.fov = if foreground {
                (base.camera.fov + (draw() - 0.5) * 12.).clamp(if wide { 55. } else { 35. }, 85.)
            } else if hints.cabin {
                37. + 8. * draw()
            } else if wide {
                54. + 19. * draw()
            } else {
                29. + 22. * draw()
            };
            c.distance = (base.camera.distance * before * factor / (c.fov.to_radians() / 2.).tan())
                .clamp(0.38, 42.);
            if foreground {
                c.distance = c
                    .distance
                    .clamp(0.93 * base.camera.distance, 1.23 * base.camera.distance);
            } else if hints.cabin {
                c.distance = c.distance.clamp(1.75, 2.5);
            } else if !hints.portrait && !hints.close && !hints.moon && !base.figures.is_empty() {
                fit(base, &mut c, 1.05 + 0.45 * draw());
            }
            if !no_framing.is_empty()
                && ((c.distance < 2.48 && no_framing.contains(&2))
                    || (c.distance >= 3.95 && no_framing.contains(&0))
                    || ((2.48..3.95).contains(&c.distance) && no_framing.contains(&1)))
            {
                continue;
            }
        }
        if hints.low {
            let eye = base.camera.eye().y.clamp(0.052, 0.225);
            c.pitch = ((eye - c.focus.y) / c.distance)
                .clamp(-0.97, 0.97)
                .asin()
                .to_degrees();
        }
        if allowed.elevation {
            floor(&mut c, 0.048);
        }
        if !c.valid()
            || c.eye().y < 0.03
            || no_pitch.contains(&if c.pitch > 0.5 {
                25.
            } else if c.pitch < -0.5 {
                -14.
            } else {
                0.
            })
        {
            continue;
        }
        let same = |b: Camera| {
            (b.yaw - c.yaw).abs() < 3.
                && (b.pitch - c.pitch).abs() < 2.
                && (b.distance - c.distance).abs() < 0.06
                && (b.roll - c.roll).abs() < 2.
                && (b.fov - c.fov).abs() < 2.
        };
        if same(base.camera) || pool.iter().any(|(s, _)| same(s.camera)) {
            continue;
        }
        if base.figures.iter().any(|f| {
            if read_faces {
                // Do not promote a reverse angle that hides a requested
                // contrast in gaze. The authored view is never replaced here.
                let to_eye = (f.local(c.eye()) - f[Joint::Head]).normalize_or_zero();
                let look = f.axes() * Quat::from_rotation_y(f.gaze.to_radians()) * Vec3::Z;
                if look.dot(to_eye) < -0.15 {
                    return true;
                }
            }
            c.project(f.world(f[Joint::Head]), 1024, 720)
                .is_none_or(|[x, y, _]| !(16.0..1008.).contains(&x) || !(14.0..706.).contains(&y))
        }) {
            continue;
        }
        let mut next = base.clone();
        next.camera = c;
        let measured = evidence.as_ref().map_or(0., |a| a.penalty(&next, c));
        let active = base
            .figures
            .iter()
            .any(|f| matches!(f.pose, Pose::Run | Pose::Leap | Pose::Lunge | Pose::DrawCut));
        let perspective = if active {
            (52. - c.fov).max(0.) * 0.021 + (c.pitch + 8.).max(0.) * 0.009
        } else {
            0.
        };
        let loss = readability::cost(&next, c) + measured + perspective + 0.07 * draw();
        pool.push((next, loss));
    }
    explore::pick_three(pool, &mut entropy)
}
