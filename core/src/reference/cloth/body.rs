//! Unilateral cloth contact in figure-local metres. The dimensions below
//! follow mesh::skin, including the changing aspect ratio of the limbs.
use super::*;
use Joint::*;

// Include room for chords between neighbouring particles cutting inside a
// curved section, as well as the thickness of the drawn cloth.
const GAP: f32 = 0.006;

#[derive(Clone, Copy)]
struct Ring {
    center: Vec3,
    x: Vec3,
    z: Vec3,
    axis: Vec3,
}

impl Ring {
    fn new(center: Vec3, x: Vec3, z: Vec3, rx: f32, rz: f32) -> Self {
        Self {
            center,
            x: x * (rx + GAP),
            z: z * (rz + GAP),
            axis: z.cross(x).try_normalize().unwrap_or(Vec3::Y),
        }
    }
    fn height(self, p: Vec3) -> f32 {
        (p - self.center).dot(self.axis)
    }
}

struct Sweep {
    min: Vec3,
    max: Vec3,
    rings: Vec<Ring>,
    caps: [f32; 2],
}

impl Sweep {
    fn new(rings: Vec<Ring>, caps: [f32; 2]) -> Self {
        let caps = caps.map(|v| v + GAP);
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for (i, r) in rings.iter().enumerate() {
            let mut extent = r.x.abs() + r.z.abs();
            if i == 0 {
                extent += r.axis.abs() * caps[0];
            }
            if i + 1 == rings.len() {
                extent += r.axis.abs() * caps[1];
            }
            min = min.min(r.center - extent);
            max = max.max(r.center + extent);
        }
        Self {
            min,
            max,
            rings,
            caps,
        }
    }

    fn gauge(&mut self, thickness: f32) {
        let extra = (thickness - 0.20) * 0.009;
        self.min -= Vec3::splat(extra.max(0.));
        self.max += Vec3::splat(extra.max(0.));
        for ring in &mut self.rings {
            ring.x += ring.x.normalize_or_zero() * extra;
            ring.z += ring.z.normalize_or_zero() * extra;
        }
        self.caps = self.caps.map(|r| r + extra);
    }
    #[inline]
    fn resolve(&self, p: &mut Vec3, prev: Vec3) {
        if p.cmplt(self.min).any() || p.cmpgt(self.max).any() {
            return;
        }
        let mut lo = 0;
        let mut hi = self.rings.len() - 1;
        let mut low = self.rings[lo];
        let mut high = self.rings[hi];
        let mut h0 = low.height(*p);
        let mut h1 = high.height(*p);
        // Hemispherical ends overlap at a joint, so a flexed elbow never
        // opens a gap on the outside or fills the entire inside of the bend.
        let (center, x, z, axial, mut d2) = if h0 < 0. || h1 > 0. {
            let (r, h, cap) = if h0 < 0. {
                (low, h0, self.caps[0])
            } else {
                (high, h1, self.caps[1])
            };
            if h.abs() >= cap {
                return;
            }
            (
                r.center,
                r.x,
                r.z,
                r.axis * (h / (cap * cap)),
                (h / cap).powi(2),
            )
        } else {
            // Signed distances bracket the particle even on a tilted pelvis.
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                let r = self.rings[mid];
                let h = r.height(*p);
                if h >= 0. {
                    lo = mid;
                    low = r;
                    h0 = h;
                } else {
                    hi = mid;
                    high = r;
                    h1 = h;
                }
            }
            let t = h0 / (h0 - h1).max(1e-7);
            (
                low.center.lerp(high.center, t),
                low.x.lerp(high.x, t),
                low.z.lerp(high.z, t),
                Vec3::ZERO,
                0.,
            )
        };
        let delta = *p - center;
        let ix = x / x.length_squared().max(1e-10);
        let iz = z / z.length_squared().max(1e-10);
        let u = delta.dot(ix);
        let v = delta.dot(iz);
        d2 += u * u + v * v;
        if d2 >= 1. {
            return;
        }
        if d2 < 1e-10 {
            *p = center + if (prev - center).dot(z) < 0. { -z } else { z };
            return;
        }
        let d = d2.sqrt();
        let mut gradient = ix * u + iz * v + axial;
        if h0 >= 0. && h1 <= 0. {
            // Orthogonal to the longitudinal tangent. This supplies the
            // upward reaction on shoulders and hips that holds up a garment.
            let tangent =
                high.center - low.center + ((high.x - low.x) * u + (high.z - low.z) * v) / d;
            let axis = z.cross(x);
            let span = axis.dot(tangent);
            if span > 1e-8 {
                gradient -= axis * (gradient.dot(tangent) / span);
            }
        }
        let inv = gradient.length().max(1e-6).recip();
        let n = gradient * inv;
        let depth = (1. - d) * d * inv;
        // Coulomb friction only during compression. Limit the tangential
        // correction so cloth can slide over a hip or leave the surface.
        let motion = *p - prev;
        let slip = motion - n * motion.dot(n);
        *p += n * depth - slip * (0.32 * depth / slip.length().max(1e-7)).min(1.);
    }
}

