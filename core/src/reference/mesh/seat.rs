//! Disposable support geometry for a seated figure. All coordinates here
//! are in the same world as the ground plane. No synthetic prop is saved.
use super::*;

const TOP: Rgb = [147, 155, 166];

struct SeatBlock {
    center: Vec3, // top centre
    rotation: Quat,
    half: f32,
}

// Clip just the triangles crossing the support footprint. The lowest
// vertex of the clipped polygon may be on an edge of the seat.
fn underside(tri: [Vec3; 3], half: f32) -> Option<f32> {
    let mut polygon = [Vec3::ZERO; 8];
    polygon[..3].copy_from_slice(&tri);
    let mut n = 3;
    for axis in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        let mut out = [Vec3::ZERO; 8];
        let mut next = 0;
        let mut a = polygon[n - 1];
        let mut da = a.dot(axis) - half;
        for &b in &polygon[..n] {
            let db = b.dot(axis) - half;
            if (da > 0.) != (db > 0.) {
                out[next] = a.lerp(b, da / (da - db));
                next += 1;
            }
            if db <= 0. {
                out[next] = b;
                next += 1;
            }
            a = b;
            da = db;
        }
        if next == 0 {
            return None;
        }
        n = next;
        polygon = out;
    }
    Some(
        polygon[..n]
            .iter()
            .map(|p| p.y)
            .fold(f32::INFINITY, f32::min),
    )
}

impl SeatBlock {
    fn fit(f: &Figure, skin: &[Face]) -> Option<Self> {
        let unit = f.scale;
        let [left, right, pelvis] = [HipL, HipR, Pelvis].map(|j| f.world(f[j]));
        let hip = (left + right) * 0.5;
        let origin = hip.lerp(pelvis, 0.35);
        // Let the seat follow a manually rotated pelvis, independently of
        // chest bends. Ignore roll to keep the lower face level.
        let lateral = (left - right)
            .with_y(0.)
            .try_normalize()
            .unwrap_or_else(|| Quat::from_rotation_y(f.yaw.to_radians()) * Vec3::X);
        let forward = lateral.cross(Vec3::Y);
        let rotation = Quat::from_rotation_y(forward.x.atan2(forward.z));
        let half = (0.5 * (left - right).dot(lateral)
            + unit * (0.10 * f.limb_thickness(0.17, true) + 0.036))
            .clamp(0.19 * unit, 0.31 * unit);
        let mut front = half + 0.044 * unit;
        for [_, knee, ankle, toe] in LEGS {
            // The entire lower leg lies in the convex hull of its padded
            // endpoints. Move the square backwards for a tucked ankle.
            for (j, pad) in [(knee, 0.084), (ankle, 0.085), (toe, 0.062)] {
                let clearance = pad * unit * f.limb_thickness(1.1, true).max(1.);
                front = front.min((f.world(f[j]) - origin).dot(forward) - clearance);
            }
        }
        if front < 0.055 * unit {
            return None;
        }
        let mut center = origin + forward * (front - half);
        let inv = rotation.conjugate();
        let mut low = 0_f32;
        for face in skin {
            if face.color != PORCELAIN || face.verts.iter().all(|v| v.point.y >= origin.y + low) {
                continue;
            }
            let tri = face.verts.map(|v| inv * (v.point - center));
            if let Some(bottom) = underside(tri, half) {
                low = low.min(bottom);
            }
        }
        center.y += low;
        // Reject ground sitting, collapsed rigs and points far below the
        // pelvis (e.g. a leg folded back below the hip).
        if center.y < 0.115 * unit || low >= -0.025 * unit || low < -0.245 * unit {
            return None;
        }
        // Keep the forward edge clear of the shins when the footprint
        // changes. A tall figure must not push the cube into a bent calf.
        let half = center.y * 0.5;
        center +=
            forward * (front.min(half + 0.044 * unit) - half - (center - origin).dot(forward));
        Some(Self {
            center,
            rotation,
            half,
        })
    }

    fn supported(&self, p: &Prop, f: &Figure) -> bool {
        let (width, top, depth) = match p.kind {
            PropKind::Chair => (0.2465, 0.425, 0.241),
            PropKind::Bench => (1.14, 0.425, 0.241),
            PropKind::Box => (0.3, 0.6, 0.3),
            PropKind::Platform => (0.95, 0.184, 0.78),
            _ => return false,
        };
        if p.asset.is_some() {
            return false;
        }
        let rotation = Quat::from_rotation_y(p.yaw.to_radians())
            * Quat::from_rotation_x(p.pitch.to_radians())
            * Quat::from_rotation_z(p.roll.to_radians());
        let contact = f.world(f[Pelvis]).with_y(self.center.y);
        let local = rotation.conjugate() * (contact - p.position);
        local.x.abs() <= width * p.scale.x
            && local.z.abs() <= depth * p.scale.z
            && (local.y - top * p.scale.y).abs() < 0.085 * f.scale.max(1.)
    }
}

impl Sculpt {
    pub(super) fn seat_guide(&mut self, f: &Figure, skin: std::ops::Range<usize>, props: &[Prop]) {
        let Some(cube) = SeatBlock::fit(f, &self.faces[skin]) else {
            return;
        };
        if props.iter().any(|p| cube.supported(p, f)) {
            return;
        }
        let old = (self.offset, self.orientation, self.scale);
        self.offset = cube.center.with_y(0.);
        self.orientation = cube.rotation;
        self.scale = Vec3::ONE;
        let height = cube.center.y;
        // One cube only. Its edge equals the measured seating height.
        self.solid(Vec3::Y * (height * 0.5), Vec3::splat(cube.half * 2.), TOP);
        (self.offset, self.orientation, self.scale) = old;
    }
}
