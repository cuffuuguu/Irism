//! Shared editor commands for the experimental native clients.
use super::*;
mod advanced;
mod artist;
mod assist;
mod brushes;
mod catalogs;
mod colour;
mod composition;
mod edit;
mod exchange;
mod figure;
mod files;
mod fill;
mod filters;
mod geometry;
mod layers;
mod lettering;
mod library;
pub(super) mod limits;
#[cfg(not(target_os = "android"))]
mod native_file;
mod navigation;
mod output;
mod panels;
mod reference_image;
pub(super) mod proof;
mod recovery;
mod render;
mod rulers;
mod shapes;
mod stack;
pub(super) mod vector;

struct Gesture {
    tool: u32,
    path: Vec<[f32; 2]>,
}
pub(super) struct Workspace {
    artist: artist::State,
    geometry: geometry::State,
    fill: fill::State,
    library: library::State,
    colour: colour::State,
    proof: proof::Proof,
    rulers: rulers::State,
    brushes: brushes::Brushes,
    gesture: Option<Gesture>,
    combine: u32,
    tolerance: u8,
    source: u32,
    controls: [i32; 2],
    pub(super) lights: [u32; 2],
    pub(super) levels: [u8; 3],
    pub(super) vector: vector::State,
    clipboard: Option<crate::Clipboard>,
    clip_profile: std::sync::Arc<Vec<u8>>,
    pub(super) liquid: Option<(u32, Box<LiquifySession>)>,
    liquify: filters::LiquifySettings,
    shapes: shapes::Settings,
    assist: assist::Settings,
    shown_overlay: bool,
    figure: figure::State,
    composition: composition::State,
    lettering: lettering::State,
    import_status: u32,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            artist:Default::default(),
            geometry: Default::default(),
            fill: Default::default(),
            library: Default::default(),
            colour: Default::default(),
            proof: Default::default(),
            rulers: Default::default(),
            brushes: Default::default(),
            gesture: None,
            combine: 0,
            tolerance: 16,
            source: 1,
            controls: [-1; 2],
            lights: [0xffd69e, 0x719ede],
            levels: [42, 40, 28],
            vector: Default::default(),
            clipboard: Default::default(),
            clip_profile: Default::default(),
            liquid: None,
            liquify: Default::default(),
            shapes: Default::default(),
            assist: Default::default(),
            shown_overlay: false,
            figure: Default::default(),
            composition: Default::default(),
            lettering: Default::default(),
            import_status: Default::default(),
        }
    }
}
impl Workspace {
    pub(super) fn busy(&self) -> bool {
        self.gesture.is_some() || self.liquid.is_some() || self.artist.mixing
    }
    pub(super) fn cancel(&mut self) {
        self.gesture = None;
        self.liquid = None;
        self.artist.cancel_mix();
    }
    pub(super) fn begin(
        &mut self,
        engine: &mut Engine,
        kind: u32,
        brush: Brush,
        point: Sample,
    ) -> bool {
        let symmetry = self.rulers.begin(engine, point);
        if engine.doc().current().kind == Kind::Vector
            && engine.target() == Target::Pixels
            && !engine.quick_mask()
        {
            return self.vector.begin(
                engine,
                kind,
                brush,
                point,
                self.controls,
                &self.brushes,
                symmetry,
            );
        }
        self.brushes.begin_with_fence(
            engine,
            kind,
            brush,
            point,
            self.controls,
            self.fill.overflow(),
            symmetry,
        )
    }
}
fn rgb(p: u32) -> Rgb {
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}
fn pack(c: Rgb) -> u32 {
    u32::from_be_bytes([0, c[0], c[1], c[2]])
}
impl Session {
    fn palette(&self) -> [Rgb; 4] {
        let [key, ambient] = self.workspace.lights.map(rgb);
        spectrum::light_palette(
            self.wheel.display_base(),
            key,
            ambient,
            self.workspace.levels,
        )
    }
    fn command(&mut self, op: u32, arg: i32) -> bool {
        self.command_text(op, arg, "")
    }
    fn command_text(&mut self, op:u32,arg:i32,text:&str)->bool{
        let success=self.execute_command(op,arg,text);
        if success{self.workspace.artist.record(op,arg,text);}
        success
    }
    fn execute_command(&mut self, op: u32, arg: i32, text: &str) -> bool {
        if self.workspace.busy() || self.engine.is_drawing() || self.contact.active().is_some() {
            return false;
        }
        if geometry::info(self, 1100) != 0 && !(1100..=1199).contains(&op) {
            return false;
        }
        if colour::info(self, 1420) != 0 && !(1420..=1429).contains(&op) {
            return false;
        }
        if matches!(op,700..=899|1660..=1699) {
            return figure::action(self, op, arg, text);
        }
        if figure::info(self, 700) != 0 {
            // Fresh proposals leave the current draft alone until insertion succeeds.
            if figure::info(self, 1660) != 0 && matches!(op,430..=436|442..=469) {
                let applied = composition::action(self, op, arg, text);
                if applied && matches!(op, 431 | 433) {
                    figure::action(self, 703, 0, "");
                }
                return applied;
            }
            return false;
        }
        match op {
            1100..=1199 => return geometry::action(self, op, arg, text),
            1200..=1299 => return fill::action(self, op, arg, text),
            1300..=1399 => return library::action(self, op, arg, text),
            2100..=2160 => return artist::action(self,op,arg,text),
            1800..=2027 => return super::ink::action(self,op,arg,text),
            1400..=1499 => return colour::action(self, op, arg, text),
            1500..=1599 => return rulers::action(self, op, arg, text),
            1600..=1649 => return stack::action(self, op, arg, text),
            1650..=1659 => return proof::action(self, op, arg, text),
            900..=1099 => return brushes::action(self, op, arg, text),
            200..=259 => return layers::action(self, op, arg, text),
            260..=289 => return vector::action(self, op, arg, text),
            290..=339 => return filters::action(self, op, arg, text),
            340..=369 => return shapes::action(self, op, arg, text),
            370..=399 => return assist::action(self, op, arg, text),
            400..=429 => return brushes::action(self, op, arg, text),
            430..=469 => return composition::action(self, op, arg, text),
            470..=489 => return lettering::action(self, op, arg, text),
            _ => {}
        }
        match (op, arg) {
            (25, _) => {
                if self.engine.selection().is_none() {
                    return false;
                }
                let [r, g, b] = rgb(self.wheel.value(0));
                return crate::workbench::commands::Command::Fill([r, g, b, 255])
                    .apply(&mut self.engine);
            }
            (40, 0..=3) => self.workspace.combine = arg as u32,
            (41, 0..=255) => self.workspace.tolerance = arg as u8,
            (42, 0..=4) => self.workspace.source = arg as u32,
            (43 | 44, -1..=100) => self.workspace.controls[(op - 43) as usize] = arg,
            (50 | 51, 0..=0xffffff) => self.workspace.lights[(op - 50) as usize] = arg as u32,
            (52..=54, 0..=100) => self.workspace.levels[(op - 52) as usize] = arg as u8,
            (55, 0..=3) => return self.wheel.suggest(self.palette()[arg as usize]),
            (10..=30, _) => return edit::action(&mut self.engine, op, arg),
            _ => return false,
        }
        true
    }
    fn pick_visible(&mut self, [x, y]: [f32; 2]) -> bool {
        let d = self.engine.doc();
        if x < 0. || y < 0. || x >= d.width() as f32 || y >= d.height() as f32 {
            return false;
        }
        let Some(sample) = self
            .engine
            .sample_from(x as usize, y as usize, SampleSource::Visible)
        else {
            return false;
        };
        let working =
            std::array::from_fn(|i| crate::mix(d.settings().paper[i], sample[i], sample[3]));
        self.wheel
            .set(0, pack(self.wheel.space.to_display(working)))
    }
    fn gesture(&mut self, tool: u32, phase: u32, p: [f32; 2]) -> bool {
        if phase == 3 {
            self.workspace.cancel();
            return true;
        }
        if self.engine.is_drawing() || self.contact.active().is_some() {
            return false;
        }
        if editing_figure(self) {
            return false;
        }
        if !(1..=31).contains(&tool)
            || phase > 2
            || p.iter().any(|v| !v.is_finite() || v.abs() > 1e6)
        {
            self.workspace.cancel();
            return false;
        }
        if tool==31 || self.workspace.artist.mixing{
            return artist::mix(self,tool,phase,p);
        }
        if matches!(tool,16..=19) || self.workspace.liquid.is_some(){
            return filters::live(self,tool,phase,p);
        }
        if phase == 0 {
            if self.workspace.busy() {
                return false;
            }
            self.workspace.gesture = Some(Gesture {
                tool,
                path: vec![p],
            });
            return true;
        }
        let Some(mut g) = self.workspace.gesture.take() else {
            return false;
        };
        if g.tool != tool {
            return false;
        }
        let freehand = matches!(tool,3|5|12..=19|25..=28);
        if freehand && g.path.last() != Some(&p) {
            if g.path.len() >= 65536 {
                return false;
            }
            g.path.push(p);
        }
        if phase == 1 {
            self.workspace.gesture = Some(g);
            return true;
        }
        if tool == 7 {
            return self.pick_visible(p);
        }
        if !freehand {
            g.path.push(p);
        }
        let color = rgb(self.wheel.value(0));
        match tool {
            4 | 5 => return fill::gesture(self, tool, &g.path, color),
            8..=11 | 20..=24 => return shapes::gesture(self, tool, &g.path, color),
            12..=15 => return vector::gesture(self, tool, &g.path, color),
            25..=28 => return assist::gesture(self, tool, &g.path, color),
            29..=30 => return lettering::gesture(self, tool, &g.path, color),
            _ => {}
        }
        edit::gesture(
            &mut self.engine,
            tool,
            &g.path,
            self.workspace.combine,
            rgb(self.wheel.value(0)),
            self.workspace.tolerance,
            self.workspace.source.min(2),
        )
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_action(ptr: *mut Session, op: u32, arg: i32) -> bool {
    unsafe { ptr.as_mut() }.is_some_and(|s| s.command(op, arg))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_info(ptr: *const Session, field: u32) -> u32 {
    let Some(s) = (unsafe { ptr.as_ref() }) else {
        return 0;
    };
    let w = &s.workspace;
    match field {
        200..=259 => layers::info(s, field),
        260..=289 => vector::info(s, field),
        290..=339 => filters::info(s, field),
        340..=369 => shapes::info(s, field),
        370..=399 => assist::info(s, field),
        400..=429 => brushes::info(s, field),
        430..=469 => composition::info(s, field),
        470..=489 => lettering::info(s, field),
        700..=899 | 1660..=1699 => figure::info(s, field),
        1100..=1199 => geometry::info(s, field),
        1200..=1299 => fill::info(s, field),
        1300..=1399 => library::info(s, field),
        2100..=2380 => artist::info(s,field),
        1800..=2027 => super::ink::info(s,field),
        1400..=1499 => colour::info(s, field),
        1500..=1599 => rulers::info(s, field),
        1600..=1649 => stack::info(s, field),
        1650..=1659 => proof::info(s, field),
        30 => edit::info(&s.engine, 15),
        900..=1099 => brushes::info(s, field),
        499 => u32::from(cfg!(feature = "clip-interop")),
        19 => w.import_status,
        17 => w.brushes.count().saturating_sub(10) as u32,
        18 => {
            // Duplicating a folder or cleanup pair may add multiple rows.
            let doc = s.engine.doc();
            let (first, last) = doc.cleanup_block(doc.active());
            (last + 1 - first) as u32
        }
        40 => w.combine,
        41 => w.tolerance.into(),
        42 => w.source,
        43 | 44 => w.controls[(field - 43) as usize]
            .try_into()
            .unwrap_or_else(|_| crate::workbench::brush::default_info(field)),
        50 | 51 => w.lights[(field - 50) as usize],
        52..=54 => w.levels[(field - 52) as usize].into(),
        60..=63 => pack(s.palette()[(field - 60) as usize]),
        100..=199 => w.brushes.size(field - 100),
        500..=643 => w.brushes.size(field - 500),
        _ => edit::info(&s.engine, field),
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_gesture(ptr: *mut Session, tool: u32, phase: u32, x: f32, y: f32) -> bool {
    unsafe { ptr.as_mut() }.is_some_and(|s| s.gesture(tool, phase, [x, y]))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_selection(ptr: *const Session, alpha: *mut u8, length: usize) -> bool {
    let Some(s) = (unsafe { ptr.as_ref() }) else {
        return false;
    };
    let Some(sel) = s.engine.selection() else {
        return false;
    };
    let doc = s.engine.doc();
    let w = doc.width();
    let n = w * doc.height();
    if alpha.is_null() || length < n {
        return false;
    }
    let dst = unsafe { std::slice::from_raw_parts_mut(alpha, n) };
    dst.fill(0);
    let [l, t, r, b] = sel.bounds();
    for y in t..b.min(doc.height()) {
        let row = &mut dst[y * w..(y + 1) * w];
        if sel.is_rectangle() {
            row[l..r].fill(255)
        } else {
            for x in l..r {
                row[x] = sel.sample(x, y)
            }
        }
    }
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_layer_state(ptr: *const Session, index: u32) -> u32 {
    let Some(s) = (unsafe { ptr.as_ref() }) else {
        return 0;
    };
    let Some(l) = s.engine.doc().info(index as usize) else {
        return 0;
    };
    (!l.hidden as u32)
        | (l.locked as u32) << 1
        | (l.alpha_lock as u32) << 2
        | (s.engine.is_sample_reference(index as usize) as u32) << 3
        | (l.clip as u32) << 4
        | ((l.kind == Kind::Group) as u32) << 5
        | ((l.kind == Kind::Vector) as u32) << 6
        | (s.engine.layer_selected(index as usize) as u32) << 7
        | (l.opacity as u32) << 8
        | (crate::LAYER_COLORS
            .iter()
            .position(|c| *c == l.palette_color)
            .unwrap_or_default() as u32)
            << 16
        | (l.mask as u32) << 20
        | (l.position_locked as u32) << 21
        | (s.engine
            .doc()
            .layer_style(index as usize)
            .is_some_and(|v| v.enabled()) as u32)
            << 22
        | ((l.role == crate::Role::Guide) as u32) << 23
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_layer_name(
    ptr: *const Session,
    index: u32,
    out: *mut u8,
    capacity: usize,
) -> usize {
    if out.is_null() || capacity == 0 {
        return 0;
    }
    unsafe { *out = 0 }
    let Some(s) = (unsafe { ptr.as_ref() }) else {
        return 0;
    };
    let Some(l) = s.engine.doc().info(index as usize) else {
        return 0;
    };
    unsafe { copy_text(&l.name, out, capacity) }
}

unsafe fn copy_text(name: &str, out: *mut u8, capacity: usize) -> usize {
    if capacity == 0 || out.is_null() {
        return 0;
    }
    let mut n = name.len().min(capacity - 1);
    while !name.is_char_boundary(n) {
        n -= 1
    }
    unsafe {
        std::ptr::copy_nonoverlapping(name.as_ptr(), out, n);
        *out.add(n) = 0;
    }
    n
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_load_brushes(ptr: *mut Session, file: *const c_char) -> bool {
    let Some(s) = (unsafe { ptr.as_mut() }) else {
        return false;
    };
    !editing_figure(s)
        && !s.engine.is_drawing()
        && !s.workspace.busy()
        && unsafe { path(file) }.is_some_and(|p| s.workspace.brushes.append(&p))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_brush_name(
    ptr: *const Session,
    tip: u32,
    out: *mut u8,
    capacity: usize,
) -> usize {
    let text = unsafe { ptr.as_ref() }
        .and_then(|s| s.workspace.brushes.name(tip.checked_sub(10)?))
        .unwrap_or("");
    unsafe { copy_text(text, out, capacity) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_open_mobile(file: *const c_char) -> *mut Session {
    unsafe { advanced::iw_import(file, true, std::ptr::null_mut()) }
}

pub(super) fn editing_figure(s: &Session) -> bool {
    figure::info(s, 700) != 0 || geometry::info(s, 1100) != 0 || colour::info(s, 1420) != 0
}
