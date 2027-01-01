//! CPU inference kernels. Dense matrices are row-major as stored by PyTorch.
use super::{D, weights::Weights};
use glam::Vec4;
use rayon::prelude::*;

#[inline(always)]
fn dot(x: &[f32], w: &[f32]) -> f32 {
    debug_assert_eq!(x.len(), w.len());
    debug_assert!(x.len().is_multiple_of(16));
    let mut sums = [Vec4::ZERO; 4];
    for (a, b) in x.as_chunks::<16>().0.iter().zip(w.as_chunks::<16>().0) {
        for i in 0..4 {
            let j = i * 4;
            let left = Vec4::new(a[j], a[j + 1], a[j + 2], a[j + 3]);
            let right = Vec4::new(b[j], b[j + 1], b[j + 2], b[j + 3]);
            sums[i] += left * right;
        }
    }
    (sums[0] + sums[1] + sums[2] + sums[3]).element_sum()
}

pub(super) fn dense(x: &[f32], w: &[f32], bias: &[f32]) -> Vec<f32> {
    let cols = w.len() / bias.len();
    let mut out = vec![0.; x.len() / cols * bias.len()];
    out.par_chunks_exact_mut(bias.len())
        .zip(x.par_chunks_exact(cols))
        .for_each(|(output, input)| {
            for ((v, row), b) in output.iter_mut().zip(w.chunks_exact(cols)).zip(bias) {
                *v = dot(input, row) + b;
            }
        });
    out
}

pub(super) fn project(
    weights: &mut Weights,
    name: &str,
    x: &[f32],
    input: usize,
    output: usize,
) -> Option<Vec<f32>> {
    let w = weights.read(&format!("{name}.weight"), &[output, input])?;
    let bias = weights.read(&format!("{name}.bias"), &[output])?;
    Some(dense(x, &w, &bias))
}

pub(super) fn norm(
    weights: &mut Weights,
    name: &str,
    x: &mut [f32],
    skip: Option<&[f32]>,
) -> Option<()> {
    let scale = weights.read(&format!("{name}.weight"), &[D])?;
    let bias = weights.read(&format!("{name}.bias"), &[D])?;
    if let Some(skip) = skip {
        for (v, r) in x.iter_mut().zip(skip) {
            *v += r;
        }
    }
    for row in x.chunks_exact_mut(D) {
        let mean = row.iter().map(|&v| v as f64).sum::<f64>() / D as f64;
        let variance = row.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / D as f64;
        let inverse = (variance + 1e-12).sqrt().recip() as f32;
        for i in 0..D {
            row[i] = (row[i] - mean as f32) * inverse * scale[i] + bias[i];
        }
    }
    Some(())
}

// Normal-CDF GELU using the Abramowitz–Stegun 7.1.26 erf approximation.
pub(super) fn gelu(x: &mut [f32]) {
    for v in x {
        let z = *v * std::f32::consts::FRAC_1_SQRT_2;
        let t = 1. / (1. + 0.3275911 * z.abs());
        let poly =
            ((((1.0614054 * t - 1.4531521) * t + 1.4214138) * t - 0.28449672) * t + 0.2548296) * t;
        let erf = (1. - poly * (-z * z).exp()).copysign(z);
        *v *= 0.5 * (1. + erf);
    }
}

fn softmax(x: &mut [f32]) {
    let high = x.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0.;
    for value in x.iter_mut() {
        *value = (*value - high).exp();
        sum += *value;
    }
    for value in x {
        *value /= sum;
    }
}

// 12 heads of 32 channels. Never mix attention across prompts.
pub(super) fn attention(q: &[f32], k: &[f32], v: &[f32], len: usize) -> Vec<f32> {
    let mut result = vec![0.; q.len()];
    result
        .par_chunks_exact_mut(D)
        .enumerate()
        .for_each(|(n, row)| {
            let first = n / len * len * D;
            let mut scores = [0f32; 128];
            for c in (0..D).step_by(32) {
                let query = &q[n * D + c..n * D + c + 32];
                for (i, s) in scores[..len].iter_mut().enumerate() {
                    let start = first + i * D + c;
                    *s = dot(query, &k[start..start + 32]) * (1. / 32f32.sqrt());
                }
                softmax(&mut scores[..len]);
                for (i, s) in scores[..len].iter().enumerate() {
                    let start = first + i * D + c;
                    for (a, b) in row[c..c + 32].iter_mut().zip(&v[start..start + 32]) {
                        *a += s * b;
                    }
                }
            }
        });
    result
}

// The first learned pool conditions the body and the second the arms.
pub(super) fn pool(x: &[f32], weights: &[f32], len: usize) -> Vec<f32> {
    let mut pooled = Vec::with_capacity(x.len() / len * 2);
    for sentence in x.chunks_exact(D * len) {
        for w in weights.chunks_exact(D) {
            let mut scores: Vec<f32> = sentence.chunks_exact(D).map(|row| dot(row, w)).collect();
            softmax(&mut scores);
            let mut channels = [0.; D];
            for (row, s) in sentence.chunks_exact(D).zip(scores) {
                for (a, b) in channels.iter_mut().zip(row) {
                    *a += s * b;
                }
            }
            let gain = 18. / dot(&channels, &channels).sqrt().max(1e-12);
            pooled.extend(channels.map(|v| v * gain));
        }
    }
    pooled
}
