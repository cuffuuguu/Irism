//! Toolkit-independent layer controls. The native dialogs hold a draft until
//! OK; a palette command edits immediately through the same layer-mode IDs.
pub mod commands;
pub mod canvas;
pub mod mixing;
pub mod workflow;
pub mod input;
pub mod viewport;
pub mod typography;
pub mod adjustments;
pub mod brush;
pub mod pose;
pub mod pose_library;
pub mod documents;

use crate::{Blend, Engine, Kind, Lang, LayerProperties, Role, ThroughIssue, through_title};

/// This is a folder property, not an extra blend operator in an IRSP file.
pub const THROUGH: usize = Blend::ALL.len();

/// Stable order for command specifications and localized menu construction.
pub fn blend_names(lang: Lang) -> Vec<String> {
    Blend::ALL
        .iter()
        .map(|mode| mode.title(lang))
        .chain([through_title(lang)])
        .map(str::to_owned)
        .collect()
}

/// The Windows inspector can present a disabled reason before an artist
/// edits the opacity in the same dialog. Regular rows omit the folder option.
pub fn layer_blend_names(lang: Lang, kind: Kind, issue: Option<ThroughIssue>) -> Vec<String> {
    let mut items = blend_names(lang);
    if kind != Kind::Group {
        items.truncate(THROUGH);
    } else if let Some(issue) = issue {
        items[THROUGH].push_str(" · ");
        items[THROUGH].push_str(issue.title(lang));
    }
    items
}

pub fn blend_index(kind: Kind, blend: Blend, pass_through: bool) -> usize {
    if kind == Kind::Group && pass_through {
        THROUGH
    } else {
        Blend::ALL
            .iter()
            .position(|&item| item == blend)
            .unwrap_or(0)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum LayerMode {
    Blend(Blend),
    Through,
}

impl LayerMode {
    fn from_index(kind: Kind, index: usize) -> Option<Self> {
        if kind == Kind::Group && index == THROUGH {
            Some(Self::Through)
        } else {
            Blend::ALL.get(index).copied().map(Self::Blend)
        }
    }
}

/// Stage opacity and the corresponding mode together. An existing through
/// group may stay paused while a mask or reduced opacity prevents passthrough.
/// The live engine rechecks the completed draft before committing the edit.
pub fn stage_layer_blend(
    props: &mut LayerProperties,
    kind: Kind,
    index: usize,
    opacity: u8,
    issue_at_full_opacity: Option<ThroughIssue>,
) -> Result<(), ThroughIssue> {
    // A native combo box without a selection historically resets to Normal.
    let mode = LayerMode::from_index(kind, index).unwrap_or(LayerMode::Blend(Blend::Normal));
    if mode == LayerMode::Through
        && !props.pass_through
        && let Some(reason) =
            issue_at_full_opacity.or((opacity != 255).then_some(ThroughIssue::Opacity))
    {
        return Err(reason);
    }
    props.opacity = opacity;
    props.pass_through = mode == LayerMode::Through;
    props.blend = match mode {
        LayerMode::Blend(blend) => blend,
        LayerMode::Through => Blend::Normal,
    };
    Ok(())
}

/// Apply a single layer's palette choice. Invalid command IDs must never
/// change a layer. Enabling passthrough uses the compositor's current checks.
pub fn set_layer_blend(engine: &mut Engine, index: usize) -> bool {
    let page = engine.doc();
    let kind = page.current().kind;
    if engine.is_drawing()
        || engine.quick_mask()
        || !page.unlocked(page.active())
        || kind == Kind::Cleanup
        || engine.selected_layers().len() != 1
    {
        return false;
    }
    match LayerMode::from_index(kind, index) {
        Some(LayerMode::Blend(blend)) => engine.blend(blend),
        Some(LayerMode::Through) => engine.enable_pass_through(),
        None => false,
    }
}

pub fn opacity_from_percent(text: &str) -> Option<u8> {
    let percent: f32 = text.trim().parse().ok()?;
    (0.0..=100.)
        .contains(&percent)
        .then(|| (percent * 2.55).round() as u8)
}

pub const ROLES: [Role; 4] = [Role::Artwork, Role::Reference, Role::Guide, Role::Practice];

pub fn role_names(l: Lang) -> [&'static str; ROLES.len()] {
    ROLES.map(|role| match role {
        Role::Artwork => l.text("作品", "作品", "Artwork"),
        Role::Reference => l.text(
            "參考，不輸出",
            "参照・書き出さない",
            "Reference · omit on export",
        ),
        Role::Guide => l.text(
            "草稿，不輸出",
            "下描き・書き出さない",
            "Draft · omit on export",
        ),
        Role::Practice => l.text(
            "練習，不輸出",
            "練習・書き出さない",
            "Practice · omit on export",
        ),
    })
}
