//! Per-editor composition tray. Generate and relight studies without touching
//! the document. Only explicit insert / edit operations enter history.
use super::Session;
use crate::reference::{self, CameraFreedom, Scene, ValueBlocks, ValueMode};
use crate::workbench::pose::light;
use crate::workbench::pose::{self as controller, Job};
use crate::*;

const EDGE: usize = 512;
const INSERT_PIXELS: usize = 8 * 1024 * 1024;

type PageKey = (u128, usize, usize, usize);

#[derive(Default)]
pub(super) struct State {
    cards: Vec<Card>,
    sheet: Option<ValueSheet>,
    pub(super) pending: Option<(String, reference::Hypotheses)>,
    used_model: bool,
    job: Option<Job>,
    selected: usize,
    page: Option<PageKey>,
    mode: u32,
    seed: u32,
}

struct Card {
    scene: Scene,
    size: [usize; 2],
    pixels: Vec<u8>,
    values: ValueBlocks,
}

impl State {
    fn count(&self) -> usize {
        self.sheet.as_ref().map_or(0, ValueSheet::count)
    }
    fn standalone(&self) -> u32 {
        if !self.cards.is_empty() {
            return 0;
        }
        match self.sheet.as_ref().map(ValueSheet::source) {
            Some(StudySource::Artwork) => 1,
            Some(StudySource::Blank) => 2,
            _ => 0,
        }
    }
    fn offer(&mut self, cards: Vec<Card>, d: &Snapshot) {
        self.sheet = cards.first().map(|first| {
            ValueSheet::proposals(
                d,
                first.size,
                cards.iter().map(|c| (c.pixels.as_slice(), c.values)),
            )
        });
        self.cards = cards;
        self.selected = 0;
    }
    fn values(&mut self, op: u32, arg: i32) -> bool {
        let i = self.selected;
        let Some(sheet) = self.sheet.as_mut() else {
            return false;
        };
        if i >= sheet.count() {
            return false;
        }
        match op {
            443 | 444 | 445 => {
                let mut map = sheet.card(i).map;
                if op == 445 {
                    let art = sheet.card(i).original();
                    let mut auto = match arg {
                        0 | 1 => ValueBlocks::auto(3, art, arg == 1),
                        2 => ValueBlocks::proportions(art, 0.55, 0.08),
                        3 => ValueBlocks::proportions(art, 0.14, 0.48),
                        _ => return false,
                    };
                    if arg != 1 {
                        auto.colours = ValueBlocks::new(3).colours;
                    }
                    map = auto;
                } else if let Ok(cut) = u8::try_from(arg) {
                    map.cuts[(op - 443) as usize] = cut;
                } else {
                    return false;
                }
                if !map.valid() || !sheet.begin(i) {
                    return false;
                }
                let ok = sheet.update_map(map);
                sheet.end(ok);
                if ok {
                    self.mode = 2;
                }
                ok
            }
            446 | 447 => {
                if let Some(index) = sheet.history(op == 447) {
                    self.selected = index;
                    self.mode = 2;
                    true
                } else {
                    false
                }
            }
            448 => sheet.clear_marks(i),
            449 => sheet.copy_paint(i, arg as usize),
            _ => false,
        }
    }
    fn study_info(&self, op: u32) -> u32 {
        let Some(sheet) = self.sheet.as_ref() else {
            return 0;
        };
        let i = self.selected;
        if i >= sheet.count() {
            return 0;
        }
        match op {
            443 | 444 => sheet.card(i).map.cuts[(op - 443) as usize] as u32,
            446 | 447 => sheet.can_traverse(op == 447) as u32,
            448 => sheet.edited() as u32,
            450..=453 if ((op - 450) as usize) < sheet.count() => {
                let a = sheet.areas((op - 450) as usize);
                let low = (a[0] * 100.).round() as u32;
                let high = ((a[2] * 100.).round() as u32).min(100 - low);
                low | ((100 - low - high) << 8) | (high << 16)
            }
            454 => sheet.size()[0] as u32,
            455 => sheet.size()[1] as u32,
            _ => 0,
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_value_mark(
    p: *mut Session,
    tool: u32,
    tone: u32,
    diameter: f32,
    xy: *const f32,
    count: usize,
) -> bool {
    let Some(s) = (unsafe { p.as_mut() }) else {
        return false;
    };
    if xy.is_null()
        || !(1..=8192).contains(&count)
        || tone > 2
        || !(1.0..=256.0).contains(&diameter)
        || s.workspace.busy()
        || s.engine.is_drawing()
        || s.contact.active().is_some()
        || s.workspace.composition.page != Some(key(&s.engine))
    {
        return false;
    }
    let points = unsafe { std::slice::from_raw_parts(xy.cast::<[f32; 2]>(), count) };
    paint_study(
        &mut s.workspace.composition,
        tool,
        tone as u8,
        diameter,
        points,
    )
}
fn paint_study(state: &mut State, tool: u32, tone: u8, diameter: f32, points: &[[f32; 2]]) -> bool {
    let mode = match tool {
        0 => BlockTool::Brush,
        1 if points.len() >= 3 => BlockTool::Lasso,
        2 => BlockTool::Bucket,
        3 => BlockTool::Restore,
        _ => return false,
    };
    if points.iter().flatten().any(|p| !(0.0..=1.0).contains(p)) {
        return false;
    }
    let Some(sheet) = state.sheet.as_mut() else {
        return false;
    };
    let [w, h] = sheet.size();
    let convert = |&[x, y]: &[f32; 2]| {
        [
            (x * w as f32).min(w as f32 - 0.001),
            (y * h as f32).min(h as f32 - 0.001),
        ]
    };
    let mut path: Vec<[f32; 2]> = Vec::new();
    if path.try_reserve_exact(points.len()).is_err() {
        return false;
    }
    let mut effort = 0.0;
    let radius = diameter * 0.5;
    for step in points.iter().map(convert) {
        if let Some(p) = path.last() {
            let dx = (p[0] - step[0]).abs();
            let dy = (p[1] - step[1]).abs();
            if dx + dy < 0.25 {
                continue;
            }
            effort += (dx + diameter + 1.) * (dy + diameter + 1.);
        }
        path.push(step);
        if mode == BlockTool::Bucket {
            break;
        }
    }
    if (mode == BlockTool::Lasso && path.len() < 3)
        || effort > 130_000_000.
        || !sheet.begin(state.selected)
    {
        return false;
    }
    if mode == BlockTool::Lasso {
        sheet.close_lasso(&path, tone);
    } else {
        let mut previous = path[0];
        for p in path {
            sheet.mark(mode, p, previous, radius, tone);
            previous = p;
        }
    }
    sheet.end(true);
    state.mode = 2;
    true
}

fn key(e: &Engine) -> PageKey {
    let d = e.doc();
    (d.id(), d.page_index(), d.width(), d.height())
}

fn fit([w, h]: [usize; 2], width: usize, height: usize) -> [usize; 2] {
    let scale = (width as f64 / w as f64).min(height as f64 / h as f64);
    [
        (w as f64 * scale).round().clamp(1., width as f64) as usize,
        (h as f64 * scale).round().clamp(1., height as f64) as usize,
    ]
}

impl Card {
    fn new(scene: Scene, page: PageKey) -> Option<Self> {
        if !scene.valid() {
            return None;
        }
        let gate = [page.2, page.3];
        let size = fit(gate, EDGE, EDGE);
        let pixels = scene.study_image(gate, size);
        if pixels.len() != size[0] * size[1] * 4 || !pixels.chunks_exact(4).any(|p| p[3] != 0) {
            return None;
        }
        let mut values = if scene.figures_only {
            ValueBlocks::proportions(&pixels, 0.43, 0.34)
        } else {
            ValueBlocks::auto(3, &pixels, false)
        };
        values.colours = ValueBlocks::new(3).colours;
        Some(Self {
            scene,
            size,
            pixels,
            values,
        })
    }

    fn image(&self, mode: u32) -> Vec<u8> {
        let mut bytes = self.pixels.clone();
        match mode {
            1 => ValueMode::Gray.apply(&mut bytes),
            2 => self.values.apply(&mut bytes),
            3 => ValueMode::Five.apply(&mut bytes),
            _ => (),
        }
        bytes
    }
}

fn generate(
    text: &str,
    count: usize,
    seed: u32,
    page: PageKey,
    learned: Option<&reference::Hypotheses>,
    applied: &mut bool,
) -> Option<Vec<Card>> {
    // The offline rules also work in packages without model weights.
    let plan = reference::explore_scene(text, seed).ok()?;
    let free = CameraFreedom::from(&plan);
    let mut scenes = plan.scenes;
    if scenes.len() < count {
        let base = scenes.first()?.clone();
        scenes.extend(reference::alternate_views(
            &base,
            free,
            seed.wrapping_add(1),
        ));
        if plan.free_light && !base.locks.light && scenes.len() < count {
            scenes.extend((1..4).map(|i| light(&base, i)));
        }
    }
    let mut cards: Vec<Card> = Vec::with_capacity(count);
    for mut scene in scenes {
        if let Some(batch) = learned {
            if !scene.figures.is_empty() {
                *applied |=
                    controller::apply_sample(&mut scene, batch, cards.len(), !plan.default_pose);
            }
        }
        scene.fit_new_study([page.2, page.3]);
        if cards.iter().any(|c| c.scene == scene) {
            continue;
        }
        if let Some(card) = Card::new(scene, page) {
            cards.push(card);
            if cards.len() == count {
                break;
            }
        }
    }
    // A fully constrained request may genuinely allow only one view.
    (!cards.is_empty()).then_some(cards)
}

fn room(e: &Engine) -> bool {
    let d = e.doc();
    d.width().saturating_mul(d.height()) <= INSERT_PIXELS
        && d.total_tiles().saturating_add(d.span()) <= e.allocation_limit()
}

fn raster_size(w: usize, h: usize) -> [usize; 2] {
    let n = w * h;
    if n <= 512 * 1024 {
        return [2 * w, 2 * h];
    }
    if n <= reference::MAX_RENDER_PIXELS {
        return [w, h];
    }
    let scale = (reference::MAX_RENDER_PIXELS as f64 / n as f64).sqrt();
    [
        ((w as f64 * scale) as usize).max(1),
        ((h as f64 * scale) as usize).max(1),
    ]
}

// The transparent scene pass does not resolve silhouette edges. Keep flat
// interiors intact and only spread coverage across a one-pixel boundary.
fn coverage(pixels: &mut [u8], w: usize, h: usize) {
    let alpha: Vec<u8> = pixels.chunks_exact(4).map(|p| p[3]).collect();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let mut sum = 4 * u32::from(alpha[i]);
            let mut source = i;
            for j in [
                y * w + x.saturating_sub(1),
                y * w + (x + 1).min(w - 1),
                y.saturating_sub(1) * w + x,
                (y + 1).min(h - 1) * w + x,
            ] {
                sum += u32::from(alpha[j]);
                if alpha[j] > alpha[source] {
                    source = j;
                }
            }
            if alpha[i] == 0 && sum > 0 {
                pixels.copy_within(source * 4..source * 4 + 3, i * 4);
            }
            pixels[i * 4 + 3] = ((sum + 4) / 8) as u8;
        }
    }
}

// Pixel-centred bilinear sampling in premultiplied alpha. At 2x this is
// exactly a four-sample area resolve, with no dark fringe on clear paper.
fn sample(pixels: &[u8], sw: usize, sh: usize, x: f32, y: f32) -> [u8; 4] {
    let (x, y) = (x.max(0.), y.max(0.));
    let (fx, fy) = (x.fract(), y.fract());
    let (x0, y0) = ((x as usize).min(sw - 1), (y as usize).min(sh - 1));
    let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
    let mut sum = [0.; 4];
    for (sx, sy, weight) in [
        (x0, y0, (1. - fx) * (1. - fy)),
        (x1, y0, fx * (1. - fy)),
        (x0, y1, (1. - fx) * fy),
        (x1, y1, fx * fy),
    ] {
        let i = (sy * sw + sx) * 4;
        let a = pixels[i + 3] as f32 * weight;
        for k in 0..3 {
            sum[k] += pixels[i + k] as f32 * a;
        }
        sum[3] += a;
    }
    if sum[3] < 0.5 {
        return [0; 4];
    }
    let mut out = [0; 4];
    for k in 0..3 {
        out[k] = (sum[k] / sum[3]).round() as u8;
    }
    out[3] = sum[3].round() as u8;
    out
}

fn rendered(
    d: &Snapshot,
    scene: &Scene,
    values: Option<ValueBlocks>,
    marks: Option<(&ValueSheet, usize)>,
) -> Option<Ink> {
    let (w, h) = (d.width(), d.height());
    let [sw, sh] = raster_size(w, h);
    // Use the exact integer render gate on these unregistered scenes. If the
    // renderer derived its short edge a second time from the page aspect it
    // could round up and exceed MAX_RENDER_PIXELS by a row.
    let mut pixels = scene.study_image([sw, sh], [sw, sh]);
    if pixels.len() != sw * sh * 4 || !pixels.chunks_exact(4).any(|p| p[3] != 0) {
        return None;
    }
    if let Some(map) = values {
        map.apply(&mut pixels);
    }
    if scene.figures_only && sw <= w {
        coverage(&mut pixels, sw, sh);
    }
    if let Some((sheet, i)) = marks {
        sheet.overlay_study(i, &mut pixels, sw, sh);
    }
    if !d.rgb_profile.is_empty() {
        Convert::new(&[], false, &d.rgb_profile, false, d.settings.intent)
            .ok()?
            .rgba(&mut pixels)
            .ok()?;
    }
    if [sw, sh] == [w, h] {
        return Some(Ink::from_bytes(w, h, &pixels, 0));
    }
    let mut ink = Ink::default();
    for ty in 0..h.div_ceil(SIDE) {
        for tx in 0..w.div_ceil(SIDE) {
            let key = (ty * d.cols() + tx) as u32;
            let tile = ink.edit(key, 0);
            for j in 0..(h - ty * SIDE).min(SIDE) {
                let y = ((ty * SIDE + j) as f32 + 0.5) * sh as f32 / h as f32 - 0.5;
                for i in 0..(w - tx * SIDE).min(SIDE) {
                    let x = ((tx * SIDE + i) as f32 + 0.5) * sw as f32 / w as f32 - 0.5;
                    let b = (j * SIDE + i) * 4;
                    tile[b..b + 4].copy_from_slice(&sample(&pixels, sw, sh, x, y));
                }
            }
            ink.compact(key, 0);
        }
    }
    (!ink.is_empty()).then_some(ink)
}

fn insert(
    e: &mut Engine,
    card: &Card,
    label: &str,
    guide: bool,
    marks: Option<(&ValueSheet, usize)>,
) -> bool {
    let d = e.doc();
    let pixels = if !guide && d.width().max(d.height()) <= 1536 {
        reference::figure_pixels(&card.scene, d)
    } else {
        rendered(
            d,
            &card.scene,
            guide.then_some(marks.map(|(s, i)| s.card(i).map).unwrap_or(card.values)),
            marks,
        )
    };
    let Some(tiles) = pixels else {
        return false;
    };
    place(e, tiles, label, (!guide).then_some(&card.scene))
}

// Use the value sheet's tile renderer so large sketches do not require a
// second full-size buffer. The chosen card is inserted below the drawing.
fn insert_study(e: &mut Engine, sheet: &ValueSheet, index: usize) -> bool {
    let d = e.doc();
    if index >= sheet.count()
        || e.target() != Target::Pixels
        || !sheet.current_for(d)
        || d.total_tiles().saturating_add(d.span()) > e.allocation_limit()
    {
        return false;
    }
    let convert = if d.rgb_profile.is_empty() {
        None
    } else {
        let Ok(op) = Convert::new(&[], false, &d.rgb_profile, false, d.settings.intent) else {
            return false;
        };
        Some(op)
    };
    let Some(tiles) = sheet.raster(index, d.width(), d.height(), convert.as_ref()) else {
        return false;
    };
    let suffix = (b'A' + index as u8) as char;
    place(e, tiles, &format!("Value · {suffix}"), None)
}

fn place(e: &mut Engine, tiles: Ink, label: &str, scene: Option<&Scene>) -> bool {
    let d = e.doc();
    let limit = if cfg!(target_os = "android") {
        super::limits::mobile().layers
    } else {
        MAX_LAYERS
    };
    if d.layer_count() >= limit || !d.parent_unlocked(d.active()) {
        return false;
    }
    let previous = scene
        .and_then(|_| super::figure::current_scene(d))
        .and_then(|id| d.find(id))
        .filter(|&i| d.editable(i) && d.visible(i) && d.layers[i].role == Role::Reference);
    e.edit(|s| {
        let p = &mut s.page;
        let Some(i) = p.below_clip_chain(p.active) else {
            return false;
        };
        let mut layer = p.fresh(label);
        layer.parent = p.current().parent;
        layer.tiles = tiles;
        if let Some(scene) = scene {
            if let Some(old) = previous {
                p.layers[old].hidden = true;
            }
            layer.role = Role::Reference;
            layer.kind = Kind::Scene;
            layer.opacity = 220;
            std::sync::Arc::make_mut(&mut layer.extra).scene = Some(scene.clone());
        } else {
            layer.role = Role::Guide;
        }
        p.layers.insert(i, layer);
        p.active += 1;
        super::figure::paint_above(s, i) && s.layer_count() <= limit
    })
}

fn edit_reference(e: &mut Engine, text: &str) -> bool {
    if !room(e) {
        return false;
    }
    let d = e.doc();
    let Some(row) = super::figure::current_scene(d).and_then(|id| d.find(id)) else {
        return false;
    };
    let layer = &d.layers[row];
    if layer.hidden {
        return false;
    }
    let id = layer.id;
    let Some(scene) = d.scene(id) else {
        return false;
    };
    let Ok(change) = reference::interpret_edit(scene, text) else {
        return false;
    };
    if !change.unsupported.is_empty() {
        return false;
    }
    if d.width().max(d.height()) <= 1536 || scene.registration.is_some() {
        return e.edit_scene(id, change.edit);
    }
    let Some(tiles) = rendered(d, &change.preview, None, None) else {
        return false;
    };
    e.edit(|s| {
        let layer = &mut s.page.layers[row];
        layer.tiles = tiles;
        std::sync::Arc::make_mut(&mut layer.extra).scene = Some(change.preview);
        true
    })
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    if s.workspace.busy()
        || s.engine.is_drawing()
        || s.engine.quick_mask()
        || s.contact.active().is_some()
    {
        return false;
    }
    if matches!(op, 430 | 436 | 437) && controller::prompt(text).is_none() {
        return false;
    }
    let page = key(&s.engine);
    let state = &mut s.workspace.composition;
    match (op, arg) {
        (456, 0 | 1) => {
            let Some(sheet) = ValueSheet::draft(s.engine.doc(), arg == 1, EDGE) else {
                return false;
            };
            *state = State {
                sheet: Some(sheet),
                mode: 2,
                page: Some(page),
                seed: state.seed,
                ..Default::default()
            };
            return true;
        }
        (443..=449, _) if state.page == Some(page) => return state.values(op, arg),
        (439, 3 | 4) => {
            let Some(job) = Job::begin(s.engine.doc(), arg, text) else {
                return false;
            };
            state.job = Some(job);
            state.pending = None;
            return true;
        }
        (440 | 441, _) => {
            let Some(job) = Job::take(&mut state.job, arg) else {
                return false;
            };
            if op == 440 || !job.matches(s.engine.doc()) {
                state.pending = None;
                return op == 440;
            }
            // The same path evaluates the rule fallback when no weights were
            // present, inference failed, or a prediction was unusable.
            return action(s, 430, job.count, &job.prompt);
        }
        (442, 0..=3) if state.page == Some(page) && (arg as usize) < state.count() => {
            state.selected = arg as usize;
            return true;
        }
        (430, 3 | 4) => {
            state.job = None;
            let seed = state.seed.wrapping_add(1);
            let learned = state
                .pending
                .take()
                .filter(|(prompt, _)| prompt == text.trim());
            let mut used = false;
            let Some(cards) = generate(
                text.trim(),
                arg as usize,
                seed,
                page,
                learned.as_ref().map(|(_, v)| v),
                &mut used,
            ) else {
                return false;
            };
            state.offer(cards, s.engine.doc());
            state.used_model = used;
            state.mode = 0;
            state.seed = seed;
            state.page = Some(page);
            return true;
        }
        (434, 0) => {
            *state = State {
                seed: state.seed,
                ..Default::default()
            };
            return true;
        }
        (435, 0..=3) => {
            state.mode = arg as u32;
            return true;
        }
        (437, 0) => return edit_reference(&mut s.engine, text.trim()),
        (433, 0..=2) if state.page == Some(page) && state.standalone() != 0 => {
            return state
                .sheet
                .as_ref()
                .is_some_and(|sheet| insert_study(&mut s.engine, sheet, arg as usize));
        }
        (431..=433 | 436, 0..=3) if state.page == Some(page) => (),
        _ => return false,
    }
    let index = arg as usize;
    let Some(card) = state.cards.get(index) else {
        return false;
    };
    match op {
        431 | 433 => {
            let e = &mut s.engine;
            let d = e.doc();
            if !room(e)
                || e.target() != Target::Pixels
                || d.layer_count() >= MAX_LAYERS
                || !d.parent_unlocked(d.active())
                || d.below_clip_chain(d.active()).is_none()
            {
                return false;
            }
            let suffix = (b'A' + index as u8) as char;
            if op == 431 {
                insert(e, card, &format!("3D · {suffix}"), false, None)
            } else {
                insert(
                    e,
                    card,
                    &format!("Value · {suffix}"),
                    true,
                    state.sheet.as_ref().map(|s| (s, index)),
                )
            }
        }
        432 => {
            if card.scene.locks.light {
                return false;
            }
            let Some(cards) = (0..4)
                .map(|i| Card::new(light(&card.scene, i), page))
                .collect::<Option<Vec<_>>>()
            else {
                return false;
            };
            state.offer(cards, s.engine.doc());
            state.selected = 0;
            true
        }
        436 => {
            let Ok(change) = reference::interpret_edit(&card.scene, text.trim()) else {
                return false;
            };
            if !change.unsupported.is_empty() {
                return false;
            }
            let Some(next) = Card::new(change.preview, page) else {
                return false;
            };
            if let Some(sheet) = state.sheet.as_mut() {
                sheet.replace_proposal(index, &next.pixels, next.values);
            }
            state.cards[index] = next;
            true
        }
        _ => false,
    }
}

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let state = &s.workspace.composition;
    match field {
        443..=455 if state.page == Some(key(&s.engine)) => state.study_info(field),
        430 if state.page == Some(key(&s.engine)) => state.count() as u32,
        456 if state.page == Some(key(&s.engine)) => state.standalone(),
        435 => state.mode,
        439 => state.job.as_ref().map_or(0, |job| job.ticket as u32),
        442 if state.page == Some(key(&s.engine)) => state.selected as u32,
        438 => u32::from(state.used_model && state.page == Some(key(&s.engine))),
        _ => 0,
    }
}

