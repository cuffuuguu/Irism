//! CPU implementation of the shipping pose/kinematic.py denoiser.
//! One lane per candidate. A batch reads each matrix only once per step.
use crate::reference::{Hypotheses, Joint, JointSet, Scene, Vec3};
use glam::Vec4;
use rayon::prelude::*;
use std::{fs::File, io::Read, path::Path};

const WIDTH: usize = 1024;
const STEPS: usize = 24;
const HEADER: usize = 3536;
const SIZE: usize = 84_873_820;
const PARENTS: [usize; 19] = [
    0, 1, 2, 1, 4, 5, 6, 1, 8, 9, 10, 0, 12, 13, 14, 0, 16, 17, 18,
];

/// Only the approved little-endian F32 layout is accepted. The package
/// verifier checks SHA-256. These checks also detect a short or damaged copy
/// during loading. No shape, offset or allocation is taken on trust.
struct Loader {
    file: File,
    manifest: serde_json::Value,
    offset: usize,
    checksum: crc32fast::Hasher,
    scratch: Vec<u8>,
}
impl Loader {
    fn open(path: &Path) -> Option<Self> {
        let mut file = File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() != SIZE as u64 {
            return None;
        }
        let mut header = [0; 8 + HEADER];
        file.read_exact(&mut header).ok()?;
        if header[..8] != (HEADER as u64).to_le_bytes() || crc32fast::hash(&header) != 0x89e18b8a {
            return None;
        }
        let manifest: serde_json::Value = serde_json::from_slice(&header[8..]).ok()?;
        if manifest.as_object()?.len() != 43 || manifest["__metadata__"]["steps"] != "100000" {
            return None;
        }
        let mut checksum = crc32fast::Hasher::new();
        checksum.update(&header);
        Some(Self {
            file,
            manifest,
            offset: 0,
            checksum,
            scratch: vec![0; 64 * 1024],
        })
    }
    fn tensor(&mut self, name: &str, shape: &[usize]) -> Option<Vec<f32>> {
        let entry = self.manifest.get(name)?;
        let dims = entry.get("shape")?.as_array()?;
        let range = entry.get("data_offsets")?.as_array()?;
        let n = shape.iter().product::<usize>();
        let end = self.offset.checked_add(n * 4)?;
        if entry.get("dtype")? != "F32"
            || dims.len() != shape.len()
            || dims
                .iter()
                .zip(shape)
                .any(|(d, &n)| d.as_u64() != Some(n as u64))
            || range.len() != 2
            || range[0].as_u64() != Some(self.offset as u64)
            || range[1].as_u64() != Some(end as u64)
            || end > SIZE - 8 - HEADER
        {
            return None;
        }
        let mut data = Vec::new();
        data.try_reserve_exact(n).ok()?;
        while self.offset != end {
            let len = (end - self.offset).min(self.scratch.len());
            let buf = &mut self.scratch[..len];
            self.file.read_exact(buf).ok()?;
            self.checksum.update(buf);
            for &bytes in buf.as_chunks::<4>().0 {
                let v = f32::from_le_bytes(bytes);
                if !v.is_finite() || v.abs() > 1024. {
                    return None;
                }
                data.push(v);
            }
            self.offset += len;
        }
        Some(data)
    }
    fn affine(&mut self, key: &str, out: usize, input: usize) -> Option<Affine> {
        let bias = self.tensor(&format!("{key}.bias"), &[out])?;
        let weight = if input == 0 {
            self.tensor(&format!("{key}.weight"), &[out])?
        } else {
            self.tensor(&format!("{key}.weight"), &[out, input])?
        };
        Some(Affine { weight, bias })
    }
}
struct Affine {
    weight: Vec<f32>,
    bias: Vec<f32>,
}

impl Affine {
    fn norm(&self, x: &[Vec4], out: &mut [Vec4]) {
        let mean = x.iter().copied().sum::<Vec4>() / WIDTH as f32;
        let variance = x
            .iter()
            .map(|&v| {
                let z = v - mean;
                z * z
            })
            .sum::<Vec4>()
            / WIDTH as f32;
        let inverse = Vec4::ONE / (variance + Vec4::splat(1e-5)).sqrt();
        for i in 0..WIDTH {
            out[i] = (x[i] - mean) * inverse * self.weight[i] + Vec4::splat(self.bias[i]);
        }
    }
    fn linear(&self, x: &[Vec4], out: &mut [Vec4], residual: bool) {
        let n = x.len();
        let row = |i: usize, y: &mut Vec4| {
            let w = &self.weight[i * n..(i + 1) * n];
            let (a, ar) = x.as_chunks::<4>();
            let (b, br) = w.as_chunks::<4>();
            let mut sum = [Vec4::ZERO; 4];
            for (v, k) in a.iter().zip(b) {
                for j in 0..4 {
                    sum[j] += v[j] * k[j];
                }
            }
            let mut total = (sum[0] + sum[1]) + (sum[2] + sum[3]) + Vec4::splat(self.bias[i]);
            for (&v, &k) in ar.iter().zip(br) {
                total += v * k;
            }
            if residual {
                *y += total;
            } else {
                *y = total;
            }
        };
        if out.len() * n >= WIDTH * WIDTH {
            out.par_iter_mut()
                .with_min_len(128)
                .enumerate()
                .for_each(|(i, y)| row(i, y));
        } else {
            for (i, y) in out.iter_mut().enumerate() {
                row(i, y);
            }
        }
    }
}

