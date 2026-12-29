//! Model choices in the pose panel. Show the selection even when a layer or
//! pose lock disables the buttons and the accent colour is no longer drawn.
use super::*;

fn base_label(base: BodyBase, l: Lang) -> &'static str {
    match base {
        BodyBase::Male => l.text("男體", "男性", "Male"),
        BodyBase::Female => l.text("女體", "女性", "Female"),
    }
}
pub(super) fn custom(f: &Figure) -> bool {
    f.shape() != f.base.shape()
}
pub(super) fn actor_label(f: &Figure, index: usize, l: Lang) -> String {
    format!(
        "{} · {} · {} · {} · {}",
        index + 1,
        base_label(f.base, l),
        f.style.name(l),
        f.pose.name(l),
        f.gesture.name(l)
    )
}
pub(super) fn choices(
    f: Option<&Figure>,
    l: Lang,
    enabled: bool,
    compact: bool,
) -> [(&'static str, String, bool, bool); 6] {
    let select = |key: &'static str, label: &str, chosen: bool| {
        let title = if chosen {
            format!("✓ {label}")
        } else {
            label.to_string()
        };
        (key, title, chosen, enabled)
    };
    let male = select(
        "male_shape",
        base_label(BodyBase::Male, l),
        f.is_some_and(|f| f.base == BodyBase::Male),
    );
    let female = select(
        "female_shape",
        base_label(BodyBase::Female, l),
        f.is_some_and(|f| f.base == BodyBase::Female),
    );
    let bust_label = l.text("胸部", "胸部", "Bust");
    let bust = if let Some(f) = f.filter(|f| f.base == BodyBase::Female) {
        (
            "bust",
            format!("{bust_label} {:.0}%", f.bust * 100.),
            false,
            enabled,
        )
    } else {
        ("bust", format!("{bust_label} —"), false, false)
    };
    let natural = select(
        "natural_style",
        ModelStyle::Natural.name(l),
        f.is_some_and(|f| f.style == ModelStyle::Natural),
    );
    let anime = select(
        "anime_style",
        ModelStyle::Anime.name(l),
        f.is_some_and(|f| f.style == ModelStyle::Anime),
    );
    let face = select(
        "simple_face",
        if compact {
            l.text("簡易臉", "簡易顔", "Simple")
        } else {
            l.text("簡化五官", "顔を簡略化", "Simple face")
        },
        f.is_some_and(|f| f.simple_face),
    );
    [male, female, bust, natural, anime, face]
}
pub(super) fn edit(key: &str, index: usize, f: &Figure) -> Option<SceneEdit> {
    let style = match key {
        "natural_style" => ModelStyle::Natural,
        "anime_style" => ModelStyle::Anime,
        "simple_face" => return Some(SceneEdit::SimpleFace(index, !f.simple_face)),
        _ => return None,
    };
    (style != f.style).then_some(SceneEdit::Style(index, style))
}
