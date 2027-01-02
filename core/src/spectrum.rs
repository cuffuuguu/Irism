//! Perceptual picking in the same sRGB preview space as the unproofed canvas.
//! The brush and stored pixels still use the document's RGB profile. OKLab
//! lightness is deliberately distinct from the relative luminance of a glaze.
use crate::Rgb;
use crate::color::{decode_channel, encode_channel};
use glam::{Vec3, vec3};

mod space;
pub use space::ColourSpace;
mod palette;
pub use palette::{Lighting,LIGHT_PRESETS,record_colour,glaze_strip};
mod relationships;
pub use relationships::{WheelLocks, ColourDifference, HueRelation, compare_colours};

// D65 linear sRGB ↔ OKLab. The wet brush may have fractional RGB samples,
// so neither transfer functions nor quantisation belong in these matrices.
#[inline]
pub(crate) fn linear_to_oklab(c: Vec3) -> Vec3 {
    let lms = vec3(
        c.dot(vec3(0.41222146, 0.53633255, 0.051445995)),
        c.dot(vec3(0.2119035, 0.6806995, 0.10739696)),
        c.dot(vec3(0.08830246, 0.28171885, 0.6299787)),
    )
    .map(f32::cbrt);
    vec3(
        lms.dot(vec3(0.21045426, 0.7936178, -0.004072047)),
        lms.dot(vec3(1.9779985, -2.4285922, 0.4505937)),
        lms.dot(vec3(0.025904037, 0.78277177, -0.80867577)),
    )
}

#[inline]
pub(crate) fn oklab_to_linear(p: Vec3) -> Vec3 {
    let c = vec3(
        p.dot(vec3(1., 0.39633778, 0.21580376)),
        p.dot(vec3(1., -0.105561346, -0.06385417)),
        p.dot(vec3(1., -0.08948418, -1.2914855)),
    );
    let lms = c * c * c;
    vec3(
        lms.dot(vec3(4.0767417, -3.3077116, 0.23096994)),
        lms.dot(vec3(-1.268438, 2.6097574, -0.3413194)),
        lms.dot(vec3(-0.0041960863, -0.7034186, 1.7076147)),
    )
}

fn hue(h: f32) -> f32 {
    // A tiny negative angle may round to 360 after rem_euclid.
    if h.is_finite() {
        h.rem_euclid(360.) % 360.
    } else {
        0.
    }
}

/// Returns [perceptual lightness 0..1, chroma in native units, hue in degrees].
/// An achromatic colour has no defined hue. UI callers can retain their last
/// hue when chroma is zero.
pub fn to_lch(rgb: Rgb) -> [f32; 3] {
    if rgb == [rgb[0]; 3] {
        return [decode_channel(rgb[0]).cbrt(), 0., 0.];
    }
    let p = linear_to_oklab(Vec3::from_array(rgb.map(decode_channel)));
    [
        p.x.clamp(0., 1.),
        p.y.hypot(p.z),
        hue(p.z.atan2(p.y).to_degrees()),
    ]
}

struct Ray {
    l: f32,
    a: f32,
    b: f32,
}

impl Ray {
    fn new(l: f32, h: f32) -> Self {
        let (b, a) = hue(h).to_radians().sin_cos();
        Self { l, a, b }
    }

    #[inline]
    fn at(&self, c: f32) -> Vec3 {
        oklab_to_linear(vec3(self.l, self.a * c, self.b * c))
    }

