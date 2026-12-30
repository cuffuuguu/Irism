//! Pressed box pleats. Each repeat has a broad face, a return, a hidden
//! valley and a second return. These are material lengths and rest angles,
//! not markings on a smooth cylinder.
use super::*;

pub(super) fn columns(count: u8, fine: usize) -> usize {
    if count == 0 {
        20 * fine
    } else {
        count as usize * if fine == 1 { 4 } else { 6 }
    }
}

pub(super) fn offset(g: Garment, cols: usize, c: usize, travel: f32, u: f32, flare: f32) -> f32 {
    if g.pleats == 0 {
        return 0.;
    }
    let repeat = cols / g.pleats as usize;
    let segment = c % repeat;
    let level = if segment < repeat / 2 { 1. } else { 0. };
    let width = TAU * (0.156 + flare * 0.84) / g.pleats as f32;
    let depth = (width * (0.215 + 0.095 * g.looseness)).min(0.044);
    // The folded seam is taken into the belt. Leave a small radial margin
    // under the valley so that outward-facing crests can lift off the body.
    depth * ramp(0.012, 0.115, travel) * (0.7 + 0.3 * u) * (level - 0.16)
}

// Stitch unequal perimeter subdivisions with a monotone zipper. The dress
// uses the bodice's original number of belt points regardless of pleat count.
pub(super) fn join(p: &mut Pattern, top: Grid, skirt: Grid) {
    let mut a = 0;
    let mut b = 0;
    while a < top.cols || b < skirt.cols {
        let i = top.at(top.rows - 1, a);
        let j = skirt.at(1, b);
        // The original one-piece dress is supported at the waist.
        if a % (top.cols / 20).max(1) == 0 {
            p.nodes[i].pinned = true;
        }
        let triangle = if (a + 1) * skirt.cols <= (b + 1) * top.cols {
            a += 1;
            [i, j, top.at(top.rows - 1, a)]
        } else {
            b += 1;
            [i, j, skirt.at(1, b)]
        };
        p.faces.push(triangle);
        p.trim.push([true; 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn pleat_counts_and_v1_presets_keep_plain_skirts() {
        let plain = Garment {
            kind: Skirt,
            ..Garment::default()
        };
        let mut old = serde_json::to_value(plain).unwrap();
        old.as_object_mut().unwrap().remove("pleats");
        assert_eq!(serde_json::from_value::<Garment>(old).unwrap(), plain);
        for count in [0, 1, 7, 8, 16, 24, 25, 255] {
            let g = Garment {
                pleats: count,
                ..plain
            };
            let valid = count == 0 || (8..=24).contains(&count);
            assert_eq!(g.valid(), valid);
            assert_eq!(g.to_json().is_ok(), valid);
            if valid {
                assert_eq!(Garment::from_json(&g.to_json().unwrap()).unwrap(), g);
            }
        }
    }

    #[test]
    fn each_fold_has_a_physical_return_and_opens_the_hem() {
        let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
        f.garment.kind = Skirt;
        let circumference = |p: &Pattern, n: usize| {
            let ring = &p.nodes[p.nodes.len() - n..];
            (0..n)
                .map(|i| ring[i].rest.distance(ring[(i + 1) % n].rest))
                .sum::<f32>()
        };
        for detail in [false, true] {
            let fine = if detail { 2 } else { 1 };
            f.garment.pleats = 0;
            let plain = circumference(&cut(&f, detail, None), 20 * fine);
            for count in [8, 13, 16, 24] {
                f.garment.pleats = count;
                let p = cut(&f, detail, None);
                let n = columns(count, fine);
                assert!(circumference(&p, n) > plain * 1.04);
                let ring = &p.nodes[p.nodes.len() - n..];
                let mut turns = 0;
                for i in 0..n {
                    let a = ring[(i + n - 1) % n].rest;
                    let b = ring[i].rest;
                    let c = ring[(i + 1) % n].rest;
                    if (b - a).cross(c - b).y < 0. {
                        turns += 1;
                    }
                }
                assert!(
                    turns >= count as usize,
                    "{count} missing inward folds: {turns}"
                );
            }
        }
    }

    #[test]
    fn sitting_pleats_settle_over_the_lap_and_keep_the_belt_attached() {
        let mut f = Figure::new(Pose::Sit, Gesture3::Cup);
        f.garment = Garment {
            kind: Skirt,
            pleats: 16,
            ..Garment::default()
        };
        let seat = body::Seat::nearest(&f, &[Prop::new(PropKind::Chair, vec3(0., 0., 0.078))]);
        let mut p = cut(&f, false, seat);
        let mut body = body::Body::new(&f);
        body.seat = seat;
        let original = p.nodes.clone();
        xpbd::relax(
            &mut p.nodes,
            &p.faces,
            &p.seams,
            &p.spans,
            &body,
            f.garment,
            false,
        );
        let mut moved = 0;
        for (node, seed) in p.nodes.iter().zip(original) {
            assert!(node.p.is_finite() && node.p.y >= 0.);
            if seed.pinned {
                assert_eq!(node.p, seed.p);
            } else if node.p.distance(seed.p) > 0.003 {
                moved += 1;
            }
        }
        assert!(moved > p.nodes.len() / 4);
        for [hip, knee, ..] in LEGS {
            let center = f[hip].lerp(f[knee], 0.55);
            assert!(p.nodes.iter().any(|n| {
                let delta = n.p - center;
                delta.y > 0.065 && delta.with_y(0.).length() < 0.085
            }));
        }
    }

    #[test]
    fn uneven_dress_waist_is_watertight_and_seated_panels_keep_their_cut() {
        let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
        f.garment = Garment {
            kind: LongDress,
            pleats: 17,
            ..Garment::default()
        };
        let flat = cut(&f, true, None);
        f.set_pose(Pose::Sit, Gesture3::Cup);
        let seated = cut(&f, true, None);
        assert_eq!(flat.faces, seated.faces);
        let mut map: Vec<_> = (0..flat.nodes.len()).collect();
        for [a, b] in flat.seams {
            map[b] = a;
        }
        let mut edges = HashSet::new();
        for face in flat.faces {
            let [a, b, c] = face.map(|i| map[i]);
            for edge in [(a, b), (b, c), (c, a)] {
                assert!(edges.insert(edge));
            }
        }
        let boundary = edges
            .iter()
            .filter(|&&(a, b)| !edges.contains(&(b, a)))
            .count();
        assert_eq!(boundary, 40 + 24 + 24 + columns(17, 2));
        for (a, b) in flat.nodes.iter().zip(seated.nodes) {
            assert_eq!(a.rest, b.rest);
            assert!(b.p.is_finite());
        }
    }
}
