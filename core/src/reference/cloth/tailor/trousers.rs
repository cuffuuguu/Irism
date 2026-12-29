//! Sew one continuous waistband and seat to two legs. Each thigh shares half
//! the lower seat perimeter; the remaining arcs meet in a front-to-back seam.
use super::*;

pub(super) fn trousers(pattern: &mut Pattern, f: &Figure, fine: usize) {
    let g = f.garment;
    let cut = g.cut;
    let cols = 20 * fine;
    let half = cols / 2;
    let rise = 6 * fine;
    let frame = f.axes();
    let up = frame * Vec3::Y;
    let front = frame * Vec3::Z;
    let pelvis = f[Pelvis];
    let hip_width = 0.097 * f.shape().hips;
    let scale = f.shape().leg();
    let shape = f.torso_profile();
    let depth = shape[4].2 / 0.117;
    let ease = g.looseness;
    let waist = (
        shape[7].1 + 0.012 + 0.009 * cut.waist,
        shape[7].2 + 0.012 + 0.007 * cut.waist,
    );
    let height = 0.155;
    let seat = pattern.panel(Part::Skirt, cols, rise + 1, |r, c| {
        let a = TAU * c as f32 / cols as f32;
        let (s, z) = a.sin_cos();
        let t = r as f32 / rise as f32;
        let leg = if c < half { 1 } else { 0 };
        let [hip, knee, ..] = LEGS[leg].map(|j| f[j]);
        let thigh = (knee - hip).try_normalize().unwrap_or(-up);
        let turn = Quat::from_rotation_arc(-up, thigh);
        // Blend both knee lifts at centre front. In a running stride
        // choosing one thigh here would twist the adjoining seat panel.
        let other = LEGS[1 - leg];
        let other_thigh = (f[other[1]] - f[other[0]]).normalize_or_zero();
        let forward = other_thigh
            .lerp(thigh, 0.5 + 0.5 * ramp(0., 0.73, s.abs()))
            .dot(front)
            .max(0.);
        let band = vec3(waist.0 * s, 0., waist.1 * z);
        let width = hip_width + 0.091 * f.limb_thickness(0.2, true) + 0.008 + ease * 0.021;
        let across = s * (1.29 - 0.29 * s * s);
        let edge = vec3(
            width * across,
            -(0.018 + 0.086 * s * s) * scale,
            z * (0.126 * depth + ease * 0.015) - 0.01,
        );
        let local = band.lerp(edge, t);
        let rest = local + Vec3::Y * (height * f.shape().spine() * (1. - t));
        // Pivot the side seams with the thighs. Both centre-front and
        // centre-back remain common endpoints of the crotch arc.
        let lap = pelvis + frame * edge;
        let side = (hip - pelvis).try_normalize().unwrap_or(frame * Vec3::X);
        let point =
            hip + thigh * (0.104 * scale) + turn * (side * (width - hip_width) + front * (edge.z));
        let fitted = lap.lerp(point, s.abs().powi(3));
        let lift = up * (0.079 * forward * z.max(0.).powi(3));
        let p =
            spine(f, height * (1. - t)) + frame * band * (1. - t) + (fitted + lift - pelvis) * t;
        (rest, p, r == 0 && c % fine == 0)
    });
    pattern.stitch(seat, false, true, |_, _| false);
    // Only the waistband is a visible hem. The lower ring is sewn in.
    let start = pattern.trim.len() - 2 * cols;
    pattern.trim[start..].fill([false; 3]);
    let centre_front = pattern.nodes[seat.at(rise, 0)];
    let centre_back = pattern.nodes[seat.at(rise, half)];
    let gusset = 6 * fine;
    let sides = half + gusset;
    let mut shared = Vec::with_capacity(gusset - 1);
    let thigh = 0.432 * scale;
    let shin = 0.434 * scale;
    let length = cut.lower_length;
    let end = scale * (0.797 + 0.522 * length.min(0.) + 0.028 * length.max(0.));
    let join = 0.192 * scale;
    let transition = 3 * fine;
    let rows = transition + ((end - join) * 21. * fine as f32).round() as usize + 1;

    for (i, chain) in LEGS.iter().enumerate() {
        let [hip, knee, ankle, _] = chain.map(|j| f[j]);
        let upper = (knee - hip).try_normalize().unwrap_or(-up);
        let lower = (ankle - knee).try_normalize().unwrap_or(upper);
        let rotate = Quat::from_rotation_arc(-up, upper) * frame;
        let bend = Quat::from_rotation_arc(upper, lower);
        let flex = (1. - upper.dot(lower)) * 0.5;
        let outside = (upper - lower).normalize_or_zero();
        let sign = if i == 0 { -1. } else { 1. };
        let first = if i == 0 { half } else { 0 };
        let outer: Vec<_> = (0..=half)
            .map(|c| pattern.nodes[seat.at(rise, first + c)])
            .collect();
        let leg = pattern.panel(Part::Trouser(i), sides, rows, |r, c| {
            let (start_rest, start_p) = if c <= half {
                (outer[c].rest, outer[c].p)
            } else {
                // A single curved crotch seam, traversed in opposite
                // directions by the two inner thigh panels.
                let k = if i == 0 { c - half } else { sides - c };
                let a = std::f32::consts::PI * k as f32 / gusset as f32;
                let (drop, cos) = a.sin_cos();
                let t = 0.5 - 0.5 * cos;
                let rest =
                    centre_front.rest.lerp(centre_back.rest, t) - Vec3::Y * (drop * 0.112 * scale);
                let p = centre_front.p.lerp(centre_back.p, t) - up * (drop * 0.112 * scale);
                (rest, p)
            };
            let d = join
                + (end - join) * (r.max(transition) - transition) as f32
                    / (rows - 1 - transition) as f32;
            let t = (d - join) / (end - join);
            let angle = TAU * (c as f32 / sides as f32 - 0.0625 + if i == 0 { 0.5 } else { 0. });
            let (s, h) = angle.sin_cos();
            let thickness = f.limb_thickness(d / thigh, true);
            let leg_width = cut.leg_width;
            let wide = 0.006 + 0.028 * ease + 0.018 * leg_width.min(0.) + 0.051 * leg_width.max(0.);
            let flare = (0.057 * cut.flare.max(0.) + 0.020 * cut.flare.min(0.)) * ramp(0.48, 1., t);
            let extra = (wide + flare).max(0.003);
            let taper = ramp(join, thigh, d);
            let ankle_fit = ramp(thigh + 0.13, thigh + shin, d);
            let rx = (0.081 - 0.023 * taper - 0.022 * ankle_fit) * thickness + extra;
            let rz = (0.099 - 0.026 * taper - 0.033 * ankle_fit) * thickness + extra;
            let offset = vec3(s * rx, 0., h * rz);
            // Extra inseam length accumulates above the ankle rather than
            // scaling the skeleton or extending the cuff below the floor.
            let extra_length = length.max(0.) * scale * 0.083 * ramp(0.49, 1., t);
            let rest = vec3(sign * hip_width, -d - extra_length - 0.024 * ease * t, 0.) + offset;
            // Roll the outside fabric over the kneecap. Shorten the
            // straight run while transporting the frame around the joint.
            let relative = d - thigh;
            let local = ramp(0.145, 0., relative.abs());
            let travel = relative * (1. - 0.82 * flex * local);
            let point = knee + if travel < 0. { upper } else { lower } * travel;
            let turn = Quat::IDENTITY.slerp(bend, ramp(thigh - 0.107, thigh + 0.107, d)) * rotate;
            // Give the solver a non-intersecting seed between the thighs.
            let mut seed = offset;
            if s * sign < 0. {
                seed.x = seed.x.clamp(-hip_width * 0.95, hip_width * 0.95);
            }
            // On the compressed side the adjacent thigh and calf both
            // occupy the fold. Seed the cloth outside their common wedge.
            let radial = turn * seed;
            let inside = (-radial.normalize_or_zero().dot(outside)).max(0.);
            let p = point + radial - outside * (0.066 * flex * inside * local);
            let blend = (r as f32 / transition as f32).min(1.);
            (start_rest.lerp(rest, blend), start_p.lerp(p, blend), false)
        });
        pattern.stitch(leg, false, false, |_, _| false);
        for c in 0..=half {
            pattern.seams.push([seat.at(rise, first + c), leg.at(0, c)]);
        }
        for c in half + 1..sides {
            let id = leg.at(0, c);
            if i == 0 {
                shared.push(id);
            } else {
                pattern.seams.push([shared[sides - c - 1], id]);
            }
        }
        for r in transition..rows {
            for c in 0..sides {
                let a = leg.at(r, c);
                if r + 3 * fine < rows {
                    pattern.spans.push([a, leg.at(r + 3 * fine, c)]);
                }
                if c < sides / 2 {
                    pattern.spans.push([a, leg.at(r, c + sides / 2)]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn pattern(f: &Figure, fine: usize) -> Pattern {
        let mut p = Pattern::default();
        trousers(&mut p, f, fine);
        p.compact();
        p
    }

    #[test]
    fn a_single_sewn_surface_has_only_the_waist_and_two_cuffs_open() {
        for fine in [1, 2] {
            let p = pattern(&Figure::new(Pose::Stand, Gesture3::Relax), fine);
            let mut ids: Vec<_> = (0..p.nodes.len()).collect();
            for [a, b] in p.seams {
                ids[b] = a;
                assert!(p.nodes[a].rest.distance(p.nodes[b].rest) < 1e-6);
                assert!(p.nodes[a].p.distance(p.nodes[b].p) < 1e-6);
            }
            let mut edges = HashSet::new();
            let mut verts = HashSet::new();
            for tri in &p.faces {
                let [a, b, c] = tri.map(|i| ids[i]);
                verts.extend([a, b, c]);
                let [x, y, z] = [a, b, c].map(|i| p.nodes[i].rest);
                assert!((y - x).cross(z - x).length() > 1e-9);
                for edge in [(a, b), (b, c), (c, a)] {
                    assert!(edges.insert(edge));
                }
            }
            let boundary = edges
                .iter()
                .filter(|&&(a, b)| !edges.contains(&(b, a)))
                .count();
            assert_eq!(boundary, (20 + 2 * 16) * fine);
            // Euler characteristic of one genus-zero pair of trousers.
            assert_eq!(
                verts.len() + p.faces.len() + 1,
                (edges.len() + boundary) / 2
            );
        }
    }

    #[test]
    fn flexing_the_knees_preserves_the_cut_and_closes_the_inseam() {
        let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
        let flat = pattern(&f, 1);
        for pose in [Pose::Sit, Pose::Walk, Pose::Leap, Pose::Squat, Pose::Kneel] {
            f.set_pose(pose, Gesture3::Relax);
            let mut bent = pattern(&f, 1);
            assert_eq!(flat.faces, bent.faces);
            assert_eq!(flat.seams, bent.seams);
            for (a, b) in flat.nodes.iter().zip(&bent.nodes) {
                assert_eq!(a.rest, b.rest);
            }
            let seed = bent.nodes.clone();
            xpbd::relax(
                &mut bent.nodes,
                &bent.faces,
                &bent.seams,
                &bent.spans,
                &body::Body::new(&f),
                f.garment,
                false,
            );
            let mut displacement = 0_f32;
            for (a, b) in seed.iter().zip(&bent.nodes) {
                assert!(b.p.is_finite());
                if a.pinned {
                    assert_eq!(a.p, b.p);
                }
                displacement = displacement.max(a.p.distance(b.p));
            }
            assert!(displacement > 0.003);
            for (i, joints) in LEGS.iter().enumerate() {
                let [hip, knee, ankle, _] = joints.map(|j| f[j]);
                let upper = (knee - hip).normalize();
                let lower = (ankle - knee).normalize();
                let outside = (upper - lower).normalize();
                let leg: Vec<_> = bent
                    .nodes
                    .iter()
                    .filter(|n| n.part == Part::Trouser(i))
                    .collect();
                let cuff = &leg[leg.len() - 16..];
                let centre = cuff.iter().map(|n| n.p).sum::<Vec3>() / 16.;
                assert!(
                    centre.distance(ankle) < 0.145,
                    "{pose:?} leg {i} cuff {centre:?} detached from {ankle:?}"
                );
                if upper.dot(lower) < 0.45 {
                    // The fabric on the outer bend must still pass over the
                    // kneecap rather than crossing the hollow behind it.
                    let reach = leg
                        .iter()
                        .filter(|n| (-n.rest.y - hip.distance(knee)).abs() < 0.065)
                        .map(|n| (n.p - knee).dot(outside))
                        .fold(f32::NEG_INFINITY, f32::max);
                    assert!(reach > 0.052, "{pose:?} leg {i} coverage {reach}");
                }
            }
            for [a, b] in bent.seams {
                assert_eq!(bent.nodes[a].p, bent.nodes[b].p);
            }
        }
    }

    #[test]
    fn cuff_and_inseam_controls_change_rest_measurements() {
        let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
        let dimensions = |f: &Figure| {
            let p = pattern(f, 1);
            let cuff = &p.nodes[p.nodes.len() - 16..];
            let circumference = (0..16)
                .map(|i| cuff[i].rest.distance(cuff[(i + 1) % 16].rest))
                .sum::<f32>();
            (-cuff[0].rest.y, circumference, p.nodes[5].rest.x)
        };
        let original = dimensions(&f);
        f.garment.cut.lower_length = -1.;
        assert!(dimensions(&f).0 < original.0 * 0.5);
        f.garment.cut.lower_length = 1.;
        assert!(dimensions(&f).0 > original.0 + 0.08);
        f.garment.cut.lower_length = 0.;
        f.garment.cut.flare = 1.;
        assert!(dimensions(&f).1 > original.1 + 0.20);
        f.garment.cut.flare = 0.;
        f.garment.cut.leg_width = 1.;
        assert!(dimensions(&f).1 > original.1 + 0.20);
        f.garment.cut.waist = 1.;
        assert!(dimensions(&f).2 > original.2 + 0.005);
    }
}
