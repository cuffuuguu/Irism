//! The native inspector edits a detached scene. Only Apply enters the book's
//! history, with the final camera, lights, poses and rendered layer together.
use super::Session;
use crate::reference::{self, Joint, Scene, SceneEdit};
use crate::workbench::pose::{Anchor, Draft, ENV, existing};
use crate::{Engine, Snapshot};
use std::{
    cell::Cell,
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

mod inline;
#[path = "mesh.rs"]
mod mesh;
mod pose;

mod viewport;
pub(super) use inline::{current_scene, paint_above};
use viewport::{Drag, Viewport};

#[derive(Default)]
pub(super) struct State {
    editor: Option<Box<Editor>>,
}

struct Editor {
    anchor: Anchor,
    source: Option<u32>,
    initial: Scene,
    draft: Draft,
    undo: VecDeque<Draft>,
    redo: Vec<Draft>,
    last: Option<(u32, Instant)>,
    handles: bool,
    mode: u32,
    canvas: Option<inline::Canvas>,
    // Only the dimensions of the last successful presentation are needed.
    // Like all workspace calls, preview and drag are serialized by the host.
    viewport: Cell<Option<Viewport>>,
    drag: Option<Drag>,
}

const UNDO: usize = 48;

impl Editor {
    fn open(d: &Snapshot, edit: bool) -> Option<Self> {
        let anchor = Anchor::new(d);
        let (draft, target) = Draft::open(d, edit)?;
        Some(Self {
            anchor,
            source: target.map(|binding| binding.id),
            initial: draft.scene.clone(),
            draft,
            undo: Default::default(),
            redo: Vec::new(),
            last: None,
            handles: true,
            mode: 0,
            canvas: None,
            viewport: Cell::new(None),
            drag: None,
        })
    }
    fn commit(&self, e: &mut Engine, label: &str) -> bool {
        let d = e.doc();
        if self.drag.is_some() || Anchor::new(d) != self.anchor || !self.draft.scene.valid() {
            return false;
        }
        let scene = &self.draft.scene;
        let row = if let Some(id) = self.source {
            let Some(i) = d.find(id) else { return false };
            if !d.editable(i) || d.scene(id) != Some(&self.initial) {
                return false;
            }
            if scene == &self.initial {
                return true;
            }
            Some(i)
        } else {
            None
        };
        if cfg!(target_os = "android")
            && row.is_none()
            && d.layer_count() >= super::limits::mobile().layers
        {
            return false;
        }
        let reclaimed = row.map_or(0, |i| d.layers[i].tiles.len());
        if d.total_tiles()
            .saturating_sub(reclaimed)
            .saturating_add(d.span())
            > e.allocation_limit()
        {
            return false;
        }
        let Some(i) = row else {
            let label = if label.trim().is_empty() {
                "3D"
            } else {
                label.trim()
            };
            return e.add_scene(label, scene.clone(), 220).is_some();
        };
        let Some(tiles) = reference::figure_pixels(scene, d) else {
            return false;
        };
        e.edit(|s| {
            let layer = &mut s.page.layers[i];
            layer.tiles = tiles;
            Arc::make_mut(&mut layer.extra).scene = Some(scene.clone());
            true
        })
    }
    fn record(&mut self, before: Draft, op: u32) {
        if before.scene == self.draft.scene {
            self.last = None;
            return;
        }
        let slider = matches!(op,710..=714|716..=718|731..=733|739..=747|760..=783|800..=815|822..=827|830..=840|860..=869|872..=874);
        let now = Instant::now();
        let merge = slider
            && self.last.is_some_and(|(prev, time)| {
                prev == op && now.duration_since(time) < Duration::from_millis(500)
            });
        self.last = slider.then_some((op, now));
        self.redo.clear();
        if merge {
            if self
                .undo
                .back()
                .is_some_and(|d| d.scene == self.draft.scene)
            {
                self.undo.pop_back();
                self.last = None;
            }
        } else {
            if self.undo.len() >= UNDO {
                self.undo.pop_front();
            }
            self.undo.push_back(before);
        }
    }
    fn change(&mut self, op: u32, arg: i32, text: &str) -> bool {
        if self.drag.is_some() {
            return false;
        }
        if op == 727 && self.canvas.is_some() {
            return self.revise(text);
        }
        match op {
            704 | 705 => {
                self.last = None;
                if op == 704 {
                    let Some(previous) = self.undo.pop_back() else {
                        return false;
                    };
                    self.redo.push(std::mem::replace(&mut self.draft, previous));
                } else {
                    let Some(next) = self.redo.pop() else {
                        return false;
                    };
                    self.undo
                        .push_back(std::mem::replace(&mut self.draft, next));
                }
                return true;
            }
            709 if (0..=3).contains(&arg) => {
                self.mode = arg as u32;
                self.last = None;
                return true;
            }
            726 if matches!(arg, 0 | 1) => {
                self.handles = arg == 1;
                return true;
            }
            _ => {}
        }
        let Some(next) = self.draft.updated(op, arg, text, |next| {
            if (850..=899).contains(&op) {
                mesh::action(next, op, arg, text)
            } else {
                pose::action(next, op, arg, text)
            }
        }) else {
            return false;
        };
        let old = std::mem::replace(&mut self.draft, next);
        self.record(old, op);
        true
    }
    fn value(&self, field: u32) -> u32 {
        let d = &self.draft;
        let scene = &d.scene;
        let c = scene.camera;
        let l = scene.light;
        let signed = |v: f32| v.round() as i32 as u32;
        match field {
            702 => u32::from(self.initial != d.scene),
            704 => u32::from(!self.undo.is_empty()),
            705 => u32::from(!self.redo.is_empty()),
            706 => d.actor as u32,
            707 => scene.figures.len() as u32,
            709 => self.mode,
            710 => c.yaw.round().rem_euclid(360.) as u32,
            711 => signed(c.pitch),
            712 => signed(c.distance * 100.),
            713 => signed(c.fov),
            714 => signed(if c.roll.abs() <= 180. {
                c.roll
            } else {
                (c.roll + 180.).rem_euclid(360.) - 180.
            }),
            716 => signed(l.power * 100.),
            717 => signed(l.ambient * 100.),
            718 => signed(l.warmth * 100.),
            719 => ENV
                .iter()
                .position(|v| *v == scene.environment)
                .unwrap_or(0) as u32,
            720 => u32::from(scene.grid),
            721 => u32::from(scene.construction),
            722 => u32::from(scene.monochrome),
            723 => u32::from(scene.figures_only),
            724 => u32::from(scene.locks.camera),
            725 => u32::from(scene.locks.light),
            726 => u32::from(self.handles),
            730..=849 => pose::info(d, field),
            850..=899 => mesh::info(d, field),
            _ => 0,
        }
    }
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    let state = &mut s.workspace.figure;
    if op == 703 {
        return state.editor.take().is_some();
    }
    if s.engine.is_drawing() || s.engine.quick_mask() || s.contact.active().is_some() {
        return false;
    }
    if matches!(op, 700 | 701 | 1660 | 1661) {
        if state.editor.is_some() {
            return false;
        }
        state.editor = if op >= 1660 {
            Editor::on_canvas(s.engine.doc(), op == 1661)
        } else {
            Editor::open(s.engine.doc(), op == 701)
        }
        .map(Box::new);
        return state.editor.is_some();
    }
    let Some(editor) = state.editor.as_mut() else {
        return false;
    };
    if op == 1662 {
        if editor.canvas.is_none() || !editor.commit_canvas(&mut s.engine, text) {
            return false;
        }
        state.editor = None;
        return true;
    }
    if op == 702 {
        if !editor.commit(&mut s.engine, text) {
            return false;
        }
        state.editor = None;
        return true;
    }
    editor.change(op, arg, text)
}
pub(super) fn info(s: &Session, field: u32) -> u32 {
    let editor = s.workspace.figure.editor.as_deref();
    match field {
        700 => u32::from(editor.is_some()),
        701 => u32::from(existing(s.engine.doc()).is_some()),
        1660 => u32::from(editor.is_some_and(|e| e.canvas.is_some())),
        1661 => u32::from(current_scene(s.engine.doc()).is_some()),
        1662 => u32::from(s.engine.doc().current().kind == crate::Kind::Scene),
        _ => editor.map_or(0, |e| e.value(field)),
    }
}
pub(super) fn preview(s: &Session, out: &mut [u8], w: usize, h: usize) -> bool {
    s.workspace
        .figure
        .editor
        .as_deref()
        .is_some_and(|e| e.preview(out, w, h))
}
pub(super) fn drag(s: &mut Session, phase: u32, x: f32, y: f32) -> bool {
    s.workspace
        .figure
        .editor
        .as_deref_mut()
        .is_some_and(|e| e.drag(phase, [x, y]))
}
