use super::*;

/// Preserve the composition's image gate through canvas translations and
/// resampling. Changing a light after a crop must not reframe the figure.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Registration {
    pub(super) gate: [usize; 2],
    pub(super) bounds: [f64; 4],
}
impl Registration {
    fn new([w, h]: [usize; 2]) -> Self {
        Self {
            gate: [w, h],
            bounds: [0., 0., w as f64, h as f64],
        }
    }
    pub(super) fn valid(self) -> bool {
        let [l, t, r, b] = self.bounds;
        shape_ok(self.gate[0], self.gate[1])
            && r > l
            && b > t
            && self.bounds.iter().all(|v| v.is_finite() && v.abs() <= 1e12)
    }
}
impl Scene {
    /// Normalised rectangle and original image gate, including any canvas
    /// crop or resampling performed after the 3D layer was placed.
    pub fn projection_gate(&self, size:[usize;2])->([usize;2],[f64;4]){
        let r=self.registration.unwrap_or_else(||Registration::new(size));
        (r.gate,r.bounds)
    }
    pub(crate) fn study_image(&self,size:[usize;2], [w,h]:[usize;2])->Vec<u8>{
        let ([gw,gh],[l,t,r,b])=self.projection_gate(size);
        let s=w.max(h) as f64/gw.max(gh) as f64;
        let xw=(gw as f64*s).round().max(1.) as usize;
        let yh=(gh as f64*s).round().max(1.) as usize;
        let rendered=self.render_layer(xw,yh,Quality::Preview);
        if rendered.is_empty(){return vec![];}
        let mut out=vec![0;w*h*4];
        for y in 0..h{
            let v=((y as f64+0.5)*size[1] as f64/h as f64-t)/(b-t);
            if !(0.0..1.0).contains(&v){continue;}
            for x in 0..w{
                let u=((x as f64+0.5)*size[0] as f64/w as f64-l)/(r-l);
                if !(0.0..1.0).contains(&u){continue;}
                let a=(y*w+x)*4;
                let k=(((v*yh as f64)as usize).min(yh-1)*xw+((u*xw as f64)as usize).min(xw-1))*4;
                out[a..a+4].copy_from_slice(&rendered[k..k+4]);
            }
        }
        out
    }
    /// Model joints are authored in the default rig's local metres, in Joint::ALL
    /// order. Retarget on a scratch rig before touching the artist's figure.
    /// This bypasses the gesture presets' handheld-prop creation logic.
    pub fn apply_model_pose(&mut self, joints: [[f32; 3]; 20]) -> bool {
        if self.locks.pose
            || joints
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 5.)
        {
            return false;
        }
        let mut rig = Figure::new(Pose::Stand, Gesture3::Relax);
        for (joint, point) in Joint::ALL.into_iter().zip(joints) {
            rig[joint] = Vec3::from_array(point);
        }
        if rig[Joint::Neck].distance_squared(rig[Joint::Pelvis]) < 1e-6
            || rig[Joint::ShoulderL].distance_squared(rig[Joint::ShoulderR]) < 1e-6
        {
            return false;
        }
        if let Some(first) = self.figures.first() {
            if first.shape() != rig.shape() && !rig.set_shape(first.shape()) {
                return false;
            }
            let mut posed = first.clone();
            posed.reach = None;
            posed.gesture = Gesture3::Relax;
            for joint in Joint::ALL {
                posed[joint] = rig[joint];
            }
            if !posed.valid() || posed == *first || !posed.respects_limb_locks(first) {
                return false;
            }
            self.figures[0] = posed;
        } else {
            self.figures.push(rig);
        }
        true
    }

    pub(crate) fn register_resize(&mut self, src: [usize; 2], tr: Transform) {
        let reg = self
            .registration
            .get_or_insert_with(|| Registration::new(src));
        let [l, t, r, b] = reg.bounds;
        let [x, y] = tr.point(l, t);
        let [u, v] = tr.point(r, b);
        reg.bounds = [x, y, u, v];
    }
}

