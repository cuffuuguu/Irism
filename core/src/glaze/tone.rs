//! Normal blending is in encoded RGB. A tint with the correct *opaque* Y can
//! still cause a dark seam at half coverage. Solve against the composite.
use crate::color::encode_channel;
use crate::*;
use std::{
    cell::RefCell,
    sync::{Arc, Weak},
};

type Table = [[f32; 256]; 3];

#[derive(Clone, Default)]
pub(crate) struct Tone(Option<Arc<Table>>);

fn profile_table(data: &[u8]) -> Option<Table> {
    let p = moxcms::ColorProfile::new_from_slice(data).ok()?;
    // Use the same D65 relative Y as grey() without clipping to sRGB gamut.
    let m = p.transform_matrix(&moxcms::ColorProfile::new_srgb()).v;
    let mut out = [[0.; 256]; 3];
    for (i, trc) in [p.red_trc, p.green_trc, p.blue_trc].into_iter().enumerate() {
        let weight = (0.2126 * m[0][i] + 0.7152 * m[1][i] + 0.0722 * m[2][i]) as f32;
        if !(0.0..=1.).contains(&weight) {
            return None;
        }
        let curve = trc?.make_linear_evaluator().ok()?;
        let mut last = 0.;
        for (j, y) in out[i].iter_mut().enumerate() {
            // The fast gamma evaluator can map black to about -1e-7.
            let v = curve.evaluate_value(j as f32 / 255.).clamp(0., 1.);
            if !v.is_finite() || v < last {
                return None;
            }
            last = v;
            *y = v * weight;
        }
    }
    (out.iter().map(|channel| channel[255]).sum::<f32>() > 0.).then_some(out)
}

impl Tone {
    pub(crate) fn new(s: &Snapshot) -> Self {
        if s.rgb_profile.is_empty() {
            return Self::default();
        }
        // Snapshot clones share the immutable profile. A weak key lets an
        // obsolete profile be freed, and cannot alias a new allocation.
        thread_local! {
            static CACHE: RefCell<(Weak<Vec<u8>>, Tone)> = RefCell::default();
        }
        CACHE.with_borrow_mut(|(key, table)| {
            let new = Arc::downgrade(&s.rgb_profile);
            if !Weak::ptr_eq(key, &new) {
                *key = new;
                *table = Self(profile_table(&s.rgb_profile).map(Arc::new));
            }
            table.clone()
        })
    }
    #[inline]
    fn y(&self, c: Rgb) -> f32 {
        if let Some(t) = &self.0 {
            t[0][c[0] as usize] + t[1][c[1] as usize] + t[2][c[2] as usize]
        } else {
            value(c)
        }
    }
    pub(crate) fn tint(&self, color: Rgb, source: &[u8], alpha: u8) -> Rgb {
        let base = [source[0], source[1], source[2]];
        let opaque = hold_value(color, base);
        if self.0.is_none() && alpha == 255 {
            return opaque;
        }
        let target = self.y(base);
        let error = |rgb: Rgb| {
            let mut pixel = [base[0], base[1], base[2], source[3]];
            over(&mut pixel, rgb, alpha as u32);
            self.y([pixel[0], pixel[1], pixel[2]]) - target
        };
        let mut best = opaque;
        let mut diff = error(best);
        if diff.abs() <= 0.00001 {
            return best;
        }
        // The display transform is monotone for matrix/TRC profiles. Search
        // from the value-matched colour toward white or black, retaining hue.
        let lighten = diff < 0.;
        let end = if lighten { 255 } else { 0 };
        let (mut low, mut high) = (1u16, 255u16);
        while low <= high {
            let mid = (low + high) / 2;
            let c = opaque.map(|v| mix(v, end, mid as u8));
            let e = error(c);
            if e.abs() < diff.abs() {
                best = c;
                diff = e;
                if e == 0. {
                    break;
                }
            }
            if (e < 0.) == lighten {
                low = mid + 1
            } else {
                high = mid - 1
            }
        }
        // The search above moves all three channels along a ray. Rounding
        // can skip the reference grey by one level when two channels step
        // together. A step in green can overshoot where one step in red
        // falls short. Try up to two levels in each composited channel.
        // A neutral glaze must stay neutral and pigment is never changed.
        if alpha == 0
            || best == [best[0]; 3]
            || encode_channel(target + diff) == encode_channel(target)
        {
            return best;
        }
        let near = best;
        let amount = u32::from(alpha) * 255;
        let under = u32::from(source[3]) * u32::from(255 - alpha);
        let divisor = amount + under;
        let lighten = diff < 0.;
        for i in [1, 0, 2] {
            // Invert the exact integer rounding used by over(). At very
            // low opacity a single output step may require a large colour
            // shift on the layer, so reject that correction.
            let remainder =
                (u32::from(near[i]) * amount + u32::from(base[i]) * under + divisor / 2) % divisor;
            let first = if lighten {
                divisor - remainder
            } else {
                remainder + 1
            };
            for boundary in [first, first + divisor] {
                let shift = boundary.div_ceil(amount);
                if shift > 5 {
                    break;
                }
                let mut trial = near;
                trial[i] = if lighten {
                    near[i].saturating_add(shift as u8)
                } else {
                    near[i].saturating_sub(shift as u8)
                };
                if near
                    .iter()
                    .any(|&v| (v > near[i] && v < trial[i]) || (v < near[i] && v > trial[i]))
                {
                    break;
                }
                let e = error(trial);
                if e.abs() < diff.abs() && encode_channel(target + e) == encode_channel(target) {
                    best = trial;
                    diff = e;
                }
                if (e < 0.) != lighten {
                    break;
                }
            }
        }
        best
    }
}

impl Snapshot {
    /// Picker colour at the reference value, in this document's working space.
    pub fn glaze_color(&self, tint: Rgb, source: Rgb) -> Rgb {
        Tone::new(self).tint(tint, &[source[0], source[1], source[2], 255], 255)
    }
}
