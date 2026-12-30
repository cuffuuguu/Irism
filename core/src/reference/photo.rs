//! Transfer MediaPipe landmarks into the artist's existing local skeleton.
//! View with a front camera and zero figure yaw. SceneEdit::Estimate checks
//! scene locks and installs only the returned joints and pose classification.
use super::{Figure, Joint, JointSet, Pose, Quat, Vec3, closest_body, predicted_figure, vec3};
use Joint::*;
use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, Deserialize)]
pub struct PhotoPose {
    pub score: f32,
    /// Image x/width, y/height, z/width, visibility, presence.
    #[serde(deserialize_with = "landmarks")]
    pub points: [[f32; 5]; 33],
    /// Metres, with the hip midpoint as origin. Positive Z goes into the image.
    #[serde(deserialize_with = "landmarks")]
    pub world: [[f32; 3]; 33],
}

fn landmarks<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<[T; 33], D::Error> {
    Vec::<T>::deserialize(d)?
        .try_into()
        .map_err(|v: Vec<T>| serde::de::Error::invalid_length(v.len(), &"exactly 33 landmarks"))
}

// Indices are anatomical, even when an arm crosses the image centre.
const ARMS: [[usize; 5]; 2] = [[12, 14, 16, 18, 20], [11, 13, 15, 17, 19]];
const LEGS: [[usize; 4]; 2] = [[24, 26, 28, 32], [23, 25, 27, 31]];

impl PhotoPose {
    fn visible(&self, i: usize) -> bool {
        let [x, y, _, v, p] = self.points[i];
        (0.0..=1.).contains(&x)
            && (0.0..=1.).contains(&y)
            && v >= 0.5
            && p >= 0.5
            && self.world[i].iter().all(|c| c.abs() <= 2.)
    }

    pub fn uncertain(&self) -> usize {
        (0..33).filter(|&i| !self.visible(i)).count()
    }

    fn point(&self, i: usize) -> Vec3 {
        let [x, y, z] = self.world[i];
        vec3(x, -y, -z)
    }

    pub fn valid(&self) -> bool {
        if !(0.5..=1.).contains(&self.score)
            || self.points.iter().any(|p| {
                !p.iter().all(|x| x.is_finite())
                    || !(0.0..=1.).contains(&p[3])
                    || !(0.0..=1.).contains(&p[4])
            })
            || !self.world.iter().flatten().all(|x| x.is_finite())
            || ![11, 12, 23, 24].into_iter().all(|i| self.visible(i))
        {
            return false;
        }
        let [l, r, a, b] = [11, 12, 23, 24].map(|i| self.point(i));
        let spine = (l + r - a - b) * 0.5;
        (0.14..0.95).contains(&spine.length())
            && (0.09..0.80).contains(&l.distance(r))
            && (0.05..0.65).contains(&a.distance(b))
            && (l - r).normalize().cross(spine.normalize()).length() > 0.25
    }

    // x and y have different denominators. Estimate metres per normalized
    // coordinate independently, rejecting foreshortened or occluded samples.
    fn image_scale(&self, axis: usize) -> Option<f32> {
        let mut scales = Vec::new();
        for [a, b] in [
            [11, 12],
            [23, 24],
            [11, 23],
            [12, 24],
            [11, 13],
            [13, 15],
            [12, 14],
            [14, 16],
            [23, 25],
            [25, 27],
            [24, 26],
            [26, 28],
        ] {
            let pixels = (self.points[b][axis] - self.points[a][axis]).abs();
            let metres = (self.world[b][axis] - self.world[a][axis]).abs();
            if self.visible(a) && self.visible(b) && pixels > 0.02 && metres > 0.05 {
                scales.push(metres / pixels);
            }
        }
        scales.sort_unstable_by(f32::total_cmp);
        (scales.len() >= 3).then(|| scales[scales.len() / 2])
    }

    fn segment(&self, a: usize, b: usize, length: f32, scale: [Option<f32>; 2]) -> Option<Vec3> {
        if !self.visible(a) || !self.visible(b) {
            return None;
        }
        let mut delta = self.point(b) - self.point(a);
        if !(0.32..1.85).contains(&(delta.length() / length)) {
            return None;
        }
        let [u, v, z, ..] = self.points[a];
        let [x, y, w, ..] = self.points[b];
        // Both depth estimates must agree for a strongly out-of-plane limb.
        if delta.z.abs() > 0.55 * length && (z - w) * delta.z < 0. {
            return None;
        }
        if let [Some(sx), Some(sy)] = scale {
            let image = vec3((x - u) * sx, (v - y) * sy, delta.z);
            if image.distance(delta) > length * 0.85 {
                return None;
            }
            delta = delta.lerp(image, 0.35);
        }
        delta.try_normalize()
    }

