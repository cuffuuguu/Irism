//! Small, editable three-value composition studies. A session contains no
//! live document handles. Only committing a choice can change a document.
use crate::reference::{Camera, Joint, Light, Quality, SceneEdit, ValueBlocks, ValueStats};
use crate::*;
use std::sync::Arc;
const MAX_EDGE: usize = 800;
const UNPAINTED: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudySource {
    Blank,
    Artwork,
    Scene(u32),
    Layer(u32),
}
#[derive(Clone, Debug, PartialEq)]
pub struct ValueCard {
    pub map: ValueBlocks,
    marks: Arc<Vec<u8>>,
    image: Arc<Vec<u8>>,
    luminance: Arc<Vec<u8>>,
    pub setup: Option<(Camera, Light)>,
    // Only fresh text proposals carry poses. Keep A as well, so selecting
    // B, C, D, then A always restores the exact first rig.
    poses: Option<Vec<SceneEdit>>,
}
impl ValueCard {
    fn new(map: ValueBlocks, image: Arc<Vec<u8>>, luminance: Arc<Vec<u8>>) -> Self {
        Self {
            map,
            marks: Arc::new(vec![UNPAINTED; luminance.len()]),
            image,
            luminance,
            setup: None,
            poses: None,
        }
    }
    pub fn original(&self) -> &[u8] {
        &self.image
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockTool {
    Brush,
    Lasso,
    Bucket,
    Restore,
}

#[derive(Clone)]
pub struct ValueSheet {
    source: StudySource,
    identity: (u128, u64, usize, u32),
    w: usize,
    h: usize,
    cards: Vec<ValueCard>,
    can_relight: bool,
    undo: Vec<(usize, ValueCard)>,
    redo: Vec<(usize, ValueCard)>,
    // Short strokes paint a continuous capsule path. A lasso is filled at release.
    drag: Option<(usize, ValueCard)>,
}
fn bin(cuts: [u8; 4], l: u8) -> u8 {
    u8::from(l >= cuts[0]) + u8::from(l >= cuts[1])
}
fn key(d: &Snapshot) -> (u128, u64, usize, u32) {
    (d.id(), d.version(), d.page_index(), d.current().id)
}
fn value_plane(srgb: &[u8]) -> Vec<u8> {
    srgb.as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, _]| grey([r, g, b]))
        .collect()
}

impl ValueSheet {
    fn is_paint_guide(l: &Layer) -> bool {
        l.role == Role::Guide && l.kind == Kind::Paint && !l.extra.selection_layer
    }

