//! Offline scene parsing. Vocabulary matching and constraints precede
//! staging. Seeded exploration operates on the resulting interpretation.
use super::*;

mod constraints;
mod vocabulary;
mod words;
use constraints::{allowed, bans, choose, exclude};
use vocabulary::*;
use words::{Words, boundary, one, people, phrase, terms};

mod actors;
mod appearance;
mod blocking;
mod direction;
mod dress;
mod embedding;
mod interaction;
mod languages;
mod meaning;
mod physique;
mod roles;
mod semantic;
mod signs;
mod walking;
pub use walking::{arrange_walking_group, group_adjustments, side_by_side_walk};

mod decode;
mod explore;
mod framing;
mod lighting;
mod modify;
mod outcome;
mod staging;
mod views;
use decode::interpret_expanded;

pub use explore::{explore_scene, pose_weights};
pub use meaning::{ActionSense, Motion};
pub use modify::*;
pub use outcome::{CompositionIssue, Interpretation, Mood};
pub use semantic::text_handoff;
pub use views::{CameraFreedom, alternate_views};

pub fn compose_scenes(text: &str) -> Result<Vec<Scene>, CompositionIssue> {
    Ok(interpret_scene(text)?.scenes)
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LanguagePass {
    /// Original clause-level matcher. Retained for comparative evaluations.
    Clause,
    /// Change only the embedding window. Keep the same rule engine.
    Local,
    /// Local embeddings plus cross-clause actor and intent resolution.
    #[default]
    Context,
}
impl Scene {
    /// A new character study starts on a transparent surface. Pure scenery
    /// and expressly requested sets keep the full view. Loaded files are untouched.
    pub fn begin_character_study(&mut self) {
        if !self.figures.is_empty() {
            self.start_guides(visibility_request(&self.description).1);
        }
    }
    fn start_guides(&mut self, solo: Option<bool>) {
        self.figures_only = solo.unwrap_or(true) && !self.figures.is_empty();
        if solo == Some(true) {
            self.grid = false;
            self.seat_guides = false;
        }
    }
}
fn visibility_request(text: &str) -> (String, Option<bool>) {
    let mut mode = None;
    let mut value = text.to_owned();
    for (solo, phrases) in [
        (
            true,
            "只要人偶|只看人物|只看人偶|只要人物|只留人物|只留人偶|只顯示人物|只显示人物|隱藏場景|隐藏场景|隱藏背景|隐藏背景|去掉背景|不要背景|不要場景物件|不要场景物件|不需要背景|無背景|无背景|人物だけ|人形だけ|背景なし|背景を隠す|figures only|mannequins only|hide background|no background|인물만|배경 숨기기",
        ),
        (
            false,
            "還原場景|还原场景|顯示場景|显示场景|顯示背景|显示背景|恢復背景|恢复背景|背景を表示|背景を戻す|show background|restore scene|배경 표시",
        ),
    ] {
        for term in phrases.split('|') {
            if term.is_ascii() && value.to_ascii_lowercase().contains(term) {
                value.make_ascii_lowercase();
            }
            if value.contains(term) {
                mode = Some(solo);
                value = value.replace(term, " ");
            }
        }
    }
    (
        value
            .trim_matches(|c: char| c.is_whitespace() || "，,。.".contains(c))
            .to_owned(),
        mode,
    )
}
pub fn interpret_scene(text: &str) -> Result<Interpretation, CompositionIssue> {
    interpret_with(text, LanguagePass::Context)
}
pub fn interpret_with(text: &str, pass: LanguagePass) -> Result<Interpretation, CompositionIssue> {
    let original = text.trim();
    if original.is_empty() {
        return Err(CompositionIssue::Empty);
    }
    if original.len() > 4096 || original.contains('\0') {
        return Err(CompositionIssue::Length);
    }
    let (subject, visibility) = visibility_request(original);
    let subject = signs::simplify(&subject);
    let prompt = if subject.is_empty() && visibility == Some(true) {
        "一個人站立"
    } else {
        &subject
    };
    let expanded = crate::knowledge::expand_scene(prompt);
    let (expanded, meanings) = meaning::resolve(&expanded);
    let (normalized, mut inferred) = match pass {
        LanguagePass::Clause => embedding::expand(&expanded),
        _ => embedding::expand_spans(&expanded),
    };
    let mut normalized = languages::normalize(&normalized);
    if pass == LanguagePass::Context {
        let (bound, trace) = roles::bind(&normalized);
        normalized = bound;
        inferred.extend(trace);
    }
    let mut result = match interpret_expanded(prompt, &normalized) {
        Err(CompositionIssue::Unknown) if signs::matches(original) => {
            interpret_expanded("一個人", &format!("一個人站立 {normalized}"))?
        }
        other => other?,
    };
    signs::fit(&mut result, original);
    for scene in &mut result.scenes {
        scene.start_guides(visibility);
        scene.description = original.to_owned();
    }
    result.inferred = inferred;
    result.meanings = meanings;
    Ok(result)
}