    pub fn retarget(&self, f: &Figure) -> Option<(JointSet, Pose)> {
        if !self.valid() || !f.valid() {
            return None;
        }
        let mut out = f.clone();
        let [l, r, a, b] = [11, 12, 23, 24].map(|i| self.point(i));
        let shoulders = (l + r) * 0.5;
        let up = (shoulders - (a + b) * 0.5).try_normalize()?;
        let front = (l - r).cross(up).try_normalize()?;
        let basis = glam::Mat3::from_cols(up.cross(front), up, front);
        let rotation = Quat::from_mat3(&basis) * f.axes().inverse();
        // Rotate the chest and shoulder triangle rigidly, preserving the
        // actual edited spine, collar width and attachment lengths.
        for j in [Chest, Neck, Head, ShoulderR, ShoulderL] {
            out[j] = out[Pelvis] + rotation * (f[j] - f[Pelvis]);
        }
        if self.visible(7) && self.visible(8) {
            let head = (self.point(7) + self.point(8)) * 0.5 - shoulders;
            if (0.07..0.43).contains(&head.length()) && head.dot(up) > 0.03 {
                out[Head] = out[Neck] + head.normalize() * f[Head].distance(f[Neck]);
            }
        }
        let scale = [self.image_scale(0), self.image_scale(1)];
        let mut feet_visible = true;
        for side in 0..2 {
            let [s, e, w, h] = super::ARMS[side];
            let [hip, k, ankle, toe] = super::LEGS[side];
            let [si, ei, wi, pinky, index] = ARMS[side];
            let [hi, ki, ai, ti] = LEGS[side];
            let sign = if side == 0 { -1. } else { 1. };
            out[hip] = out[Pelvis] + (a - b).normalize() * sign * f[hip].distance(f[Pelvis]);
            let fixed = f.peace[side].is_some()
                || f.reach.is_some_and(|g| g.paired || g.left as usize == side);
            // If a parent is lost, transport the rest of its original chain.
            // Never infer the hidden elbow or knee solely from its endpoint.
            for (chain, ids, locked) in [
                ([s, e, w, h], [si, ei, wi, index], fixed),
                ([hip, k, ankle, toe], [hi, ki, ai, ti], false),
            ] {
                let mut live = !locked;
                for i in 0..3 {
                    let (from, to) = (chain[i], chain[i + 1]);
                    let old = f[to] - f[from];
                    let length = old.length();
                    let mut axis = None;
                    if live {
                        axis = self.segment(ids[i], ids[i + 1], length, scale);
                        if to == h {
                            if let Some(other) = self.segment(wi, pinky, length, scale) {
                                axis = axis.map_or(Some(other), |v| (v + other).try_normalize());
                            }
                        }
                    }
                    live = axis.is_some();
                    out[to] = out[from] + axis.map_or(old, |v| v * length);
                }
                if chain[0] == hip {
                    feet_visible &= live;
                }
            }
        }
        // Small world-space errors otherwise leave one foot hovering. Only
        // infer double support when the image and metric heel heights agree.
        if feet_visible
            && self.visible(29)
            && self.visible(30)
            && (self.points[29][1] - self.points[30][1]).abs() < 0.04
            && (self.world[29][1] - self.world[30][1]).abs() < 0.065
            && (self.world[27][1] - self.world[28][1]).abs() < 0.09
            && (out[AnkleL].y - out[AnkleR].y).abs() < 0.12
            && [27, 28].into_iter().all(|i| {
                let drop = self.world[i + 2][1] - self.world[i][1];
                (0.015..0.15).contains(&drop)
                    && (self.world[i + 4][1] - self.world[i + 2][1]).abs() < 0.07
            })
        {
            plant_feet(&mut out);
        }
        ground(&mut out);
        let joints = Joint::ALL.map(|j| out[j].to_array());
        predicted_figure(&joints)?;
        // Classification compares local poses. Remove subject heading for
        // that comparison only, retaining the photo orientation in joints.
        let yaw = front.x.atan2(front.z);
        let unturn = Quat::from_rotation_y(-yaw);
        for j in Joint::ALL {
            out[j] = unturn * out[j];
        }
        Some((joints, closest_body(&out)))
    }
}

fn plant_feet(out: &mut Figure) {
    // Raise the lower ankle into the reachable zone before lowering the
    // pelvis. This keeps both feet planted without stretching either leg.
    let height = out[AnkleL].y.max(out[AnkleR].y);
    for [hip, knee, ankle, toe] in super::LEGS {
        let foot = out[toe] - out[ankle];
        let Some(axis) = foot.with_y(0.).try_normalize() else {
            continue;
        };
        if height > out[ankle].y + 1e-5 {
            let (k, a) = super::pose::solve(
                out[hip],
                out[ankle].with_y(height),
                out[knee],
                out[hip].distance(out[knee]),
                out[knee].distance(out[ankle]),
            );
            out[knee] = k;
            out[ankle] = a;
        }
        let drop = 0.046_f32.min(foot.length());
        out[toe] = out[ankle] + axis * (foot.length_squared() - drop * drop).max(0.).sqrt()
            - Vec3::Y * drop;
    }
}