    /// Paint guides in top-to-bottom order, including hidden alternatives.
    /// Selection layers also use Role::Guide, but are not value studies.
    pub fn guide_ids(doc: &Snapshot) -> Vec<u32> {
        doc.layers
            .iter()
            .rev()
            .filter(|l| Self::is_paint_guide(l))
            .map(|l| l.id)
            .collect()
    }
    /// (Guide, current artwork) as dark, middle and light fractions in 0..=1.
    /// Use fixed 86/171 cuts on matching thumbnails (long edge ≤ 800 px).
    /// Compare the guide's masked pixels over paper against artwork over
    /// paper with helpers off. The source's adaptive cuts are not stored
    /// on paint layers. Ignore visibility and opacity of the chosen guide.
    pub fn compare_guide(doc: &Snapshot, id: u32) -> Option<([f32; 3], [f32; 3])> {
        if !Self::is_paint_guide(&doc.layers[doc.find(id)?]) {
            return None;
        }
        let sample = |source| {
            let (_, pixels) = Self::sample(doc, source)?;
            let stat = ValueStats::from_rgba(&pixels);
            Some([stat.dark, stat.mid, stat.light])
        };
        Some((
            sample(StudySource::Layer(id))?,
            sample(StudySource::Artwork)?,
        ))
    }
    // Only the bounded thumbnails are converted to display sRGB. The sheet
    // UI, adaptive cuts and fixed-bin comparison consume these same samples.
    fn sample(d: &Snapshot, source: StudySource) -> Option<([usize; 2], Vec<u8>)> {
        Self::sample_view(d, source, MAX_EDGE, View::EXPORT)
    }
    fn sample_view(
        d: &Snapshot,
        source: StudySource,
        edge: usize,
        view: View,
    ) -> Option<([usize; 2], Vec<u8>)> {
        let (dw, dh) = (d.width(), d.height());
        let scale = (edge as f64 / dw.max(dh) as f64).min(1.);
        let scaled = |n| ((n as f64 * scale).round() as usize).max(1);
        let (w, h) = (scaled(dw), scaled(dh));
        let mut original = vec![0; w * h * 4];
        if source == StudySource::Blank {
            for p in original.chunks_exact_mut(4) {
                p.copy_from_slice(&[128, 128, 128, 255]);
            }
        } else {
            let index = match source {
                StudySource::Scene(id) => {
                    d.scene(id)?;
                    Some(d.find(id)?)
                }
                StudySource::Layer(id) => Some(d.find(id)?),
                _ => None,
            };
            if index.is_some_and(|i| matches!(d.layers[i].kind, Kind::Group | Kind::Adjustment)) {
                return None;
            }
            // Visit just the tiles sampled by the thumbnails; never allocate a copy of the page.
            let coords = |a: usize, b: usize| -> Vec<usize> {
                (0..b).map(|i| ((2 * i + 1) * a) / (2 * b)).collect()
            };
            let xs = coords(dw, w);
            let ys = coords(dh, h);
            let mut scratch = vec![0; BYTES];
            let mut y0 = 0;
            while y0 < h {
                let ty = ys[y0] / SIDE;
                let y1 = ys.partition_point(|&y| y / SIDE <= ty);
                let mut x0 = 0;
                while x0 < w {
                    let tx = xs[x0] / SIDE;
                    let x1 = xs.partition_point(|&x| x / SIDE <= tx);
                    let k = (ty * d.cols() + tx) as u32;
                    let tile = if let Some(i) = index {
                        d.visible_ink(i).get(&k).map(|p| p.as_slice())
                    } else {
                        d.compose(k, &mut scratch, Some(d.settings.paper), view);
                        Some(scratch.as_slice())
                    };
                    for (y, &v) in ys.iter().enumerate().take(y1).skip(y0) {
                        for (x, &u) in xs.iter().enumerate().take(x1).skip(x0) {
                            let a = (v % SIDE * SIDE + u % SIDE) * 4;
                            let c = tile.map_or([0; 4], |data| data[a..a + 4].try_into().unwrap());
                            let alpha = index.map_or(c[3], |i| mul(c[3], d.mask_at(i, u, v)));
                            let dst = &mut original[(y * w + x) * 4..][..4];
                            if matches!(source, StudySource::Scene(_)) {
                                // The scene cache is in working RGB. Its neutral
                                // preview backdrop belongs to display sRGB.
                                dst.copy_from_slice(&c);
                                dst[3] = alpha;
                            } else {
                                for n in 0..3 {
                                    dst[n] = mix(d.settings.paper[n], c[n], alpha);
                                }
                                dst[3] = 255;
                            }
                        }
                    }
                    x0 = x1;
                }
                y0 = y1;
            }
            if let Some(op) = d.display_transform(false).ok()? {
                op.paint(&mut original).ok()?;
            }
            if matches!(source, StudySource::Scene(_)) {
                for p in original.as_chunks_mut::<4>().0 {
                    let a = p[3];
                    for ch in &mut p[..3] {
                        *ch = mix(196, *ch, a);
                    }
                    p[3] = 255;
                }
            }
        }
        Some(([w, h], original))
    }
    pub fn capture(d: &Snapshot, source: StudySource) -> Option<Self> {
        let ([w, h], original) = Self::sample(d, source)?;
        Self::from_sample(d, source, w, h, original)
    }
    /// Sketch layers can be excluded from export. The drafting study samples
    /// what the artist can see, without allocating a page-sized bitmap.
    pub fn draft(d: &Snapshot, blank: bool, edge: usize) -> Option<Self> {
        let source = if blank {
            StudySource::Blank
        } else {
            StudySource::Artwork
        };
        let ([w, h], original) =
            Self::sample_view(d, source, edge.clamp(1, MAX_EDGE), View::DISPLAY)?;
        Self::from_sample(d, source, w, h, original)
    }
    fn from_sample(
        d: &Snapshot,
        source: StudySource,
        w: usize,
        h: usize,
        original: Vec<u8>,
    ) -> Option<Self> {
        let luminance = value_plane(&original);
        let initial = if source == StudySource::Blank {
            [ValueBlocks::new(3); 3]
        } else {
            let mut maps = [
                ValueBlocks::auto(3, &original, false),
                ValueBlocks::proportions(&original, 0.55, 0.08),
                ValueBlocks::proportions(&original, 0.14, 0.48),
            ];
            for m in &mut maps {
                m.colours = ValueBlocks::new(3).colours;
            }
            maps
        };
        let (pixels, luma) = (Arc::new(original), Arc::new(luminance));
        let mut cards = initial.map(|m| ValueCard::new(m, pixels.clone(), luma.clone()));
        if source == StudySource::Blank {
            cards[1].cuts_for_blank(true);
            cards[2].cuts_for_blank(false);
        }
        Some(Self {
            source,
            identity: key(d),
            w,
            h,
            cards: cards.into(),
            can_relight: false,
            undo: Vec::new(),
            redo: Vec::new(),
            drag: None,
        })
    }
    pub fn count(&self) -> usize {
        self.cards.len()
    }
    pub fn can_relight(&self) -> bool {
        self.can_relight
    }
    pub fn size(&self) -> [usize; 2] {
        [self.w, self.h]
    }
    pub fn source(&self) -> StudySource {
        self.source
    }
    pub fn current_for(&self, d: &Snapshot) -> bool {
        self.identity == key(d)
    }
    pub fn switch_view(&mut self, e: &mut Engine, i: usize) -> bool {
        if !self.apply_view(e, i) {
            return false;
        }
        self.identity = key(e.doc());
        true
    }
    pub fn original(&self) -> &[u8] {
        self.cards[0].original()
    }
    pub fn card(&self, i: usize) -> &ValueCard {
        &self.cards[i]
    }
    fn value_at(&self, i: usize, pos: usize) -> u8 {
        let c = &self.cards[i];
        let m = c.marks[pos];
        if m == UNPAINTED {
            bin(c.map.cuts, c.luminance[pos])
        } else {
            m
        }
    }
    pub fn rgba(&self, i: usize) -> Vec<u8> {
        let mut result = Vec::with_capacity(4 * self.w * self.h);
        for pos in 0..self.w * self.h {
            result.extend_from_slice(&self.cards[i].map.colours[self.value_at(i, pos) as usize]);
            result.push(255);
        }
        result
    }
    pub fn areas(&self, i: usize) -> [f32; 3] {
        let mut counts = [0usize; 3];
        for pos in 0..self.w * self.h {
            counts[self.value_at(i, pos) as usize] += 1;
        }
        counts.map(|v| v as f32 / (self.w * self.h) as f32)
    }
    pub fn edited(&self) -> bool {
        !self.undo.is_empty() || self.drag.is_some()
    }
    pub fn begin(&mut self, i: usize) -> bool {
        if i >= self.count() || self.drag.is_some() {
            return false;
        }
        self.drag = Some((i, self.cards[i].clone()));
        true
    }
    pub fn end(&mut self, commit: bool) -> bool {
        let Some((i, old)) = self.drag.take() else {
            return false;
        };
        if !commit {
            self.cards[i] = old;
            return false;
        }
        if old == self.cards[i] {
            return false;
        }
        if self.undo.len() >= 48 {
            self.undo.remove(0);
        }
        self.undo.push((i, old));
        self.redo.clear();
        true
    }
    pub fn history(&mut self, forward: bool) -> Option<usize> {
        if self.drag.is_some() {
            return None;
        }
        let (from, to) = if forward {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let (i, c) = from.pop()?;
        to.push((i, std::mem::replace(&mut self.cards[i], c)));
        Some(i)
    }
    pub fn copy(&mut self, from: usize, to: usize) -> bool {
        if from >= self.count() || from == to || !self.begin(to) {
            return false;
        }
        self.cards[to] = self.cards[from].clone();
        self.end(true)
    }
    pub fn update_map(&mut self, map: ValueBlocks) -> bool {
        if map.bands != 3 || !map.valid() {
            return false;
        }
        let Some((i, _)) = &self.drag else {
            return false;
        };
        self.cards[*i].map = map;
        true
    }
    pub fn clear_marks(&mut self, i: usize) -> bool {
        if !self.begin(i) {
            return false;
        }
        Arc::make_mut(&mut self.cards[i].marks).fill(UNPAINTED);
        self.end(true)
    }
    pub fn mark(
        &mut self,
        tool: BlockTool,
        point: [f32; 2],
        previous: [f32; 2],
        radius: f32,
        tone: u8,
    ) {
        let Some((i, _)) = self.drag.as_ref() else {
            return;
        };
        let i = *i;
        if tone > 2
            || !radius.is_finite()
            || radius <= 0.
            || !point
                .into_iter()
                .chain(previous)
                .all(|n| n.is_finite() && n.abs() <= 1e6)
        {
            return;
        }
        let [w, h] = self.size();
        let [x, y] = point;
        if tool == BlockTool::Bucket {
            if x < 0. || y < 0. || x >= w as f32 || y >= h as f32 {
                return;
            }
            let start = y as usize * w + x as usize;
            let src = self.value_at(i, start);
            if src == tone {
                return;
            }
            let cuts = self.cards[i].map.cuts;
            let card = &mut self.cards[i];
            let marks = Arc::make_mut(&mut card.marks);
            marks[start] = tone;
            let mut pending = vec![start];
            while let Some(p) = pending.pop() {
                let mut offer = |q: usize| {
                    let old = if marks[q] == UNPAINTED {
                        bin(cuts, card.luminance[q])
                    } else {
                        marks[q]
                    };
                    if old == src {
                        marks[q] = tone;
                        pending.push(q);
                    }
                };
                if p % w > 0 {
                    offer(p - 1)
                }
                if p % w + 1 < w {
                    offer(p + 1)
                }
                if p >= w {
                    offer(p - w)
                }
                if p + w < w * h {
                    offer(p + w)
                }
            }
            return;
        }
        if tool == BlockTool::Lasso {
            return;
        }
        let [a, b] = previous;
        let dx = x - a;
        let dy = y - b;
        let denom = (dx * dx + dy * dy).max(1e-9);
        let marks = Arc::make_mut(&mut self.cards[i].marks);
        let ink = if tool == BlockTool::Restore {
            UNPAINTED
        } else {
            tone
        };
        let r = radius.clamp(0.75, 800.);
        for v in ((y.min(b) - r) as usize)..((y.max(b) + r).ceil() as usize).min(h) {
            for u in ((x.min(a) - r) as usize)..((x.max(a) + r).ceil() as usize).min(w) {
                let px = u as f32 + 0.5 - a;
                let py = v as f32 + 0.5 - b;
                let t = ((px * dx + py * dy) / denom).clamp(0., 1.);
                if (px - t * dx).powi(2) + (py - t * dy).powi(2) <= r * r {
                    marks[v * w + u] = ink;
                }
            }
        }
    }
    pub fn close_lasso(&mut self, points: &[[f32; 2]], tone: u8) {
        let Some((i, _)) = self.drag.as_ref() else {
            return;
        };
        if tone > 2
            || points.len() < 3
            || points.len() > 8192
            || points
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 1e6)
        {
            return;
        }
        let marks = Arc::make_mut(&mut self.cards[*i].marks);
        let mut intersections = Vec::new();
        for y in 0..self.h {
            let scan = y as f32 + 0.5;
            intersections.clear();
            let mut a = points[points.len() - 1];
            for &b in points {
                if (a[1] > scan) != (b[1] > scan) {
                    intersections.push(a[0] + (scan - a[1]) * (b[0] - a[0]) / (b[1] - a[1]));
                }
                a = b;
            }
            intersections.sort_unstable_by(f32::total_cmp);
            for pair in intersections.chunks_exact(2) {
                let x = |r: f32| ((r - 0.5).ceil() as usize).min(self.w);
                marks[y * self.w + x(pair[0])..y * self.w + x(pair[1])].fill(tone);
            }
        }
    }
    /// A map is drawn at sketch resolution. Preserve its deliberately hard
    /// edges on the full-size page and share solid tiles across the sheet.
    pub(crate) fn raster(
        &self,
        i: usize,
        w: usize,
        h: usize,
        convert: Option<&Convert>,
    ) -> Option<Ink> {
        let mut result = Ink::default();
        let mut colors = self.cards[i].map.colours.map(|[r, g, b]| [r, g, b, 255]);
        if let Some(op) = convert {
            op.rgba(colors.as_flattened_mut()).ok()?;
        }
        let solid = colors.map(|c| Arc::new(c.repeat(AREA)));
        let pixels = (0..self.w * self.h)
            .map(|k| self.value_at(i, k))
            .collect::<Vec<_>>();
        let xs = (0..w)
            .map(|x| (2 * x + 1) * self.w / (2 * w))
            .collect::<Vec<_>>();
        let cols = w.div_ceil(SIDE);
        let mut buf = vec![0; BYTES];
        for top in (0..h).step_by(SIDE) {
            for left in (0..w).step_by(SIDE) {
                let key = ((top / SIDE) * cols + left / SIDE) as u32;
                let col = (w - left).min(SIDE);
                let lines = (h - top).min(SIDE);
                let mut first = None;
                let mut uniform = col == SIDE && lines == SIDE;
                if !uniform {
                    buf.fill(0);
                }
                for row in 0..lines {
                    let start = (2 * (row + top) + 1) * self.h / (2 * h) * self.w;
                    for (offset, &x) in xs[left..left + col].iter().enumerate() {
                        let k = pixels[start + x] as usize;
                        uniform &= *first.get_or_insert(k) == k;
                        let j = 4 * (row * SIDE + offset);
                        buf[j..j + 4].copy_from_slice(&colors[k]);
                    }
                }
                result.insert(
                    key,
                    if uniform {
                        solid[first.unwrap()].clone()
                    } else {
                        Arc::new(buf.clone())
                    },
                );
            }
        }
        Some(result)
    }
}
impl ValueCard {
    fn cuts_for_blank(&mut self, dark: bool) {
        self.map.cuts = if dark {
            [151, 193, 0, 0]
        } else {
            [63, 110, 0, 0]
        };
    }
}

