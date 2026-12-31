//! Pressed box pleats. Each repeat has a broad face, a return, a hidden
//! valley and a second return. These are material lengths and rest angles,
//! not markings on a smooth cylinder.
use super::*;

pub(super) fn columns(count: u8, fine: usize) -> usize {
    if count == 0 {
        20 * fine
    } else {
        count as usize * if fine == 1 { 4 } else { 6 }
    }
}

pub(super) fn offset(g: Garment, cols: usize, c: usize, travel: f32, u: f32, flare: f32) -> f32 {
    if g.pleats == 0 {
        return 0.;
    }
    let repeat = cols / g.pleats as usize;
    let segment = c % repeat;
    let level = if segment < repeat / 2 { 1. } else { 0. };
    let width = TAU * (0.156 + flare * 0.84) / g.pleats as f32;
    let depth = (width * (0.215 + 0.095 * g.looseness)).min(0.044);
    // The folded seam is taken into the belt. Leave a small radial margin
    // under the valley so that outward-facing crests can lift off the body.
    depth * ramp(0.012, 0.115, travel) * (0.7 + 0.3 * u) * (level - 0.16)
}

// Stitch unequal perimeter subdivisions with a monotone zipper. The dress
// uses the bodice's original number of belt points regardless of pleat count.
pub(super) fn join(p: &mut Pattern, top: Grid, skirt: Grid) {
    let mut a = 0;
    let mut b = 0;
    while a < top.cols || b < skirt.cols {
        let i = top.at(top.rows - 1, a);
        let j = skirt.at(1, b);
        // The original one-piece dress is supported at the waist.
        if a % (top.cols / 20).max(1) == 0 {
            p.nodes[i].pinned = true;
        }
        let triangle = if (a + 1) * skirt.cols <= (b + 1) * top.cols {
            a += 1;
            [i, j, top.at(top.rows - 1, a)]
        } else {
            b += 1;
            [i, j, skirt.at(1, b)]
        };
        p.faces.push(triangle);
        p.trim.push([true; 3]);
    }
}