fn ground(out: &mut Figure) {
    let mut lift = f32::NEG_INFINITY;
    for [_, k, ankle, toe] in super::LEGS {
        lift = lift
            .max(0.078 - out[ankle].y)
            .max(0.032 - out[toe].y)
            .max(0.055 - out[k].y);
    }
    for j in Joint::ALL {
        lift = lift.max(0.01 - out[j].y);
    }
    for j in Joint::ALL {
        out[j].y += lift;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reference::{BodyShape, Gesture3, Scene, SceneEdit};

    fn raised_left() -> PhotoPose {
        let mut photo = PhotoPose {
            score: 0.98,
            points: [[0.5, 0.5, 0., 1., 1.]; 33],
            world: [[0.; 3]; 33],
        };
        for (i, x, y, z) in [
            (7, 0.08, -0.71, 0.),
            (8, -0.08, -0.71, 0.),
            (11, 0.18, -0.49, 0.),
            (12, -0.18, -0.49, 0.),
            (13, 0.23, -0.78, 0.),
            (14, -0.21, -0.19, 0.),
            (15, 0.27, -1.03, -0.02),
            (16, -0.23, 0.06, -0.02),
            (17, 0.28, -1.12, -0.03),
            (18, -0.24, 0.16, -0.02),
            (19, 0.26, -1.12, -0.03),
            (20, -0.22, 0.16, -0.02),
            (23, 0.11, 0., 0.),
            (24, -0.11, 0., 0.),
            (25, 0.14, 0.43, -0.04),
            (26, -0.14, 0.43, -0.04),
            (27, 0.16, 0.86, 0.),
            (28, -0.16, 0.86, 0.),
            (29, 0.16, 0.91, 0.04),
            (30, -0.16, 0.91, 0.04),
            (31, 0.2, 0.90, -0.16),
            (32, -0.2, 0.90, -0.16),
        ] {
            photo.world[i] = [x, y, z];
            photo.points[i] = [0.5 + x / 1.4, 0.54 + y / 2.2, z / 1.4, 0.99, 1.];
        }
        photo
    }

    #[test]
    fn preserves_anatomical_sides_lengths_ground_and_scene_lock() {
        let mut scene = Scene::default();
        let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
        f.set_shape(BodyShape::MALE);
        scene.figures[0] = f.clone();
        let photo = raised_left();
        assert_eq!(photo.uncertain(), 0);
        let (joints, pose) = photo.retarget(&f).unwrap();
        let edit = SceneEdit::Estimate(0, joints, pose);
        scene.locks.pose = true;
        assert!(!scene.apply(edit));
        assert_eq!(scene.figures[0], f);
        scene.locks.pose = false;
        assert!(scene.apply(edit));
        let g = &scene.figures[0];
        assert_eq!(g.shape(), f.shape());
        assert!(g[HandL].y > g[Head].y && g[HandR].y < g[Chest].y);
        assert!(g[AnkleL].x > g[AnkleR].x && g[ToeR].z > g[AnkleR].z);
        assert!((g[AnkleL].y - 0.078).abs() < 1e-4);
        assert!((g[AnkleR].y - 0.078).abs() < 1e-4);
        let parents = [
            Pelvis, Pelvis, Chest, Neck, Chest, ShoulderR, ElbowR, WristR, Chest, ShoulderL,
            ElbowL, WristL, Pelvis, HipR, KneeR, AnkleR, Pelvis, HipL, KneeL, AnkleL,
        ];
        for (j, parent) in Joint::ALL.into_iter().zip(parents) {
            assert!((f[j].distance(f[parent]) - g[j].distance(g[parent])).abs() < 1e-5);
        }
    }

    #[test]
    fn missing_elbow_or_bad_depth_transports_original_chain() {
        let f = Figure::new(Pose::Stand, Gesture3::Relax);
        let mut occluded = raised_left();
        occluded.points[13][3] = 0.2;
        assert_eq!(occluded.uncertain(), 1);
        let mut depth = raised_left();
        depth.world[13][2] = 0.95;
        for photo in [occluded, depth] {
            let (joints, _) = photo.retarget(&f).unwrap();
            let g = predicted_figure(&joints).unwrap();
            for j in [ElbowL, WristL, HandL] {
                assert!((g[j] - g[ShoulderL]).distance(f[j] - f[ShoulderL]) < 1e-5);
            }
        }
    }

    #[test]
    fn reject_malformed_counts_and_degenerate_torsos() {
        let mut photo = raised_left();
        let mut data = serde_json::json!({"score":photo.score,"points":photo.points.as_slice(),"world":photo.world.as_slice()});
        assert!(
            serde_json::from_value::<PhotoPose>(data.clone())
                .unwrap()
                .valid()
        );
        data["points"].as_array_mut().unwrap().pop();
        assert!(serde_json::from_value::<PhotoPose>(data).is_err());
        photo.world[12] = photo.world[11];
        assert!(!photo.valid());
        photo = raised_left();
        photo.points[11][4] = 0.1;
        assert!(!photo.valid());
        photo = raised_left();
        photo.world[15][1] = f32::NAN;
        assert!(!photo.valid());
    }
}

/// Decode only raster pictures. Respect orientation and bound the working
/// buffer before allocating it. No metadata is forwarded to inference.
pub fn pose_photo(path: &std::path::Path) -> std::io::Result<(Vec<u8>, [usize; 2])> {
    use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
    use std::io::{Error, ErrorKind};
    let bad = || Error::from(ErrorKind::InvalidData);
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Tiff)
    ) {
        return Err(bad());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(Error::other)?;
    let (w, h) = decoder.dimensions();
    if w.min(h) < 32
        || u64::from(w) * u64::from(h) > 64_000_000
        || decoder.total_bytes() > 384 * 1024 * 1024
    {
        return Err(bad());
    }
    let orientation = decoder.orientation().map_err(Error::other)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(Error::other)?;
    image.apply_orientation(orientation);
    if w.max(h) > 1440 {
        image = image.resize(1440, 1440, image::imageops::FilterType::Triangle);
    }
    let size = [image.width() as usize, image.height() as usize];
    let rgb = if image.color().has_alpha() {
        let mut out = Vec::with_capacity(3 * size[0] * size[1]);
        for c in image.into_rgba8().pixels() {
            out.extend([0, 1, 2].map(|i| crate::mix(239, c[i], c[3])));
        }
        out
    } else {
        image.into_rgb8().into_raw()
    };
    Ok((rgb, size))
}

