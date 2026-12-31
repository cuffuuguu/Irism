//! Editable centre lines. Sparse RGBA tiles are only the display/export cache.
//! Undo shares all untouched paths and their per-node pressure-derived widths.
use crate::*;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, sync::Arc};

mod nib;
pub use nib::VectorTip;
mod correct;
pub use correct::{VectorCorrection, VectorRetrace};
mod brush;
pub use brush::VectorBrush;
mod raster;
mod sweep;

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
    /// Only an explicitly closed loop has a shared first and last node.
    /// Old IRSP paths and strokes ending at their start remain open.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) closed_paths: BTreeSet<usize>,
    /// A source curve with extra handles can extend beyond the straight
    /// segment mask. Its cached ink must not survive as a detached arc.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) curved_paths: BTreeSet<usize>,
    /// Absent entries use the original round brush, including older IRSPs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    tips: BTreeMap<usize, VectorTip>,
    /// Reframing the page must not change which grain samples are visible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grain_origin: Option<[i32; 2]>,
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
    /// The original and its symmetry copies share one history step.
    AddStrokes(Vec<VectorPath>),
    Move(usize, usize, [f32; 2]),
    /// (path, node) pairs can span strokes. A repeated loop endpoint is
    /// one logical node, even when both indices are present.
    MoveNodes(BTreeSet<(usize, usize)>, [f32; 2]),
    ScaleWidths(BTreeSet<(usize, usize)>, f32),
    /// Bridge open endpoints, or close one stroke by joining its ends.
    Join((usize, usize), (usize, usize)),
    /// Apply the drawing color, preserving the original stroke opacity.
    Recolor(usize, Rgb),
    SetTips(BTreeSet<usize>, VectorTip),
    Correct(VectorCorrection),
    Brush(VectorBrush, Vec<[f32; 2]>, f32),
    Insert(VectorHit),
    Remove(usize, usize),
    Width(usize, usize, f32),
    Trim(VectorHit),
    /// A single gesture, always resolved against the unmodified drawing.
    TrimSweep(Vec<[f32; 2]>, f32),
    Delete(usize),
    Rasterize,
}

/// One path in the old drawing and its replacement range in the new one.
type Replacement = (usize, std::ops::Range<usize>);

impl VectorDrawing {
    pub fn is_closed(&self, index: usize) -> bool {
        self.closed_paths.contains(&index)
    }

    /// Include the caps. Along a segment both the center and the radius
    /// interpolate linearly, so their extrema are at the control points.
    pub(crate) fn ink_bounds(&self) -> Option<[i32; 4]> {
        let mut nodes = self.paths.iter().flat_map(|path| &path.nodes);
        let first = nodes.next()?;
        let mut lo = first.pos() - Vec2::splat(first.width * 0.5);
        let mut hi = first.pos() + Vec2::splat(first.width * 0.5);
        for n in nodes {
            let radius = Vec2::splat(n.width * 0.5);
            lo = lo.min(n.pos() - radius);
            hi = hi.max(n.pos() + radius);
        }
        Some([lo.x.floor() as i32, lo.y.floor() as i32, hi.x.ceil() as i32, hi.y.ceil() as i32])
    }

    pub fn extends_beyond(&self, w: usize, h: usize) -> bool {
        self.ink_bounds().is_some_and(|[l, t, r, b]| {
            l < 0 || t < 0 || r > w as i32 || b > h as i32
        })
    }

    fn replace_with_open_paths(&mut self, index: usize, count: usize) {
        self.tips = self.tips.iter().filter_map(|(&i, &tip)| {
            if i == index { None } else { Some((if i > index { i - 1 + count } else { i }, tip)) }
        }).collect();
        for indices in [&mut self.closed_paths, &mut self.curved_paths] {
            *indices = indices.iter().filter_map(|&i| {
                if i == index { None } else if i > index { Some(i - 1 + count) } else { Some(i) }
            }).collect();
        }
    }

    fn update_node(&mut self, i: usize, j: usize, op: impl FnOnce(&mut VectorNode)) -> Option<()> {
        let closed = self.is_closed(i);
        let nodes = &mut Arc::make_mut(self.paths.get_mut(i)?).nodes;
        op(nodes.get_mut(j)?);
        let last = nodes.len() - 1;
        if closed && (j == 0 || j == last) {
            nodes[last - j] = nodes[j];
        }
        Some(())
    }

    fn update_nodes(
        &mut self,
        nodes: BTreeSet<(usize, usize)>,
        op: impl Fn(&mut VectorNode),
    ) -> Option<()> {
        if nodes.is_empty() || nodes.len() > 131_072 {
            return None;
        }
        for &(i, j) in &nodes {
            if self.is_closed(i)
                && j == self.paths.get(i)?.nodes.len() - 1
                && nodes.contains(&(i, 0))
            {
                continue;
            }
            self.update_node(i, j, &op)?;
        }
        Some(())
    }

