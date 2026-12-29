//! A visible-surface quadrature for directional relighting. All samples
//! refer to actual covered pixel centres in the common atlas rasterizer.
use super::*;

fn sign(x: f32) -> f32 {
    if x < 0. { -1. } else { 1. }
}

fn oct(n: Vec3) -> (i8, i8) {
    let q = n / (n.x.abs() + n.y.abs() + n.z.abs());
    let (x, y) = if q.z < 0. {
        ((1. - q.y.abs()) * sign(q.x), (1. - q.x.abs()) * sign(q.y))
    } else {
        (q.x, q.y)
    };
    ((127. * x).round() as i8, (127. * y).round() as i8)
}

/// Right, up, towards the eye. Full octahedral encoding also handles
/// grazing normals with a small negative axial component off centre.
pub(in crate::reference::atlas) fn normal(p: LightPoint) -> Vec3 {
    let x = f32::from(p.nx) / 127.;
    let y = f32::from(p.ny) / 127.;
    let z = 1. - x.abs() - y.abs();
    let fold = (-z).max(0.);
    vec3(x - fold * sign(x), y - fold * sign(y), z).normalize()
}

// In a 2x2 footprint all four centres are equally far from the tile
// centre. Select the medoid of the covered pixels in depth and image
// space. Do not average unrelated foreground and background depths.
fn representative(buf: &Buffer, x: usize, y: usize) -> Option<(usize, usize, u8)> {
    let pixels = [
        buf.pixels[y][x],
        buf.pixels[y][x + 1],
        buf.pixels[y + 1][x],
        buf.pixels[y + 1][x + 1],
    ];
    let mut count = 0u8;
    let mut sum = Vec3::ZERO;
    for (i, p) in pixels.iter().enumerate() {
        if p.mask != 0 {
            count += 1;
            sum += vec3((i & 1) as f32, (i >> 1) as f32, p.z);
        }
    }
    if count == 0 {
        return None;
    }
    let centre = sum / f32::from(count);
    let pixel_width = buf.inverse_lens * centre.z;
    let mut chosen = 0;
    let mut best = f32::INFINITY;
    for (i, p) in pixels.iter().enumerate() {
        if p.mask == 0 {
            continue;
        }
        let dx = (i & 1) as f32 - centre.x;
        let dy = (i >> 1) as f32 - centre.y;
        let dz = p.z - centre.z;
        let error = (dx * dx + dy * dy) * pixel_width * pixel_width + dz * dz;
        if error < best || (error == best && p.z < pixels[chosen].z) {
            best = error;
            chosen = i;
        }
    }
    Some((x + (chosen & 1), y + (chosen >> 1), count))
}

fn owner(mask: u32, position: Vec3, joints: &[Vec3; 20]) -> u8 {
    // Each tapered segment belongs to one or two landmarks.
    let first = mask.trailing_zeros() as usize;
    let second = (31 - mask.leading_zeros()) as usize;
    if first != second
        && joints[second].distance_squared(position) < joints[first].distance_squared(position)
    {
        second as u8
    } else {
        first as u8
    }
}

fn gradient(p: Pixel, minus: Pixel, plus: Pixel, lens: f32) -> f32 {
    // Reject depth discontinuities before differentiating. Use a
    // one-sided derivative where only one adjacent sample is on the
    // same sheet. Inverse depth varies linearly on a perspective plane.
    let slope = |q: Pixel| {
        if q.mask & p.mask == 0 {
            return None;
        }
        let v = (q.z - p.z) * lens / q.z;
        (v.abs() <= 3.8).then_some(v)
    };
    match (slope(minus), slope(plus)) {
        (Some(a), Some(b)) if (a + b).abs() < 0.85 => (b - a) * 0.5,
        (Some(a), Some(b)) => {
            if a.abs() < b.abs() {
                -a
            } else {
                b
            }
        }
        (Some(a), None) => -a,
        (None, Some(b)) => b,
        _ => 0.,
    }
}

fn surface_normal(buf: &Buffer, x: usize, y: usize, u: f32, v: f32, lens: f32) -> Vec3 {
    let p = buf.pixels[y][x];
    let sample = |i: usize, j: usize| {
        if i < W && j < H {
            buf.pixels[j][i]
        } else {
            Pixel { mask: 0, z: 0. }
        }
    };
    let a = gradient(p, sample(x.wrapping_sub(1), y), sample(x + 1, y), lens);
    let b = gradient(p, sample(x, y + 1), sample(x, y.wrapping_sub(1)), lens);
    // Cross product of tangents to P(u,v) = depth * (u,v,-1).
    vec3(a, b, 1. + a * u + b * v).normalize()
}

