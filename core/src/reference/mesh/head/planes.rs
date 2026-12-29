//! Head landmarks in millimetres. Each row records height, half width,
//! front and back. The nose and lips are relief on these planes.
use super::*;

const NATURAL: &[[f32; 4]] = &[
    [-112., 0., 61., 61.],
    [-110., 14., 73., 42.],
    [-106., 23., 78., 22.],
    [-101., 31., 80., 4.],
    [-95., 39., 80., -13.],
    [-89., 46., 80., -26.],
    [-83., 51., 80.5, -36.],
    [-78., 54., 81., -42.],
    [-75., 55.5, 81.4, -46.],
    [-72., 56.8, 81.8, -49.],
    [-69., 58., 82.2, -52.],
    [-65., 59.5, 82.7, -56.],
    [-60., 61., 83.1, -61.],
    [-56., 62.2, 83.4, -65.],
    [-52., 63.5, 83.6, -69.],
    [-48., 64.7, 83.8, -74.],
    [-44., 66., 84., -79.],
    [-40., 67., 84., -83.],
    [-34., 68.5, 84., -89.],
    [-27., 70., 84., -94.],
    [-20., 71., 84., -97.],
    [-15., 71.5, 84., -99.],
    [-12., 71.8, 84., -100.],
    [-9., 72., 84., -101.],
    [-6., 72.2, 84., -102.],
    [-3., 72.4, 84.3, -103.],
    [1., 72.7, 85., -104.],
    [6., 73., 86., -105.],
    [13., 73.5, 86.5, -106.],
    [22., 74., 86., -106.],
    [33., 74.5, 85., -105.],
    [45., 74.5, 83., -103.],
    [57., 73.5, 80.5, -99.],
    [70., 70.5, 76., -94.],
    [82., 66., 70., -87.],
    [93., 59., 61., -78.],
    [103., 49., 49., -66.],
    [111., 36., 34., -52.],
    [117., 20., 14., -33.],
    [119., 0., -9., -9.],
];

const ANIME: &[[f32; 4]] = &[
    [-103., 0., 61., 61.],
    [-101., 11., 69., 44.],
    [-96., 21., 74., 22.],
    [-89., 32., 76., 0.],
    [-82., 41., 77., -17.],
    [-77., 46., 78., -27.],
    [-73., 49.5, 78.8, -34.],
    [-70., 52., 79.4, -39.],
    [-67., 54.5, 80., -43.],
    [-64., 56.7, 80.5, -47.],
    [-59., 59.8, 81., -53.],
    [-54., 62.2, 81.4, -58.],
    [-50., 64., 81.7, -62.],
    [-46., 65.5, 81.9, -66.],
    [-42., 66.8, 82., -70.],
    [-37., 68., 82., -75.],
    [-32., 69., 82., -80.],
    [-27., 69.8, 82., -85.],
    [-23., 70.2, 82., -88.],
    [-20., 70.5, 82., -89.],
    [-17., 70.8, 82., -90.],
    [-14., 71., 82., -91.],
    [-11., 71.2, 82., -92.],
    [-7., 71.5, 82., -93.],
    [0., 72., 83., -94.],
    [9., 72.7, 83.5, -95.],
    [19., 73., 83.5, -95.],
    [31., 73., 82.5, -94.],
    [43., 72.5, 81., -92.],
    [54., 71.5, 78.5, -89.],
    [65., 69., 74., -84.],
    [76., 64., 67., -78.],
    [87., 56., 58., -69.],
    [96., 46., 47., -58.],
    [103., 33., 33., -44.],
    [108., 18., 15., -27.],
    [110., 0., -6., -6.],
];

