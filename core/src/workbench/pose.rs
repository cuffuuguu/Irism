//! Portable decisions shared by the Win32 observer and native workspaces.
//! No sockets, model loading, native window handles or event loops live here.
use crate::reference::{
    self, Camera, Environment, Figure, Gesture3, Hypotheses, Joint, Pose, Scene, SceneEdit,
};
use crate::{Kind, Lang, Snapshot};
use std::sync::atomic::{AtomicI32, Ordering};

pub const WEIGHTS: [(&str, &str); 4] = [
    (
        "language.safetensors",
        "ffd8353cf69d8917223060d6abac348d2f9c45c0a60ac88262c3552f53e232d3",
    ),
    (
        "model.safetensors",
        "eaa086f0ffee582aeb45b36e34cdd1fe2d6de2bef61f8a559a1bbc9bd955917b",
    ),
    (
        "motion.safetensors",
        "fc8aed88bd134758a8c6a3561cbb6d51e003662792e57ae5e3a77248781b96f7",
    ),
    (
        "tokenizer.json",
        "2c3387be76557bd40970cec13153b3bbf80407865484b209e655e5e4729076b8",
    ),
];

pub fn pose_choices() -> Vec<Pose> {
    Pose::ALL
        .into_iter()
        .filter(|&p| p != Pose::DrawCut)
        .collect()
}
pub fn arm_choices() -> Vec<Gesture3> {
    Gesture3::ALL
        .into_iter()
        .filter(|&g| g != Gesture3::DrawCut)
        .collect()
}

pub fn prompt(text: &str) -> Option<&str> {
    let p = text.trim();
    (!p.is_empty() && p.len() <= 4096 && !p.contains('\0')).then_some(p)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    doc: u128,
    page: usize,
    pub id: u32,
}
impl Binding {
    pub fn new(d: &Snapshot, id: u32) -> Self {
        Self {
            doc: d.id(),
            page: d.page_index(),
            id,
        }
    }
    pub fn matches(self, d: &Snapshot) -> bool {
        self.doc == d.id() && self.page == d.page_index()
    }
    pub fn scene(self, d: &Snapshot) -> Option<&Scene> {
        self.matches(d).then(|| d.scene(self.id)).flatten()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    target: Binding,
    version: u64,
    pub size: [usize; 2],
}
impl Anchor {
    pub fn new(d: &Snapshot) -> Self {
        Self {
            target: Binding::new(d, d.current().id),
            version: d.version(),
            size: [d.width(), d.height()],
        }
    }
}

pub fn existing(d: &Snapshot) -> Option<u32> {
    let i = if d.current().kind == Kind::Scene {
        d.active()
    } else {
        d.below_clip_chain(d.active())?.checked_sub(1)?
    };
    let layer = d.layers.get(i)?;
    (layer.kind == Kind::Scene
        && layer.parent == d.current().parent
        && d.editable(i)
        && d.scene(layer.id).is_some())
    .then_some(layer.id)
}

// A result can only finish the same request on the same page, revision and
// layer. A stale callback must not consume or cancel the newer request.
static NEXT: AtomicI32 = AtomicI32::new(1);
pub struct Job {
    pub ticket: i32,
    pub count: i32,
    pub prompt: String,
    target: Anchor,
}
impl Job {
    pub fn begin(doc: &Snapshot, count: i32, text: &str) -> Option<Self> {
        if !matches!(count, 3 | 4) {
            return None;
        }
        let prompt = prompt(text)?.to_owned();
        // Reserve zero for "no request" and stay representable by signed JNI
        // and Swift parameters even if the global counter wraps.
        let ticket = loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed) & i32::MAX;
            if n != 0 {
                break n;
            }
        };
        Some(Self {
            ticket,
            count,
            prompt,
            target: Anchor::new(doc),
        })
    }
    pub fn matches(&self, doc: &Snapshot) -> bool {
        Anchor::new(doc) == self.target
    }
    pub fn take(slot: &mut Option<Self>, ticket: i32) -> Option<Self> {
        slot.take_if(|job| job.ticket == ticket)
    }
}
#[derive(Clone, Default)]
pub struct Draft {
    pub scene: Scene,
    pub actor: usize,
    pub joint: usize,
    pub prop: usize,
}

pub const ENV: [Environment; 6] = [
    Environment::Studio,
    Environment::Sun,
    Environment::Sunset,
    Environment::Night,
    Environment::Overcast,
    Environment::Forest,
];
impl Draft {
    pub fn open(doc: &Snapshot, edit: bool) -> Option<(Self, Option<Binding>)> {
        let target = if edit {
            Some(Binding::new(doc, existing(doc)?))
        } else {
            None
        };
        let scene = if let Some(binding) = target {
            binding.scene(doc)?.clone()
        } else {
            let mut scene = Scene::default();
            scene.fit_new_study([doc.width(), doc.height()]);
            scene
        };
        Some((
            Self {
                scene,
                ..Default::default()
            },
            target,
        ))
    }

