//! Read-only ICC inspection. Colour separations use exactly the conversion
//! used for export. Gamut warnings describe the profile, not a press measurement.
use super::*;
use crate::spectrum::linear_to_oklab;
use moxcms::{LutStore, LutType, LutWarehouse, Matrix3d, Transform16BitExecutor};

/// Local heuristic used only when no supported PCS gamut table is available.
/// OKLab units (not CIE Delta E 2000 or a printing tolerance).
pub const PROOF_DELTA_LIMIT: f32 = 0.04;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamutBasis {
    ProfileTable,
    DeltaEstimate,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProofSwatch {
    /// 8-bit sRGB before proofing.
    pub display: Rgb,
    /// The four bytes produced by the active RGB → CMYK export transform.
    pub cmyk: [u8; 4],
    /// sRGB after conversion back through the selected proofing profile.
    pub proof: Rgb,
    pub delta_ok: f32,
    pub warning: bool,
    pub basis: GamutBasis,
}

fn difference(a: Rgb, b: Rgb) -> f32 {
    let lab = |c: Rgb| linear_to_oklab(glam::Vec3::from_array(c.map(crate::color::decode_channel)));
    (lab(a) - lab(b)).length()
}

/// The ICC gamutTag is a PCS → one-channel LUT. Support Lab mft2 tables
/// with identity matrix; never treat a CMYK channel or a missing tag as one.
struct Table {
    lab: Arc<Transform16BitExecutor>,
    input: Vec<u16>,
    grid: Vec<u16>,
    output: Vec<u16>,
    n: usize,
    scale: f32,
}
impl Table {
    fn build(d: &Snapshot) -> Option<Self> {
        let dest = profile(d.proof_bytes(), true).ok()?;
        if dest.pcs != DataColorSpace::Lab {
            return None;
        }
        let LutWarehouse::Lut(g) = dest.gamut? else {
            return None;
        };
        if g.lut_type != LutType::Lut16
            || g.num_input_channels != 3
            || g.num_output_channels != 1
            || g.matrix != Matrix3d::IDENTITY
        {
            return None;
        }
        let (LutStore::Store16(input), LutStore::Store16(grid), LutStore::Store16(output)) =
            (g.input_table, g.clut_table, g.output_table)
        else {
            return None;
        };
        let n = g.num_clut_grid_points as usize;
        let m = g.num_input_table_entries as usize;
        if n < 2
            || m < 2
            || output.len() < 2
            || input.len() != 3 * m
            || grid.len() != n * n * n
            || output.len() != g.num_output_table_entries as usize
        {
            return None;
        }
        // moxcms normalizes 16-bit Lab to the v4 range. An ICC v2 lut16
        // addresses L*=100 at 0xff00, and a*=b*=0 at 0x8000.
        let scale = match *d.proof_bytes().get(8)? {
            2 => 65280. / 65535.,
            4 => 1.,
            _ => return None,
        };
        let mut lab_profile = ColorProfile::new_lab();
        lab_profile.pcs = DataColorSpace::Lab;
        let lab = profile(&d.rgb_profile, false)
            .ok()?
            .create_transform_16bit(
                Layout::Rgb,
                &lab_profile,
                Layout::Rgb,
                opts(Intent::Relative),
            )
            .ok()?;
        Some(Self {
            lab,
            input,
            grid,
            output,
            n,
            scale,
        })
    }
    fn warn(&self, pcs: [u16; 3]) -> bool {
        let mix = |x: f32, y: f32, t: f32| x + (y - x) * t;
        let curve = |v: &[u16], f: f32| {
            let u = f.clamp(0., 1.) * (v.len() - 1) as f32;
            let i = (u as usize).min(v.len() - 2);
            mix(v[i] as f32, v[i + 1] as f32, u - i as f32)
        };
        let n = self.n;
        let m = self.input.len() / 3;
        let axis = |channel: usize| {
            let input = &self.input[channel * m..(channel + 1) * m];
            let p =
                curve(input, pcs[channel] as f32 / 65535. * self.scale) * (n - 1) as f32 / 65535.;
            let i = (p as usize).min(n - 2);
            (i, (p - i as f32).clamp(0., 1.))
        };
        let ((x, u), (y, v), (z, w)) = (axis(0), axis(1), axis(2));
        let sample = |x, y| {
            let at: usize = (x * n + y) * n + z;
            mix(self.grid[at] as f32, self.grid[at + 1] as f32, w)
        };
        let line = |x| mix(sample(x, y), sample(x, y + 1), v);
        curve(&self.output, mix(line(x), line(x + 1), u) / 65535.).round() != 0.
    }
    fn flags(&self, rgba: &[u8]) -> io::Result<Vec<bool>> {
        let mut input = Vec::with_capacity(rgba.len() / 4 * 3);
        for p in rgba.as_chunks::<4>().0 {
            input.extend([p[0], p[1], p[2]].map(|c| c as u16 * 257));
        }
        let mut pcs = vec![0; input.len()];
        self.lab
            .transform(&input, &mut pcs)
            .map_err(io::Error::other)?;
        Ok(pcs
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| self.warn(*p))
            .collect())
    }
}