impl super::Scene {
    /// Place the retargeted rigs at the relative positions seen in the
    /// photograph. Preserve their scale instead of stretching bones to fit.
    pub fn from_photo(
        people: &[PhotoPose],
        selected: &[usize],
        photo: [usize; 2],
        aspect: f32,
    ) -> Option<Self> {
        use super::{Camera, Gesture3, SceneEdit};
        if selected.is_empty()
            || selected.len() > 6
            || photo.contains(&0)
            || !aspect.is_finite()
            || aspect <= 0.
        {
            return None;
        }
        let mut s = Self {
            figures: vec![],
            figures_only: true,
            grid: false,
            ..Default::default()
        };
        let mut anchors = vec![];
        for (i, &n) in selected.iter().enumerate() {
            if selected[..i].contains(&n) {
                return None;
            }
            let p = people.get(n)?;
            let f = Figure::new(Pose::Stand, Gesture3::Relax);
            let (joints, pose) = p.retarget(&f)?;
            s.figures.push(f);
            let edit = SceneEdit::Estimate(i, joints, pose);
            if !s.apply(edit) && s.figures[i].pose != pose {
                return None;
            }
            let hip = (p.points[23][0] + p.points[24][0]) * 0.5;
            let sh = (p.points[11][1] + p.points[12][1]) * 0.5;
            let h = (p.points[23][1] + p.points[24][1]) * 0.5;
            let torso = (h - sh).abs().max(0.12);
            anchors.push((hip, h, torso));
        }
        let mean = anchors.iter().map(|a| a.2).sum::<f32>() / anchors.len() as f32;
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for (i, f) in s.figures.iter_mut().enumerate() {
            let (x, y, torso) = anchors[i];
            let horizontal = (0.43 * photo[0] as f32 / (mean * photo[1] as f32)).clamp(0.25, 18.);
            f.scale = (torso / mean).clamp(0.65, 1.35);
            f.position.x = horizontal * (x - 0.5) - f.joint(Pelvis).x * f.scale;
            if selected.len() > 1 {
                f.position.z = ((y - 0.5) * 0.7).clamp(-0.45, 0.45);
            }

            for j in Joint::ALL {
                let p = f.world(f.joint(j));
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        let span = hi - lo;
        let fov = 32_f32;
        let h = (span.y + 0.36).max((span.x + 0.35) / aspect);
        let distance = (h * 0.53 * (aspect * 1.4).min(1.) / (fov.to_radians() * 0.5).tan()
            + span.z * 0.5)
            .clamp(0.55, 45.);
        s.camera = Camera {
            yaw: 0.,
            pitch: 0.,
            roll: 0.,
            fov,
            distance,
            focus: (lo + hi) * 0.5,
        };
        s.valid().then_some(s)
    }
}