/// Prepared on the caller's render thread. The immutable source catches stale
/// results after undo, removal, a page switch or a competing scene edit.
pub struct SceneFrame {
    document: u128,
    revision: u64,
    page: usize,
    size: [usize; 2],
    id: u32,
    previous: Scene,
    next: Scene,
    pixels: Ink,
}
/// A rendered insertion bound to its original draft, independent of its ink.
/// Do not retain a copy of the user's drawing while waiting for pen-up.
pub struct PreparedScene {
    document: u128,
    page: usize,
    page_label: String,
    other_pages: Vec<std::sync::Weak<Page>>,
    size: [usize; 2],
    settings: Settings,
    rgb: Arc<Vec<u8>>,
    proof: Arc<Vec<u8>>,
    anchor: u32,
    scene: Scene,
    pixels: Ink,
}
fn scene_label_valid(label: &str) -> bool {
    !label.trim().is_empty() && label.len() <= 1024 && !label.contains('\0')
}
#[cfg(feature = "experimental-workspace")]
pub(crate) fn figure_pixels(scene: &Scene, doc: &Snapshot) -> Option<Ink> {
    raster(scene, doc, Quality::Fine)
}

fn raster(scene: &Scene, doc: &Snapshot, quality: Quality) -> Option<Ink> {
    let (w, h) = (doc.w, doc.h);
    let reg = scene
        .registration
        .unwrap_or_else(|| Registration::new([w, h]));
    let [left, top, right, bottom] = reg.bounds;
    let [vw, vh] = reg.gate;
    let long = match quality {
        Quality::Drag => 416.,
        Quality::Preview => 864.,
        Quality::Fine => 1536.,
    };
    let ratio = (long / vw.max(vh) as f32).min(if quality == Quality::Fine { 2. } else { 1. });
    let rw = (vw as f32 * ratio).round().max(1.) as usize;
    let rh = (vh as f32 * ratio).round().max(1.) as usize;
    let mut pixels = scene.render_layer(rw, rh, quality);
    if pixels.is_empty() {
        return None;
    }
    if !doc.rgb_profile.is_empty() {
        Convert::new(&[], false, &doc.rgb_profile, false, doc.settings.intent)
            .ok()?
            .rgba(&mut pixels)
            .ok()?;
    }
    if (rw, rh) == (w, h) && scene.registration.is_none() {
        return Some(Ink::from_bytes(w, h, &pixels, 0));
    }
    let cols = w.div_ceil(SIDE);
    let mut out = Ink::default();
    let index = |i: usize, lo: f64, hi: f64, extent: usize| {
        let u = (i as f64 + 0.5 - lo) / (hi - lo);
        if !(0.0..1.0).contains(&u) {
            return None;
        }
        let offset = (u as f32 * extent as f32 - 0.5).max(0.);
        let a = (offset as usize).min(extent - 1);
        Some((a, (a + 1).min(extent - 1), (offset.fract() * 255.) as u8))
    };
    let xs: Vec<_> = (0..w).map(|x| index(x, left, right, rw)).collect();
    for ty in 0..h.div_ceil(SIDE) {
        if (ty * SIDE) as f64 >= bottom || ((ty + 1) * SIDE) as f64 <= top {
            continue;
        }
        for tx in 0..cols {
            if (tx * SIDE) as f64 >= right || ((tx + 1) * SIDE) as f64 <= left {
                continue;
            }
            let tile = out.edit((ty * cols + tx) as u32, 0);
            for j in 0..(h - ty * SIDE).min(SIDE) {
                let Some((ay, by, fy)) = index(ty * SIDE + j, top, bottom, rh) else {
                    continue;
                };
                for i in 0..(w - tx * SIDE).min(SIDE) {
                    let Some((ax, bx, fx)) = xs[tx * SIDE + i] else {
                        continue;
                    };
                    let p = (j * SIDE + i) * 4;
                    let a = (ay * rw + ax) * 4;
                    if quality == Quality::Drag {
                        tile[p..p + 4].copy_from_slice(&pixels[a..a + 4]);
                        continue;
                    }
                    let b = (ay * rw + bx) * 4;
                    let c = (by * rw + ax) * 4;
                    let d = (by * rw + bx) * 4;
                    if scene.figures_only && [a, b, c, d].iter().any(|&i| pixels[i + 3] != 255) {
                        let x = fx as u32;
                        let y = fy as u32;
                        let weights = [(255 - x) * (255 - y), x * (255 - y), (255 - x) * y, x * y];
                        let mut sum = [0u32; 3];
                        let mut alpha = 0;
                        for (src, weight) in [a, b, c, d].into_iter().zip(weights) {
                            let a = pixels[src + 3] as u32 * weight;
                            alpha += a;
                            for k in 0..3 {
                                sum[k] += pixels[src + k] as u32 * a;
                            }
                        }
                        if alpha > 0 {
                            for k in 0..3 {
                                tile[p + k] = ((sum[k] + alpha / 2) / alpha) as u8;
                            }
                            tile[p + 3] = ((alpha + 32512) / 65025) as u8;
                        }
                        continue;
                    }
                    for k in 0..3 {
                        tile[p + k] = mix(
                            mix(pixels[a + k], pixels[b + k], fx),
                            mix(pixels[c + k], pixels[d + k], fx),
                            fy,
                        )
                    }
                    tile[p + 3] = 255;
                }
            }
        }
    }
    Some(out)
}
impl Page {
    pub fn scene(&self, id: u32) -> Option<&Scene> {
        self.layers.get(self.find(id)?)?.extra.scene.as_ref()
    }
    pub fn reference_id(&self) -> Option<u32> {
        let c = self.current();
        if c.kind == Kind::Scene {
            return Some(c.id);
        }
        self.layers
            .iter()
            .rev()
            .find(|l| l.kind == Kind::Scene && !l.hidden)
            .or_else(|| self.layers.iter().rev().find(|l| l.kind == Kind::Scene))
            .map(|l| l.id)
    }
}
impl Snapshot {
    fn can_insert_scene(&self) -> bool {
        self.layer_count() < MAX_LAYERS
            && self.parent_unlocked(self.active)
            && self.total_tiles() + self.span() <= MAX_TILES
            && self.below_clip_chain(self.active).is_some()
    }