    /// Apply a transient pointer edit to a copy, never the linked layer.
    pub fn preview(scene: &Scene, motion: Option<SceneEdit>) -> Scene {
        let mut shown = scene.clone();
        if let Some(edit) = motion {
            shown.apply(edit);
        }
        shown
    }

    /// A rejected edit leaves both selection and rig untouched. Mesh assets
    /// and face controls use the same transaction as camera and light edits.
    pub fn updated(
        &self,
        op: u32,
        arg: i32,
        text: &str,
        extra: impl FnOnce(&mut Self) -> bool,
    ) -> Option<Self> {
        if let Some((lo, hi)) = limits(op)
            && !(lo..=hi).contains(&arg)
        {
            return None;
        }
        let mut next = self.clone();
        let ok = if op >= 730 {
            extra(&mut next)
        } else {
            next.change(op, arg, text)
        };
        if !ok || !next.scene.valid() {
            return None;
        }
        next.actor = next.actor.min(next.scene.figures.len().saturating_sub(1));
        next.prop = next.prop.min(next.scene.props.len().saturating_sub(1));
        Some(next)
    }

    fn change(&mut self, op: u32, arg: i32, text: &str) -> bool {
        let scene = &mut self.scene;
        let mut c = scene.camera;
        let mut l = scene.light;
        let mut locks = scene.locks;
        let on = arg == 1;
        let edit = match (op, arg) {
            (706, _) if (arg as usize) < scene.figures.len() => {
                self.actor = arg as usize;
                return true;
            }
            (707, _) => {
                self.actor = scene.figures.len();
                SceneEdit::AddFigure
            }
            (708, _) if scene.figures.len() > 1 || !scene.props.is_empty() => {
                if scene.figures.len() == 1 {
                    scene.figures_only = false;
                }
                SceneEdit::RemoveFigure(self.actor)
            }
            (710, _) => {
                c.yaw = arg as f32;
                SceneEdit::Camera(c)
            }
            (711, _) => {
                c.pitch = arg as f32;
                SceneEdit::Camera(c)
            }
            (712, _) => {
                c.distance = arg as f32 / 100.;
                SceneEdit::Camera(c)
            }
            (713, _) => {
                c.fov = arg as f32;
                SceneEdit::Camera(c)
            }
            (714, _) => {
                c.roll = arg as f32;
                SceneEdit::Camera(c)
            }
            (715, _) => SceneEdit::Camera(Camera::default()),
            (716, _) => {
                l.power = arg as f32 / 100.;
                SceneEdit::Light(l)
            }
            (717, _) => {
                l.ambient = arg as f32 / 100.;
                SceneEdit::Light(l)
            }
            (718, _) => {
                l.warmth = arg as f32 / 100.;
                SceneEdit::Light(l)
            }
            (719, 0..=5) => SceneEdit::Environment(ENV[arg as usize]),
            (720, 0 | 1) => SceneEdit::Grid(on),
            (721, 0 | 1) => SceneEdit::Construction(on),
            (722, 0 | 1) => SceneEdit::Monochrome(on),
            (723, 0 | 1) => SceneEdit::FiguresOnly(on),
            (724, 0 | 1) => {
                locks.camera = on;
                SceneEdit::Locks(locks)
            }
            (725, 0 | 1) => {
                locks.light = on;
                SceneEdit::Locks(locks)
            }
            (727, _) if !text.trim().is_empty() => {
                let Ok(change) = reference::interpret_edit(scene, text.trim()) else {
                    return false;
                };
                if !change.unsupported.is_empty() {
                    return false;
                }
                change.edit
            }
            _ => return false,
        };
        scene.apply(edit)
    }
}

