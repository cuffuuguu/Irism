//! A local approximation for CSP's perceptual mode. The RGB ↔ Oklab
//! transform uses the D65 matrices from https://bottosson.github.io/posts/oklab/.
//! The mixing and brightness curves are Irism's own, not a CSP reference.
use crate::spectrum::{linear_to_oklab, oklab_to_linear};
use glam::{Vec3, Vec4, vec2, vec3};
use std::sync::LazyLock;

const N: usize = 2048;
static LINEAR: LazyLock<[f32; N + 1]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let x = i as f32 / N as f32;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    })
});
static ENCODED: LazyLock<[f32; N + 1]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let x = i as f32 / N as f32;
        255. * if x <= 0.0031308 {
            12.92 * x
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        }
    })
});

#[inline]
fn transfer(x: f32, table: &[f32; N + 1]) -> f32 {
    let t = x.clamp(0., 1.) * N as f32;
    let i = (t as usize).min(N - 1);
    table[i] + (table[i + 1] - table[i]) * (t - i as f32)
}

#[inline]
fn lab(rgb: Vec3) -> Vec3 {
    let c = (rgb / 255.).map(|x| transfer(x, &LINEAR));
    linear_to_oklab(c)
}

fn rgb(p: Vec3) -> Vec3 {
    let in_gamut = |c: Vec3| c.min_element() >= -1e-6 && c.max_element() <= 1.000001;
    let mut c = oklab_to_linear(p);
    if !in_gamut(c) {
        // Reduce chroma along the same hue until the result fits the
        // document gamut. Independent channel clipping can shift hue.
        let neutral = vec3(p.x, 0., 0.);
        c = oklab_to_linear(neutral);
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..9 {
            let t = (lo + hi) * 0.5;
            let candidate = oklab_to_linear(neutral.lerp(p, t));
            if in_gamut(candidate) {
                lo = t;
                c = candidate;
            } else {
                hi = t;
            }
        }
    }
    c.map(|x| transfer(x, &ENCODED))
}

/// Straight colour in byte units. Interpolate lightness and chroma
/// separately, smoothly returning to Cartesian mixing near neutral colours
/// and exact opposites, where a hue angle is not well-defined.
pub(super) fn mix(a: Vec3, b: Vec3, t: f32, level: u8) -> Vec3 {
    if t <= 0. {
        return a;
    }
    if t >= 1. {
        return b;
    }
    if (a - b).abs().max_element() < 0.01 {
        return a.lerp(b, t);
    }
    let (p, q) = (lab(a), lab(b));
    let mut result = p.lerp(q, t);
    let (x, y) = (vec2(p.y, p.z), vec2(q.y, q.z));
    let (u, v) = (x.length(), y.length());
    let least = u.min(v);
    if least > 0.001 {
        let dir = (x / u).lerp(y / v, t);
        let chroma = u + (v - u) * t;
        let vivid = dir * (chroma / dir.length().max(0.22));
        let ab = x.lerp(y, t).lerp(vivid, (least * 16.).min(1.));
        result.y = ab.x;
        result.z = ab.y;
    }
    // Vary the middle of the mixture only. Never brighten an unmixed
    // stroke, identical pigments or transparent paper.
    let level = (f32::from(level.min(4)) - 2.) * 0.35;
    let strength = level * (4. * t * (1. - t)) * p.distance(q).min(1.);
    result.x = (result.x + strength * result.x * (1. - result.x)).clamp(0., 1.);
    rgb(result)
}

/// Mix two reservoir cells using their actual pigment fractions. The
/// alpha component remains on the same linear path as standard mixing.
#[inline]
pub(super) fn carry(a: Vec4, b: Vec4, t: f32, level: Option<u8>) -> Vec4 {
    let linear = a.lerp(b, t);
    let Some(level) = level else {
        return linear;
    };
    if t <= 0. || t >= 1. || a.w < 1e-6 || b.w < 1e-6 || linear.w < 1e-6 {
        return linear;
    }
    let amount = (b.w * t / linear.w).clamp(0., 1.);
    let color = mix(a.truncate() / a.w, b.truncate() / b.w, amount, level);
    (color * linear.w).extend(linear.w)
}