struct Block {
    norm: Affine,
    up: Affine,
    down: Affine,
}

pub(super) struct Model {
    blocks: Vec<Block>,
    start: Affine,
    norm: Affine,
    output: Affine,
    mu: Vec<f32>,
    scale: Vec<f32>,
    mean: Vec<f32>,
    std: Vec<f32>,
    lengths: Vec<f32>,
    freq: Vec<f32>,
}

struct Scratch {
    hidden: Vec<Vec4>,
    normalized: Vec<Vec4>,
    wide: Vec<Vec4>,
}
impl Scratch {
    fn new() -> Self {
        Self {
            hidden: vec![Vec4::ZERO; WIDTH],
            normalized: vec![Vec4::ZERO; WIDTH],
            wide: vec![Vec4::ZERO; WIDTH * 2],
        }
    }
}

impl Model {
    pub(super) fn load(path: &Path) -> Option<Self> {
        let mut file = Loader::open(path)?;
        let mut blocks = Vec::with_capacity(5);
        for i in 0..5 {
            blocks.push(Block {
                norm: file.affine(&format!("blocks.{i}.0"), WIDTH, 0)?,
                up: file.affine(&format!("blocks.{i}.1"), WIDTH * 2, WIDTH)?,
                down: file.affine(&format!("blocks.{i}.3"), WIDTH, WIDTH * 2)?,
            });
        }
        let model = Self {
            blocks,
            mu: file.tensor("control_mean", &[32])?,
            scale: file.tensor("control_scale", &[32])?,
            norm: file.affine("end.0", WIDTH, 0)?,
            output: file.affine("end.1", 58, WIDTH)?,
            freq: file.tensor("freq", &[32])?,
            lengths: file.tensor("lengths", &[19])?,
            mean: file.tensor("mean", &[58])?,
            start: file.affine("start", WIDTH, 154)?,
            std: file.tensor("std", &[58])?,
        };
        if file.offset != SIZE - HEADER - 8
            || file.checksum.finalize() != 0xa7edfd71
            || model.scale.iter().chain(&model.std).any(|&s| s <= 0.)
            || model.lengths.iter().any(|x| !(0.015..1.1).contains(x))
        {
            return None;
        }
        Some(model)
    }

    fn denoise(&self, x: &[Vec4; 58], goal: &[f32; 32], t: f32, state: &mut Scratch) -> [Vec4; 58] {
        let mut input = [Vec4::ZERO; 154];
        input[..58].copy_from_slice(x);
        for i in 0..32 {
            let (s, c) = (t * self.freq[i]).sin_cos();
            input[58 + i] = Vec4::splat(s);
            input[90 + i] = Vec4::splat(c);
            input[122 + i] =
                Vec4::splat(((goal[i] - self.mu[i]) / self.scale[i]).clamp(-5., 5.) * 1.75);
        }
        let Scratch {
            hidden,
            normalized,
            wide,
        } = state;
        self.start.linear(&input, hidden, false);
        for block in &self.blocks {
            block.norm.norm(hidden, normalized);
            block.up.linear(normalized, wide, false);
            for v in wide.iter_mut() {
                *v /= Vec4::ONE + (-*v).exp();
            }
            block.down.linear(wide, hidden, true);
        }
        self.norm.norm(hidden, normalized);
        let mut clean = [Vec4::ZERO; 58];
        self.output.linear(normalized, &mut clean, false);
        clean
    }

    pub(super) fn predict(&self, goal: [f32; 32], seed: u64) -> Option<Hypotheses> {
        if goal.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let mut x = noise(seed);
        let mut state = Scratch::new();
        let (mut s, mut a) = std::f32::consts::FRAC_PI_2.sin_cos();
        for i in 0..STEPS {
            let t = (STEPS - i) as f32 / STEPS as f32;
            let next = (STEPS - i - 1) as f32 / STEPS as f32;
            let clean = self.denoise(&x, &goal, t, &mut state);
            let (ns, na) = (next * std::f32::consts::FRAC_PI_2).sin_cos();
            for j in 0..58 {
                x[j] = clean[j] * na + (x[j] - clean[j] * a) * ns / s;
                if !x[j].is_finite() {
                    return None;
                }
            }
            (s, a) = (ns, na);
        }
        for i in 0..58 {
            x[i] = x[i] * self.std[i] + Vec4::splat(self.mean[i]);
        }
        let poses = std::array::from_fn(|k| skeleton(x.map(|v| v[k]), &self.lengths));
        poses
            .iter()
            .flatten()
            .flatten()
            .all(|v| v.is_finite() && v.abs() < 16.)
            .then_some(poses)
    }