impl Engine {
    /// Keep the chosen variant on top. Hidden alternates remain editable
    /// ordinary guide layers. Standard exports exclude them all.
    pub fn add_value_study(
        &mut self,
        sheet: &ValueSheet,
        choice: usize,
        all: bool,
        title: &str,
    ) -> bool {
        self.install_study(sheet, choice, all, title, true)
    }
    /// Bring back only the painted value shapes. The current camera,
    /// models and light are untouched even if another card was chosen.
    pub fn add_value_guide(
        &mut self,
        sheet: &ValueSheet,
        choice: usize,
        all: bool,
        title: &str,
    ) -> bool {
        self.install_study(sheet, choice, all, title, false)
    }
    fn install_study(
        &mut self,
        sheet: &ValueSheet,
        choice: usize,
        all: bool,
        title: &str,
        apply_setup: bool,
    ) -> bool {
        if choice >= sheet.count()
            || title.trim().is_empty()
            || title.len() > 990
            || sheet.drag.is_some()
            || sheet.identity != key(self.doc())
        {
            return false;
        }
        let count = if all { sheet.count() } else { 1 };
        if self.doc().layer_count() + count > MAX_LAYERS
            || self.doc().total_tiles() + count * self.doc().span() > MAX_TILES
        {
            return false;
        }
        let changes = if apply_setup {
            sheet.changes(self.doc(), choice)
        } else {
            None
        };
        let frame = if let Some((id, edits)) = changes.filter(|(_, steps)| !steps.is_empty()) {
            let Some(frame) = self.doc().prepare_scene_edits(id, &edits, Quality::Fine) else {
                return false;
            };
            Some(frame)
        } else {
            None
        };
        // The artist chooses the palette on an sRGB preview. Convert those
        // few colours back once per guide, never the entire document.
        let doc = self.doc();
        let convert = if doc.rgb_profile.is_empty() {
            None
        } else {
            let Ok(op) = Convert::new(&[], false, &doc.rgb_profile, false, doc.settings.intent)
            else {
                return false;
            };
            Some(op)
        };
        self.edit(|d| {
            if let Some(edit) = frame
                && !edit.install(d)
            {
                return false;
            }
            let p = &mut d.page;
            let (mut insert, parent) = if let StudySource::Scene(id) = sheet.source {
                let Some(i) = p.find(id) else {
                    return false;
                };
                if !p.parent_unlocked(i) {
                    return false;
                }
                let mut i = i + 1;
                while i < p.layers.len() && p.layers[i].clip {
                    i += 1;
                }
                (i, p.layers[p.find(id).unwrap()].parent)
            } else {
                (p.layers.len(), None)
            };
            for i in (0..sheet.count())
                .filter(|i| all && *i != choice)
                .chain(std::iter::once(choice))
            {
                let mut l = p.fresh(&format!("{} {}", title.trim(), ["A", "B", "C", "D"][i]));
                l.role = Role::Guide;
                l.parent = parent;
                l.hidden = i != choice;
                let Some(ink) = sheet.raster(i, p.w, p.h, convert.as_ref()) else {
                    return false;
                };
                l.tiles = ink;
                p.layers.insert(insert, l);
                p.active = insert;
                insert += 1;
            }
            true
        })
    }
}

