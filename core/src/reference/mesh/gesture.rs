//! Plain studio guides aligned with the grip. No pose-specific imported art.
use super::*;

pub(super) fn grip(f: &Figure, i: usize) -> (Vec3, Vec3, Vec3) {
    let [_, _, wrist, palm] = ARMS[i].map(|j| f[j]);
    let along = (palm - wrist).try_normalize().unwrap_or(Vec3::Z);
    let basis = f.axes();
    let cut = f.gesture == Gesture3::DrawCut;
    let towards = if cut {
        if i == 0 {
            vec3(-1., 0.47, 0.038)
        } else {
            vec3(-0.785, 0.34, 0.58)
        }
    } else {
        Vec3::Y
    };
    let shaft = (basis * towards)
        .reject_from_normalized(along)
        .try_normalize()
        .unwrap_or_else(|| along.any_orthonormal_vector());
    let mut inward = shaft.cross(along);
    let want = if cut && i == 0 {
        -(basis * Vec3::Y)
    } else {
        (basis * Vec3::X) * if i == 0 { 1. } else { -1. }
    };
    if inward.dot(want) < 0. {
        inward = -inward;
    }
    (wrist.lerp(palm, 0.74) + inward * 0.025, shaft, inward)
}
pub(in crate::reference) fn ends(f: &Figure) -> [Vec3; 2] {
    let (a, axis, _) = grip(f, 0);
    let (b, back, _) = grip(f, 1);
    [f.world(a + axis * 0.854), f.world(b - back * 0.742)]
}

impl Sculpt {
    pub(super) fn action_hand(&mut self, f: &Figure, i: usize) {
        let [_, _, wrist, palm] = ARMS[i].map(|j| f[j]);
        let (centre, dir, inward) = grip(f, i);
        self.closed_hand(wrist, palm, dir, inward);
        if f.gesture != Gesture3::DrawCut {
            return;
        }
        let at = |t: f32| centre + dir * t;
        if i == 1 {
            self.rod(at(-0.742), at(0.056), 0.016, [64, 81, 100]);
            self.rod(at(0.043), at(0.074), 0.021, [167, 145, 113]);
            self.rod(at(-0.747), at(-0.72), 0.019, [104, 116, 131]);
            return;
        }
        self.rod(at(-0.194), at(0.078), 0.014, [72, 89, 108]);
        self.rod(at(-0.201), at(-0.181), 0.016, [175, 159, 132]);
        self.loft(
            at(0.071),
            at(0.083),
            dir.any_orthonormal_vector(),
            &[
                (0., 0., 0., 0.),
                (0.03, 0.046, 0.046, 0.),
                (0.97, 0.046, 0.046, 0.),
                (1., 0., 0., 0.),
            ],
            [145, 123, 93],
            if self.detail { 24 } else { 12 },
        );
        let up = (f.axes() * Vec3::Y)
            .reject_from_normalized(dir)
            .try_normalize()
            .unwrap_or(inward);
        let normal = dir.cross(up).normalize_or_zero();
        let mut last = None::<[Vertex; 4]>;
        for k in 0..=14 {
            let t = k as f32 / 14.;
            let p = at(0.081 + t * 0.772) + up * (0.027 * t * t);
            let width = if k == 14 { 0.0008 } else { 0.0175 - 0.006 * t };
            let depth = 0.0043 * (1. - 0.6 * t);
            let ring = [
                self.vertex(p + width * up, up),
                self.vertex(p + depth * normal, normal),
                self.vertex(p - width * up, -up),
                self.vertex(p - depth * normal, -normal),
            ];
            if let Some(prev) = last {
                for j in 0..4 {
                    let m = (j + 1) % 4;
                    self.quad(
                        [prev[j], prev[m], ring[m], ring[j]],
                        if j == 1 || j == 2 {
                            [221, 231, 239]
                        } else {
                            [162, 187, 205]
                        },
                    );
                }
            }
            last = Some(ring);
        }
    }
}
