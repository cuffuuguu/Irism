//! Approximate visible value distribution for the search pass. This is a
//! soft prior. The accepted image is always rendered from the original mesh.
use super::*;
use std::f32::consts::TAU;

fn transmission(p: LightPoint, ray: Vec3) -> f32 {
    let angle = ray.y.atan2(ray.x).rem_euclid(TAU) * (8. / TAU);
    let a = (angle as usize) % 8;
    let h0 = p.horizon[a] as f32;
    let h = h0 + (p.horizon[(a + 1) % 8] as f32 - h0) * angle.fract();
    if h <= 0. {
        return 1.;
    }
    let altitude = ray.z.clamp(-1., 1.).asin() * (510. / std::f32::consts::PI);
    (0.54 + (altitude - h) / 15.).clamp(0.04, 1.)
}

#[derive(Default, Clone, Copy)]
struct Meter {
    weight: f32,
    sum: f32,
    square: f32,
}
impl Meter {
    fn add(&mut self, w: f32, v: f32) {
        self.weight += w;
        self.sum += w * v;
        self.square += w * v * v;
    }
    fn mean(self) -> f32 {
        self.sum / self.weight.max(1.)
    }
    fn contrast(self) -> f32 {
        (self.square / self.weight.max(1.) - self.mean().powi(2))
            .max(0.)
            .sqrt()
    }
}
fn measure(f: &Figure, light: Light, directional: bool, view: &Case, points: &[LightPoint]) -> f32 {
    let camera = view.camera;
    let (r, u, v) = camera.basis();
    let model = rigs::build(f.pose, f.gesture, rigs::nearest(f));
    let scale = f.scale / model.scale;
    let rotation = Quat::from_rotation_y(-f.yaw.to_radians());
    let lamp = (rotation * (light.position - f.position)) / scale + model.position;
    let sun = rotation * (light.position - light.aim).normalize_or_zero();
    let mut all = Meter::default();
    let mut face = Meter::default();
    let mut hands = Meter::default();
    let mut shade = 0.;
    let mut highlight = 0.;
    let lens = 2. * (0.5 * camera.fov.to_radians()).tan() / H as f32;
    let eye = camera.eye();
    for &p in points {
        let depth = f32::from(p.depth) * 0.001;
        let x = (f32::from(p.x) + 0.5 - 0.5 * W as f32) * lens;
        let y = (0.5 * H as f32 - f32::from(p.y) - 0.5) * lens;
        let pos = eye + depth * (v + r * x + u * y);
        let toward = if directional {
            sun
        } else {
            (lamp - pos).normalize_or_zero()
        };
        let ray = vec3(toward.dot(r), toward.dot(u), -toward.dot(v));
        let normal = projection::normal(p);
        let diffuse = normal.dot(ray).max(0.) * transmission(p, ray);
        let value = (light.ambient + light.power * diffuse * 0.72).clamp(0., 1.);
        let weight = p.weight as f32;
        all.add(weight, value);
        if value < 0.37 {
            shade += weight;
        } else if value > 0.68 {
            highlight += weight;
        }
        match Joint::ALL[p.region as usize] {
            Joint::Head => face.add(weight, value),
            Joint::HandL | Joint::HandR | Joint::WristL | Joint::WristR => hands.add(weight, value),
            _ => {}
        }
    }
    let mut cost = 0.;
    // Prefer a legible value break, with sufficient area on both sides
    // of the notan. Deliberate backlight is allowed to stay in silhouette.
    if all.weight > 0. {
        let low = shade / all.weight;
        let high = highlight / all.weight;
        let front = (lamp - camera.focus).normalize_or_zero().dot(-v) > 0.;
        cost += 0.36 * (high - 0.81).max(0.) + 0.32 * (low - 0.86).max(0.);
        cost += (0.136 - all.contrast()).max(0.) * 1.12;
        if front && face.weight > 2. {
            cost += (0.39 - face.mean()).max(0.) * 1.1 + (0.082 - face.contrast()).max(0.) * 0.7;
        }
        if hands.weight > 2. && !matches!(f.gesture, Gesture3::Relax) {
            cost += (0.27 - hands.mean()).max(0.) * 0.47;
        }
    }
    cost
}

pub(in crate::reference) fn cost(s: &Scene) -> f32 {
    let Some(db) = current() else {
        return 0.;
    };
    if db.lighting.is_none() {
        return 0.;
    }
    let mut value = 0.;
    for f in &s.figures {
        let Ok(block) = db.get(f) else {
            db.faults.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        let c = block.at(f, s.camera);
        match db.sample(&block, f, c) {
            Ok(points) => value += measure(f, s.light, s.directional, c, &points),
            Err(_) => {
                db.faults.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    value / s.figures.len().max(1) as f32
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_horizon_changes_directional_visibility() {
        let mut p = LightPoint {
            x: 20,
            y: 15,
            region: 0,
            weight: 4,
            depth: 2000,
            nx: 0,
            ny: 0,
            horizon: [0; 8],
        };
        let lamp = vec3(1., 0., 0.19).normalize();
        assert_eq!(transmission(p, lamp), 1.);
        p.horizon[0] = 100;
        assert!(transmission(p, lamp) < 0.15);
        assert_eq!(transmission(p, Vec3::Z), 1.);
        assert_eq!(transmission(p, -lamp), 1.);
    }
}