impl ValueSheet {
    /// The current camera is always A. Alternate cameras must already have
    /// passed the composition solver's framing and prompt constraints.
    pub fn compositions(
        doc: &Snapshot,
        id: u32,
        cameras: &[Camera],
        vary_light: bool,
    ) -> Option<Self> {
        Self::compositions_with_poses(doc, id, cameras, vary_light, &[])
    }

    /// B, C and D may carry separate sampled skeletons for a new scene.
    /// Never allow this path to replace an asset, lock, body shape or layer.
    pub fn compositions_with_poses(
        doc: &Snapshot,
        id: u32,
        cameras: &[Camera],
        vary_light: bool,
        alternatives: &[Vec<SceneEdit>],
    ) -> Option<Self> {
        Self::compose(
            doc,
            id,
            doc.scene(id)?,
            cameras,
            vary_light,
            alternatives,
            false,
        )
    }
    /// Keep one composition intact while auditioning lights. Resolve the
    /// selected setup on a clone. No undo step or live document mutation.
    pub fn lighting_for(&self, doc: &Snapshot, choice: usize) -> Option<Self> {
        if !self.can_relight || self.drag.is_some() {
            return None;
        }
        let (id, edits) = self.changes(doc, choice)?;
        let mut base = doc.scene(id)?.clone();
        if base.locks.light || edits.iter().any(|&edit| !base.apply(edit)) {
            return None;
        }
        let carry = self.cards[choice].poses.is_some();
        Self::compose(doc, id, &base, &[], true, &[], carry)
    }
    fn compose(
        doc: &Snapshot,
        id: u32,
        scene: &reference::Scene,
        cameras: &[Camera],
        vary_light: bool,
        alternatives: &[Vec<SceneEdit>],
        carry_pose: bool,
    ) -> Option<Self> {
        let mut sheet = Self::capture(doc, StudySource::Scene(id))?;
        sheet.cards.clear();
        let pose_choices =
            !scene.locks.pose && (carry_pose || alternatives.iter().any(|v| !v.is_empty()));
        let row = doc.find(id)?;
        let allowed = doc.editable(row);
        sheet.can_relight = allowed && !scene.locks.light;
        let mut variants = cameras.iter().filter(|&&c| c != scene.camera && c.valid());
        for k in 0..4 {
            let mut proposal = scene.clone();
            if k > 0 && allowed {
                if pose_choices && let Some(changes) = alternatives.get(k - 1) {
                    let mut probe = scene.clone();
                    if changes
                        .iter()
                        .all(|&edit| matches!(edit, SceneEdit::Estimate(..)) && probe.apply(edit))
                    {
                        proposal = probe;
                    }
                }
                if !scene.locks.camera {
                    proposal.camera = variants.next().copied().unwrap_or(scene.camera);
                }
                if vary_light && !scene.locks.light {
                    let key = &mut proposal.light;
                    let offset = key.position - key.aim;
                    let angle = [0., 2.12, -1.10, 1.08][k];
                    key.position = key.aim + glam::Quat::from_rotation_y(angle) * offset;
                    key.ambient = (key.ambient * [1., 0.46, 1.8, 0.6][k]).clamp(0.03, 1.5);
                    key.power = (key.power * [1., 1.38, 1.12, 1.45][k]).clamp(0.25, 8.);
                    if k == 3 {
                        // Raking light. Separate the plane of the face from the
                        // shadow under the jaw while keeping the source hue.
                        key.position.y = key.aim.y + offset.length().clamp(0.6, 5.) * 0.23;
                    }
                    if !key.valid() {
                        *key = scene.light;
                    }
                }
            }
            if pose_choices
                && k > 0
                && allowed
                && !scene.locks.camera
                && proposal.camera != scene.camera
            {
                // Signed group shots may cross the page edge while orbiting.
                // Refit after the independent skeleton has been installed.
                if proposal.figures.len() > 1
                    && proposal
                        .figures
                        .iter()
                        .any(|f| f.peace.iter().any(Option::is_some))
                {
                    proposal.fit_new_study([doc.w, doc.h]);
                }
                proposal.aim_signs(scene, doc.w as f32 / doc.h as f32);
            }
            let mut raw = proposal.study_image([doc.w, doc.h], sheet.size());
            if raw.len() != sheet.w * sheet.h * 4 {
                return None;
            }
            // Transparent space remains part of a composition. Compare a
            // neutral, dark and light ground without adding props to the set.
            // Use only visible forms to choose the cuts. Quantizing the whole
            // page makes a large flat background swallow the face and limbs.
            let mut map = if proposal.figures_only {
                match k {
                    0 => ValueBlocks::proportions(&raw, 0.43, 0.34),
                    1 => ValueBlocks::proportions(&raw, 0.18, 0.29),
                    2 => ValueBlocks::proportions(&raw, 0.61, 0.09),
                    _ => ValueBlocks::proportions(&raw, 0.48, 0.43),
                }
            } else {
                ValueBlocks::auto(3, &raw, false)
            };
            map.colours = ValueBlocks::new(3).colours;
            // Keep the backdrop in its assigned band, leaving enough separation
            // for low-key figures in the unquantized view. This is a preview
            // matte only. Do not relight a figure or add a scene object.
            let gap = (map.colours[2][0] - map.colours[0][0]) / 3;
            let base = match k {
                0 | 3 => ((u16::from(map.cuts[0]) + u16::from(map.cuts[1])) / 2) as u8,
                1 => map.cuts[0].saturating_sub(gap).min(56),
                _ => map.cuts[1].saturating_add(gap).max(219),
            };
            for (i, c) in raw.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = (2 * (i % sheet.w) + 1) * doc.w / (2 * sheet.w);
                let y = (2 * (i / sheet.w) + 1) * doc.h / (2 * sheet.h);
                let alpha = mul(c[3], doc.mask_at(row, x, y));
                for v in &mut c[..3] {
                    *v = mix(base, *v, alpha);
                }
                c[3] = 255;
            }
            // study_image renders directly to sRGB, unlike the stored
            // working-space scene layer read by sample().
            let luma = value_plane(&raw);
            let mut card = ValueCard::new(map, Arc::new(raw), Arc::new(luma));
            card.setup = Some((proposal.camera, proposal.light));
            if pose_choices && allowed {
                card.poses = Some(
                    proposal
                        .figures
                        .iter()
                        .enumerate()
                        .map(|(i, f)| {
                            SceneEdit::StudyPose(
                                i,
                                Joint::ALL.map(|j| f.joint(j).to_array()),
                                f.pose,
                                f.peace,
                                f.gaze,
                            )
                        })
                        .collect(),
                );
            }
            sheet.cards.push(card);
        }
        Some(sheet)
    }
    fn changes(&self, d: &Snapshot, choice: usize) -> Option<(u32, Vec<SceneEdit>)> {
        if self.identity != key(d) {
            return None;
        }
        let StudySource::Scene(id) = self.source else {
            return None;
        };
        let (c, l) = self.cards.get(choice)?.setup?;
        let s = d.scene(id)?;
        let mut changes = vec![];
        if let Some(poses) = &self.cards[choice].poses {
            if s.figures.len() != poses.len() {
                return None;
            }
            for (i, (&edit, f)) in poses.iter().zip(&s.figures).enumerate() {
                let current = SceneEdit::StudyPose(
                    i,
                    Joint::ALL.map(|j| f.joint(j).to_array()),
                    f.pose,
                    f.peace,
                    f.gaze,
                );
                if current != edit {
                    changes.push(edit);
                }
            }
        }
        if c != s.camera {
            changes.push(SceneEdit::Camera(c));
        }
        if l != s.light {
            changes.push(SceneEdit::Light(l));
        }
        Some((id, changes))
    }
    pub fn apply_view(&self, e: &mut Engine, i: usize) -> bool {
        let Some((id, edits)) = self.changes(e.doc(), i) else {
            return false;
        };
        edits.is_empty()
            || e.doc()
                .prepare_scene_edits(id, &edits, Quality::Fine)
                .is_some_and(|f| e.commit_scene(f))
    }
}

