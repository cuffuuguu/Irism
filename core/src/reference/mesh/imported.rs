//! Position an embedded mesh in its proxy's local frame. The scene still
//! owns the orientation, scale, tint and attachment to a hand or the floor.
use super::*;

impl Sculpt {
    pub(super) fn imported(&mut self, asset: &MeshAsset, kind: PropKind, color: Rgb) {
        use PropKind::*;
        if !asset.valid() {
            return;
        }
        // Centre and overall dimensions of the untransformed proxies.
        let (mut center, size) = match kind {
            Box => (vec3(0., 0.3, 0.), Vec3::splat(0.6)),
            Sphere => (vec3(0., 0.328, 0.), Vec3::splat(0.656)),
            Cylinder => (vec3(0., 0.3615, 0.), vec3(0.516, 0.723, 0.516)),
            Plane => (vec3(0., -0.012, 0.), vec3(2., 0.024, 2.)),
            Platform => (vec3(0., 0.092, 0.), vec3(1.9, 0.184, 1.56)),
            Wall => (vec3(0., 1.23, 0.), vec3(2.49, 2.46, 0.09)),
            Chair | Bench => (
                vec3(0., 0.433, -0.035),
                vec3(if kind == Chair { 0.493 } else { 2.28 }, 0.866, 0.553),
            ),
            Table => (vec3(0., 0.376, 0.), vec3(1.34, 0.752, 0.711)),
            Shelter => (vec3(-0.138, 1.143, 0.), vec3(3.616, 2.286, 1.426)),
            Window => (vec3(0., 0.99, 0.024), vec3(1.733, 1.95, 0.241)),
            Steps => (vec3(0., 0.498, -0.936), vec3(1.42, 0.996, 1.872)),
            Cup => (vec3(0., -0.001, 0.), vec3(0.106, 0.13, 0.106)),
            Book => (vec3(-0.003, 0., 0.), vec3(0.244, 0.241, 0.038)),
            Umbrella => (vec3(0., 0.3085, 0.), vec3(1.27, 0.963, 1.27)),
        };
        let mut extent = Vec3::ZERO;
        let mut points: Vec<_> = (0..asset.points.len())
            .map(|i| {
                let p = asset.point(i as u16);
                extent = extent.max(p.abs());
                p
            })
            .collect();
        // A fresh free-standing object uses the box slot. Keep its aspect
        // ratio and rest its bottom at the base, even for flat meshes.
        let fit = if kind == Box {
            center.y *= extent.y;
            size * 0.5
        } else {
            size * 0.5 / extent.max(Vec3::splat(1. / 32767.))
        };
        for p in &mut points {
            *p = self.offset + self.orientation * (self.scale * (center + *p * fit));
        }
        self.faces.reserve(asset.triangles.len());
        for f in &asset.triangles {
            let [a, b, c] = f.map(|i| points[i as usize]);
            let Some(normal) = (b - a).cross(c - a).try_normalize() else {
                continue;
            };
            self.faces.push(Face {
                verts: [a, b, c].map(|point| Vertex { point, normal }),
                color,
            });
        }
    }
}
