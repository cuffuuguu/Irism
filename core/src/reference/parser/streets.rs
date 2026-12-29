//! Editable, metre-scale composition props. All existing objects, including
//! any hand props, keep their indices. Later decorative details are optional.
use super::*;

const STEEL: Rgb = [62, 77, 89];
const TRIM: Rgb = [39, 50, 62];
const GLASS: Rgb = [109, 148, 162];
const IVORY: Rgb = [229, 226, 204];
const OCHRE: Rgb = [216, 160, 86];
const ROAD: Rgb = [100, 110, 123];

struct Set<'a>(&'a mut Vec<Prop>);
impl Set<'_> {
    fn push(&mut self, p: Prop) {
        if self.0.len() < 48 && p.valid() {
            self.0.push(p);
        }
    }
    // Geometry primitives are bottom-anchored. Keep the supplied centre
    // fixed when a seat back reclines or a windscreen pillar slopes.
    fn block(&mut self, centre: Vec3, size: Vec3, c: Rgb) {
        self.tilt(centre, size, c, 0., 0.);
    }
    fn tilt(&mut self, centre: Vec3, size: Vec3, c: Rgb, pitch: f32, roll: f32) {
        let q =
            Quat::from_rotation_x(pitch.to_radians()) * Quat::from_rotation_z(roll.to_radians());
        let mut p = Prop::new(PropKind::Box, centre - q * Vec3::Y * (size.y * 0.5));
        p.scale = size / 0.6;
        p.pitch = pitch;
        p.roll = roll;
        p.tint = c;
        self.push(p);
    }
    fn post(&mut self, base: Vec3, r: f32, h: f32, c: Rgb) {
        let mut p = Prop::new(PropKind::Cylinder, base);
        p.scale = vec3(r / 0.258, h / 0.723, r / 0.258);
        p.tint = c;
        self.push(p);
    }
    fn paving(&mut self, centre: Vec3, half_width: f32, half_length: f32) {
        let mut p = Prop::new(PropKind::Plane, centre);
        p.scale = vec3(half_width, 1., half_length);
        p.tint = ROAD;
        self.push(p);
    }
}

