//! Editable comic lettering with ordinary raster tiles for display and interchange.
use crate::*;
use glam::{DMat3, DVec3, Vec2};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod geometry;
mod menu;
mod render;
mod story;
use geometry::*;
pub use story::StoryEntry;
pub const TEXT_PIXELS: usize = 16_777_216;
pub const TEXT_UNITS: usize = 8192;
type Pt = [f32; 2];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextBlock {
    /// Layout origin. Vertical columns run from right to left.
    pub at: Pt,
    pub content: String,
    pub family: String,
    pub size: u16,
    pub leading: u16,
    pub wrap: u16,
    pub align: TextAlign,
    pub vertical: bool,
    pub bold: bool,
    pub italic: bool,
    pub color: Rgb,
    pub stroke: u8,
    pub stroke_color: Rgb,
}
impl Default for TextBlock {
    fn default() -> Self {
        Self {
            at: [0.; 2],
            content: String::new(),
            family: "Microsoft JhengHei".into(),
            size: 48,
            leading: 125,
            wrap: 0,
            align: TextAlign::Start,
            vertical: false,
            bold: false,
            italic: false,
            color: [0; 3],
            stroke: 0,
            stroke_color: [255; 3],
        }
    }
}
impl TextBlock {
    pub fn valid(&self) -> bool {
        coord(self.at)
            && !self.content.trim().is_empty()
            && !self.content.contains('\0')
            && self.content.encode_utf16().take(TEXT_UNITS + 1).count() <= TEXT_UNITS
            && !self.family.trim().is_empty()
            && !self.family.contains(['\0', '\r', '\n'])
            && self.family.encode_utf16().count() <= 31
            && (4..=1024).contains(&self.size)
            && (50..=400).contains(&self.leading)
            && self.wrap <= 32000
            && self.stroke <= 64
    }
}
/// Single-channel glyph coverage, relative to the layout origin. Discarded after commit.
pub struct GlyphMask {
    pub origin: [i32; 2],
    pub size: [usize; 2],
    pub alpha: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BalloonShape {
    #[default]
    Ellipse,
    Rounded,
    Burst,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Balloon {
    pub a: Pt,
    pub b: Pt,
    pub shape: BalloonShape,
    /// Drag from inside the balloon towards the speaker.
    pub tail: Option<[Pt; 2]>,
    pub tail_width: f32,
    pub color: Rgb,
    pub fill: Option<Rgb>,
    pub weight: f32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Cut {
    panel: usize,
    from: Pt,
    to: Pt,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComicFrame {
    pub a: Pt,
    pub b: Pt,
    pub color: Rgb,
    pub weight: f32,
    /// Clear space between the two border strokes, in canvas pixels.
    pub gutter: f32,
    cuts: Vec<Cut>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionLines {
    pub from: Pt,
    pub to: Pt,
    pub focus: bool,
    pub color: Rgb,
    pub weight: f32,
    pub count: u16,
    /// Width of the bundle of parallel lines.
    pub span: f32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ComicObject {
    Text(TextBlock),
    Balloon(Balloon),
    Frame(ComicFrame),
    Lines(MotionLines),
}
impl ComicObject {
    pub fn valid(&self) -> bool {
        let width = |w: f32| (0.25..=256.).contains(&w);
        match self {
            Self::Text(t) => t.valid(),
            Self::Balloon(b) => {
                width(b.weight)
                    && (1.0..=4096.).contains(&b.tail_width)
                    && rect_valid(b.a, b.b)
                    && b.tail.is_none_or(|[s, t]| coord(s) && coord(t) && s != t)
            }
            Self::Frame(f) => width(f.weight) && f.panels().is_some(),
            Self::Lines(m) => {
                width(m.weight)
                    && coord(m.from)
                    && coord(m.to)
                    && Vec2::from(m.from).distance(Vec2::from(m.to)) >= 2.
                    && (2..=512).contains(&m.count)
                    && (1.0..=300_000.).contains(&m.span)
            }
        }
    }
}
/// Maps original object space to page space across moves, crops, rotation,
/// resampling and perspective edits, including transforms of parent groups.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lettering {
    object: ComicObject,
    source: [usize; 2],
    matrix: [f64; 9],
    text_bounds: Option<[f32; 4]>,
    // Only the first, disjoint CLIP caption is editable. The remaining
    // regions identify protected siblings, not additional raster layers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clip_frames: Option<Vec<[u32; 4]>>,
}
impl Lettering {
    pub fn object(&self) -> &ComicObject {
        &self.object
    }
    pub(crate) fn from_psd_text(
        text: TextBlock,
        source: [usize; 2],
        bounds: [f32; 4],
    ) -> Option<Self> {
        let item = Self {
            object: ComicObject::Text(text),
            source,
            matrix: DMat3::IDENTITY.to_cols_array(),
            text_bounds: Some(bounds),
            clip_frames: None,
        };
        item.valid().then_some(item)
    }
    pub fn partial_text_frame(&self) -> Option<[u32; 4]> {
        self.clip_frames.as_ref()?.first().copied()
    }

    pub fn protected_text_hit(&self, point: Pt) -> bool {
        let Some(frames) = &self.clip_frames else {
            return false;
        };
        let Some([x, y]) = self.local(point) else {
            return false;
        };
        frames
            .iter()
            .skip(1)
            .any(|&[l, t, r, b]| x >= l as f32 && y >= t as f32 && x < r as f32 && y < b as f32)
    }

    #[cfg(feature = "clip-interop")]
    pub(crate) fn with_clip_frames(mut self, frames: Vec<[u32; 4]>) -> Option<Self> {
        self.clip_frames = Some(frames);
        self.valid().then_some(self)
    }

    fn valid_frames(&self) -> bool {
        let Some(frames) = &self.clip_frames else {
            return true;
        };
        let ComicObject::Text(t) = &self.object else {
            return false;
        };
        let Some([l, top, r, b]) = self.text_bounds else {
            return false;
        };
        if !(2..=64).contains(&frames.len())
            || t.vertical
            || t.stroke != 0
            || t.wrap != 0
            || t.content.contains(['\r', '\n', '\t'])
        {
            return false;
        }
        let [x, y, right, bottom] = frames[0];
        if t.at != [x as f32, y as f32]
            || l >= r
            || top >= b
            || l < t.at[0]
            || top < t.at[1]
            || r > right as f32
            || b > bottom as f32
        {
            return false;
        }
        frames.iter().enumerate().all(|(i, &[x, y, r, b])| {
            x < r
                && y < b
                && r as usize <= self.source[0]
                && b as usize <= self.source[1]
                && (r - x) as usize * (b - y) as usize <= TEXT_PIXELS
                && frames[..i]
                    .iter()
                    .all(|&[u, v, a, c]| x >= a || y >= c || r <= u || b <= v)
        })
    }

    /// Region edits regenerate only one disjoint caption. Retain the existing
    /// plane outside its rectangle, including siblings sharing the same tile.
    fn edit_region(
        &self,
        old: &Self,
        mut base: Ink,
        fresh: &Ink,
        mask: &GlyphMask,
        dims: [usize; 2],
    ) -> Option<Ink> {
        let [x, y, r, b] = self.partial_text_frame()?;
        let (ComicObject::Text(prior), ComicObject::Text(text)) = (&old.object, &self.object)
        else {
            return None;
        };
        let allowed = TextBlock {
            content: text.content.clone(),
            color: text.color,
            ..prior.clone()
        };
        if !self.valid()
            || self.transform() != DMat3::IDENTITY
            || self.source != dims
            || text != &allowed
            || text.content.encode_utf16().count() > prior.content.encode_utf16().count()
        {
            return None;
        }
        // render() clips to the document. Check actual mask coverage before
        // accepting even an overhang that would otherwise have been clipped.
        let [dx, dy] = mask.origin;
        for (i, &alpha) in mask.alpha.iter().enumerate() {
            if alpha == 0 {
                continue;
            }
            let u = dx as i64 + (i % mask.size[0]) as i64;
            let v = dy as i64 + (i / mask.size[0]) as i64;
            if u < 0 || v < 0 || u >= i64::from(r - x) || v >= i64::from(b - y) {
                return None;
            }
        }
        let cols = dims[0].div_ceil(SIDE);
        for j in y as usize..b as usize {
            for i in x as usize..r as usize {
                base.set(cols, i, j, fresh.read(cols, i, j, 0), 0);
            }
        }
        base.retain(|_, tile| tile.iter().any(|&x| x != 0));
        Some(base)
    }

    pub(crate) fn transform(&self) -> DMat3 {
        DMat3::from_cols_array(&self.matrix)
    }
    pub(crate) fn apply_transform(&mut self, tr: DMat3) {
        self.matrix = (tr * self.transform()).to_cols_array();
    }
    pub(crate) fn valid(&self) -> bool {
        let m = self.transform();
        shape_ok(self.source[0], self.source[1])
            && self.matrix.iter().all(|v| v.abs() <= 1.0e12)
            && m.determinant().abs() > 1.0e-12
            && m.inverse().is_finite()
            && self.object.valid()
            && self.valid_frames()
            && matches!(self.object, ComicObject::Text(_)) == self.text_bounds.is_some()
            && self
                .text_bounds
                .is_none_or(|b| b.iter().all(|x| x.abs() < 2.0e6))
    }
    pub(crate) fn convert(&mut self, op: &Convert) -> std::io::Result<()> {
        let apply = |c: &mut Rgb| -> std::io::Result<()> {
            let v = op.run(c)?;
            c.copy_from_slice(&v);
            Ok(())
        };
        match &mut self.object {
            ComicObject::Text(t) => {
                apply(&mut t.color)?;
                apply(&mut t.stroke_color)?;
            }
            ComicObject::Balloon(b) => {
                apply(&mut b.color)?;
                if let Some(c) = &mut b.fill {
                    apply(c)?;
                }
            }
            ComicObject::Lines(m) => apply(&mut m.color)?,
            ComicObject::Frame(f) => apply(&mut f.color)?,
        }
        Ok(())
    }
    pub fn local(&self, [x, y]: Pt) -> Option<Pt> {
        let p = self.transform().inverse() * DVec3::new(x as f64, y as f64, 1.);
        let q = [(p.x / p.z) as f32, (p.y / p.z) as f32];
        coord(q).then_some(q)
    }
    pub fn page_point(&self, [x, y]: Pt) -> Option<Pt> {
        let p = self.transform() * DVec3::new(x as f64, y as f64, 1.);
        let q = [(p.x / p.z) as f32, (p.y / p.z) as f32];
        coord(q).then_some(q)
    }
    pub fn text_bounds(&self) -> Option<[f32; 4]> {
        self.text_bounds
    }
    pub fn hit(&self, point: Pt) -> bool {
        let Some(at) = self.local(point) else {
            return false;
        };
        match &self.object {
            ComicObject::Text(_) => self
                .text_bounds
                .is_some_and(|[x, y, r, b]| x <= at[0] && at[0] <= r && y <= at[1] && at[1] <= b),
            ComicObject::Balloon(b) => inside(&b.contour(), at),
            ComicObject::Frame(f) => f
                .panels()
                .is_some_and(|pp| pp.iter().any(|p| inside(p, at))),
            ComicObject::Lines(_) => false,
        }
    }
}
impl Page {
    pub fn lettering(&self, i: usize) -> Option<&Lettering> {
        self.layers.get(i)?.extra.lettering.as_ref()
    }
}

impl Engine {
    /// None creates a new sibling or child. Replacement requires the existing
    /// layer id and object class, so a stale selection cannot overwrite paint.
    pub fn put_lettering(
        &mut self,
        id: Option<u32>,
        name: &str,
        object: ComicObject,
        glyphs: Option<&GlyphMask>,
    ) -> bool {
        if !object.valid() || (id.is_none() && name.trim().is_empty()) {
            return false;
        }
        self.edit(|s| {
            let p = &mut s.page;
            let mut desc = if let Some(id) = id {
                if p.current().id != id || !p.editable(p.active) || p.current().alpha_lock {
                    return false;
                }
                let Some(old) = p.lettering(p.active) else {
                    return false;
                };
                if std::mem::discriminant(&object) != std::mem::discriminant(&old.object) {
                    return false;
                }
                Lettering {
                    object,
                    ..old.clone()
                }
            } else {
                if p.layer_count() >= MAX_LAYERS {
                    return false;
                }
                Lettering {
                    object,
                    source: [p.w, p.h],
                    matrix: DMat3::IDENTITY.to_cols_array(),
                    text_bounds: None,
                    clip_frames: None,
                }
            };
            let (ink, outer) = if desc.partial_text_frame().is_some() {
                let Some(ink) = desc.render(glyphs) else {
                    return false;
                };
                let (Some(old), Some(mask)) = (p.lettering(p.active), glyphs) else {
                    return false;
                };
                let Some(merged) = desc.edit_region(
                    old,
                    p.layers[p.active].tiles.clone(),
                    &ink,
                    mask,
                    [p.w, p.h],
                ) else {
                    return false;
                };
                (merged, p.layers[p.active].outside.tiles.clone())
            } else {
                let Some(result) = desc.render_object(glyphs, [p.w, p.h]) else {
                    return false;
                };
                result
            };
            if ink.is_empty() && outer.is_empty() {
                return false;
            }
            if id.is_none() {
                let mut layer = p.fresh(name);
                layer.kind = Kind::Lettering;
                let idx = if p.current().kind == Kind::Group {
                    layer.parent = Some(p.current().id);
                    p.active
                } else {
                    layer.parent = p.current().parent;
                    p.active + 1
                };
                p.layers.insert(idx, layer);
                p.active = idx;
                if !p.editable(idx) {
                    return false;
                }
            }
            let layer = &mut p.layers[p.active];
            layer.tiles = ink;
            Arc::make_mut(&mut layer.outside).tiles = outer;
            Arc::make_mut(&mut layer.extra).lettering = Some(desc);
            true
        })
    }
    pub fn rasterize_lettering(&mut self) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            if !p.editable(p.active) || p.lettering(p.active).is_none() {
                return false;
            }
            let layer = &mut p.layers[p.active];
            Arc::make_mut(&mut layer.extra).lettering = None;
            layer.kind = Kind::Paint;
            true
        })
    }
    /// A normal masked folder with a blank child, inserted below the border.
    /// Artists can edit the mask independently, including after new splits.
    pub fn panel_folder(&mut self, point: Pt, folder: &str, paint: &str) -> bool {
        self.frame_mask(Some((point, folder, paint)))
    }
    /// Clip the sibling below the frame to all panels. Never replace an existing mask.
    pub fn mask_below_frame(&mut self) -> bool {
        self.frame_mask(None)
    }
    fn frame_mask(&mut self, folder: Option<(Pt, &str, &str)>) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            let i = p.active;
            if !p.editable(i) {
                return false;
            }
            let Some(desc) = p.lettering(i) else {
                return false;
            };
            let ComicObject::Frame(f) = &desc.object else {
                return false;
            };
            let Some(mut panels) = f.panels() else {
                return false;
            };
            if let Some((at, name, paint)) = folder {
                if p.layer_count() + 2 > MAX_LAYERS
                    || name.trim().is_empty()
                    || paint.trim().is_empty()
                {
                    return false;
                }
                let Some(q) = desc.local(at) else {
                    return false;
                };
                panels.retain(|poly| inside(poly, q));
            } else if i == 0
                || !p.editable(i - 1)
                || p.layers[i - 1].parent != p.current().parent
                || p.layers[i - 1].info.mask
            {
                return false;
            }
            if panels.is_empty() {
                return false;
            }
            let Some((desc, [dx, dy])) = desc.local_figure() else {
                return false;
            };
            for at in panels.iter_mut().flatten() {
                at[0] -= dx;
                at[1] -= dy;
            }
            let Some((mask, outer)) = crate::transform::off_canvas::object_mask(
                render::fill_panels(desc.source, &panels),
                desc.source,
                [p.w, p.h],
                desc.transform(),
            ) else {
                return false;
            };
            if mask.is_empty() && outer.is_empty() {
                return false;
            }
            if let Some((_, name, paint)) = folder {
                let mut group = p.fresh(name);
                group.kind = Kind::Group;
                group.parent = p.current().parent;
                let mut child = p.fresh(paint);
                child.parent = Some(group.id);
                p.layers.splice(i..i, [child, group]);
                p.active = i;
            }
            let index = if folder.is_some() { i + 1 } else { i - 1 };
            let layer = &mut p.layers[index];
            layer.info.mask = true;
            layer.mask_default = 0;
            layer.mask_enabled = true;
            layer.mask = mask;
            Arc::make_mut(&mut layer.outside).mask = outer;
            true
        })
    }
}