    /// Render on a worker from a cheap snapshot clone. A stroke completed
    /// during rendering is allowed to advance the document revision.
    pub fn prepare_new_scene(&self, scene: Scene) -> Option<PreparedScene> {
        if !scene.valid() || !self.can_insert_scene() {
            return None;
        }
        Some(PreparedScene {
            document: self.id(),
            page: self.page_index(),
            page_label: self.label().to_owned(),
            other_pages: self.others.iter().map(Arc::downgrade).collect(),
            size: [self.w, self.h],
            settings: self.settings.clone(),
            rgb: self.rgb_profile.clone(),
            proof: self.proof_profile.clone(),
            anchor: self.current().id,
            pixels: raster(&scene, self, Quality::Fine)?,
            scene,
        })
    }
    pub fn prepare_scene(&self, id: u32, edit: SceneEdit, quality: Quality) -> Option<SceneFrame> {
        self.prepare_scene_edits(id, &[edit], quality)
    }
    /// Validate the complete revision on an isolated rig. Rasterise only the
    /// final arrangement and publish all adjustments as one undoable frame.
    pub fn prepare_scene_edits(
        &self,
        id: u32,
        edits: &[SceneEdit],
        quality: Quality,
    ) -> Option<SceneFrame> {
        if edits.is_empty() || edits.len() > 64 {
            return None;
        }
        let idx = self.find(id)?;
        if !self.editable(idx) {
            return None;
        }
        let previous = self.scene(id)?.clone();
        let mut next = previous.clone();
        for &edit in edits {
            if !next.apply(edit) {
                return None;
            }
        }
        if next == previous {
            return None;
        }
        let pixels = if edits.iter().all(|edit| matches!(edit, SceneEdit::Locks(_))) {
            self.layers[idx].tiles.clone()
        } else {
            raster(&next, self, quality)?
        };
        Some(SceneFrame {
            document: self.id(),
            revision: self.version(),
            page: self.page_index(),
            size: [self.w, self.h],
            id,
            previous,
            next,
            pixels,
        })
    }
    /// Rendering a drag never modifies the document or adds undo steps.
    pub fn scene_preview_bgra(&self, id: u32, edit: SceneEdit) -> Option<Vec<u8>> {
        let frame = self.prepare_scene(id, edit, Quality::Drag)?;
        let mut snapshot = self.clone();
        let index = snapshot.find(id)?;
        snapshot.layers[index].tiles = frame.pixels;
        let mut out = vec![0; self.w * self.h * 4];
        let keys = (0..self.span() as u32).collect();
        if !crate::parallel::render_tiles(&snapshot, &mut out, true, &keys) {
            let mut tmp = vec![0; BYTES];
            for k in keys {
                snapshot.blit(
                    k,
                    &mut out,
                    &mut tmp,
                    Some(self.settings.paper),
                    View::DISPLAY,
                    true,
                )
            }
        }
        Some(out)
    }
}
impl Engine {
    /// Update all twenty controls and the rendered reference in one undo step.
    pub fn apply_model_pose(&mut self, id: u32, joints: [[f32; 3]; 20]) -> bool {
        self.edit(|doc| {
            let Some(row) = doc.find(id) else {
                return false;
            };
            if !doc.editable(row) {
                return false;
            }
            let Some(mut scene) = doc.scene(id).cloned() else {
                return false;
            };
            if !scene.apply_model_pose(joints) {
                return false;
            }
            let Some(pixels) = raster(&scene, doc, Quality::Fine) else {
                return false;
            };
            let layer = &mut doc.layers[row];
            layer.tiles = pixels;
            Arc::make_mut(&mut layer.extra).scene = Some(scene);
            true
        })
    }