    pub(super) fn propose(&self, scene: &Scene, actor: usize, seed: u64) -> Option<Hypotheses> {
        if scene.locks.pose {
            return None;
        }
        let f = scene.figures.get(actor)?;
        let goal = controls(&Joint::ALL.map(|j| f.joint(j).to_array()))?;
        self.predict(goal, seed)
    }
}

// Reproduce the CPU randn([4,58]) layout: MT19937 low 24 bits, vector
// Box–Muller blocks and the redrawn final partial block. No global RNG.
fn noise(seed: u64) -> [Vec4; 58] {
    let mut state = [0u32; 624];
    state[0] = seed as u32;
    for i in 1..624 {
        let p = state[i - 1];
        state[i] = 1812433253u32
            .wrapping_mul(p ^ (p >> 30))
            .wrapping_add(i as u32);
    }
    let uniform: [f32; 248] = std::array::from_fn(|i| {
        let v = (state[i] & 0x80000000) | (state[i + 1] & 0x7fffffff);
        state[i] = state[(i + 397) % 624] ^ (v >> 1) ^ if v & 1 == 1 { 0x9908b0df } else { 0 };
        let mut y = state[i];
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c5680;
        y ^= (y << 15) & 0xefc60000;
        y ^= y >> 18;
        (y & 0xffffff) as f32 / 16777216.
    });
    let mut flat = [0.; 232];
    for k in 0..15 {
        let (src, dst) = if k == 14 {
            (232, 216)
        } else {
            (16 * k, 16 * k)
        };
        for i in 0..8 {
            let radius = (-2. * (1. - uniform[src + i]).ln()).sqrt();
            let (sn, cs) = (std::f32::consts::TAU * uniform[src + 8 + i]).sin_cos();
            flat[dst + i] = radius * cs;
            flat[dst + i + 8] = radius * sn;
        }
    }
    std::array::from_fn(|j| Vec4::from_array(std::array::from_fn(|k| flat[k * 58 + j])))
}

fn unit(v: Vec3) -> Vec3 {
    v / v.length().max(1e-7)
}

fn skeleton(raw: [f32; 58], lengths: &[f32]) -> JointSet {
    let mut joints = [Vec3::ZERO; 20];
    for (i, &parent) in PARENTS.iter().enumerate() {
        let v = Vec3::from_slice(&raw[3 * i..3 * i + 3]);
        joints[i + 1] = joints[parent] + unit(v) * lengths[i];
    }
    let low = joints.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let lift = (0.03 - low).max(raw[57]);
    joints.map(|mut v| {
        v.y += lift;
        v.to_array()
    })
}

/// The fallback is still geometry-conditioned diffusion. World position,
/// orientation and camera are deliberately excluded from the 32 controls.
pub(super) fn controls(joints: &JointSet) -> Option<[f32; 32]> {
    let q = joints.map(Vec3::from_array);
    if q.iter().any(|p| !p.is_finite()) {
        return None;
    }
    let up = unit(q[2] - q[0]);
    let front = unit((q[8] - q[4]).cross(up));
    if up.length_squared() < 0.99 || front.length_squared() < 0.99 {
        return None;
    }
    let axis = up.cross(front);
    let local = |v: Vec3| Vec3::new(v.dot(axis), v.dot(up), v.dot(front));
    let origin = (q[4] + q[8]) * 0.5;
    let mut goal = [0.; 32];
    goal[0] = q[0].y;
    goal[1..4].copy_from_slice(&up.to_array());
    goal[4] = front.x;
    for (i, j) in [14, 18].into_iter().enumerate() {
        goal[5 + 3 * i..8 + 3 * i].copy_from_slice(&(q[j] - q[0]).to_array());
        goal[11 + i] = q[j - 1].z - q[0].z;
    }
    for (i, j) in [7, 11, 5, 9].into_iter().enumerate() {
        goal[13 + 3 * i..16 + 3 * i].copy_from_slice(&local(q[j] - origin).to_array());
    }
    for (i, j) in [7, 11].into_iter().enumerate() {
        goal[25 + 3 * i..28 + 3 * i].copy_from_slice(&unit(local(q[j] - q[j - 1])).to_array());
    }
    goal[31] = q[7].distance(q[11]);
    goal.iter().all(|v| v.is_finite()).then_some(goal)
}