// Re-bin directions after perspective unprojection. A foreground limb
// can project to the right yet lie above this point in camera space.
fn sector(x: f32, y: f32) -> usize {
    let a = x.abs();
    let b = y.abs();
    const K: f32 = 0.41421357; // tan(pi/8)
    if b <= a * K {
        if x >= 0. { 0 } else { 4 }
    } else if a <= b * K {
        if y >= 0. { 2 } else { 6 }
    } else if y >= 0. {
        if x >= 0. { 1 } else { 3 }
    } else if x < 0. {
        5
    } else {
        7
    }
}

fn horizons(buf: &Buffer, x: usize, y: usize, u: f32, v: f32, n: Vec3) -> [u8; 8] {
    const DIRS: [(i32, i32); 8] = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];
    let z = buf.pixels[y][x].z;
    let width = z * buf.inverse_lens;
    let mut slopes = [0_f32; 8];
    for (dx, dy) in DIRS {
        // Rounded projections of 1,3,6,12,24 px along each ray.
        let steps = if dx == 0 || dy == 0 {
            [1, 3, 6, 12, 24]
        } else {
            [1, 2, 4, 8, 17]
        };
        for step in steps {
            let i = (x as i32 + dx * step) as usize;
            let j = (y as i32 - dy * step) as usize;
            if i >= W || j >= H {
                break;
            }
            let q = buf.pixels[j][i];
            let rise = z - q.z;
            if rise <= 0.04 * width {
                continue;
            }
            let span = q.z * buf.inverse_lens * step as f32;
            let a = span * dx as f32 - u * rise;
            let b = span * dy as f32 - v * rise;
            // The local tangent plane cannot cast a shadow on itself.
            // A subpixel bias also suppresses false rims on convex skin.
            if a * n.x + b * n.y + rise * n.z <= 0.12 * width {
                continue;
            }
            let dir = sector(a, b);
            let lateral2 = (a * a + b * b).max(0.25 * width * width);
            slopes[dir] = slopes[dir].max(rise * rise / lateral2);
        }
    }
    slopes.map(|s| {
        if s > 0. {
            (s.sqrt().atan() * (510. / std::f32::consts::PI) + 0.5).min(254.) as u8
        } else {
            0
        }
    })
}