    /// Add below the current draft without stealing its selection or breaking
    /// a clipping stack. A separate layer can be used for every composition.
    pub fn add_scene(&mut self, label: &str, scene: Scene, opacity: u8) -> Option<u32> {
        if self.is_drawing() || self.quick_mask() || !scene_label_valid(label) {
            return None;
        }
        let prepared = self.doc().prepare_new_scene(scene)?;
        self.commit_new_scene(label, prepared, opacity)
    }

    /// Insert one reference in one history step. The UI waits until pen-up.
    /// Layer IDs are page-local, so guard the page and book topology too.
    pub fn commit_new_scene(
        &mut self,
        label: &str,
        prepared: PreparedScene,
        opacity: u8,
    ) -> Option<u32> {
        if !scene_label_valid(label) {
            return None;
        }
        let mut id = None;
        let target = self.target();
        let inserted = self.edit(|s| {
            if prepared.document != s.id()
                || prepared.page != s.page_index()
                || prepared.page_label != s.label()
                || prepared.other_pages.len() != s.others.len()
                || prepared
                    .other_pages
                    .iter()
                    .zip(&s.others)
                    .any(|(a, b)| a.as_ptr() != Arc::as_ptr(b))
                || prepared.size != [s.w, s.h]
                || prepared.settings != s.settings
                || !Arc::ptr_eq(&prepared.rgb, &s.rgb_profile)
                || !Arc::ptr_eq(&prepared.proof, &s.proof_profile)
                || prepared.anchor != s.current().id
                || !s.can_insert_scene()
            {
                return false;
            }
            let p = &mut s.page;
            let parent = p.current().parent;
            let Some(i) = p.below_clip_chain(p.active) else {
                return false;
            };
            let mut l = p.fresh(label.trim());
            l.kind = Kind::Scene;
            l.role = Role::Reference;
            l.opacity = opacity;
            l.parent = parent;
            l.tiles = prepared.pixels;
            Arc::make_mut(&mut l.extra).scene = Some(prepared.scene);
            id = Some(l.id);
            p.layers.insert(i, l);
            p.active += 1;
            true
        });
        if !inserted {
            return None;
        }
        // edit() resets the drawing target when the active row shifts.
        // Its layer ID is unchanged, so restore an active mask or guard.
        self.set_target(target);
        id
    }
    pub fn scene_opacity(&mut self, id: u32, value: u8) -> bool {
        self.edit(|s| {
            let Some(i) = s.find(id) else { return false };
            if !s.editable(i) || s.layers[i].kind != Kind::Scene || s.layers[i].opacity == value {
                return false;
            }
            s.layers[i].opacity = value;
            true
        })
    }
    pub fn edit_scene(&mut self, id: u32, edit: SceneEdit) -> bool {
        if self.is_drawing() {
            return false;
        }
        let Some(frame) = self.doc().prepare_scene(id, edit, Quality::Fine) else {
            return false;
        };
        self.commit_scene(frame)
    }
    /// Replace only the geometry of an existing prop, or append a new mesh
    /// when there is no index. File paths and textures do not enter the page.
    pub fn import_scene_asset(
        &mut self,
        id: u32,
        replace: Option<usize>,
        mesh: Arc<MeshAsset>,
    ) -> bool {
        self.edit(|doc| {
            let Some(row) = doc.find(id) else {
                return false;
            };
            if !doc.editable(row) {
                return false;
            }
            let Some(mut scene) = doc.scene(id).cloned() else {
                return false;
            };
            if scene.locks.objects {
                return false;
            }
            let i = if let Some(i) = replace {
                i
            } else {
                if !scene.apply(SceneEdit::AddProp(PropKind::Box)) {
                    return false;
                }
                scene.props.len() - 1
            };
            scene.figures_only = false;
            if !scene.replace_asset(i, mesh) {
                return false;
            }
            let Some(ink) = raster(&scene, doc, Quality::Fine) else {
                return false;
            };
            let layer = &mut doc.layers[row];
            layer.tiles = ink;
            Arc::make_mut(&mut layer.extra).scene = Some(scene);
            true
        })
    }
    pub fn commit_scene(&mut self, frame: SceneFrame) -> bool {
        self.edit(|s| frame.install(s))
    }
}