pub fn linked(s: &Scene) -> bool {
    // Preserve existing contact targets, including hand-to-hand interactions.
    let touches = |f: &Figure, g: &Figure| {
        [Joint::HandL, Joint::HandR].iter().any(|&a| {
            [
                Joint::HandL,
                Joint::HandR,
                Joint::ShoulderL,
                Joint::ShoulderR,
            ]
            .iter()
            .any(|&b| f.world(f[a]).distance(g.world(g[b])) < 0.105)
        })
    };
    s.figures.iter().enumerate().any(|(i, f)| {
        s.figures
            .iter()
            .skip(i + 1)
            .any(|g| touches(f, g) || touches(g, f))
    })
}
pub fn apply_predictions(s: &mut Scene, batch: &[Hypotheses], explicit: bool) -> Vec<bool> {
    let contact = linked(s);
    let mut used = vec![false; s.figures.len()];
    if batch.len() != used.len() || s.locks.pose {
        return used;
    }
    for (i, candidates) in batch.iter().enumerate() {
        let specified = explicit || s.figures[i].pose != Pose::Stand;
        if let Some(edit) = s.estimate_edit(i, candidates, specified, false, contact) {
            used[i] = s.apply(edit);
        }
    }
    used
}
pub fn apply_sample(scene: &mut Scene, batch: &Hypotheses, index: usize, explicit: bool) -> bool {
    let sample = [batch[index % 4]; 4];
    let estimate = |choices: &reference::Hypotheses| {
        scene.estimate_edit(0, choices, explicit, false, !scene.props.is_empty())
    };
    if let Some(edit) = estimate(&sample).or_else(|| estimate(batch)) {
        let mut next = scene.clone();
        if next.apply(edit) && next.valid() {
            *scene = next;
            return true;
        }
    }

    false
}
// The same four key-light choices as the desktop value sheet. Keep the
// first study intact, including the scene's own fill and key intensities.
pub fn light(base: &Scene, variant: usize) -> Scene {
    let mut scene = base.clone();
    if (1..=3).contains(&variant) {
        let key = &mut scene.light;
        let off = key.position - key.aim;
        key.position = key.aim + glam::Quat::from_rotation_y([0., 2.12, -1.1, 1.08][variant]) * off;
        key.ambient = (key.ambient * [1., 0.46, 1.8, 0.6][variant]).clamp(0.03, 1.5);
        key.power = (key.power * [1., 1.38, 1.12, 1.45][variant]).clamp(0.25, 8.);
        if variant == 3 {
            key.position.y = key.aim.y + off.length().clamp(0.6, 5.) * 0.23;
        }
    }
    scene
}

pub fn limits(op: u32) -> Option<(i32, i32)> {
    Some(match op {
        710 => (0, 359),
        711 => (-80, 85),
        712 => (32, 4500),
        713 => (12, 105),
        714 | 747 => (-180, 180),
        716 => (0, 800),
        717 => (0, 200),
        718 | 800..=815 | 826 | 830..=840 => (-100, 100),
        739 => (-95, 95),
        740 => (550, 900),
        741 | 742 => (75, 130),
        743 => (80, 120),
        744 => (70, 150),
        745 | 822..=825 => (0, 100),
        746 => (25, 400),
        _ => return None,
    })
}

pub fn catalog(lang: Lang) -> String {
    use serde_json::json;
    let ranges = (700..=849)
        .filter_map(|id| limits(id).map(|r| (id.to_string(), r)))
        .collect::<std::collections::BTreeMap<_, _>>();
    // The desktop menu hides DrawCut but the persisted enum includes it.
    // Native editors use the full ID-indexed list to keep legacy scenes editable.
    let column = match lang {
        Lang::Zh => 0,
        Lang::Ja => 1,
        Lang::En => 2,
        Lang::ZhHans => 3,
        Lang::Ko => 4,
    };
    let labels = |keys: &[&str]| {
        keys.iter()
            .map(|s| {
                #[cfg(feature = "experimental-workspace")]
                if let Some(label) =
                    include_str!("../../resources/lab-ui.tsv")
                        .lines()
                        .find_map(|line| {
                            let mut cols = line.split('\t');
                            if cols.next() == Some(*s) {
                                line.split('\t').nth(column)
                            } else {
                                None
                            }
                        })
                {
                    return label.to_owned();
                }
                let _ = column;
                s.to_string()
            })
            .collect::<Vec<_>>()
    };
    json!({
        "weights":WEIGHTS,
        "ranges":ranges,
        "options":{
            "730":Joint::ALL.map(|v|v.name(lang)),
            "734":Pose::ALL.map(|v|v.name(lang)),
            "735":Gesture3::ALL.map(|v|v.name(lang)),
            "736":labels(&["男體","女體"]),
            "737":reference::ModelStyle::ALL.map(|v|v.name(lang)),
            "748":labels(&["無","右手","左手","雙手"]),
            "749":labels(&["自然放鬆","右手","左手","雙手"]),
            "719":labels(&["攝影棚","晴天","黃昏","夜晚","陰天","森林"]),
            "820":labels(&["無","T 恤","襯衫","短袖洋裝","長袖洋裝","披風"]),
            "821":labels(&["無","長裙","短裙","長褲","短褲"]),
            "435":labels(&["原色","灰階","三階","五階"])
        },
        "limbJoints":[6,10,14,18],
        "pleats":[0,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24]
    })
    .to_string()
}
