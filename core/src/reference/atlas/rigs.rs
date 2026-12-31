//! Stable morphology indices for the composition atlas. Only the authored
//! measurements live here. The native rig generates the posed skeleton.
use super::*;
use BodyBase::{Female, Male};
use ModelStyle::{Anime, Natural};

pub(super) const VARIANTS: usize = 16;

#[derive(Clone, Copy)]
struct Profile {
    base: BodyBase,
    style: ModelStyle,
    cm: u16,
    build: f32,
    bust: f32,
    shape: BodyShape,
}

const fn profile(
    base: BodyBase,
    style: ModelStyle,
    cm: u16,
    build: f32,
    bust: f32,
    shape: BodyShape,
) -> Profile {
    Profile {
        base,
        style,
        cm,
        build,
        bust,
        shape,
    }
}

const fn proportions(heads: f32, shoulders: f32, hips: f32, legs: f32) -> BodyShape {
    BodyShape {
        heads,
        shoulders,
        hips,
        legs,
    }
}

// Pairs use the same broad silhouette goal, with male then female anatomy.
// Keep this order stable: the index is part of the on-disk layout.
#[rustfmt::skip]
const PROFILES:[Profile;VARIANTS]=[
    // Native defaults for direct lookup of unmodified figures.
    profile(Male,   Natural, 177, 1.00, 0.50, BodyShape::MALE),
    profile(Female, Natural, 177, 1.00, 0.50, BodyShape::FEMALE),
    // Long strides, narrow build.
    profile(Male,   Natural, 193, 0.86, 0.50, proportions(8.15, 1.02, 0.91, 1.14)),
    profile(Female, Natural, 184, 0.83, 0.29, proportions(7.95, 0.87, 1.04, 1.16)),
    // Athletic stance and greater upper-arm clearance.
    profile(Male,   Natural, 184, 1.22, 0.50, proportions(7.60, 1.24, 1.03, 0.97)),
    profile(Female, Natural, 173, 1.10, 0.39, proportions(7.45, 1.06, 1.10, 1.01)),
    // Shorter legs relative to the trunk, useful for mixed-height casts.
    profile(Male,   Natural, 165, 1.03, 0.50, proportions(7.06, 1.03, 0.98, 0.87)),
    profile(Female, Natural, 155, 0.89, 0.38, proportions(6.90, 0.85, 1.05, 0.90)),
    // General illustration, with the anime head and softer limb contours.
    profile(Male,   Anime,   177, 1.00, 0.50, proportions(7.60, 1.08, 0.93, 1.04)),
    profile(Female, Anime,   168, 0.95, 0.48, proportions(7.20, 0.89, 1.09, 1.06)),
    // Fashion and action silhouettes, high waist and longer reach on screen.
    profile(Male,   Anime,   188, 0.97, 0.50, proportions(8.58, 1.16, 0.88, 1.18)),
    profile(Female, Anime,   180, 0.85, 0.36, proportions(8.45, 0.82, 1.03, 1.19)),
    // Wider torso and pelvis for testing close grouping and foreshortening.
    profile(Male,   Natural, 181, 1.38, 0.50, proportions(7.23, 1.23, 1.17, 0.83)),
    profile(Female, Natural, 164, 1.29, 0.68, proportions(6.78, 1.03, 1.26, 0.94)),
    // Compact, large-head stylization. The two hip and shoulder spans differ.
    profile(Male,   Anime,   160, 1.04, 0.50, proportions(6.10, 1.03, 0.96, 0.82)),
    profile(Female, Anime,   151, 0.92, 0.20, proportions(5.80, 0.81, 1.01, 0.86)),
];

pub(super) fn build(pose: Pose, gesture: Gesture3, index: usize) -> Figure {
    let p = PROFILES[index];
    let mut f = Figure::new(pose, gesture);
    f.base = p.base;
    f.style = p.style;
    f.build = p.build;
    f.bust = p.bust;
    f.set_shape(p.shape);
    // Regenerate from the authored pose after sizing, including the
    // build-dependent targets for folded arms and hands on the hips.
    f.set_pose(pose, gesture);
    f.scale = f32::from(p.cm) / 177.;
    if pose == Pose::Sit {
        f.position.y = f[Joint::Pelvis].y * (1. - f.scale);
        // Furniture keeps its world height. Solve the legs again after
        // scaling so a tall sitter's soles do not disappear into the floor
        // and a short sitter can keep both feet planted.
        for [_, _, ankle, _] in LEGS {
            let target = f[ankle].with_y(0.078 - f.position.y / f.scale);
            f.move_joint(ankle, target);
        }
    }
    f
}

/// Compare rest measurements, never pose-space joint positions. The scales
/// below express a representative change in each control so that one extra
/// head does not dominate a ten-percent change in skeletal proportions.
pub(super) fn nearest(f: &Figure) -> usize {
    let shape = f.shape();
    let mut best = (f32::INFINITY, 0);
    for (i, p) in PROFILES.iter().enumerate() {
        if p.base != f.base || p.style != f.style {
            continue;
        }
        let mut score = ((f.scale * 177. - f32::from(p.cm)) / 16.).powi(2)
            + ((f.build - p.build) / 0.22).powi(2)
            + ((shape.heads - p.shape.heads) / 0.85).powi(2)
            + ((shape.shoulders - p.shape.shoulders) / 0.16).powi(2)
            + ((shape.hips - p.shape.hips) / 0.16).powi(2)
            + ((shape.legs - p.shape.legs) / 0.12).powi(2);
        if f.base == Female {
            score += ((f.bust - p.bust) / 0.62).powi(2);
        }
        if score < best.0 {
            best = (score, i);
        }
    }
    best.1
}