// Preview a pending reference on the actual draft, including the layer
// stack above it. The preview never enters the document's history or saves.
impl Snapshot {
    pub fn inline_scene_preview(
        &self, target: Option<u32>, scene: &Scene, opacity: u8, quality: Quality,
    ) -> Option<(Vec<u8>, [usize; 2])> {
        if !scene.valid() {
            return None;
        }
        let mut copy = self.clone();
        let tiles = raster(scene, self, quality)?;
        if let Some(id) = target {
            let i = copy.find(id)?;
            copy.scene(id)?;
            copy.layers[i].tiles = tiles;
        } else {
            if !copy.can_insert_scene() {return None;}
            let p = &mut copy.page;
            let at = p.below_clip_chain(p.active)?;
            let mut layer = p.fresh("3D");
            layer.kind = Kind::Scene;
            layer.role = Role::Reference;
            layer.opacity = opacity;
            layer.parent = p.current().parent;
            layer.tiles = tiles;
            Arc::make_mut(&mut layer.extra).scene = Some(scene.clone());
            p.layers.insert(at, layer);
            p.active += 1;
        }
        // Keep the reference at its exact stack position and sample the
        // composed tiles, without allocating another full-size display image.
        let (mut out, size) = if self.w.checked_mul(self.h)? > 8_388_608 {
            let (w,h,mut pixels)=copy.framing_preview(1536);
            for pixel in pixels.chunks_exact_mut(4) {
                let a=pixel[3];
                for channel in &mut pixel[..3] {
                    *channel=crate::composite::mix(255,*channel,a);
                }
                pixel[3]=255;
            }
            (pixels,[w,h])
        } else {
            (copy.preview(true),[self.w,self.h])
        };
        if let Some(convert) = copy.display_transform(false).ok()? {
            convert.paint(&mut out).ok()?;
        }
        for pixel in out.chunks_exact_mut(4) { pixel.swap(0, 2); }
        Some((out,size))
    }
}

impl Engine {
    /// Replay a validated interactive edit session without rendering any
    /// intermediate frames. Retain the document's ordinary one-step undo.
    pub fn commit_inline_scene(
        &mut self, id: u32, previous: &Scene, edits: &[SceneEdit],
    ) -> bool {
        if self.is_drawing() || self.quick_mask() || edits.is_empty() || edits.len()>4096 {
            return false;
        }
        let d = self.doc();
        if d.scene(id)!=Some(previous) || !d.find(id).is_some_and(|i|d.editable(i)) {
            return false;
        }
        let mut next = previous.clone();
        for &edit in edits {
            if !next.apply(edit) {return false;}
        }
        if next==*previous {return true;}
        let Some(pixels) = raster(&next, d, Quality::Fine) else {return false;};
        self.commit_scene(SceneFrame {
            document:d.id(), revision:d.version(), page:d.page_index(), size:[d.w,d.h],
            id, previous:previous.clone(), next,pixels
        })
    }
}

impl SceneFrame {
    pub(crate) fn install(self, s:&mut Snapshot)->bool {
            let frame=self;
            let Some(i) = s.find(frame.id) else {
                return false;
            };
            if s.id() != frame.document
                || s.version() != frame.revision
                || s.page_index() != frame.page
                || [s.w, s.h] != frame.size
                || s.scene(frame.id) != Some(&frame.previous)
                || !s.editable(i)
            {
                return false;
            }
            let l = &mut s.layers[i];
            l.tiles = frame.pixels;
            Arc::make_mut(&mut l.extra).scene = Some(frame.next);
            true
    }
}

impl Studio {
    /// Selecting a brush while inspecting a 3D layer should return to an
    /// editable sibling above it. Never redirect a stroke on a layer mask.
    pub(crate) fn resume_scene_draft(&mut self) {
        let d = self.doc();
        if d.current().kind != Kind::Scene || self.e.target() != Target::Pixels || self.busy() {
            return;
        }
        let dest = (d.active() + 1..d.layer_count()).find(|&i| {
            let layer = &d.layers[i];
            layer.parent == d.current().parent
                && layer.kind == Kind::Paint
                && matches!(layer.role, Role::Artwork | Role::Guide)
                && !layer.clip
                && d.editable(i)
        });
        if let Some(i) = dest {
            self.choose_layer(i);
        } else if d.parent_unlocked(d.active) {
            let label = self.lang().text("畫稿", "下絵", "Drawing");
            self.e.add_layer(label);
        }
    }
}