fn torso(f: &Figure) -> Sweep {
    let axis = f.axes();
    let (x, up, z) = (axis * Vec3::X, axis * Vec3::Y, axis * Vec3::Z);
    let hips = (f[HipL] - f[HipR]).try_normalize().unwrap_or(x);
    let profile = f.torso_profile();
    let mut stations = Vec::with_capacity(22);
    for (i, &row) in profile.iter().enumerate() {
        if f.style == ModelStyle::Anime && f.base == BodyBase::Female && (10..=12).contains(&i) {
            let (a, b, c, d, _) = profile[i - 1];
            stations.push((
                (a + row.0) * 0.5,
                (b + row.1) * 0.5,
                (c + row.2) * 0.5,
                (d + row.3) * 0.5,
                false,
            ));
        }
        stations.push(row);
    }
    let rings = stations
        .into_iter()
        .skip(2)
        .map(|(t, rx, rz, offset, _)| {
            let center = if t < 0. {
                f[Pelvis] + up * t
            } else if t < 0.343 {
                f[Pelvis].lerp(f[Chest], t / 0.343)
            } else {
                f[Chest].lerp(f[Neck], (t - 0.343) / 0.221)
            };
            let side = hips
                .lerp(x, (t / 0.206).clamp(0., 1.))
                .try_normalize()
                .unwrap_or(x);
            // A hand-moved hip can have a forward component. Keep the two
            // radial vectors orthogonal for the elliptical distance calculation.
            let side = (side - z * side.dot(z)).try_normalize().unwrap_or(x);
            // Enclose the relief of the pectorals, clavicle and shoulder
            // blades without widening the sides or lifting the waistband.
            let form = f.shape().taper();
            let peak = |centre: f32, span: f32| (1. - ((t - centre) / span).powi(2)).max(0.);
            let stylized = f.style == ModelStyle::Anime;
            let front = if stylized {
                (0.012 - 0.006 * form) * f.pectoral_weight() * peak(0.382 + 0.022 * form, 0.115)
                    + 0.003 * peak(0.488, 0.04)
                    + 0.003 * peak(0.122, 0.115)
            } else {
                (0.021 - 0.005 * form) * peak(0.39 + 0.016 * form, 0.084)
                    + (0.009 + 0.002 * form) * peak(0.488, 0.04)
                    + (0.006 + 0.003 * form) * peak(0.236, 0.167)
                    + 0.006 * peak(0.122, 0.115)
            };
            // Split the added depth between centre displacement and radius.
            // This leaves the back exactly in place; the final skin query
            // resolves individual contours on the forward half.
            let front = front + 1.065 * f.bust_relief(t, 0.47);
            let back = (if stylized { 0.005 } else { 0.014 }) * peak(0.408, 0.145);
            Ring::new(
                center + z * (offset + (front - back) * 0.5),
                side,
                z,
                rx,
                rz + (front + back) * 0.5,
            )
        })
        .collect();
    Sweep::new(rings, [0.033, 0.068])
}

// Coordinates along each chain use 0 at the socket, 1 at the bend and
// 2 at the wrist or ankle. The lower frame follows the shortest rotation
// of the upper bone, like the skin's transported elbow and knee sections.
type Profile = (f32, f32, f32, f32);
const ARM: &[Profile] = &[
    // The uppermost surface is bridged by the shoulder contact below.
    // Starting behind the socket would lift the sleeve above the acromion.
    (0.045, 0.060, 0.064, 0.),
    (0.11, 0.066, 0.071, -0.001),
    (0.264, 0.057, 0.061, -0.003),
    (0.469, 0.049, 0.057, 0.002),
    (0.685, 0.043, 0.051, 0.003),
    (0.856, 0.038, 0.041, 0.),
    (1., 0.04, 0.041, 0.),
    (1.13, 0.046, 0.045, 0.),
    (1.237, 0.048, 0.046, 0.),
    (1.394, 0.042, 0.041, 0.),
    (1.624, 0.034, 0.034, 0.),
    (1.809, 0.028, 0.031, 0.),
    (2., 0.026, 0.029, 0.),
];
const LEG: &[Profile] = &[
    (-0.119, 0.071, 0.085, -0.016),
    (0.012, 0.085, 0.102, -0.011),
    (0.171, 0.089, 0.107, -0.004),
    (0.34, 0.084, 0.099, 0.003),
    (0.53, 0.073, 0.087, 0.007),
    (0.746, 0.059, 0.072, 0.006),
    (0.865, 0.055, 0.064, 0.002),
    (1., 0.054, 0.062, 0.),
    (1.12, 0.056, 0.062, -0.004),
    (1.244, 0.062, 0.071, -0.014),
    (1.334, 0.061, 0.071, -0.016),
    (1.47, 0.054, 0.064, -0.017),
    (1.62, 0.043, 0.052, -0.012),
    (1.778, 0.033, 0.042, -0.006),
    (1.91, 0.032, 0.038, 0.),
    (2., 0.037, 0.038, 0.),
];

