//! Editable centre lines. Sparse RGBA tiles are only the display/export cache.
//! Undo shares all untouched paths and their per-node pressure-derived widths.
use crate::*;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod raster;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct VectorNode {
    pub point: [f32; 2],
    pub width: f32,
}
impl VectorNode {
    pub fn new(x: f32, y: f32, width: f32) -> Self {
        Self {
            point: [x, y],
            width,
        }
    }
    fn valid(self) -> bool {
        self.point.iter().all(|v| v.abs() <= 1_000_000.) && (0.01..=4096.).contains(&self.width)
    }
    fn pos(self) -> Vec2 {
        Vec2::from(self.point)
    }
    fn interpolate(self, b: Self, t: f32) -> Self {
        Self {
            point: self.pos().lerp(b.pos(), t).to_array(),
            width: self.width + (b.width - self.width) * t,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct VectorPath {
    pub color: Rgba,
    pub nodes: Vec<VectorNode>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct VectorDrawing {
    pub paths: Vec<Arc<VectorPath>>,
}

/// Segment hits use the fraction from node i to i+1.
#[derive(Clone, Copy, Debug)]
pub struct VectorHit {
    pub path: usize,
    pub segment: usize,
    pub t: f32,
}

#[derive(Debug)]
pub enum VectorEdit {
    Add(VectorPath),
    Move(usize, usize, [f32; 2]),
    Insert(VectorHit),
    Remove(usize, usize),
    Width(usize, usize, f32),
    Trim(VectorHit),
    Delete(usize),
    Rasterize,
}

impl VectorDrawing {
    pub(crate) fn valid(&self) -> bool {
        self.paths.len() <= 4096
            && self.paths.iter().all(|p| {
                (2..=MAX_POINTS).contains(&p.nodes.len())
                    && p.color[3] != 0
                    && p.nodes.iter().all(|n| n.valid())
            })
            && self.paths.iter().map(|p| p.nodes.len()).sum::<usize>() <= 131_072
    }

    pub fn nearest_node(&self, point: [f32; 2], radius: f32) -> Option<(usize, usize)> {
        let mut result = None;
        let mut best = radius;
        for (i, p) in self.paths.iter().enumerate() {
            for (j, node) in p.nodes.iter().enumerate() {
                let d = node.pos().distance(point.into());
                if d <= best {
                    best = d;
                    result = Some((i, j));
                }
            }
        }
        result
    }

    pub fn nearest_segment(&self, point: [f32; 2], radius: f32) -> Option<VectorHit> {
        let point = Vec2::from(point);
        let mut result = None;
        let mut best = f32::INFINITY;
        for (path, p) in self.paths.iter().enumerate() {
            for (segment, pair) in p.nodes.windows(2).enumerate() {
                let a = pair[0].pos();
                let ab = pair[1].pos() - a;
                let t = ((point - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0., 1.);
                let node = pair[0].interpolate(pair[1], t);
                let d = node.pos().distance(point);
                if d <= radius + node.width * 0.5 && d <= best {
                    best = d;
                    result = Some(VectorHit { path, segment, t });
                }
            }
        }
        result
    }

    pub(crate) fn mesh_transform(&mut self,grid:&MeshGrid,dst:[usize;2])->Option<Ink>{
        let [l,t,r,b]=grid.bounds();
        let [cols,rows]=grid.dimensions();
        let spacing=(((r-l)as f32/(cols-1)as f32).min((b-t)as f32/(rows-1)as f32)/8.).clamp(2.,40.);
        let map=|node:VectorNode|{
            let p=node.point.map(f64::from);
            let q=glam::DVec2::from(grid.point(p));
            let dx=glam::DVec2::from(grid.point([p[0]+0.5,p[1]]))-glam::DVec2::from(grid.point([p[0]-0.5,p[1]]));
            let dy=glam::DVec2::from(grid.point([p[0],p[1]+0.5]))-glam::DVec2::from(grid.point([p[0],p[1]-0.5]));
            VectorNode{point:q.as_vec2().to_array(),width:(node.width*dx.perp_dot(dy).abs().sqrt()as f32).clamp(0.01,4096.)}
        };
        let mut total=0;
        for path in &mut self.paths{
            let mut nodes=vec![map(path.nodes[0])];
            for pair in path.nodes.windows(2){
                let count=(pair[0].pos().distance(pair[1].pos())/spacing).ceil().max(1.) as usize;
                if nodes.len()+count>MAX_POINTS || total+nodes.len()+count>131072{return None;}
                for k in 1..=count {
                    nodes.push(map(pair[0].interpolate(pair[1],k as f32/count as f32)));
                }
            }
            total+=nodes.len();
            Arc::make_mut(path).nodes=nodes;
        }
        if !self.valid(){return None;}
        self.render(dst[0],dst[1],None)
    }
    pub(crate) fn transform(&mut self, tr: Transform, dst: [usize; 2]) -> Option<Ink> {
        for path in &mut self.paths {
            for node in &mut Arc::make_mut(path).nodes {
                let [x, y] = node.point.map(f64::from);
                let q = glam::DVec2::from(tr.point(x, y));
                let dx = glam::DVec2::from(tr.point(x + 1., y)) - q;
                let dy = glam::DVec2::from(tr.point(x, y + 1.)) - q;
                node.point = q.as_vec2().to_array();
                node.width = (node.width * dx.perp_dot(dy).abs().sqrt() as f32).clamp(0.01, 4096.);
            }
        }
        if !self.valid() {
            return None;
        }
        self.render(dst[0], dst[1], None)
    }

    fn change(&mut self, edit: VectorEdit) -> Option<()> {
        use VectorEdit::*;
        match edit {
            Add(path) => self.paths.push(Arc::new(path)),
            Move(i, j, point) => {
                Arc::make_mut(self.paths.get_mut(i)?)
                    .nodes
                    .get_mut(j)?
                    .point = point
            }
            Width(i, j, width) => {
                Arc::make_mut(self.paths.get_mut(i)?)
                    .nodes
                    .get_mut(j)?
                    .width = width
            }
            Insert(hit) => {
                let path = Arc::make_mut(self.paths.get_mut(hit.path)?);
                let i = hit.segment;
                if i >= path.nodes.len() - 1 || !(0.001..=0.999).contains(&hit.t) {
                    return None;
                }
                let node = path.nodes[i].interpolate(path.nodes[i + 1], hit.t);
                path.nodes.insert(i + 1, node);
            }
            Remove(i, j) => {
                let path = Arc::make_mut(self.paths.get_mut(i)?);
                if path.nodes.len() <= 2 || j >= path.nodes.len() {
                    return None;
                }
                path.nodes.remove(j);
            }
            Delete(i) => {
                self.paths.get(i)?;
                self.paths.remove(i);
            }
            Trim(hit) => self.trim(hit)?,
            Rasterize => return None,
        }
        self.valid().then_some(())
    }

    // Cut the open interval around the click. Parameterize by segment index
    // plus its fractional position, so adjacent-node crossings are identical.
    fn trim(&mut self, hit: VectorHit) -> Option<()> {
        let p = self.paths.get(hit.path)?;
        let end = p.nodes.len() - 1;
        if hit.segment >= end || !(0.0..=1.).contains(&hit.t) {
            return None;
        }
        let click = hit.segment as f64 + hit.t as f64;
        let mut left = 0.;
        let mut right = end as f64;
        // Small runs of neighbouring segments usually occupy a tight
        // rectangle. Reject whole runs before testing individual crossings.
        let mut ranges = vec![];
        for (k, other) in self.paths.iter().enumerate() {
            for start in (0..other.nodes.len() - 1).step_by(32) {
                let run = &other.nodes[start..(start + 33).min(other.nodes.len())];
                let mut lo = run[0].pos();
                let mut hi = lo;
                for n in &run[1..] {
                    lo = lo.min(n.pos());
                    hi = hi.max(n.pos());
                }
                ranges.push((lo, hi, k, start, run));
            }
        }
        let mut budget = 64_000_000usize;
        for (i, pair) in p.nodes.windows(2).enumerate() {
            let lo = pair[0].pos().min(pair[1].pos());
            let hi = pair[0].pos().max(pair[1].pos());
            let a = pair[0].pos().as_dvec2();
            let r = pair[1].pos().as_dvec2() - a;
            budget = budget.checked_sub(ranges.len())?;
            for &(min, max, k, start, run) in &ranges {
                if lo.x > max.x || lo.y > max.y || hi.x < min.x || hi.y < min.y {
                    continue;
                }
                budget = budget.checked_sub(run.len() - 1)?;
                for (offset, edge) in run.windows(2).enumerate() {
                    let j = start + offset;
                    if hit.path == k && i.abs_diff(j) <= 1 {
                        continue;
                    }
                    let b = edge[0].pos().as_dvec2();
                    let s = edge[1].pos().as_dvec2() - b;
                    let det = r.perp_dot(s);
                    if det.abs() < 1e-10 {
                        continue;
                    }
                    let t = (b - a).perp_dot(s) / det;
                    let u = (b - a).perp_dot(r) / det;
                    if !(0.0..=1.).contains(&u) || !(0.0..=1.).contains(&t) {
                        continue;
                    }
                    let v = i as f64 + t;
                    if (v - click).abs() < 1e-6 && v > 0. && v < end as f64 {
                        return None;
                    }
                    if v < click && v > left {
                        left = v;
                    }
                    if v > click && v < right {
                        right = v;
                    }
                }
            }
        }
        let mut kept = Vec::new();
        let mut keep = |lo: f64, hi: f64| {
            if hi - lo < 1e-6 {
                return;
            }
            let mut nodes = vec![];
            for i in lo.floor() as usize..=hi.ceil() as usize {
                if i == lo.floor() as usize && lo.fract() > 0. {
                    nodes.push(p.nodes[i].interpolate(p.nodes[i + 1], lo.fract() as f32));
                } else if i == hi.ceil() as usize && hi.fract() > 0. {
                    nodes.push(p.nodes[i - 1].interpolate(p.nodes[i], hi.fract() as f32));
                } else {
                    nodes.push(p.nodes[i]);
                }
            }
            kept.push(Arc::new(VectorPath {
                nodes,
                color: p.color,
            }));
        };
        keep(0., left);
        keep(right, end as f64);
        self.paths.splice(hit.path..=hit.path, kept);
        Some(())
    }
}

impl Page {
    pub fn vector(&self, index: usize) -> Option<&VectorDrawing> {
        self.layers.get(index)?.extra.vector.as_ref()
    }
}

impl Engine {
    pub fn add_vector_layer(&mut self, name: &str) -> bool {
        if name.trim().is_empty() {
            return false;
        }
        self.edit(|s| {
            let p = &mut s.page;
            if p.layer_count() >= MAX_LAYERS || !p.parent_unlocked(p.active) {
                return false;
            }
            let mut layer = p.fresh(name.trim());
            layer.kind = Kind::Vector;
            Arc::make_mut(&mut layer.extra).vector = Some(VectorDrawing::default());
            let i = if p.current().kind == Kind::Group {
                layer.parent = Some(p.current().id);
                p.active
            } else {
                layer.parent = p.current().parent;
                p.active + 1
            };
            p.layers.insert(i, layer);
            p.active = i;
            p.editable(i)
        })
    }
    pub fn edit_vector(&mut self, id: u32, edit: VectorEdit) -> bool {
        if self.target() != Target::Pixels || self.selected_layers().len() != 1 {
            return false;
        }
        self.edit(|s| {
            let p = &mut s.page;
            let i = p.active;
            if p.current().id != id || !p.editable(i) || p.current().alpha_lock {
                return false;
            }
            let Some(old) = p.vector(i) else { return false };
            if matches!(edit, VectorEdit::Rasterize) {
                let l = &mut p.layers[i];
                Arc::make_mut(&mut l.extra).vector = None;
                l.kind = Kind::Paint;
                return true;
            }
            let cache = matches!(edit, VectorEdit::Add(_)).then_some(&p.layers[i].tiles);
            let mut next = old.clone();
            if next.change(edit).is_none() || next == *old {
                return false;
            }
            let Some(ink) = next.render(p.w, p.h, cache) else {
                return false;
            };
            let l = &mut p.layers[i];
            l.tiles = ink;
            Arc::make_mut(&mut l.extra).vector = Some(next);
            true
        })
    }
}