// Eye dimensions are stored in the same unscaled frame as the landmark
// rows. Evaluate once per head so the lids share precisely the same corners.
struct Orbit {
    center: f32,
    half_width: f32,
    rise: f32,
    slope: f32,
}
impl Orbit {
    fn new(anime: bool, face: FaceShape) -> Self {
        let center = if anime { 32. } else { 31. } + 4.8 * face.eye_spacing;
        // Narrow the permitted range near the bridge and near the temples.
        // Even the widest eyes leave a central strip for the nasal root.
        let room = (center - 11.5).min(57. - center);
        let width: f32 = if anime { 17.8 } else { 15.4 };
        let neutral = width.min(room - 1.6);
        let half_width = neutral
            + face.eye_width
                * if face.eye_width > 0. {
                    (room - neutral).min(4.)
                } else {
                    4.
                };
        let open = 1. + 0.33 * face.eye_open - 0.63 * face.eye_open.min(0.).powi(2);
        let rise = if anime { 7.7 } else { 5.9 } * open;
        Self {
            center,
            half_width,
            rise,
            slope: 0.045 + 0.185 * face.eye_tilt,
        }
    }
    fn edges(&self, t: f32) -> (f32, f32) {
        // Both lids roll into the canthi. The smooth falloff also avoids
        // pinching the interpolated normal at the last longitude sample.
        let tilt = self.slope * t * self.half_width;
        let arch = (1. - t * t).max(0.);
        let h = self.rise * arch * (1. + 0.22 * t * t);
        (tilt + h * (1. - 0.09 * t), tilt - h * (0.68 + 0.08 * t))
    }
    fn lid(&self, u: f32, v: f32) -> f32 {
        let t = u / self.half_width;
        if t.abs() >= 1. {
            return 0.;
        }
        let (top, bottom) = self.edges(t);
        let edge = ((1. - t.abs()) / 0.44).min(1.);
        let taper = edge * edge * (3. - 2. * edge);
        let upper = v - top;
        let lower = v - bottom;
        taper
            * (0.64 + 0.36 * (self.rise / 5.).min(1.))
            * (0.95 * bell(upper - 2.8, 3.2) - 1.13 * bell(upper, 2.25)
                + 0.43 * bell(lower + 2.9, 3.)
                - 0.66 * bell(lower, 2.4))
    }
}