pub(crate) struct GamutCheck {
    table: Option<Table>,
    fallback: Option<(Option<DisplayTransform>, DisplayTransform)>,
}
impl GamutCheck {
    pub(crate) fn build(d: &Snapshot) -> io::Result<Self> {
        let table = Table::build(d);
        let fallback = if table.is_none() {
            Some((
                d.display_transform(false)?,
                d.display_transform(true)?.ok_or_else(bad)?,
            ))
        } else {
            None
        };
        Ok(Self { table, fallback })
    }
    pub(crate) fn basis(&self) -> GamutBasis {
        if self.table.is_some() {
            GamutBasis::ProfileTable
        } else {
            GamutBasis::DeltaEstimate
        }
    }
    pub(crate) fn flags(&self, rgba: &[u8]) -> io::Result<Vec<bool>> {
        let count = rgba.len() / 4;
        let uniform = count > 1 && rgba.as_chunks::<4>().0.iter().all(|p| p[..3] == rgba[..3]);
        let pixels = if uniform { &rgba[..4] } else { rgba };
        let flags = if let Some(table) = &self.table {
            table.flags(pixels)?
        } else {
            let (display, proof) = self.fallback.as_ref().ok_or_else(bad)?;
            let mut normal = pixels.to_vec();
            let mut print = pixels.to_vec();
            if let Some(op) = display {
                op.paint(&mut normal)?;
            }
            proof.paint(&mut print)?;
            normal
                .as_chunks::<4>()
                .0
                .iter()
                .zip(print.as_chunks::<4>().0)
                .map(|(a, b)| {
                    difference([a[0], a[1], a[2]], [b[0], b[1], b[2]]) >= PROOF_DELTA_LIMIT
                })
                .collect()
        };
        if uniform {
            Ok(vec![flags[0]; count])
        } else {
            Ok(flags)
        }
    }
}
impl Snapshot {
    /// Inspect a solid brush colour in the working RGB space. This is
    /// separate from any display overlays, opacity or compositing.
    pub fn proof_swatch(&self, rgb: Rgb) -> io::Result<ProofSwatch> {
        let display = self
            .display_transform(false)?
            .map_or(Ok(rgb), |p| p.first.rgb(rgb).ok_or_else(bad))?;
        let op = self.display_transform(true)?.ok_or_else(bad)?;
        let cmyk: [u8; 4] = op.first.run(&rgb)?.try_into().map_err(|_| bad())?;
        let proof: Rgb = op
            .back
            .as_ref()
            .ok_or_else(bad)?
            .run(&cmyk)?
            .try_into()
            .map_err(|_| bad())?;
        let delta_ok = difference(display, proof);
        let (basis, warning) = if let Some(table) = Table::build(self) {
            (
                GamutBasis::ProfileTable,
                table.flags(&[rgb[0], rgb[1], rgb[2], 255])?[0],
            )
        } else {
            (GamutBasis::DeltaEstimate, delta_ok >= PROOF_DELTA_LIMIT)
        };
        Ok(ProofSwatch {
            display,
            cmyk,
            proof,
            delta_ok,
            warning,
            basis,
        })
    }
}
