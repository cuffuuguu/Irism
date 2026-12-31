//! One local, lazy CPU service. No pictures, file names or user data beyond the
//! current action phrases cross the pipe. Drop the child after an idle minute.
use super::*;
mod cast;
use irism_core::reference::*;
use std::{
    io::{BufRead, BufReader},
    sync::OnceLock,
    time::Duration,
};

struct Server {
    process: Child,
    input: std::process::ChildStdin,
    replies: mpsc::Receiver<Vec<Hypotheses>>,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
impl Server {
    fn start(dir: &Path) -> Option<Self> {
        let mut p = Command::new(dir.join("runtime/python.exe"))
            .args(["-I", "-B", "-X", "utf8"])
            .arg(dir.join("predict.py"))
            .arg("--serve")
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()
            .ok()?;
        let input = p.stdin.take()?;
        let mut pipe = BufReader::new(p.stdout.take()?);
        let (tx, replies) = mpsc::sync_channel(1);
        let server = Self {
            process: p,
            input,
            replies,
        };
        thread::Builder::new()
            .name("irism-pose-pipe".into())
            .spawn(move || {
                loop {
                    let mut line = Vec::new();
                    if !matches!(
                        pipe.by_ref().take(131073).read_until(b'\n', &mut line),
                        Ok(1..=131072)
                    ) {
                        break;
                    }
                    let Ok(batch) = serde_json::from_slice(&line) else {
                        break;
                    };
                    if tx.send(batch).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(server)
    }
    fn solve(&mut self, input: &[u8]) -> Option<Vec<Hypotheses>> {
        self.input.write_all(input).ok()?;
        self.input.flush().ok()?;
        self.replies.recv_timeout(Duration::from_secs(26)).ok()
    }
}
type Reply = mpsc::SyncSender<Option<Vec<Hypotheses>>>;
type Message = (PathBuf, Vec<u8>, Reply);
static PIPE: OnceLock<Option<mpsc::SyncSender<Message>>> = OnceLock::new();
fn launch() -> Option<mpsc::SyncSender<Message>> {
    let (tx, rx) = mpsc::sync_channel::<Message>(2);
    thread::Builder::new()
        .name("irism-v5".into())
        .spawn(move || {
            let mut active: Option<(PathBuf, Server)> = None;
            loop {
                let (dir, payload, reply) = match rx.recv_timeout(Duration::from_secs(60)) {
                    Ok(work) => work,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        active = None;
                        continue;
                    }
                    Err(_) => break,
                };
                if active.as_ref().is_none_or(|(path, _)| *path != dir) {
                    active = Server::start(&dir).map(|s| (dir, s));
                }
                let result = active
                    .as_mut()
                    .and_then(|(_, server)| server.solve(&payload));
                if result.is_none() {
                    active = None;
                }
                let _ = reply.send(result);
            }
        })
        .ok()?;
    Some(tx)
}
fn infer(dir: &Path, prompts: &[String], seed: u32) -> Option<Vec<Hypotheses>> {
    sample(dir, prompts, seed, false)
}
fn sample(dir: &Path, prompts: &[String], seed: u32, explore: bool) -> Option<Vec<Hypotheses>> {
    if !(1..=6).contains(&prompts.len()) || !complete(dir) {
        return None;
    }
    let prompts = prompts
        .iter()
        .map(|p| p.chars().take(1024).collect::<String>())
        .collect::<Vec<_>>();
    let mut payload =
        serde_json::to_vec(&serde_json::json!({"prompts":prompts,"seed":seed,"explore":explore}))
            .ok()?;
    payload.push(b'\n');
    let (tx, rx) = mpsc::sync_channel(1);
    PIPE.get_or_init(launch)
        .as_ref()?
        .try_send((dir.into(), payload, tx))
        .ok()?;
    let frames = rx.recv_timeout(Duration::from_secs(30)).ok()??;
    (frames.len() == prompts.len()).then_some(frames)
}
fn linked(s: &Scene) -> bool {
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
fn apply_predictions(s: &mut Scene, batch: &[Hypotheses], explicit: bool) -> Vec<bool> {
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
fn run_on(
    dir: &Path,
    text: &str,
    study: &mut Interpretation,
) -> Option<(Vec<Hypotheses>, Vec<bool>)> {
    let count = study.scenes.first()?.figures.len();
    if count == 0 {
        return None;
    }
    let prompts = inputs(text, count);
    let batch = infer(dir, &prompts, 450)?;
    let mut used = vec![false; count];
    for (j, scene) in study.scenes.iter_mut().enumerate() {
        let flags = apply_predictions(scene, &batch, !study.default_pose);
        if j == 0 {
            used = flags;
        }
    }
    Some((batch, used))
}
fn note(l: Lang, n: usize, total: usize) -> String {
    if n == total {
        format!("V5 · {n}/{total}")
    } else {
        format!(
            "V5 · {n}/{total} · {}",
            l.text(
                "其餘人偶沿用規則參考",
                "残りは基本ポーズ",
                "Other figures use rule fallback"
            )
        )
    }
}
/// Preserve the batch used to select A. A second, conditioned draw explores
/// nearby motions. This runs only for *new* text scenes, never on the artist's
/// edits, on a photo pose or when comparing an existing scene.
pub(crate) fn propose(
    text: &str,
    study: &mut Interpretation,
    l: Lang,
) -> (String, Vec<Vec<SceneEdit>>) {
    propose_with(bundled().as_deref(), text, study, l)
}
pub(crate) fn propose_with(
    dir: Option<&Path>,
    text: &str,
    study: &mut Interpretation,
    l: Lang,
) -> (String, Vec<Vec<SceneEdit>>) {
    let Some(original) = study.scenes.first().cloned() else {
        return (String::new(), vec![]);
    };
    let n = original.figures.len();
    if n == 0 {
        return (String::new(), vec![]);
    }
    let Some((dir, batch, used)) =
        dir.and_then(|dir| run_on(dir, text, study).map(|(batch, flags)| (dir, batch, flags)))
    else {
        return (note(l, 0, n), vec![]);
    };
    let count = used.iter().filter(|v| **v).count();
    if count == 0 || original.locks.pose {
        return (note(l, count, n), vec![]);
    }
    let prompts = inputs(text, n);
    let extra = sample(dir, &prompts, 1169, true);
    let mut batches = vec![batch.as_slice()];
    if let Some(hypotheses) = extra.as_deref() {
        batches.push(hypotheses);
    }
    let mut choices = motion_options(&original, &study.scenes[0], &batches, &used);
    // Keep the first result stable. Only resample if a complete card would
    // otherwise reuse the first skeleton. Never perturb an edited scene.
    if let Some(prior) = extra.as_deref()
        && choices.iter().any(Vec::is_empty)
        && let Some(more) = sample(dir, &prompts, 2719, true)
    {
        choices = motion_options(&original, &study.scenes[0], &[&batch, prior, &more], &used);
    }
    (note(l, count, n), choices)
}
fn motion_options(
    original: &Scene,
    first: &Scene,
    batches: &[&[Hypotheses]],
    used: &[bool],
) -> Vec<Vec<SceneEdit>> {
    use Joint::*;
    let mut options = vec![vec![], vec![], vec![]];
    let contact = linked(original);
    for (i, primary) in first.figures.iter().enumerate() {
        if !used.get(i).copied().unwrap_or(false) {
            continue;
        }
        let mut poses = vec![primary.clone()];
        // Work in a pelvis-relative frame, so body translation isn't mistaken
        // for a new pose. Include the head and feet for silhouette changes.
        let difference = |a: &Figure, b: &Figure| {
            let joints = [
                Head, Chest, ElbowR, WristR, HandR, ElbowL, WristL, HandL, KneeR, KneeL, AnkleR,
                AnkleL, ToeR, ToeL,
            ];
            let sq = joints.map(|j| {
                ((a.joint(j) - a.joint(Pelvis)) - (b.joint(j) - b.joint(Pelvis))).length_squared()
            });
            (sq.into_iter().sum::<f32>() / joints.len() as f32).sqrt()
        };
        let mut candidates = vec![];
        for points in batches.iter().filter_map(|batch| batch.get(i)).flatten() {
            if predicted_figure(points).is_none() {
                continue;
            }
            // A determined the body class. Retarget against that rig rather
            // than the stand-in used before inference. If a candidate clips
            // a visible hand, back off its angular change, then re-solve the
            // real bone lengths and floor contact before accepting anything.
            let mut target = *points;
            for _ in 0..4 {
                let Some(edit @ SceneEdit::Estimate(_, joints, _)) =
                    first.estimate_edit(i, &[target; 4], true, false, contact)
                else {
                    break;
                };
                let mut probe = first.clone();
                if !probe.apply(edit) {
                    break;
                }
                let f = &probe.figures[i];
                let distance = difference(primary, f);
                if distance <= 0.001 {
                    break;
                }
                let displaced = contact
                    && [HandR, HandL]
                        .iter()
                        .any(|&j| primary.joint(j).distance(f.joint(j)) > 0.045);
                let clipped = [Head, HandL, HandR].iter().any(|&j| {
                    let inside = |actor: &Figure| {
                        first
                            .camera
                            .project(actor.world(actor.joint(j)), 640, 640)
                            .is_some_and(|[x, y, _]| {
                                (20.0..620.).contains(&x) && (20.0..620.).contains(&y)
                            })
                    };
                    inside(primary) && !inside(f)
                });
                if distance <= 0.21 && !displaced && !clipped {
                    candidates.push((edit, f.clone()));
                    break;
                }
                for (k, j) in Joint::ALL.into_iter().enumerate() {
                    target[k] = primary
                        .joint(j)
                        .lerp(Vec3::from_array(joints[k]), 0.55)
                        .to_array();
                }
            }
        }
        for list in &mut options {
            let distance = |f: &Figure| {
                poses
                    .iter()
                    .map(|prior| difference(prior, f))
                    .fold(f32::INFINITY, f32::min)
            };
            if let Some((edit, f)) = candidates
                .iter()
                .max_by(|a, b| distance(&a.1).total_cmp(&distance(&b.1)))
                && distance(f) > 0.001
            {
                list.push(*edit);
                poses.push(f.clone());
            }
        }
    }
    options
}
pub(crate) fn apply(text: &str, study: &mut Interpretation, l: Lang) -> String {
    let n = study.scenes.first().map_or(0, |s| s.figures.len());
    if n == 0 {
        return String::new();
    }
    let count = bundled()
        .and_then(|dir| run_on(&dir, text, study))
        .map_or(0, |(_, used)| used.into_iter().filter(|b| *b).count());
    note(l, count, n)
}
pub(crate) fn parse(text: &str) -> Result<Interpretation, CompositionIssue> {
    if bundled().is_some() {
        cast::parse(text)
    } else {
        interpret_scene(text)
    }
}
fn inputs(text: &str, count: usize) -> Vec<String> {
    let separate = cast::split(text);
    if separate.len() == count && count >= 2 {
        separate
    } else {
        actor_prompts(text, count)
    }
}
pub(crate) fn refine(dir: &Path, s: &mut Scene, text: &str, steps: &[SceneEdit]) -> Vec<SceneEdit> {
    if s.locks.pose {
        return vec![];
    }
    let mut requests = actor_revisions(s, text);
    let mut selected = Vec::new();
    for edit in steps {
        match *edit {
            SceneEdit::Pose(i, _) | SceneEdit::Arms(i, _) | SceneEdit::Reach(i, _) => {
                selected.push(i)
            }
            SceneEdit::WalkTogether => selected.extend(0..s.figures.len()),
            _ => {}
        }
    }
    if !selected.is_empty() {
        requests.retain(|(i, _)| selected.contains(i));
        for i in selected {
            if !requests.iter().any(|(j, _)| i == *j) {
                requests.push((i, text.into()));
            }
        }
    } else if !steps.is_empty() {
        return vec![];
    }
    if requests.is_empty() {
        return vec![];
    }
    let prompts = requests.iter().map(|(_, t)| t.clone()).collect::<Vec<_>>();
    let Some(batch) = infer(dir, &prompts, 450) else {
        return vec![];
    };
    let contact = linked(s);
    let mut added = Vec::new();
    for ((i, _), candidates) in requests.into_iter().zip(&batch) {
        let explicit = steps.iter().any(|e| {
            matches!(e,SceneEdit::Pose(j,_) if *j==i) || matches!(e, SceneEdit::WalkTogether)
        });
        let arms_only = !explicit && !steps.is_empty();
        if let Some(edit) = s.estimate_edit(i, candidates, explicit, arms_only, contact)
            && s.apply(edit)
        {
            added.push(edit);
        }
    }
    added
}
pub(crate) fn revise(scene: &Scene, text: &str, l: Lang) -> Result<Vec<SceneEdit>, String> {
    let mut edits = match interpret_revision(scene, text) {
        Ok(edits) => edits,
        // An ambiguous figure is a stop, not permission to infer a fresh
        // posture for everyone. Also never drop a rejected second clause
        // and run the first clause as a full-body request.
        Err((ref failed, EditIssue::Unsupported | EditIssue::Parse(CompositionIssue::Unknown)))
            if failed.trim() == text.trim()
                && !pose_targets(scene, text).is_empty()
                && bundled().is_some() =>
        {
            Vec::new()
        }
        Err((phrase, issue)) => {
            return Err(format!(
                "{}  ·  {}",
                phrase.chars().take(50).collect::<String>(),
                issue.message(l)
            ));
        }
    };
    let mut next = scene.clone();
    for &edit in &edits {
        if !next.apply(edit) {
            return Err(EditIssue::NoChange.message(l).into());
        }
    }
    if let Some(dir) = bundled() {
        edits.extend(refine(&dir, &mut next, text, &edits));
    }
    if edits.is_empty() {
        return Err(EditIssue::Unsupported.message(l).into());
    }
    Ok(edits)
}