pub(super) struct Planes {
    orbit: Orbit,
    nose_y: f32,
    mouth_y: f32,
    pub(super) anime: bool,
    pub(super) eye: f32,
    pub(super) shape: f32,
    simple: bool,
    face: FaceShape,
}
impl Planes {
    pub(super) fn new(f: &Figure) -> Self {
        let anime = f.style == ModelStyle::Anime;
        let face = f.face;
        // Keep the nose tip and mouth seam at least 16 mm apart. A shift
        // towards the lips is shared by both without moving the chin.
        let gap = if f.simple_face {
            0.
        } else {
            (face.mouth_y - face.nose_y).max(0.)
        };
        let travel = if anime {
            5.5 / (1. + 0.46 * gap)
        } else {
            7. / (1. + 0.18 * gap)
        };
        let nose_y = if anime { -47. } else { -43. } + face.nose_y * travel;
        let mouth_y = if anime { -69. } else { -73. } + face.mouth_y * travel;
        Self {
            anime,
            orbit: Orbit::new(anime, face),
            nose_y,
            mouth_y,
            eye: if anime { -17. } else { -9. },
            shape: if f.base == BodyBase::Female { -1. } else { 1. },
            simple: f.simple_face,
            face: f.face,
        }
    }
    pub(super) fn profile(&self) -> &'static [[f32; 4]] {
        if self.anime { ANIME } else { NATURAL }
    }
    /// Deform the skull, guides and ears together. Each horizontal section
    /// keeps positive width. The chin ramps over 42 mm, limiting its maximum
    /// vertical derivative to 0.40 even with the shortest face selected.
    pub(super) fn proportions(&self, p: Vec3) -> Vec3 {
        let face = self.face;
        let width = 1.
            + 0.125 * face.width
            + 0.096 * face.cheek * bell(p.y + 30., 23.)
            + 0.15 * face.jaw * bell(p.y + 78., 25.);
        let t = ((-p.y - 66.) / 42.).clamp(0., 1.);
        let chin = t * t * (3. - 2. * t);
        let y = p.y * (1. + face.length * 0.104) - 11. * face.chin * chin;
        // Lift the eye band towards the forehead. Weight by depth to leave
        // the ear and jaw hinge in place while the front guide follows it.
        let lift = 9. * face.eye_y * bell(p.y - self.eye, 20.) * ((p.z - 8.) / 46.).clamp(0., 1.);
        vec3(p.x * width, y + lift, p.z)
    }
    pub(super) fn point(&self, [y, w, front, back]: [f32; 4], s: f32, c: f32, build: f32) -> Vec3 {
        let jaw = bell(y + 78., 30.);
        let width = w * (1. + self.shape * (0.012 + 0.058 * jaw) + 0.055 * (build - 1.));
        let x = width * s;
        let mut z = (front + back) * 0.5 + (front - back) * 0.5 * c;
        if c > 0. && w > 0. {
            let flat = if self.anime { 0.63 } else { 0.53 };
            z += 0.5 * (front - back) * flat * c * c * s * s * bell(y + 8., 71.);
            z += c * self.relief(x.abs(), y);
            z += c * self.shape * (1.65 * jaw - 1.6 * bell(y - 46., 34.));
        }
        // Keep the anime cranium rounded without extending the vault.
        let crown = if self.anime { 0.94 } else { 1. };
        let height = y.min(0.) * (1. + self.shape * 0.027) + y.max(0.) * crown;
        vec3(x, height, z)
    }

    fn relief(&self, x: f32, y: f32) -> f32 {
        // Let the nose descend from the forehead in a shallow continuous
        // slope. Its underside rolls into the upper lip without dark holes.
        let face = self.face;
        let cheek =
            (3.8 + 1.65 * face.cheek) * bell(x - 39., 26.) * bell(y + 31. - 0.22 * (x - 39.), 22.);
        let nose = {
            let h = y - self.nose_y;
            let x = x / (1. + 0.27 * face.nose_width);
            let projection = if self.anime {
                3.4 * bell(x, 13.) * bell(h - 10., 19.) + 5.5 * bell(x, 9.) * bell(h, 8.5)
            } else {
                // The bridge broadens into the face above the inner corners
                // and flares into the wings below the tip.
                let root = 3.8 * bell(x, 18.) * bell(h - 23., 21.);
                let bridge = 7.6 * bell(x, 12.5) * bell(h - 9., 19.);
                let tip = 7.6 * bell(x, 11.) * bell(h, 9.);
                let wings = 4.3 * bell(x - 12., 7.6) * bell(h + 4.5, 6.8);
                root + bridge + tip + wings
            };
            projection * (1. + 0.085 * self.shape) * (1. + 0.44 * face.nose_height)
        };
        if self.simple {
            return 0.72 * cheek + 0.8 * nose;
        }
        let orbit = &self.orbit;
        let u = x - orbit.center;
        let v = y - self.eye;
        let t = u / orbit.half_width;
        let lid = orbit.lid(u, v);
        let globe = 3.65 * bell(t, 1.04) * bell(v - orbit.slope * u, 10.5 + 0.25 * orbit.rise);
        let socket = -4.05 * bell(u, 21.) * bell(v - 3., 15.);
        // Tilt belongs to the lids, never to the entire brow ridge.
        let brow = (1.95 + self.shape * 0.47 + 1.85 * face.brow)
            * bell(u, 23.)
            * bell(v - 18. + 0.007 * (u - 1.5).powi(2), 12.);
        let eyes = if self.anime {
            0.70 * (globe + socket) + 0.42 * brow + 0.95 * lid
        } else {
            globe + socket + brow + lid
        };
        // Keep the chin in its own frame when moving or widening the lips.
        let rest = if self.anime { y + 69. } else { y + 73. };
        let chin = bell(x, 22.) * (2.2 * bell(rest + 25., 8.) - 1.9 * bell(rest + 14., 6.5));
        let mouth = y - self.mouth_y;
        let x = x / (1. + 0.36 * face.mouth_width);
        let seam = mouth - 1.8 * (x / 21.).powi(2) - 0.45 * bell(x - 6., 4.);
        let lips = bell(x, 18.)
            * (1.7 * bell(seam - 3.5, 4.4) + 1.9 * bell(seam + 4.8, 4.4) - 1.2 * bell(seam, 2.1));
        let muzzle =
            3.25 * bell(x, 24.) * bell(mouth - 3., 14.) - 0.75 * bell(x - 20., 4.) * bell(seam, 4.);

        if self.anime {
            0.64 * cheek + nose + eyes + 0.6 * (muzzle + lips) + 0.76 * chin
        } else {
            cheek + nose + eyes + muzzle + lips + chin
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(f: &Figure) -> Vec<Vec3> {
        let face = Planes::new(f);
        let mut points = Vec::new();
        for &row in face.profile() {
            for i in 0..24 {
                let (s, c) = (i as f32 * PI / 24.).sin_cos();
                let p = face.point(row, s, c, f.build);
                let q = face.proportions(p);
                assert!(q.is_finite() && q.x >= 0.);
                if f.face == FaceShape::default() {
                    assert_eq!(p, q);
                }
                points.push(q);
            }
        }
        points
    }

    #[test]
    fn each_face_control_changes_the_surface_in_both_styles() {
        for style in ModelStyle::ALL {
            let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
            f.style = style;
            f.simple_face = false;
            let original = surface(&f);
            for index in 0..FaceShape::LEN {
                for value in [-1., 1.] {
                    f.face[index] = value;
                    assert!(
                        surface(&f)
                            .iter()
                            .zip(&original)
                            .any(|(a, b)| a.distance(*b) > 0.1),
                        "inactive facial control {index} at {value} in {style:?}"
                    );
                }
                f.face[index] = 0.;
            }
        }
    }

    #[test]
    fn extreme_combinations_keep_sections_ordered() {
        for style in ModelStyle::ALL {
            for base in [BodyBase::Male, BodyBase::Female] {
                let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
                f.style = style;
                f.base = base;
                for simple in [false, true] {
                    f.simple_face = simple;
                    for seed in [0u16, 0xffff, 0x5555, 0xaaaa, 0x93c5, 0x6c3a] {
                        for i in 0..FaceShape::LEN {
                            f.face[i] = if seed & (1 << i) == 0 { -1. } else { 1. };
                        }
                        let points = surface(&f);
                        assert!(
                            points
                                .iter()
                                .zip(points.iter().skip(24))
                                .all(|(a, b)| a.y < b.y)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn eyelids_clear_the_bridge_and_meet_only_at_the_corners() {
        for style in ModelStyle::ALL {
            let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
            f.style = style;
            for mask in 0usize..128 {
                let sign = |bit: usize| if mask & (1usize << bit) == 0 { -1. } else { 1. };
                f.face = FaceShape {
                    eye_spacing: sign(0),
                    eye_width: sign(1),
                    eye_open: sign(2),
                    eye_tilt: sign(3),
                    eye_y: sign(4),
                    width: sign(5),
                    cheek: sign(6),
                    jaw: -1.,
                    length: -1.,
                    ..FaceShape::default()
                };
                let planes = Planes::new(&f);
                let orbit = &planes.orbit;
                assert!(orbit.center - orbit.half_width >= 11.49);
                assert!(orbit.center + orbit.half_width <= 57.01);
                assert_eq!(orbit.lid(10. - orbit.center, 0.), 0.);
                for k in -20..=20 {
                    let t = k as f32 / 20.;
                    let x = orbit.center + t * orbit.half_width;
                    let (hi, lo) = orbit.edges(t);
                    let warped = |y| planes.proportions(vec3(x, planes.eye + y, 72.));
                    let (upper, lower) = (warped(hi), warped(lo));
                    assert!(upper.x > 8. && lower.x > 8.);
                    if k == 20 || k == -20 {
                        assert_eq!(upper, lower);
                    } else {
                        assert!(upper.y > lower.y);
                    }
                }
            }
        }
    }

    #[test]
    fn nose_and_lip_landmarks_keep_separate_at_maximum_travel() {
        for style in ModelStyle::ALL {
            for base in [BodyBase::Male, BodyBase::Female] {
                let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
                f.style = style;
                f.base = base;
                f.simple_face = false;
                for mask in 0usize..32 {
                    let sign = |bit: usize| if mask & (1usize << bit) == 0 { -1. } else { 1. };
                    f.face = FaceShape {
                        nose_y: sign(0),
                        mouth_y: sign(1),
                        eye_y: sign(2),
                        length: sign(3),
                        chin: sign(4),
                        ..FaceShape::default()
                    };
                    let p = Planes::new(&f);
                    let warped =
                        |y: f32| p.proportions(vec3(0., y * (1. + p.shape * 0.027), 84.)).y;
                    assert!(p.nose_y - p.mouth_y >= 16.);
                    assert!(warped(p.nose_y) - warped(p.mouth_y) > 10.);
                    assert!(warped(p.nose_y - 7.) > warped(p.mouth_y + 5.));
                }
            }
        }
    }
}