pub(super) fn cabin(s: &mut Scene) {
    let mut seats: Vec<_> = s
        .figures
        .iter()
        .filter(|f| f.pose == Pose::Sit)
        .take(2)
        .collect();
    if seats.is_empty() {
        return;
    }
    seats.sort_by(|a, b| a.position.x.total_cmp(&b.position.x));
    let mid = seats.iter().map(|f| f.position.x).sum::<f32>() / seats.len() as f32;
    let z = seats
        .iter()
        .map(|f| f.position.z)
        .fold(f32::NEG_INFINITY, f32::max);
    let half = (seats[0].position.x - mid).abs().max(0.35) + 0.54;
    let at = |x, y, d| vec3(mid + x, y, z + d);
    let mut set = Set(&mut s.props);
    for f in &seats {
        // Retain each real chair for cloth contact. Wrap the stock slatted
        // back behind its support surface, leaving the sightline open.
        let x = f.position.x;
        let back = f.position.z - 0.262 * f.scale;
        let head = f.world(f[Joint::Head]);
        let cap = head.y - 0.159 * f.scale;
        let shoulder = (cap - 0.182).clamp(0.78, 0.964);
        let width = 0.56 * f.scale;
        set.tilt(
            vec3(x, (0.28 + shoulder) * 0.5, back),
            vec3(width, shoulder - 0.28, 0.115),
            STEEL,
            -7.,
            0.,
        );
        set.tilt(
            vec3(x, cap - 0.071, back - 0.055),
            vec3(0.278 * f.scale, 0.142, 0.114),
            [81, 97, 108],
            -5.,
            0.,
        );
        set.block(
            vec3(x, shoulder + 0.021, back - 0.044),
            vec3(0.132, 0.071, 0.036),
            [151, 155, 155],
        );
        set.tilt(
            vec3(x, shoulder - 0.258, back - 0.063),
            vec3(width * 0.8, 0.365, 0.018),
            [111, 100, 94],
            -7.,
            0.,
        );
    }
    // Dashboard, central display, footwell and open windscreen surround.
    set.block(at(0., 0.728, 0.84), vec3(half * 2., 0.294, 0.29), STEEL);
    set.block(at(0., 0.882, 0.827), vec3(half * 2., 0.053, 0.374), TRIM);
    set.block(at(0., 0.811, 0.674), vec3(0.206, 0.163, 0.051), TRIM);
    set.block(at(0., 0.816, 0.644), vec3(0.176, 0.111, 0.011), GLASS);
    set.block(at(0., 0.274, 0.195), vec3(0.145, 0.38, 0.928), STEEL);
    for sign in [-1., 1.] {
        set.tilt(
            at(sign * half, 1.211, 0.61),
            vec3(0.094, 0.89, 0.102),
            TRIM,
            -30.,
            sign * 7.,
        );
        set.block(
            at(sign * half, 0.481, 0.056),
            vec3(0.105, 0.735, 1.699),
            STEEL,
        );
        set.block(
            at(sign * (half - 0.058), 0.719, 0.045),
            vec3(0.038, 0.035, 1.58),
            [186, 133, 88],
        );
        set.block(
            at(sign * half, 1.541, -0.355),
            vec3(0.124, 0.156, 1.58),
            TRIM,
        );
    }
    set.block(at(0., 1.583, 0.398), vec3(half * 2., 0.106, 0.193), TRIM);
    // Only the liner above the occupants: the rear side stays cut away.
    set.block(
        at(0., 1.751, -0.455),
        vec3(2. * half + 0.135, 0.363, 1.69),
        [76, 70, 71],
    );
    set.post(at(0., 1.426, 0.446), 0.015, 0.116, TRIM);
    set.block(at(0., 1.406, 0.423), vec3(0.278, 0.099, 0.055), TRIM);
    set.block(
        at(0., 1.406, 0.392),
        vec3(0.246, 0.076, 0.01),
        [184, 211, 213],
    );
    // Project the inside of the wheel into the gap between the shoulders
    // of a right-hand drive car. In rear view screen right is -X.
    let wheel = at((seats[0].position.x - mid) * 0.75, 0.978, 0.556);
    let tilt = Quat::from_rotation_x(0.28);
    for k in 0..8 {
        let a = 45. * k as f32;
        let q = Quat::from_rotation_z(a.to_radians());
        set.tilt(
            wheel + tilt * q * Vec3::Y * 0.184,
            vec3(0.163, 0.025, 0.029),
            TRIM,
            0.28_f32.to_degrees(),
            a,
        );
    }
    set.tilt(wheel, vec3(0.364, 0.037, 0.028), [149, 123, 97], 16., 0.);
    set.block(wheel, vec3(0.103, 0.078, 0.075), STEEL);
    // The road rises gently into view above the dashboard, without any
    // opaque proxy for the windscreen. Markings share its exact grade.
    let grade = -4.9_f32;
    let h = |d: f32| 0.032 - (d - 1.28) * grade.to_radians().tan();
    set.tilt(
        at(0., h(6.) - 0.035, 6.),
        vec3(7.35, 0.064, 9.45),
        [78, 95, 105],
        grade,
        0.,
    );
    for sign in [-1., 1.] {
        set.tilt(
            at(sign * 1.49, h(6.) + 0.009, 6.),
            vec3(0.125, 0.014, 9.25),
            IVORY,
            grade,
            0.,
        );
        set.block(
            at(sign * 3.64, 1.65, 8.5),
            vec3(2.54, 3.3, 6.8),
            if sign < 0. {
                [150, 163, 169]
            } else {
                [200, 166, 127]
            },
        );
    }
    for d in [8.97, 6.77, 4.57] {
        set.tilt(
            at(0., h(d) + 0.01, d),
            vec3(0.142, 0.014, 1.32),
            [250, 180, 62],
            grade,
            0.,
        );
    }
}

