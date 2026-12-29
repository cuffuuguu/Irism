//! Separate the intent expressed by a phrase from its geometric action.
//! Preserve every interpretation for display. The ordinary per-actor
//! grammar then de-duplicates compatible actions and rejects conflicts.
use super::*;
use std::{collections::BTreeMap, sync::LazyLock};

const TABLE: &str = include_str!("../../../resources/motion-senses.tsv");
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Posture(Pose),
    Hands(Gesture3),
}
impl Motion {
    pub fn name(self, l: Lang) -> &'static str {
        match self {
            Self::Posture(p) => p.name(l),
            Self::Hands(g) => g.name(l),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionSense {
    pub phrase: String,
    pub purpose: &'static str,
    pub motion: Motion,
}
#[derive(Clone, Copy)]
struct Cue {
    surface: &'static str,
    canonical: &'static str,
    purpose: &'static str,
    motion: Motion,
}
fn target(key: &str) -> (Motion, &'static str) {
    use Motion::*;
    match key {
        "wave" => (Hands(Gesture3::Wave), "揮手"),
        "wave_left" => (Hands(Gesture3::WaveLeft), "左手揮手"),
        "raise" => (Hands(Gesture3::Raise), "舉起雙手"),
        "open" => (Hands(Gesture3::Open), "張開雙臂"),
        "fold" => (Hands(Gesture3::Fold), "抱胸"),
        "hips" => (Hands(Gesture3::Hips), "叉腰"),
        "reach" => (Hands(Gesture3::Point), "右手向前伸"),
        "cup" => (Hands(Gesture3::Cup), "捧杯"),
        "read" => (Hands(Gesture3::Read), "讀書"),
        "umbrella" => (Hands(Gesture3::Umbrella), "撐傘"),
        "draw" => (Hands(Gesture3::DrawCut), "拔刀斬"),
        "strike" => (Hands(Gesture3::Strike), "出拳"),
        "stand" => (Posture(Pose::Stand), "站立"),
        "balance" => (Posture(Pose::Balance), "單腿承重"),
        "walk" => (Posture(Pose::Walk), "步行"),
        "run" => (Posture(Pose::Run), "跑步"),
        "sit" => (Posture(Pose::Sit), "坐著"),
        "kneel" => (Posture(Pose::Kneel), "跪"),
        "squat" => (Posture(Pose::Squat), "蹲"),
        "lean" => (Posture(Pose::Lean), "前傾"),
        "leap" => (Posture(Pose::Leap), "跳躍"),
        "stretch" => (Posture(Pose::Stretch), "伸展"),
        "recline" => (Posture(Pose::Recline), "仰臥"),
        _ => panic!("unknown built-in motion {key}"),
    }
}
static ROWS: LazyLock<BTreeMap<char, Vec<Cue>>> = LazyLock::new(|| {
    let mut index: BTreeMap<char, Vec<Cue>> = BTreeMap::new();
    for line in TABLE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut it = line.split('\t');
        let (motion, canonical) = target(it.next().unwrap());
        let purpose = it.next().unwrap();
        for surface in it.next().unwrap().split('|') {
            index
                .entry(surface.chars().next().unwrap())
                .or_default()
                .push(Cue {
                    surface,
                    canonical,
                    purpose,
                    motion,
                });
        }
    }
    for bucket in index.values_mut() {
        bucket.sort_by_key(|w| std::cmp::Reverse(w.surface.len()));
    }
    index
});

pub(super) fn resolve(input: &str) -> (String, Vec<ActionSense>) {
    let text = input.to_ascii_lowercase();
    let mut cursor = 0;
    let mut out = String::new();
    let mut senses = vec![];
    for (start, ch) in text.char_indices() {
        if start < cursor {
            continue;
        }
        let Some(items) = ROWS.get(&ch) else {
            continue;
        };
        let Some(cue) = items.iter().find(|cue| {
            text[start..].starts_with(cue.surface) && boundary(&text, start, cue.surface)
        }) else {
            continue;
        };
        let end = start + cue.surface.len();
        let leading = &text[..start];
        // Side is a constraint, and is stronger than the right-handed default.
        let left = cue.motion == Motion::Hands(Gesture3::Wave)
            && ["左手", "左腕", "左臂", "左手で", "왼손으로", "left hand "]
                .iter()
                .any(|s| leading.ends_with(s));
        let (motion, canonical) = if left {
            target("wave_left")
        } else {
            (cue.motion, cue.canonical)
        };
        let mut prefix = &input[cursor..start];
        if left && prefix.ends_with("左手") {
            prefix = &prefix[..prefix.len() - "左手".len()];
        }
        out.push_str(prefix);
        out.push_str(canonical);
        senses.push(ActionSense {
            phrase: input[start..end].to_owned(),
            purpose: cue.purpose,
            motion,
        });
        cursor = end;
    }
    out.push_str(&input[cursor..]);
    (out, senses)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mechanics_and_intents_are_independent() {
        let mut figures = vec![];
        for (text, purpose) in [
            ("揮手告別", "goodbye"),
            ("舉手發問", "question"),
            ("攔計程車", "hail"),
            ("向朋友招手", "greet"),
        ] {
            let study = interpret_scene(text).unwrap();
            assert_eq!(study.meanings[0].purpose, purpose);
            assert_eq!(study.meanings[0].motion, Motion::Hands(Gesture3::Wave));
            assert_eq!(study.scenes[0].description, text);
            figures.push(study.scenes[0].figures[0].clone());
        }
        assert!(figures.windows(2).all(|p| p[0] == p[1]));
        let study = interpret_scene("舉手發問，招手，揮手告別").unwrap();
        assert_eq!(study.meanings.len(), 3);
        assert_eq!(study.scenes[0].figures.len(), 1);
        assert_eq!(study.scenes[0].figures[0].gesture, Gesture3::Wave);
    }
    #[test]
    fn all_built_in_senses_have_a_real_physical_target() {
        for cue in ROWS.values().flatten() {
            let s = interpret_expanded(cue.surface, cue.canonical).unwrap();
            let f = &s.scenes[0].figures[0];
            match cue.motion {
                Motion::Hands(g) => assert_eq!(f.gesture, g, "{}", cue.surface),
                Motion::Posture(p) => assert_eq!(f.pose, p, "{}", cue.surface),
            }
        }
    }
    #[test]
    fn preserve_actor_constraints_when_two_people_share_the_action() {
        let text = "兩人，右邊舉手發問，左邊左手揮手告別";
        let q = interpret_scene(text).unwrap();
        let s = &q.scenes[0];
        assert_eq!(s.figures[0].gesture, Gesture3::WaveLeft);
        assert_eq!(s.figures[1].gesture, Gesture3::Wave);
        let revised = interpret_edit(s, "右邊改成高舉雙手").unwrap().preview;
        assert_eq!(s.figures[0], revised.figures[0]);
        assert_eq!(revised.figures[1].gesture, Gesture3::Raise);
        assert!(matches!(
            interpret_scene("舉手發問又雙手環胸"),
            Err(CompositionIssue::Gesture)
        ));
        let f = &compose_scenes("一人站立，不要攔計程車").unwrap()[0].figures[0];
        assert_eq!(f.gesture, Gesture3::Relax);
    }
}
