//! Camera and idea alternatives belong only to the current text composition. Store
//! scenes by moving each batch out of the live session, never its bitmaps.
use super::*;
use std::collections::VecDeque;
use std::hash::{BuildHasher, RandomState};

const LIMIT: usize = 8;

#[derive(Clone, Copy)]
pub(super) enum Change {
    Previous,
    Random,
    Seed(u32),
    Explore(Option<u32>),
    Standard,
    Automatic,
}

pub(super) fn parse_seed(input: &str, l: Lang) -> Result<u32, String> {
    let digits = input.trim();
    if !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && let Ok(seed) = digits.parse::<u32>()
    {
        return Ok(seed);
    }
    Err(l
        .text(
            "請輸入 0 到 4294967295 的整數。",
            "0 から 4294967295 までの整数を入力してください。",
            "Enter an integer from 0 to 4294967295.",
        )
        .into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Initial,
    Automatic(u32),
    Camera(u32),
    Idea(u32),
}
impl Origin {
    fn seed(self) -> Option<u32> {
        match self {
            Self::Initial => None,
            Self::Camera(n) | Self::Idea(n) | Self::Automatic(n) => Some(n),
        }
    }
    fn summary(self, l: Lang) -> String {
        match self {
            Self::Initial => l
                .text("標準構圖", "標準構図", "Standard composition")
                .into(),
            Self::Automatic(n) => format!(
                "{} {n}",
                l.text("自動構思種子", "自動構想シード", "Auto idea seed")
            ),
            Self::Camera(n) => format!("{} {n}", l.text("鏡頭種子", "視点シード", "Camera seed")),
            Self::Idea(n) => format!("{} {n}", l.text("構思種子", "構想シード", "Idea seed")),
        }
    }
}

struct Batch {
    session: Session,
    origin: Origin,
    allowed: CameraFreedom,
    exhausted: bool,
}

pub(super) struct History {
    exclusions: String,
    allowed: CameraFreedom,
    past: VecDeque<Batch>,
    origin: Origin,
    last_seed: Option<u32>,
    source: RandomState,
    draws: u64,
    exhausted: bool,
    no_ideas: bool,
}

impl History {
    pub(super) fn new(study: &Interpretation) -> Self {
        Self {
            exclusions: study.exclusions.join(" · "),
            allowed: CameraFreedom::from(study),
            past: VecDeque::new(),
            origin: Origin::Initial,
            last_seed: None,
            source: RandomState::new(),
            draws: 0,
            exhausted: false,
            no_ideas: false,
        }
    }
    pub(super) fn is_idea(&self) -> bool {
        matches!(self.origin, Origin::Idea(_) | Origin::Automatic(_))
    }
    pub(super) fn start(
        text: String,
        study: Interpretation,
        l: Lang,
        automatic: bool,
    ) -> (Self, Session) {
        let mut history = Self::new(&study);
        let freedom = if history.can_change() {
            format!(
                "{} · {}",
                l.text("可變動", "未指定", "Open choices"),
                study.freedom(l)
            )
        } else {
            history.reason(l).into()
        };
        let mut first = Session::composition(text, study, freedom, l);
        if automatic {
            history.change(&mut first, Change::Automatic, l);
            // The standard interpretation was never shown, so it isn't
            // an earlier user-visible batch. It remains available in the menu.
            history.past.clear();
        }
        (history, first)
    }
    pub(super) fn describe(&self, s: &Scene, l: Lang) -> String {
        let mut description = s.brief(l);
        if !self.exclusions.is_empty() {
            description.push_str("   ·   ");
            description.push_str(&self.exclusions);
        }
        description
    }
    pub(super) fn can_change(&self) -> bool {
        !self.exhausted
            && (self.allowed.direction || self.allowed.elevation || self.allowed.distance)
    }
    pub(super) fn can_return(&self) -> bool {
        !self.past.is_empty()
    }
    pub(super) fn seed(&self) -> Option<u32> {
        self.origin.seed()
    }
    #[cfg(test)]
    pub(super) fn previous_seed(&self) -> Option<u32> {
        self.past.back().and_then(|batch| batch.origin.seed())
    }
    pub(super) fn recent_seed(&self, idea: bool) -> Option<u32> {
        std::iter::once(self.origin)
            .chain(self.past.iter().rev().map(|b| b.origin))
            .find_map(|o| match o {
                Origin::Idea(n) | Origin::Automatic(n) if idea => Some(n),
                Origin::Camera(n) if !idea => Some(n),
                _ => None,
            })
    }
    pub(super) fn seed_summary(&self, l: Lang) -> Option<String> {
        let mut parts = Vec::new();
        if self.no_ideas {
            parts.push(
                l.text(
                    "沒有其他可用構圖。",
                    "ほかの構図はありません。",
                    "No other compositions available.",
                )
                .into(),
            );
        }
        parts.push(self.origin.summary(l));
        if let Some(previous) = self.past.back() {
            parts.push(format!(
                "{} {}",
                l.text("上一組", "前の組", "Previous set"),
                previous.origin.summary(l)
            ));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
    fn draw(&mut self) -> u32 {
        loop {
            self.draws = self.draws.wrapping_add(1);
            let candidate = self.source.hash_one(self.draws) as u32;
            if self.last_seed != Some(candidate) && self.seed() != Some(candidate) {
                return candidate;
            }
        }
    }
    pub(super) fn reason(&self, l: Lang) -> &'static str {
        if self.exhausted {
            l.text(
                "目前條件下沒有其他鏡頭。",
                "この条件では別の視点がありません。",
                "No other views fit these conditions.",
            )
        } else {
            l.text(
                "方向、仰角與距離已指定。請修改文字以變更鏡頭。",
                "方向・仰角・距離は指定済みです。文章を修正して視点を変更してください。",
                "Direction, elevation and distance are set. Edit the text to change the view.",
            )
        }
    }
    fn change(&mut self, b: &mut Session, change: Change, l: Lang) -> bool {
        if b.fit.is_some() || b.update.is_some() {
            return false;
        }
        self.no_ideas = false;
        let (next, origin, allowed) = match change {
            Change::Previous => {
                let Some(old) = self.past.pop_back() else {
                    return false;
                };
                *b = old.session;
                self.origin = old.origin;
                self.allowed = old.allowed;
                self.exhausted = old.exhausted;
                return true;
            }
            Change::Standard => {
                if self.origin == Origin::Initial {
                    return false;
                }
                let Ok(study) = crate::pose_bridge::v5::parse(&b.text) else {
                    return false;
                };
                let (standard, next) = Self::start(b.text.clone(), study, l, false);
                (next, Origin::Initial, standard.allowed)
            }
            Change::Automatic | Change::Explore(_) => {
                // Reinterpret the untouched prompt, never a camera variant or
                // the generated description. Explicit seed requests run once.
                let automatic = matches!(change, Change::Automatic);
                let requested = if let Change::Explore(seed) = change {
                    seed
                } else {
                    None
                };
                let mut result = None;
                for _ in 0..if requested.is_some() || automatic {
                    1
                } else {
                    4
                } {
                    let seed = requested.unwrap_or_else(|| self.draw());
                    let Ok(study) = explore_scene(&b.text, seed) else {
                        break;
                    };
                    if study.scenes.is_empty() || study.scenes[0].figures.len()!=b.slides[0].figures.len(){
                        break;
                    }
                    if study.scenes == b.slides {
                        continue;
                    }
                    let allowed = CameraFreedom::from(&study);
                    let freedom = idea_changes(&b.slides, &study.scenes, l);
                    let session = Session::composition(b.text.clone(), study, freedom, l);
                    let origin = if automatic {
                        Origin::Automatic(seed)
                    } else {
                        Origin::Idea(seed)
                    };
                    result = Some((session, origin, allowed));
                    break;
                }
                let Some(next) = result else {
                    self.no_ideas = !automatic;
                    return false;
                };
                next
            }
            Change::Random | Change::Seed(_) => {
                if !self.can_change() {
                    return false;
                }
                let Some(base) = b.slides.get(b.index) else {
                    return false;
                };
                let mut seed = if let Change::Seed(n) = change {
                    n
                } else {
                    self.draw()
                };
                let mut slides = alternate_views(base, self.allowed, seed);
                if matches!(change, Change::Random) {
                    for _ in 0..4 {
                        if slides.is_empty() || slides != b.slides {
                            break;
                        }
                        seed = self.draw();
                        slides = alternate_views(base, self.allowed, seed);
                    }
                }
                if slides.is_empty() {
                    self.exhausted = true;
                    b.freedom = self.reason(l).into();
                    return false;
                }
                let freedom = l
                    .text(
                        "只換鏡頭，保留選定的人物、物件與光線。",
                        "視点のみ変更。選んだ人物・物体・照明はそのままです。",
                        "Only the camera changes. Figures, objects and lighting stay fixed.",
                    )
                    .to_owned();
                let session = Session {
                    fit: None,
                    text: b.text.clone(),
                    slides,
                    update: None,inferred:vec![],
                    index: 0,
                    description: b.description.clone(),
                    freedom,
                    warnings: b.warnings.clone(),
                    notes: b.notes.clone(),
                    thumbs: Vec::new(),
                };
                (session, Origin::Camera(seed), self.allowed)
            }
        };
        if self.past.len() == LIMIT {
            self.past.pop_front();
        }
        self.last_seed = origin.seed();
        b.thumbs = Vec::new();
        self.past.push_back(Batch {
            session: std::mem::replace(b, next),
            origin: std::mem::replace(&mut self.origin, origin),
            allowed: std::mem::replace(&mut self.allowed, allowed),
            exhausted: std::mem::take(&mut self.exhausted),
        });
        true
    }
}

fn idea_changes(old: &[Scene], new: &[Scene], l: Lang) -> String {
    let mut changes = Vec::new();
    let changed = |test: fn(&Scene, &Scene) -> bool| {
        new.iter()
            .enumerate()
            .any(|(i, b)| test(old.get(i).unwrap_or(&old[0]), b))
    };
    if changed(|a, b| a.figures != b.figures) {
        changes.push(l.text("動作", "動作", "Action"));
    }
    if changed(|a, b| a.light != b.light || a.environment != b.environment) {
        changes.push(l.text("光影", "光と影", "Lighting"));
    }
    if changed(|a, b| a.camera != b.camera) {
        changes.push(l.text("鏡頭", "視点", "Camera"));
    }
    if changes.is_empty() {
        return l.text("探索構思", "構想を探る", "Explore ideas").into();
    }
    format!(
        "{} · {}",
        l.text("本組變化", "この組の変更点", "Changes"),
        changes.join(" / ")
    )
}

impl Session {
    pub(super) fn composition(
        text: String,
        study: Interpretation,
        freedom: String,
        l: Lang,
    ) -> Self {
        let mut study=study;
        let source=crate::pose_bridge::v5::apply(&text,&mut study,l);
        let mut description = study.scenes[0].brief(l);
        if !study.exclusions.is_empty() {
            description.push_str("   ·   ");
            description.push_str(&study.exclusions.join(" · "));
        }
        let warnings = if study.unsupported.is_empty() {
            String::new()
        } else {
            format!(
                "{} · {}",
                l.text(
                    "未辨認，未套用",
                    "未認識・適用なし",
                    "Not recognized or applied"
                ),
                study.unsupported.join(" · ")
            )
        };
        let notes = format!("{source}  {}",study.notes(l));
        Self {
            fit: None,
            text,
            slides: study.scenes,
            index: 0,
            update: None,inferred:vec![],
            description,
            freedom,
            warnings,
            notes,
            thumbs: Vec::new(),
        }
    }
}

impl Session {
    pub(super) fn refresh_thumbnails(&mut self, doc: &Snapshot) {
        self.thumbs.clear();
        if self.slides.len() < 2 {
            return;
        }
        self.thumbs.extend(self.slides.iter().map(|s| {
            Picture::make(
                Request {
                    scene: s.clone(),
                    camera: s.camera,
                    values: if s.monochrome {
                        ValueMode::Gray
                    } else {
                        ValueMode::Color
                    },
                    w: doc.width(),
                    h: doc.height(),
                },
                Quality::Drag,
                220,
            )
        }));
    }
}

impl Observer {
    pub(super) fn view_history(&self) -> Option<&History> {
        let study = self.study.as_ref()?;
        if study.fit.is_some() || study.update.is_some() {
            return None;
        }
        self.views.as_ref()
    }
    pub(super) fn change_views(&mut self, doc: &Snapshot, change: Change, l: Lang) {
        if let (Some(history), Some(study)) = (&mut self.views, &mut self.study)
            && history.change(study, change, l)
        {
            self.camera = study.slides[study.index].camera;
            study.refresh_thumbnails(doc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_prior_batches_restore_the_exact_selected_view_without_images() {
        let parsed = interpret_scene("一人站立，正面").unwrap();
        let mut history = History::new(&parsed);
        let mut session = Session {
            fit: None,
            text: String::new(),
            slides: parsed.scenes,
            update: None,inferred:vec![],
            index: 0,
            description: String::new(),
            freedom: String::new(),
            warnings: String::new(),
            notes: String::new(),
            thumbs: Vec::new(),
        };
        let yaw = session.slides[0].camera.yaw;
        let mut expected = Vec::new();
        for step in 0..10 {
            session.index = step % session.slides.len();
            expected.push((session.index, session.slides.clone(), history.seed()));
            assert!(history.change(&mut session, Change::Seed(step as u32), Lang::Zh));
            assert!(history.past.len() <= LIMIT);
            assert!(session.slides.iter().all(|s| s.camera.yaw == yaw));
        }
        assert_eq!(history.past.len(), LIMIT);
        for _ in 0..LIMIT {
            let (index, slides, seed) = expected.pop().unwrap();
            assert_eq!(history.previous_seed(), seed);
            assert!(history.change(&mut session, Change::Previous, Lang::Zh));
            assert_eq!(history.seed(), seed);
            assert_eq!(session.index, index);
            assert_eq!(session.slides, slides);
            assert!(session.thumbs.is_empty());
        }
        assert!(!history.can_return());
        assert!(!history.change(&mut session, Change::Previous, Lang::Zh));
    }

    #[test]
    fn seed_input_preserves_all_32_bits() {
        assert_eq!(parse_seed("0", Lang::Zh), Ok(0));
        assert_eq!(parse_seed(" 4294967295 ", Lang::En), Ok(u32::MAX));
        for text in ["4294967296", "-1", "1.1", "1e6", "NaN", "", "1 2"] {
            assert!(parse_seed(text, Lang::En).is_err());
        }
    }
}
