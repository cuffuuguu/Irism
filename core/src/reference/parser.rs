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
mod semantic;
mod streets;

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
pub fn interpret_scene(text: &str) -> Result<Interpretation, CompositionIssue> {
    let original = text.trim();
    if original.is_empty() {
        return Err(CompositionIssue::Empty);
    }
    if original.len() > 4096 || original.contains('\0') {
        return Err(CompositionIssue::Length);
    }
    let expanded = crate::knowledge::expand_scene(original);
    let (expanded, meanings) = meaning::resolve(&expanded);
    let (normalized, inferred) = embedding::expand(&expanded);
    let mut result = interpret_expanded(original, &languages::normalize(&normalized))?;
    result.inferred = inferred;
    result.meanings = meanings;
    Ok(result)
}