// Adapters for the document-independent proposal tray. Reuse the same
// brush, fill, lasso, thresholds, and history semantics as the Windows sheet.
#[cfg(feature = "experimental-workspace")]
impl ValueSheet {
    pub(crate) fn proposals<'a>(
        d: &Snapshot,
        [w, h]: [usize; 2],
        inputs: impl Iterator<Item = (&'a [u8], ValueBlocks)>,
    ) -> Self {
        let mut cards = Vec::new();
        for (source, map) in inputs {
            debug_assert_eq!(source.len(), w * h * 4);
            let original = Self::opaque_study(source);
            let lum = Arc::new(value_plane(&original));
            cards.push(ValueCard::new(map, Arc::new(original), lum));
        }
        Self {
            source: StudySource::Blank,
            identity: key(d),
            w,
            h,
            cards,
            can_relight: false,
            undo: vec![],
            redo: vec![],
            drag: None,
        }
    }
    fn opaque_study(source: &[u8]) -> Vec<u8> {
        let mut pixels = source.to_vec();
        for p in pixels.chunks_exact_mut(4) {
            for k in 0..3 {
                p[k] = mix(255, p[k], p[3]);
            }
            p[3] = 255;
        }
        pixels
    }
    pub(crate) fn replace_proposal(&mut self, i: usize, source: &[u8], map: ValueBlocks) {
        let original = Self::opaque_study(source);
        let lum = Arc::new(value_plane(&original));
        self.cards[i] = ValueCard::new(map, Arc::new(original), lum);
        self.undo.retain(|(k, _)| *k != i);
        self.redo.retain(|(k, _)| *k != i);
    }
    pub(crate) fn copy_paint(&mut self, from: usize, to: usize) -> bool {
        if from >= self.count() || from == to || !self.begin(to) {
            return false;
        }
        self.cards[to].map = self.cards[from].map;
        self.cards[to].marks = self.cards[from].marks.clone();
        self.end(true)
    }
    pub(crate) fn can_traverse(&self, redo: bool) -> bool {
        if redo {
            !self.redo.is_empty()
        } else {
            !self.undo.is_empty()
        }
    }
    // Re-render scene edges at full document resolution. Only the user's
    // explicit marks use the study's pixel grid, including outside the figure.
    pub(crate) fn overlay_study(&self, i: usize, pixels: &mut [u8], w: usize, h: usize) {
        let c = &self.cards[i];
        if c.marks.iter().all(|&x| x == UNPAINTED) {
            return;
        }
        for (j, p) in pixels.chunks_exact_mut(4).enumerate() {
            let x = ((j % w) * 2 + 1) * self.w / (2 * w);
            let y = ((j / w) * 2 + 1) * self.h / (2 * h);
            if let k @ 0..=2 = c.marks[y * self.w + x] {
                p[..3].copy_from_slice(&c.map.colours[k as usize]);
                p[3] = 255;
            }
        }
    }
}