pub(super) fn preview(
    s: &Session,
    index: u32,
    rgba: &mut [u8],
    width: usize,
    height: usize,
) -> bool {
    if !(1..=512).contains(&width)
        || !(1..=512).contains(&height)
        || rgba.len() != width * height * 4
        || index >= info(s, 430)
    {
        return false;
    }
    let state = &s.workspace.composition;
    let Some(sheet) = state.sheet.as_ref() else {
        return false;
    };
    let [sw, sh] = sheet.size();
    let i = index as usize;
    let source = if let Some(card) = state.cards.get(i) {
        if state.mode == 2 {
            let mut pixels = card.image(0);
            sheet.card(i).map.apply(&mut pixels);
            sheet.overlay_study(i, &mut pixels, sw, sh);
            pixels
        } else {
            card.image(state.mode)
        }
    } else if state.mode == 2 {
        sheet.rgba(i)
    } else {
        let mut pixels = sheet.card(i).original().to_vec();
        match state.mode {
            1 => ValueMode::Gray.apply(&mut pixels),
            3 => ValueMode::Five.apply(&mut pixels),
            _ => (),
        }
        pixels
    };
    let [w, h] = fit([sw, sh], width, height);
    rgba.fill(255);
    for y in 0..h {
        let sy = (2 * y + 1) * sh / (2 * h);
        for x in 0..w {
            let sx = (2 * x + 1) * sw / (2 * w);
            let a = (sy * sw + sx) * 4;
            let b = (((height - h) / 2 + y) * width + (width - w) / 2 + x) * 4;
            for k in 0..3 {
                rgba[b + k] = crate::mix(255, source[a + k], source[a + 3]);
            }
        }
    }
    true
}