fn frame(axis: Vec3, front: Vec3) -> (Vec3, Vec3) {
    let x = axis
        .cross(front)
        .try_normalize()
        .unwrap_or_else(|| axis.any_orthonormal_vector());
    (x, x.cross(axis))
}

fn limb(f: &Figure, joints: [Joint; 4], leg: bool) -> [Sweep; 3] {
    let [a, b, c, tip] = joints.map(|j| f[j]);
    let front = f.axes() * Vec3::Z;
    let axis = (b - a).try_normalize().unwrap_or(Vec3::NEG_Y);
    let end = (c - b).try_normalize().unwrap_or(axis);
    let q = Quat::from_rotation_arc(axis, end);
    let (x, z) = frame(axis, front);
    let profile = if leg { LEG } else { ARM };
    let mid = profile.partition_point(|r| r.0 < 1.);
    let sections = |slice: &[Profile], x: Vec3, z: Vec3| {
        slice
            .iter()
            .map(|&(t, rx, rz, d)| {
                let p = if t < 1. {
                    a.lerp(b, t)
                } else {
                    b.lerp(c, t - 1.)
                };
                let w = f.limb_thickness(t, leg);
                let pad = if leg {
                    0.011 * (1. - ((t - 1.) / 0.42).abs()).max(0.)
                } else {
                    // Allow for the olecranon as the sleeve crosses the
                    // two independently swept segments of a bent arm.
                    0.003 * (1. - ((t - 1.) / 0.17).abs()).max(0.)
                };
                Ring::new(p + z * d, x, z, rx * w + pad, rz * w + pad)
            })
            .collect()
    };
    let joint = profile[mid].2 * f.limb_thickness(1., leg) + if leg { 0.011 } else { 0.003 };
    let upper = Sweep::new(
        sections(&profile[..=mid], x, z),
        [if leg { 0.04 } else { 0.036 }, joint],
    );
    let lower = Sweep::new(
        sections(&profile[mid..], q * x, q * z),
        [joint, if leg { 0.038 } else { 0.028 }],
    );
    let (x, z) = frame(
        (tip - c).try_normalize().unwrap_or(end),
        if leg { -end } else { front },
    );
    let extremity = if leg {
        Sweep::new(
            vec![
                Ring::new(c - z * 0.026, x, z, 0.039, 0.051),
                Ring::new(c.lerp(tip, 0.42) - z * 0.011, x, z, 0.042, 0.038),
                Ring::new(c.lerp(tip, 0.87) - z * 0.005, x, z, 0.05, 0.033),
            ],
            [0.056, 0.054],
        )
    } else {
        Sweep::new(
            vec![
                Ring::new(c, x, z, 0.028, 0.028),
                Ring::new(c.lerp(tip, 0.8), x, z, 0.023, 0.042),
            ],
            [0.028, 0.065],
        )
    };
    [upper, lower, extremity]
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Seat {
    centre: Vec3,
    rotation: Quat,
    deck: Board,
    back: Board,
}

// Rounded offset of a solid board. The radius includes the cloth clearance;
// the planar faces stay at the actual wood surfaces plus that clearance.
#[derive(Clone, Copy, PartialEq)]
struct Board {
    center: Vec3,
    core: Vec3,
    radius: f32,
    // Thickness axis of the seat plank or the vertical backrest.
    axis: usize,
}
impl Board {
    fn new(center: Vec3, half_size: Vec3, axis: usize, gap: f32) -> Self {
        let bevel = (half_size.min_element() * 0.4).min(0.006);
        Self {
            center,
            core: half_size - Vec3::splat(bevel),
            radius: bevel + gap,
            axis,
        }
    }

    fn project(self, p: &mut Vec3, prev: Vec3) {
        let local = *p - self.center;
        let from = prev - self.center;
        let axis = self.axis;
        let half = self.core[axis] + self.radius;
        let limit = self.core + Vec3::splat(self.radius);
        if local.abs().min(from.abs()).cmpgt(limit).any() && local.signum() == from.signum() {
            return;
        }

        // Recover a point that crossed the thickness in one step. Only a
        // trace across the board interior counts, not a fall past its edge.
        let signed = from[axis].signum();
        let was_outside = from[axis].abs() >= half - 0.00001;
        let crossed = was_outside && local[axis] * signed < 0.;
        let mut penetration = 0.;
        let mut normal = Vec3::ZERO;
        if crossed {
            let t = from[axis] / (from[axis] - local[axis]);
            let intersection = from.lerp(local, t).abs();
            let mut within = local.abs();
            within[axis] = 0.;
            if intersection.cmple(self.core).all() && within.cmple(self.core).all() {
                normal[axis] = signed;
                penetration = half - local[axis] * signed;
            }
        }
        if penetration == 0. {
            if local.abs().cmpge(limit).any() {
                return;
            }
            let delta = local - local.clamp(-self.core, self.core);
            let d2 = delta.length_squared();
            if d2 >= self.radius * self.radius {
                return;
            }
            if d2 > 1e-14 {
                let distance = d2.sqrt();
                normal = delta / distance;
                penetration = self.radius - distance;
            } else {
                // Interior starts can occur at a folded thigh. Slide out
                // through the nearest face instead of lifting the whole hem.
                let left = self.core - local.abs();
                let i = if left.x < left.y.min(left.z) {
                    0
                } else if left.y < left.z {
                    1
                } else {
                    2
                };
                normal[i] = if local[i] == 0. {
                    from[i].signum()
                } else {
                    local[i].signum()
                };
                penetration = left[i] + self.radius;
            }
        }
        let motion = *p - prev;
        let slide = motion - normal * motion.dot(normal);
        let friction = slide.clamp_length_max(0.29 * penetration);
        *p += normal * penetration - friction;
    }
}
impl Seat {
    /// Physical top centre and front edge centre, before the fabric gap.
    pub(super) fn support(self) -> (Vec3, Vec3) {
        let bevel = -self.deck.center.y - self.deck.core.y;
        let front = self.rotation * Vec3::Z * (self.deck.core.z + bevel);
        (self.centre, self.centre + front)
    }

    pub fn nearest(f: &Figure, props: &[Prop]) -> Option<Self> {
        props
            .iter()
            .filter(|p| p.asset.is_none() && matches!(p.kind, PropKind::Chair | PropKind::Bench))
            .filter_map(|p| {
                let q = Quat::from_rotation_y(p.yaw.to_radians())
                    * Quat::from_rotation_x(p.pitch.to_radians())
                    * Quat::from_rotation_z(p.roll.to_radians());
                let centre = f.local(p.position + q * Vec3::Y * (0.425 * p.scale.y));
                let rotation = Quat::from_rotation_y(-f.yaw.to_radians()) * q;
                let extent = if p.kind == PropKind::Chair {
                    0.2465
                } else {
                    // mesh::Sculpt uses a 2.28 m bench; 1.34 m is the table.
                    1.14
                };
                let scale = p.scale / f.scale;
                let extents = vec3(extent, 0.023, 0.236) * scale;
                let gap = 0.004 + 0.005 * f.garment.thickness;
                // Fabric spans the narrow slat gaps. Keep the space below
                // the seat and between seat and backrest completely open.
                let deck = Board::new(-Vec3::Y * extents.y, extents, 1, gap);
                let back = Board::new(
                    vec3(0., 0.286, -0.241) * scale,
                    vec3(extent, 0.155, 0.0205) * scale,
                    2,
                    gap,
                );
                let hip = rotation.conjugate() * (f[Pelvis] - centre);
                (hip.x.abs() < extents.x + 0.12
                    && hip.z.abs() < extents.z + 0.12
                    && hip.y.abs() < 0.26)
                    .then_some(Self {
                        centre,
                        rotation,
                        deck,
                        back,
                    })
            })
            .min_by(|a, b| {
                a.centre
                    .distance_squared(f[Pelvis])
                    .total_cmp(&b.centre.distance_squared(f[Pelvis]))
            })
    }
    fn resolve(self, p: &mut Vec3, prev: Vec3) {
        let local = self.rotation.conjugate();
        let start = local * (*p - self.centre);
        let before = local * (prev - self.centre);
        let mut corrected = start;
        self.deck.project(&mut corrected, before);
        self.back.project(&mut corrected, before);
        *p += self.rotation * (corrected - start);
    }
}

// The front panel is threaded between the chest and crossed arms. A
// conventional nearest-point projection changes side at the medial axis
// of a wrist. Instead, intersect the front ray with the near side of the
// forearm and palm envelopes. This leaves tangential motion unrestricted.
struct FoldContact {
    front: Vec3,
    spans: [[(Vec3, f32); 4]; 2],
}
impl FoldContact {
    fn new(f: &Figure) -> Self {
        let gap = GAP + 0.009 * (f.garment.thickness - 0.2);
        Self {
            front: f.axes() * Vec3::Z,
            spans: ARMS.map(|joints| {
                let [_, e, w, h] = joints.map(|j| f[j]);
                [
                    (e, 0.044 * f.limb_thickness(1., false) + gap),
                    (e.lerp(w, 0.24), 0.048 * f.limb_thickness(1.24, false) + gap),
                    (w, 0.029 + gap),
                    (h, 0.033 + gap),
                ]
            }),
        }
    }

    fn beneath(&self, p: &mut Vec3) {
        for arm in &self.spans {
            for segment in arm.windows(2) {
                let [(a, ra), (b, rb)] = [segment[0], segment[1]];
                let span = (b - a).reject_from_normalized(self.front);
                let t = ((*p - a).dot(span) / span.length_squared().max(1e-7)).clamp(0., 1.);
                let offset = *p - a.lerp(b, t);
                let depth = offset.dot(self.front);
                let radius = ra + (rb - ra) * t;
                if depth <= -radius || depth > radius + 0.014 {
                    continue;
                }
                let remaining =
                    radius * radius - offset.reject_from_normalized(self.front).length_squared();
                if remaining > 0. {
                    *p -= self.front * (depth + remaining.sqrt()).max(0.);
                }
            }
        }
    }
}

pub(super) struct Body {
    pub seat: Option<Seat>,
    torso: Sweep,
    shoulders: [Sweep; 2],
    glutes: [Sweep; 2],
    arms: [[Sweep; 3]; 2],
    fold: Option<FoldContact>,
    legs: [[Sweep; 3]; 2],
}

impl Body {
    pub fn new(f: &Figure) -> Self {
        let mut body = Self {
            seat: None,
            torso: torso(f),
            glutes: [HipR, HipL].map(|hip| {
                let q = f.axes();
                let x = q * Vec3::X;
                let z = q * Vec3::Z;
                let y = q * Vec3::Y;
                let w = f.torso_profile()[4].2 / 0.117;
                let root = f[hip].lerp(f[Pelvis], 0.18);
                Sweep::new(
                    vec![
                        Ring::new(root - y * 0.046 - z * 0.047 * w, x, z, 0.074 * w, 0.088 * w),
                        Ring::new(root + y * 0.011 - z * 0.049 * w, x, z, 0.077 * w, 0.083 * w),
                    ],
                    [0.054, 0.076],
                )
            }),
            // Fill the deltoid bridge, including the joined skin between
            // the moving arm socket and the side of the pectoral.
            shoulders: [0, 1].map(|i| {
                let side = f.axes() * Vec3::X * if i == 0 { -1. } else { 1. };
                let [a, b, ..] = ARMS[i].map(|j| f[j]);
                let origin = f[Chest].lerp(f[Neck], 0.49) + side * (f.torso_profile()[11].1 * 0.54);
                let end = a.lerp(b, 0.12);
                let (x, z) = frame(
                    (end - origin).try_normalize().unwrap_or(side),
                    f.axes() * Vec3::Z,
                );
                let depth = f.build.sqrt();
                let width = f.limb_thickness(0.15, false);
                Sweep::new(
                    vec![
                        Ring::new(origin, x, z, 0.064 * depth, 0.095 * depth),
                        Ring::new(origin.lerp(end, 0.62), x, z, 0.056 * width, 0.093 * width),
                        Ring::new(end, x, z, 0.048 * width, 0.074 * width),
                    ],
                    [0.033, 0.042],
                )
            }),
            arms: ARMS.map(|j| limb(f, j, false)),
            fold: (f.gesture == Gesture3::Fold).then(|| FoldContact::new(f)),
            legs: LEGS.map(|j| limb(f, j, true)),
        };
        body.torso.gauge(f.garment.thickness);
        for s in body
            .legs
            .iter_mut()
            .chain(&mut body.arms)
            .flatten()
            .chain(&mut body.shoulders)
            .chain(&mut body.glutes)
        {
            s.gauge(f.garment.thickness);
        }
        body
    }

    pub fn project(&self, p: &mut Vec3, prev: Vec3, part: Part) {
        // The order chooses the support in a closed pinch where two skin
        // surfaces overlap. Preserve a sleeve on its arm, a bodice against
        // the ribs and a seated skirt on top of the thighs.
        let sleeve = if let Part::Sleeve(i) = part {
            Some(i)
        } else {
            None
        };
        if let Some(fold) = &self.fold
            && part == Part::Bodice
        {
            for arm in &self.arms {
                arm[0].resolve(p, prev);
            }
            fold.beneath(p);
        } else {
            for (i, arm) in self.arms.iter().enumerate() {
                if sleeve != Some(i) {
                    for surface in arm {
                        surface.resolve(p, prev);
                    }
                }
            }
        }
        let trouser = if let Part::Trouser(i) = part {
            Some(i)
        } else {
            None
        };
        let lower = matches!(part, Part::Skirt | Part::Trouser(_));
        if lower {
            self.torso.resolve(p, prev);
        }
        for (i, leg) in self.legs.iter().enumerate() {
            if trouser == Some(i) {
                continue;
            }
            for surface in leg {
                surface.resolve(p, prev);
            }
        }
        if lower || matches!(part, Part::Cape | Part::Bodice) {
            for seat in &self.glutes {
                seat.resolve(p, prev);
            }
        }
        if !lower {
            self.torso.resolve(p, prev);
            for shoulder in &self.shoulders {
                shoulder.resolve(p, prev);
            }
        }
        if let Some(i) = sleeve {
            for surface in &self.arms[i] {
                surface.resolve(p, prev);
            }
        }
        // In a squat or a crossed-leg pose contact on the opposite side
        // must not turn an inseam through its own thigh or shin.
        if let Some(i) = trouser {
            for surface in &self.legs[i] {
                surface.resolve(p, prev);
            }
        }
        if let Some(seat) = self.seat {
            seat.resolve(p, prev);
        }
    }

    // In an impossible pinch prefer the supporting chest to further
    // projection around the far side of a wrist.
    pub(super) fn under_fold(&self, p: &mut Vec3) {
        if let Some(fold) = &self.fold {
            let before = *p;
            fold.beneath(p);
            if *p != before {
                let prev = *p;
                self.torso.resolve(p, prev);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_forearms_and_palms_cannot_flip_the_front_panel_outward() {
        for pose in [Pose::Stand, Pose::Lean] {
            for base in BodyBase::ALL {
                let mut f = Figure::new(pose, Gesture3::Fold);
                f.set_shape(base.shape());
                f.garment.kind = GarmentKind::LongSleeve;
                let body = Body::new(&f);
                let fold = body.fold.as_ref().unwrap();
                for arm in &fold.spans {
                    for segment in arm.windows(2) {
                        let centre = segment[0].0.lerp(segment[1].0, 0.5);
                        // A collision step has pushed the cloth just past
                        // the centreline. It must return to the chest side.
                        let mut p = centre + fold.front * 0.004;
                        fold.beneath(&mut p);
                        assert!((centre - p).dot(fold.front) > 0.025);
                        let clear = centre - fold.front * 0.16;
                        let mut free = clear;
                        fold.beneath(&mut free);
                        assert_eq!(clear, free);
                    }
                }
                let crossing = f[ElbowR].lerp(f[WristR], 0.72);
                let mut p = crossing + fold.front * 0.003;
                body.project(&mut p, crossing - fold.front * 0.035, Part::Bodice);
                assert!((crossing - p).dot(fold.front) > 0.018);
            }
        }
    }

    #[test]
    fn chest_contact_expands_forward_only_on_the_female_base() {
        for style in [ModelStyle::Natural, ModelStyle::Anime] {
            for base in BodyBase::ALL {
                let mut f = Figure::new(Pose::Lean, Gesture3::Hips);
                f.set_shape(base.shape());
                f.style = style;
                let station = |figure: &Figure| torso(figure).rings[9];
                f.bust = 0.;
                let flat = station(&f);
                f.bust = 1.;
                let full = station(&f);
                assert!((flat.center - flat.z).distance(full.center - full.z) < 1e-6);
                let dx = ((full.center + full.z) - (flat.center + flat.z)).dot(f.axes() * Vec3::Z);
                if base == BodyBase::Female {
                    assert!(dx > 0.035);
                } else {
                    assert!(dx.abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn seat_contacts_are_local_to_the_seated_rig() {
        let mut f = Figure::new(Pose::Sit, Gesture3::Cup);
        f.position = vec3(1.5, 0., -1.);
        f.yaw = 63.;
        f.scale = 1.4;
        let mut p = Prop::new(PropKind::Chair, f.world(vec3(0., 0., 0.078)));
        p.yaw = f.yaw;
        p.scale = Vec3::splat(f.scale);
        let s = Seat::nearest(&f, &[p.clone()]).unwrap();
        let (center, edge) = s.support();
        assert!(center.distance(vec3(0., 0.425, 0.078)) < 1e-5);
        assert!(edge.distance(vec3(0., 0.425, 0.314)) < 1e-5);
        let mut inside = vec3(0., 0.41, 0.1);
        let before = inside;
        s.resolve(&mut inside, before);
        assert!((inside.y - 0.43).abs() < 1e-5);
        let mut edge = vec3(0.24, 0.391, 0.11);
        let before = edge;
        s.resolve(&mut edge, before);
        assert!(edge.x > 0.2465);
        p.position.x += 5.;
        assert!(Seat::nearest(&f, &[p]).is_none());
    }

    #[test]
    fn both_ends_of_a_rotated_bench_support_seated_skirts() {
        let mut bench = Prop::new(PropKind::Bench, vec3(-0.8, 0., 1.3));
        bench.yaw = 38.;
        bench.scale.x = 1.25;
        let rotation = Quat::from_rotation_y(bench.yaw.to_radians());
        for sign in [-1., 1.] {
            let mut f = Figure::new(Pose::Sit, Gesture3::Cup);
            f.yaw = bench.yaw;
            let place = |x| bench.position + rotation * vec3(sign * x * bench.scale.x, 0., -0.078);
            f.position = place(1.03);
            let props = std::slice::from_ref(&bench);
            let seat = Seat::nearest(&f, props).expect("seated within the last 11 cm");
            let mut lap = vec3(0., 0.41, 0.09);
            let before = lap;
            seat.resolve(&mut lap, before);
            assert!((lap.y - 0.43).abs() < 1e-5, "end {sign}: {lap:?}");
            let outside = vec3(sign * 0.17, 0.41, 0.09);
            let mut hanging = outside;
            let before = hanging;
            seat.resolve(&mut hanging, before);
            assert_eq!(hanging, outside);
            f.position = place(1.32);
            assert!(Seat::nearest(&f, props).is_none());
        }
    }

    #[test]
    fn chair_edges_allow_hanging_while_solid_faces_stop_crossings() {
        let f = Figure::new(Pose::Sit, Gesture3::Cup);
        let seat = Seat::nearest(&f, &[Prop::new(PropKind::Chair, Vec3::ZERO)]).unwrap();
        let resolve = |before: Vec3, mut current: Vec3| {
            seat.resolve(&mut current, before);
            current
        };
        let top = resolve(vec3(0., 0.45, 0.), vec3(0., 0.33, 0.));
        assert!((top.y - 0.43).abs() < 1e-5);
        let under = resolve(vec3(0., 0.33, 0.), vec3(0., 0.45, 0.));
        assert!((under.y - 0.374).abs() < 1e-5);
        for point in [
            vec3(0., 0.31, 0.1),
            vec3(0., 0.39, 0.252),
            vec3(0., 0.49, -0.241),
        ] {
            assert_eq!(resolve(point, point), point);
        }
        let falling = vec3(0., 0.312, 0.255);
        assert_eq!(resolve(vec3(0., 0.45, 0.25), falling), falling);
        let corner = vec3(0., 0.423, 0.234);
        let rounded = resolve(corner, corner);
        assert!(rounded.y > corner.y && rounded.z > corner.z && rounded.y < 0.43);
        let back = resolve(vec3(0., 0.68, -0.17), vec3(0., 0.68, -0.29));
        assert!((back.z + 0.2155).abs() < 1e-5);
        let behind = resolve(vec3(0., 0.68, -0.32), vec3(0., 0.68, -0.19));
        assert!((behind.z + 0.2665).abs() < 1e-5);
    }

    #[test]
    fn seat_friction_is_limited_by_compression() {
        let f = Figure::new(Pose::Sit, Gesture3::Cup);
        let seat = Seat::nearest(&f, &[Prop::new(PropKind::Bench, Vec3::ZERO)]).unwrap();
        let before = vec3(0., 0.43, 0.);
        let mut next = vec3(0.04, 0.42, 0.);
        seat.resolve(&mut next, before);
        assert!((next.x - 0.0371).abs() < 1e-5);
        let mut free = vec3(0.04, 0.47, 0.);
        seat.resolve(&mut free, before);
        assert_eq!(free, vec3(0.04, 0.47, 0.));
    }

    #[test]
    fn friction_slows_sliding_only_during_contact() {
        let cylinder = Sweep::new(
            [0., 1.]
                .map(|y| Ring::new(Vec3::Y * y, Vec3::X, Vec3::Z, 0.1, 0.06))
                .to_vec(),
            [0.08; 2],
        );
        let prev = vec3(0., 0.55, 0.066);
        let mut p = vec3(0., 0.5, 0.061);
        cylinder.resolve(&mut p, prev);
        assert!((p.z - 0.066).abs() < 1e-5);
        assert!(p.y > 0.5 && p.y < 0.503);
        let loose = vec3(0., 0.45, 0.07);
        let mut next = loose;
        cylinder.resolve(&mut next, p);
        assert_eq!(next, loose);
    }

    #[test]
    fn seated_skirt_clears_the_thigh_across_builds() {
        for build in [0.7, 1., 1.5] {
            let mut f = Figure::new(Pose::Sit, Gesture3::Raise);
            f.build = build;
            let body = Body::new(&f);
            let origin = f[HipL].lerp(f[KneeL], 0.34);
            let axis = (f[KneeL] - f[HipL]).normalize();
            let (_, z) = frame(axis, f.axes() * Vec3::Z);
            let up = if z.y > 0. { z } else { -z };
            let skin = origin + z * 0.003 + up * (0.099 * build);
            let mut p = skin;
            body.project(&mut p, skin, Part::Skirt);
            assert!(
                (p - skin).dot(up) > 0.003,
                "build {build}: {skin:?} -> {p:?}"
            );
        }
    }

    #[test]
    fn elbow_caps_support_the_outside_of_a_fold() {
        let f = Figure::new(Pose::Stand, Gesture3::Fold);
        let body = Body::new(&f);
        let a = (f[ElbowR] - f[ShoulderR]).normalize();
        let b = (f[WristR] - f[ElbowR]).normalize();
        let outside = (a - b).normalize();
        let prev = f[ElbowR] + outside * 0.047;
        let mut p = f[ElbowR] + outside * 0.035;
        body.project(&mut p, prev, Part::Sleeve(0));
        assert!((p - f[ElbowR]).dot(outside) > 0.044);
    }

    #[test]
    fn elbow_contacts_clear_the_rendered_skin_at_different_flexion_angles() {
        // Intersect the ray from the joint with the actual triangulated
        // sleeve support. This check is independent of the sweep profiles.
        let distance = |origin: Vec3, dir: Vec3, [a, b, c]: [Vec3; 3]| {
            let e = b - a;
            let g = c - a;
            let p = dir.cross(g);
            let det = e.dot(p);
            if det.abs() < 1e-11 {
                return None;
            }
            let t = origin - a;
            let q = t.cross(e);
            let u = t.dot(p) / det;
            let v = dir.dot(q) / det;
            let d = g.dot(q) / det;
            (u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 && d > 0.).then_some(d)
        };
        for base in BodyBase::ALL {
            for gesture in [Gesture3::Relax, Gesture3::Cup, Gesture3::Fold] {
                let mut f = Figure::new(Pose::Stand, gesture);
                f.set_shape(base.shape());
                let body = Body::new(&f);
                let (points, faces, body_count) = crate::reference::mesh::collision_surface(&f);
                for (i, joints) in ARMS.into_iter().enumerate() {
                    let [a, b, c, _] = joints.map(|j| f[j]);
                    let upper = (b - a).normalize();
                    let lower = (c - b).normalize();
                    let outside = (upper - lower).normalize();
                    let skin = faces[..body_count]
                        .iter()
                        .filter_map(|tri| distance(b, outside, tri.map(|idx| points[idx])))
                        .min_by(f32::total_cmp)
                        .expect("joint ray must meet the arm surface");
                    let mut contact = b + outside * skin;
                    body.project(&mut contact, b + outside * (skin + 0.012), Part::Sleeve(i));
                    let clearance = (contact - b).dot(outside) - skin;
                    let angle = upper.dot(lower).clamp(-1., 1.).acos().to_degrees();
                    eprintln!(
                        "{base:?} {gesture:?} arm {i} flexion {angle:.1}° skin {:.2}mm clearance {:.2}mm",
                        skin * 1000.,
                        clearance * 1000.
                    );
                    assert!(
                        clearance >= 0.004,
                        "{base:?} {gesture:?} arm {i}: clearance {clearance}"
                    );
                }
            }
        }
    }
}