pub(in crate::reference::atlas) fn sample_light(f: &Figure, c: Camera) -> Option<Vec<LightPoint>> {
    rasterize(f, c, |view, buf, _, joints| {
        let mut out = Vec::with_capacity(384);
        for y in (0..H).step_by(2) {
            let a = buf.bands[y];
            let b = buf.bands[y + 1];
            if a.count == 0 && b.count == 0 {
                continue;
            }
            let start = usize::from(a.left.min(b.left)) & !1;
            let end = usize::from(a.right.max(b.right));
            for x in (start..=end).step_by(2) {
                let Some((i, j, weight)) = representative(buf, x, y) else {
                    continue;
                };
                let p = buf.pixels[j][i];
                let u = (i as f32 + 0.5 - W as f32 * 0.5) * buf.inverse_lens;
                let v = (H as f32 * 0.5 - j as f32 - 0.5) * buf.inverse_lens;
                let region = owner(p.mask, vec3(u, -v, 1.) * p.z, joints);
                let n = surface_normal(buf, i, j, u, v, view.lens);
                let (nx, ny) = oct(n);
                let horizon = horizons(buf, i, j, u, v, n);
                out.push(LightPoint {
                    x: i as u8,
                    y: j as u8,
                    region,
                    weight,
                    depth: mm(p.z),
                    nx,
                    ny,
                    horizon,
                });
            }
        }
        (!out.is_empty()).then_some(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reference::{Gesture3, Pose};

    fn unpack(n: Vec3) -> Vec3 {
        let (nx, ny) = oct(n);
        normal(LightPoint {
            x: 0,
            y: 0,
            weight: 1,
            region: 0,
            depth: 2000,
            nx,
            ny,
            horizon: [0; 8],
        })
    }

    #[test]
    fn octahedral_round_trip_covers_both_hemispheres() {
        for dir in [
            Vec3::Z,
            -Vec3::Z,
            Vec3::X,
            -Vec3::Y,
            vec3(-0.7, 0.1, 0.43),
            vec3(0.32, -0.81, -0.36),
        ] {
            let decoded = unpack(dir);
            assert!((decoded.length_squared() - 1.).abs() < 1e-5);
            assert!(decoded.dot(dir.normalize()) > 0.9997);
        }
    }

    #[test]
    fn perspective_plane_has_correct_normal_and_zero_self_occlusion() {
        let f = Figure::new(Pose::Stand, Gesture3::Relax);
        let view = View::new(&f, Camera::default());
        let mut buf = Buffer::new(&view);
        let expected = vec3(0.39, -0.22, 1.).normalize();
        let uv = |x: usize, y: usize| {
            (
                (x as f32 + 0.5 - W as f32 * 0.5) / view.lens,
                (H as f32 * 0.5 - y as f32 - 0.5) / view.lens,
            )
        };
        for (y, row) in buf.pixels.iter_mut().enumerate() {
            for (x, pixel) in row.iter_mut().enumerate() {
                let (u, v) = uv(x, y);
                let z = 2. / (1. - 0.39 * u + 0.22 * v);
                *pixel = Pixel {
                    z,
                    mask: bit(Chest),
                };
            }
        }
        for (x, y) in [(W / 2, H / 2), (0, H - 1), (W - 1, 0), (21, 54)] {
            let (u, v) = uv(x, y);
            let n = surface_normal(&buf, x, y, u, v, view.lens);
            assert!(n.dot(expected) > 0.99999);
            assert_eq!(horizons(&buf, x, y, u, v, n), [0; 8]);
        }
        let (x, y) = (W / 2, H / 2);
        let (u, v) = uv(x, y);
        buf.pixels[y][x + 1] = Pixel {
            mask: bit(HandL),
            z: 1.8,
        };
        buf.pixels[y - 6][x] = Pixel {
            mask: bit(Head),
            z: 1.7,
        };
        let n = surface_normal(&buf, x, y, u, v, view.lens);
        assert!(n.dot(expected) > 0.99999);
        let h = horizons(&buf, x, y, u, v, n);
        assert!(h[0] > 180 && h[2] > 160);
        assert_eq!((h[4], h[6]), (0, 0));
    }

    #[test]
    fn each_occupied_tile_is_measured_once_and_preserves_full_coverage() {
        for (pose, gesture) in [
            (Pose::Stand, Gesture3::Fold),
            (Pose::Sit, Gesture3::Read),
            (Pose::Run, Gesture3::Point),
        ] {
            let f = Figure::new(pose, gesture);
            let camera = Camera {
                distance: 4.2,
                ..Camera::default()
            };
            let obs = observe(&f, camera).unwrap();
            let samples = sample_light(&f, camera).unwrap();
            let covered = obs.rows.iter().map(|r| r.count as usize).sum::<usize>();
            assert_eq!(
                samples.iter().map(|p| p.weight as usize).sum::<usize>(),
                covered
            );
            let mut tiles = [[false; W / 2]; H / 2];
            rasterize(&f, camera, |_, buf, _, _| {
                for &point in &samples {
                    let x = usize::from(point.x);
                    let y = usize::from(point.y);
                    let tile = &mut tiles[y / 2][x / 2];
                    assert!(!*tile);
                    *tile = true;
                    let p = buf.pixels[y][x];
                    assert!(point.region < 20 && p.mask & (1 << point.region) != 0);
                    assert_eq!(point.depth, mm(p.z));
                    assert!((normal(point).length_squared() - 1.).abs() < 1e-5);
                    assert!((1..=4).contains(&point.weight));
                }
                for (ty, tiles_row) in tiles.iter().enumerate() {
                    for (tx, &seen) in tiles_row.iter().enumerate() {
                        let occupied =
                            (0..4).any(|k| buf.pixels[ty * 2 + k / 2][tx * 2 + k % 2].mask != 0);
                        assert_eq!(seen, occupied);
                    }
                }
                Some(())
            })
            .unwrap();
            assert!(
                samples
                    .iter()
                    .any(|p| p.horizon.iter().any(|&angle| angle > 0))
            );
            assert_eq!(observe(&f, camera).unwrap(), obs);
        }
    }
}