pub(super) fn street(s: &mut Scene, corner: bool) {
    // Keep the whole volume between lens and subjects clear, even when
    // an actor extends a hand towards one of the buildings.
    let extent = s
        .figures
        .iter()
        .flat_map(|f| Joint::ALL.into_iter().map(move |j| f.world(f[j]).x.abs()))
        .fold(0., f32::max);
    let edge = (extent + 1.17).max(2.13);
    let mut set = Set(&mut s.props);
    set.paving(vec3(0., 0.003, -6.), 10., 13.);
    // The gap between the two blocks is a cross street. On an ordinary
    // street the same setback is filled by a second run of shopfronts.
    let cross = if corner { 4.1 } else { 0. };
    let near = if corner { -1.08 } else { -2.15 };
    let far = near - 4.28 - cross;
    for sign in [-1., 1.] {
        let warm = sign < 0.;
        let wall = if warm {
            [198, 161, 127]
        } else {
            [128, 157, 171]
        };
        let walk = [167, 171, 171];
        let base = sign * (edge + 2.68);
        let facade = sign * (edge + 1.14);
        for (z, h, c) in [
            (near, if warm { 4.86 } else { 5.62 }, wall),
            (far, if warm { 6.38 } else { 4.18 }, [155, 172, 177]),
        ] {
            set.block(
                vec3(sign * (edge + 0.71), 0.057, z),
                vec3(1.42, 0.11, 4.28),
                walk,
            );
            set.block(vec3(base, h * 0.5, z), vec3(3., h, 4.28), c);
            set.block(
                vec3(facade, 1.164, z),
                vec3(0.104, 1.876, 3.81),
                if warm { [91, 112, 123] } else { [71, 97, 110] },
            );
            set.block(
                vec3(facade, 2.282, z),
                vec3(0.85, 0.139, 4.15),
                if warm { [163, 84, 66] } else { [69, 107, 116] },
            );
            if z == near {
                set.block(vec3(facade, 3.278, z), vec3(0.11, 0.881, 3.46), GLASS);
            }
        }
        // Converging road edges lead to the gap between distant buildings.
        set.block(
            vec3(sign * (edge - 0.21), 0.01, near + 0.74),
            vec3(0.09, 0.012, 5.7),
            IVORY,
        );
        set.block(
            vec3(sign * (edge - 0.21), 0.01, far - 2.15),
            vec3(0.09, 0.012, 8.52),
            IVORY,
        );
        set.block(
            vec3(sign * (edge + 1.03), 3.15, far - 5.17),
            vec3(3.07, 6.3, 5.77),
            if warm {
                [164, 177, 183]
            } else {
                [181, 163, 145]
            },
        );
    }
    for k in -3..=3 {
        let x = k as f32 * 0.53;
        set.block(
            vec3(x, 0.013, if corner { -2.41 } else { -1.62 }),
            vec3(0.292, 0.017, 1.34),
            IVORY,
        );
    }
    for (sign, z) in [
        (-1., near - 1.52),
        (1., near - 1.81),
        (-1., far - 1.34),
        (1., far - 0.75),
    ] {
        let x = sign * (edge + 0.13);
        set.post(vec3(x, 0.111, z), 0.043, 3.113, STEEL);
        set.block(
            vec3(x - sign * 0.335, 3.201, z),
            vec3(0.716, 0.051, 0.052),
            STEEL,
        );
        set.block(
            vec3(x - sign * 0.637, 3.147, z),
            vec3(0.31, 0.078, 0.202),
            [252, 222, 154],
        );
    }
    if corner {
        let z = near - 2.14;
        for sign in [-1., 1.] {
            set.block(
                vec3(sign * (edge + 2.98), 0.01, z - 0.16),
                vec3(6., 0.012, 0.09),
                IVORY,
            );
        }
        let x = -(edge + 0.13);
        set.block(vec3(x, 2.38, near - 1.46), vec3(0.31, 0.712, 0.18), TRIM);
        set.block(
            vec3(x, 2.578, near - 1.356),
            vec3(0.171, 0.172, 0.043),
            [240, 88, 67],
        );
    } else {
        for z in [-3.69, -6.93, -10.17, -13.41] {
            set.block(vec3(0., 0.012, z), vec3(0.105, 0.013, 1.42), OCHRE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Clip a sightline in the prop's own frame. The box test is exact,
    // and conservative for slim posts. Include a clearance around the ray.
    fn blocked(p: &Prop, eye: Vec3, target: Vec3, pad: f32) -> bool {
        let size = match p.kind {
            PropKind::Box => Vec3::splat(0.6),
            PropKind::Cylinder => vec3(0.516, 0.723, 0.516),
            _ => return false,
        } * p.scale;
        let rotation = Quat::from_rotation_y(p.yaw.to_radians())
            * Quat::from_rotation_x(p.pitch.to_radians())
            * Quat::from_rotation_z(p.roll.to_radians());
        let from = rotation.conjugate() * (eye - p.position) - Vec3::Y * (size.y * 0.5);
        let delta = rotation.conjugate() * (target - eye);
        let (mut enter, mut exit) = (0_f32, 1_f32);
        for k in 0..3 {
            let h = size[k] * 0.5 + pad;
            if delta[k].abs() < 1e-7 {
                if from[k].abs() > h {
                    return false;
                }
            } else {
                let a = (-h - from[k]) / delta[k];
                let b = (h - from[k]) / delta[k];
                enter = enter.max(a.min(b));
                exit = exit.min(a.max(b));
            }
        }
        enter <= exit
    }
    fn verify(s: &Scene, original: &Scene, eyes: &[Vec3]) {
        assert!(s.valid() && s.props.len() <= 48);
        assert_eq!(original.figures, s.figures);
        assert_eq!(original.camera, s.camera);
        assert!(s.props.starts_with(&original.props));
        for p in &s.props[original.props.len()..] {
            assert!(p.asset.is_none());
            for f in &s.figures {
                let head = f.world(f[Joint::Head]);
                for &eye in eyes {
                    assert!(
                        !blocked(p, eye, head, 0.096),
                        "head obscured from {eye:?} by {p:?}"
                    );
                }
                for joint in Joint::ALL {
                    let marker = f.world(f[joint]);
                    if marker.y > 0.07 {
                        assert!(
                            !blocked(p, marker, marker, 0.022),
                            "{joint:?} touches {p:?}"
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn two_seats_align_with_headrests_and_rear_views_clear_both_heads() {
        let mut s = Scene {
            figures: vec![Figure::new(Pose::Sit, Gesture3::Relax); 2],
            ..Scene::default()
        };
        blocking::place(&mut s.figures);
        blocking::seats(&mut s, PropKind::Chair);
        let original = s.clone();
        cabin(&mut s);
        verify(&s, &original, &[vec3(0., 1.28, -2.), vec3(0., 1.55, -2.8)]);
        for f in &s.figures {
            assert!(s.props.iter().any(|p| p.kind == PropKind::Box
                && p.tint == [81, 97, 108]
                && (p.position.x - f.position.x).abs() < 0.001
                && p.position.z < f.position.z
                && p.position.y < f.world(f[Joint::Head]).y - 0.15));
        }
    }
    #[test]
    fn street_and_turn_leave_walking_and_camera_corridors_open() {
        for corner in [false, true] {
            let mut s = Scene {
                figures: vec![Figure::new(Pose::Walk, Gesture3::Relax); if corner { 3 } else { 1 }],
                ..Scene::default()
            };
            blocking::place(&mut s.figures);
            let original = s.clone();
            street(&mut s, corner);
            verify(
                &s,
                &original,
                &[
                    vec3(0., 0.12, 2.8),
                    vec3(-1.12, 0.23, 4.25),
                    vec3(2.16, 1.55, 4.86),
                ],
            );
            assert!(
                s.props
                    .iter()
                    .filter(|p| p.kind == PropKind::Cylinder)
                    .count()
                    >= 4
            );
            assert!(s.props.iter().any(|p| p.position.z < -9.));
        }
    }
    #[test]
    fn reserved_slots_never_displace_existing_objects() {
        let mut s = Scene {
            figures: vec![Figure::new(Pose::Sit, Gesture3::Relax); 2],
            props: vec![Prop::new(PropKind::Book, Vec3::ZERO); 47],
            ..Scene::default()
        };
        blocking::place(&mut s.figures);
        let original = s.clone();
        cabin(&mut s);
        street(&mut s, true);
        assert_eq!(s.props.len(), 48);
        assert!(s.props.starts_with(&original.props));
    }
}
