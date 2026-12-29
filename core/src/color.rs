//! Value-preserving colour operations in linear light. The palette is a
//! suggestion. Nothing in this module recognises a hue as skin.
use crate::*;
use std::sync::OnceLock;
pub(crate) fn decode_channel(v: u8) -> f32 {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let x = i as f32 / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        })
    })[v as usize]
}
pub(crate) fn encode_channel(v: f32) -> u8 {
    static LUT: OnceLock<Vec<u8>> = OnceLock::new();
    LUT.get_or_init(|| {
        (0..=65535)
            .map(|i| {
                let v = i as f32 / 65535.;
                (255.
                    * if v <= 0.0031308 {
                        v * 12.92
                    } else {
                        1.055 * v.powf(1. / 2.4) - 0.055
                    })
                .round() as u8
            })
            .collect()
    })[(v.clamp(0., 1.) * 65535.).round() as usize]
}
fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
pub fn value(c: Rgb) -> f32 {
    luminance(c.map(decode_channel))
}
pub fn grey(c: Rgb) -> u8 {
    encode_channel(value(c))
}
pub fn hold_value(tint: Rgb, source: Rgb) -> Rgb {
    let target = value(source);
    let c = tint.map(decode_channel);
    let v = luminance(c);
    if (v - target).abs() < 0.000001 {
        return tint;
    }
    if target < v {
        c.map(|x| encode_channel(x * target / v))
    } else {
        c.map(|x| encode_channel(x + (1. - x) * (target - v) / (1. - v)))
    }
}
pub fn hsv_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.) / 60.;
    let s = s.clamp(0., 1.);
    let v = v.clamp(0., 1.);
    let a = v * (1. - s);
    let b = v * (1. - s * (h - h.floor()));
    let c = v * (1. - s * (1. - h + h.floor()));
    match h as i32 {
        0 => [v, c, a],
        1 => [b, v, a],
        2 => [a, v, c],
        3 => [a, b, v],
        4 => [c, a, v],
        _ => [v, a, b],
    }
    .map(|f| (255. * f).round() as u8)
}
pub fn rgb_hsv(rgb: Rgb) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| v as f32 / 255.);
    let v = r.max(g).max(b);
    let d = v - r.min(g).min(b);
    if d == 0. {
        return [0., 0., v];
    }
    let h = if v == r {
        (g - b) / d
    } else if v == g {
        2. + (b - r) / d
    } else {
        4. + (r - g) / d
    };
    [(h * 60.).rem_euclid(360.), d / v, v]
}