    fn boundary(&self, upper: f32) -> f32 {
        let mut hi = upper;
        // Around saturated blue, linear red can fall below zero and re-enter
        // gamut along one constant hue/lightness ray. First find the outer
        // edge ignoring that lower bound. Keep it only if red is legal there.
        let blue = self.b < -0.97 && self.a < 0.;
        if blue {
            let mut lo = 0.;
            for _ in 0..19 {
                let mid = (lo + hi) * 0.5;
                let p = self.at(mid);
                if p.y >= 0. && p.z >= 0. && p.max_element() <= 1. {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            if self.at(lo).x >= -1e-6 * self.l.powi(3) {
                return lo;
            }
            hi = lo;
        }
        let mut lo = 0.;
        for _ in 0..17 {
            let mid = (lo + hi) * 0.5;
            let p = self.at(mid);
            if p.min_element() >= 0. && p.max_element() <= 1. {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }
}

/// Maximum sRGB chroma for a given OKLCH lightness and hue. Use the result
/// to normalise a wheel radius, checking for zero at black and white.
pub fn max_chroma(l: f32, h: f32) -> f32 {
    if !(l > 0. && l < 1.) {
        return 0.;
    }
    Ray::new(l, h).boundary(0.4)
}

/// Convert OKLCH to 8-bit sRGB. Reduce chroma at fixed lightness and hue,
/// never by clipping each RGB channel separately. In-gamut picks bypass the
/// boundary search, including the common case of painting the wheel itself.
pub fn from_lch(l: f32, c: f32, h: f32) -> Rgb {
    if l.is_nan() || l <= 0. {
        return [0; 3];
    }
    if l >= 1. {
        return [255; 3];
    }
    if c.is_nan() || c <= 0. {
        return [encode_channel(l * l * l); 3];
    }
    let ray = Ray::new(l, h);
    let c = c.min(0.4);
    let mut p = ray.at(c);
    // Matrix roundoff at exact primaries is smaller than a single LUT step.
    if p.min_element() < -1e-6 || p.max_element() > 1.000001 {
        p = ray.at(ray.boundary(c));
    }
    p.to_array().map(encode_channel)
}

/// Reuse the original anchor across an entire gesture to avoid RGB drift.
pub fn lock_lightness(rgb: Rgb, anchor: Rgb) -> Rgb {
    let [_, c, h] = to_lch(rgb);
    from_lch(to_lch(anchor)[0], c, h)
}

/// The centre is the original swatch. Neutral anchors offer restrained cool
/// and warm alternatives because their own hue is undefined.
pub fn glaze_candidates(rgb: Rgb) -> [Rgb; 5] {
    let [l, c, h] = to_lch(rgb);
    let hues = if c < 0.005 {
        [245., 290., 25., 65.]
    } else {
        [h - 60., h - 30., h + 30., h + 60.]
    };
    let [a, b, d, e] = hues.map(|h| from_lch(l, c.max(0.045), h));
    [a, b, rgb, d, e]
}

/// Four display-sRGB swatches. The base is never replaced by a previous
/// suggestion. Tint in linear light, then set the value hierarchy in OKLCH.
pub fn light_palette(base: Rgb, key: Rgb, ambient: Rgb, levels: [u8; 3]) -> [Rgb; 4] {
    use crate::color::{decode_channel, encode_channel};
    let [direct, bounce, depth] = levels.map(|n| n.min(100) as f32 / 100.);
    let [l, _, _] = to_lch(base);
    let tint = |light: Rgb, amount: f32, target: f32| {
        if amount == 0. && target == l {
            return base;
        }
        let mixed = std::array::from_fn(|i| {
            let pigment = decode_channel(base[i]);
            let light = decode_channel(light[i]);
            // Diffuse reflection plus a smaller contribution from the light itself.
            encode_channel(pigment * (1. - amount) + light * (0.75 * pigment + 0.25) * amount)
        });
        let [_, c, h] = to_lch(mixed);
        from_lch(target, c, h)
    };
    let energy = |rgb: Rgb| to_lch(rgb)[0];
    [
        base,
        tint(key, direct, l + (1. - l) * direct * energy(key)),
        tint(ambient, bounce, l + (energy(ambient) - l) * bounce * 0.42),
        tint(ambient, bounce * (0.45 + 0.55 * depth), l * (1. - depth)),
    ]
}

/// Relative hue angles without the base swatch. Unknown modes disable guides.
pub fn harmony_offsets(mode: u8) -> &'static [f32] {
    match mode {
        1 => &[180.],
        2 => &[-30., 30.],
        3 => &[150., 210.],
        4 => &[120., 240.],
        5 => &[90., 180., 270.],
        _ => &[],
    }
}