    pub(crate) fn valid(&self) -> bool {
        self.paths.len() <= 4096
            && self.tips.iter().all(|(&i, &tip)| i < self.paths.len() && tip != VectorTip::Round)
            && self.curved_paths.iter().all(|i| *i < self.paths.len())
            && self.closed_paths.iter().all(|&i| self.paths.get(i).is_some_and(|p| {
                p.nodes.len() >= 3 && p.nodes.first() == p.nodes.last()
            }))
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

    pub fn can_join_endpoint(&self, (i, j): (usize, usize)) -> bool {
        self.paths.get(i).is_some_and(|p| {
            p.nodes.len() >= 2 && (j == 0 || j == p.nodes.len() - 1)
        })
            && !self.is_closed(i)
            && !self.curved_paths.contains(&i)
    }

    pub fn can_join(&self, a: (usize, usize), b: (usize, usize)) -> bool {
        if a == b || !self.can_join_endpoint(a) || !self.can_join_endpoint(b) {
            return false;
        }
        let (p, q) = (&self.paths[a.0], &self.paths[b.0]);
        let weld = p.nodes[a.1].point == q.nodes[b.1].point;
        if a.0 == b.0 {
            return (4..=MAX_POINTS).contains(&(p.nodes.len() + usize::from(!weld)));
        }
        p.color == q.color && self.tip(a.0) == self.tip(b.0)
            && p.nodes.len() + q.nodes.len() - usize::from(weld) <= MAX_POINTS
    }

    /// Excluding the drag origin lets two coincident endpoints be joined.
    pub fn nearest_endpoint(
        &self,
        point: [f32; 2],
        radius: f32,
        exclude: Option<(usize, usize)>,
    ) -> Option<(usize, usize)> {
        let mut result = None;
        let mut best = radius;
        for (i, path) in self.paths.iter().enumerate() {
            if !self.can_join_endpoint((i, 0)) {
                continue;
            }
            for j in [0, path.nodes.len() - 1] {
                if Some((i, j)) == exclude {
                    continue;
                }
                let d = path.nodes[j].pos().distance(point.into());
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
        for (i,path) in self.paths.iter_mut().enumerate(){
            let mut nodes=vec![map(path.nodes[0])];
            for pair in path.nodes.windows(2){
                let count=(pair[0].pos().distance(pair[1].pos())/spacing).ceil().max(1.) as usize;
                if nodes.len()+count>MAX_POINTS || total+nodes.len()+count>131072{return None;}
                for k in 1..=count {
                    nodes.push(map(pair[0].interpolate(pair[1],k as f32/count as f32)));
                }
            }
            total+=nodes.len();
            if self.closed_paths.contains(&i) {
                let first=nodes[0];
                *nodes.last_mut()?=first;
            }
            Arc::make_mut(path).nodes=nodes;
        }
        if !self.valid(){return None;}
        self.render(dst[0],dst[1],None)
    }
    pub(crate) fn transform(&mut self, tr: Transform, dst: [usize; 2]) -> Option<Ink> {
        if self.tips.values().any(|t| *t == VectorTip::Pencil) {
            let [x, y] = self.grain_origin.unwrap_or_default().map(f64::from);
            let origin = tr.point(x, y).map(|v| v.round() as i32);
            self.grain_origin = (origin != [0; 2]).then_some(origin);
        }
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

    fn change(&mut self, edit: VectorEdit) -> Option<Vec<Replacement>> {
        use VectorEdit::*;
        let mut changes = match &edit {
            Move(i, ..) | Width(i, ..) | Recolor(i, _) | Remove(i, _) => vec![(*i, *i..i.checked_add(1)?)],
            Insert(hit) => vec![(hit.path, hit.path..hit.path.checked_add(1)?)],
            Delete(i) => vec![(*i, *i..*i)],
            MoveNodes(nodes, _) | ScaleWidths(nodes, _) => {
                let mut paths: Vec<_> = nodes.iter().map(|&(i, _)| i).collect();
                paths.dedup();
                paths.into_iter().map(|i| (i, i..i.saturating_add(1))).collect()
            }
            Join((i, _), (k, _)) => {
                let (a, b) = (*i.min(k), *i.max(k));
                let mut changes = vec![(a, a..a.saturating_add(1))];
                if a != b {
                    changes.push((b, b..b));
                }
                changes
            }
            _ => Vec::new(),
        };
        match edit {
            Add(path) => self.paths.push(Arc::new(path)),
            AddStrokes(paths) => {
                if !(1..=12).contains(&paths.len()) {
                    return None;
                }
                self.paths.extend(paths.into_iter().map(Arc::new));
            }
            Move(i, j, point) => self.update_node(i, j, |n| n.point = point)?,
            MoveNodes(nodes, delta) => self.update_nodes(nodes, |n| {
                n.point = (n.pos() + Vec2::from(delta)).to_array()
            })?,
            ScaleWidths(nodes, factor) => {
                if !factor.is_finite() || factor <= 0. {
                    return None;
                }
                self.update_nodes(nodes, |n| n.width *= factor)?;
            }
            Join(a, b) => self.join(a, b)?,
            Recolor(i, rgb) => {
                let path = Arc::make_mut(self.paths.get_mut(i)?);
                path.color[..3].copy_from_slice(&rgb);
            }
            SetTips(paths, tip) => {
                if paths.is_empty() || paths.iter().any(|&i| !self.supports_line_correction(i)) {
                    return None;
                }
                for i in paths {
                    if self.tip(i) != tip {
                        self.set_tip(i, tip);
                        changes.push((i, i..i + 1));
                    }
                }
            }
            Correct(op) => {
                let i = op.path();
                let result = self.preview_correction(&op)?;
                self.paths[i] = Arc::new(result);
                changes.push((i, i..i + 1));
            }
            Brush(mode, trace, radius) => changes = self.brush(mode, trace, radius)?,
            Width(i, j, width) => self.update_node(i, j, |n| n.width = width)?,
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
                let closed = self.is_closed(i);
                let path = Arc::make_mut(self.paths.get_mut(i)?);
                if path.nodes.len() <= 2 + usize::from(closed) || j >= path.nodes.len() {
                    return None;
                }
                if closed && (j == 0 || j == path.nodes.len() - 1) {
                    path.nodes.remove(0);
                    let first = path.nodes[0];
                    *path.nodes.last_mut()? = first;
                } else {
                    path.nodes.remove(j);
                }
            }
            Delete(i) => {
                self.paths.get(i)?;
                self.paths.remove(i);
                self.replace_with_open_paths(i, 0);
            }
            Trim(hit) => changes = self.trim_paths(Some(hit), &[], 0.)?,
            TrimSweep(trace, radius) => changes = self.trim_paths(None, &trace, radius)?,
            Rasterize => return None,
        }
        if !self.tips.values().any(|t| *t == VectorTip::Pencil) {
            self.grain_origin = None;
        }
        self.valid().then_some(changes)
    }

    fn join(&mut self, a: (usize, usize), b: (usize, usize)) -> Option<()> {
        if !self.can_join(a, b) {
            return None;
        }
        // Keep the earlier slot regardless of drag direction. Reversing a
        // path reverses the associated pressure samples as a unit.
        let ((i, from), (k, to)) = if a < b { (a, b) } else { (b, a) };
        if i == k {
            let nodes = &mut Arc::make_mut(&mut self.paths[i]).nodes;
            let mut first = nodes[0];
            if first.point == nodes[to].point {
                first.width = first.width.max(nodes[to].width);
                nodes[0] = first;
                nodes[to] = first;
            } else {
                nodes.push(first);
            }
            self.closed_paths.insert(i);
            return Some(());
        }
        let other = self.paths.remove(k);
        self.replace_with_open_paths(k, 0);
        let nodes = &mut Arc::make_mut(&mut self.paths[i]).nodes;
        if from == 0 {
            nodes.reverse();
        }
        // Two endpoints already at the same coordinate become one node.
        // Keep the wider cap rather than leave a zero-length segment.
        let last = nodes.last_mut()?;
        let weld = last.point == other.nodes[to].point;
        if weld {
            last.width = last.width.max(other.nodes[to].width);
        }
        if to == 0 {
            nodes.extend(other.nodes.iter().skip(usize::from(weld)));
        } else {
            nodes.extend(other.nodes.iter().rev().skip(usize::from(weld)));
        }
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
            if matches!(edit, VectorEdit::Rasterize) {
                let l = &mut p.layers[i];
                let Some(drawing) = Arc::make_mut(&mut l.extra).vector.take() else {
                    return false;
                };
                if drawing.rasterize_outer(l, p.w, p.h).is_none() {
                    return false;
                }
                l.kind = Kind::Paint;
                return true;
            }
            let Some(old) = p.vector(i) else { return false };
            let mut next = old.clone();
            let Some(changes) = next.change(edit) else { return false };
            if next == *old {
                return false;
            }
            let cached = &p.layers[i].tiles;
            let ink = next.render_change(p.w, p.h, old, &changes, cached);
            let Some(ink) = ink else {
                return false;
            };
            let l = &mut p.layers[i];
            l.tiles = ink;
            Arc::make_mut(&mut l.extra).vector = Some(next);
            true
        })
    }
}
