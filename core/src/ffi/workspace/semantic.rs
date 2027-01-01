//! Offline MiniLM + Irism V5 control regressor. Read the exact tensors
//! used by the Windows encoder one projection at a time on a worker.
#[path = "semantic/kernel.rs"]
mod kernel;
#[path = "semantic/tokenizer.rs"]
mod tokenizer;
#[path = "semantic/weights.rs"]
mod weights;
use kernel::{attention, dense, gelu, norm, pool, project};
use std::path::Path;
use weights::Weights;
const D: usize = 384;

fn block(file: &mut Weights, layer: usize, x: Vec<f32>, len: usize) -> Option<Vec<f32>> {
    let (query, key, value, output, ln1, up, down, ln2) = if layer < 10 {
        let p = format!("encoder.layer.{layer}");
        (
            project(file, &format!("{p}.attention.self.query"), &x, D, D)?,
            project(file, &format!("{p}.attention.self.key"), &x, D, D)?,
            project(file, &format!("{p}.attention.self.value"), &x, D, D)?,
            format!("{p}.attention.output.dense"),
            format!("{p}.attention.output.LayerNorm"),
            format!("{p}.intermediate.dense"),
            format!("{p}.output.dense"),
            format!("{p}.output.LayerNorm"),
        )
    } else {
        // Irism replaces the last two blocks with tuned weights, stored as
        // contiguous Q, K and V projections in a single matrix.
        let p = layer - 10;
        let w = file.read(&format!("{p}.qkv.weight"), &[3 * D, D])?;
        let b = file.read(&format!("{p}.qkv.bias"), &[3 * D])?;
        let qkv = |i: usize| dense(&x, &w[i * D * D..(i + 1) * D * D], &b[i * D..(i + 1) * D]);
        (
            qkv(0),
            qkv(1),
            qkv(2),
            format!("{p}.out"),
            format!("{p}.ln1"),
            format!("{p}.up"),
            format!("{p}.down"),
            format!("{p}.ln2"),
        )
    };
    let att = attention(&query, &key, &value, len);
    drop((query, key, value));
    let mut residual = project(file, &output, &att, D, D)?;
    norm(file, &ln1, &mut residual, Some(&x))?;
    let mut middle = project(file, &up, &residual, D, 4 * D)?;
    gelu(&mut middle);
    let mut next = project(file, &down, &middle, 4 * D, D)?;
    norm(file, &ln2, &mut next, Some(&residual))?;
    next.iter().all(|v| v.is_finite()).then_some(next)
}

fn forward(dir: &Path, mut ids: Vec<Vec<usize>>) -> Option<Vec<[f32; 32]>> {
    let len = ids.iter().map(Vec::len).max()?;
    if !(2..=128).contains(&len) {
        return None;
    }
    // Windows encode_batch returns right-padded ids. encoder.prefix counts
    // these existing pad tokens when constructing the attention mask.
    for tokens in &mut ids {
        tokens.resize(len, 1);
    }
    let mut base = Weights::open(&dir.join("model.safetensors"))?;
    let mut tuned = Weights::open(&dir.join("language.safetensors"))?;
    let mut x = base.embeddings(&ids)?;
    norm(&mut base, "embeddings.LayerNorm", &mut x, None)?;
    for layer in 0..12 {
        x = block(
            if layer < 10 { &mut base } else { &mut tuned },
            layer,
            x,
            len,
        )?;
    }
    let two = pool(&x, &tuned.read("pool", &[2, D])?, len);
    let mut hidden = project(&mut tuned, "head.0", &two, D, 512)?;
    gelu(&mut hidden);
    let controls = project(&mut tuned, "head.2", &hidden, 512, 32)?;
    let mean = tuned.read("mean", &[32])?;
    let scale = tuned.read("scale", &[32])?;
    let mut goals = Vec::with_capacity(ids.len());
    for pair in controls.chunks_exact(64) {
        let goal: [f32; 32] =
            std::array::from_fn(|i| pair[if i < 13 { i } else { i + 32 }] * scale[i] + mean[i]);
        if !goal.iter().all(|v| v.is_finite()) {
            return None;
        }
        goals.push(goal);
    }
    Some(goals)
}

pub(super) fn regress(dir: &Path, prompts: &[String]) -> Option<Vec<[f32; 32]>> {
    if !(1..=6).contains(&prompts.len())
        || prompts
            .iter()
            .any(|s| s.trim().is_empty() || s.chars().count() > 1024)
    {
        return None;
    }
    forward(dir, tokenizer::tokenize(dir, prompts)?)
}
