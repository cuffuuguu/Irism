//! Independent examples written as parallel phrases, never generated from
//! parser tables. One prompt counts once, and every proposed scene must pass.
use irism_core::reference::*;
use std::collections::HashSet;

type Words = [&'static str; 3];
const SOLO: Words = ["一個人", "ひとり", "one person"];
const TIMES: [(Environment, Words); 3] = [
    (Environment::Sun, ["白天", "昼", "daylight"]),
    (Environment::Sunset, ["日落", "夕方", "at dusk"]),
    (Environment::Night, ["夜晚", "夜", "at night"]),
];

#[derive(Default)]
struct Matrix {
    seen: HashSet<String>,
    errors: Vec<String>,
}
impl Matrix {
    fn check(&mut self, prompt: String, condition: impl Fn(&Scene) -> bool) {
        assert!(
            self.seen.insert(prompt.clone()),
            "Duplicate prompt {prompt}"
        );
        match interpret_scene(&prompt) {
            Err(e) => self.errors.push(format!("{prompt} => {e:?}")),
            Ok(result) if result.scenes.is_empty() => {
                self.errors.push(format!("{prompt} => no scene"))
            }
            Ok(result) => {
                if let Some(s) = result.scenes.iter().find(|s| !s.valid() || !condition(s)) {
                    let actors: Vec<_> = s
                        .figures
                        .iter()
                        .map(|f| (f.pose, f.gesture, f.garment.kind))
                        .collect();
                    let props: Vec<_> = s.props.iter().map(|p| p.kind).collect();
                    self.errors.push(format!(
                        "{prompt} => {actors:?} {props:?} {:?} yaw {:.1} pitch {:.1}",
                        s.environment, s.camera.yaw, s.camera.pitch
                    ));
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Height {
    Low,
    Level,
    High,
}
#[derive(Clone, Copy)]
enum View {
    Front,
    Side,
    Rear,
}

// Compare the actual eye to the focus. This ignores yaw wrapping, focal
// length, roll and all other unspecified camera choices.
fn framed(s: &Scene, height: Height, view: View) -> bool {
    let eye = (s.camera.eye() - s.camera.focus).normalize_or_zero();
    let level = 5_f32.to_radians().sin();
    let elevation = match height {
        Height::Low => eye.y < -level,
        Height::Level => eye.y.abs() <= level,
        Height::High => eye.y > level,
    };
    let direction = match view {
        View::Front => eye.z > eye.x.abs(),
        View::Side => eye.x.abs() > eye.z.abs(),
        View::Rear => -eye.z > eye.x.abs(),
    };
    elevation && direction
}

#[derive(Clone, Copy)]
enum Pair {
    Hands,
    Face,
    Back,
}
fn paired(s: &Scene, kind: Pair) -> bool {
    let [a, b] = s.figures.as_slice() else {
        return false;
    };
    let ab = b.position - a.position;
    let forward = |f: &Figure| f.world(Vec3::Z) - f.position;
    if ab.length_squared() <= f32::EPSILON {
        return false;
    }
    match kind {
        Pair::Face => forward(a).dot(ab) > 0. && forward(b).dot(-ab) > 0.,
        Pair::Back => forward(a).dot(ab) < 0. && forward(b).dot(-ab) < 0.,
        Pair::Hands => {
            // One palm's length is a generous rig-relative contact tolerance.
            let palm = a.joint(Joint::WristR).distance(a.joint(Joint::HandR)) * a.scale;
            let hands = |f: &Figure| [Joint::HandR, Joint::HandL].map(|j| f.world(f.joint(j)));
            hands(a)
                .iter()
                .any(|x| hands(b).iter().any(|y| x.distance(*y) <= palm))
        }
    }
}

#[test]
fn multilingual_cross_product() {
    let mut matrix = Matrix::default();
    for lang in 0..3 {
        let phrase = |parts: &[Words]| {
            parts
                .iter()
                .map(|p| p[lang])
                .collect::<Vec<_>>()
                .join(["，", "、", ", "][lang])
        };
        for (pose, action) in [
            (Pose::Sit, ["坐著", "座っている", "seated"]),
            (Pose::Walk, ["散步", "歩いている", "strolling"]),
            (Pose::Run, ["衝刺", "走っている", "sprinting"]),
            (Pose::Squat, ["蹲下", "しゃがむ", "crouching"]),
        ] {
            for (garment, outfit) in [
                (GarmentKind::Cape, ["披著斗篷", "マント姿", "in a cloak"]),
                (
                    GarmentKind::LongSleeve,
                    ["穿長袖襯衫", "長袖シャツ姿", "wearing a long-sleeved shirt"],
                ),
                (
                    GarmentKind::ShortDress,
                    ["穿短袖洋裝", "半袖ワンピース姿", "in a short-sleeved dress"],
                ),
            ] {
                for (environment, time) in TIMES {
                    matrix.check(phrase(&[time,SOLO,outfit,action]),|s|{
                        matches!(s.figures.as_slice(),[f] if f.pose==pose && f.garment.kind==garment)
                            && s.environment==environment
                    });
                }
            }
        }
        for (height, angle) in [
            (Height::Low, ["仰拍", "ローアングル", "from below"]),
            (Height::Level, ["平視", "アイレベル", "eye level"]),
            (Height::High, ["俯視", "俯瞰", "from above"]),
        ] {
            for (view, side) in [
                (View::Front, ["正面", "正面", "front view"]),
                (View::Side, ["側面", "真横", "from the side"]),
                (View::Rear, ["背面", "後ろから", "rear view"]),
            ] {
                for (prop, object) in [
                    (PropKind::Sphere, ["球體", "球体", "a sphere"]),
                    (PropKind::Table, ["桌子", "テーブル", "a desk"]),
                    (PropKind::Steps, ["樓梯", "階段", "a staircase"]),
                ] {
                    matrix.check(phrase(&[side, angle, SOLO, object]), |s| {
                        s.figures.len() == 1
                            && framed(s, height, view)
                            && s.props.iter().any(|p| p.kind == prop)
                    });
                }
            }
        }
        for (relation, interaction) in [
            (Pair::Face, ["相對而立", "向かい合う", "facing each other"]),
            (Pair::Back, ["背靠背", "背中合わせ", "back to back"]),
            (Pair::Hands, ["手拉手", "手をつなぐ", "hand in hand"]),
        ] {
            for (env, time) in &TIMES[1..] {
                matrix.check(
                    phrase(&[["兩個人", "二人", "two people"], interaction, *time]),
                    |s| s.environment == *env && paired(s, relation),
                );
            }
        }
        for (gesture, prop, activity) in [
            (
                Gesture3::Read,
                PropKind::Book,
                ["翻閱書本", "本を読む", "reading a book"],
            ),
            (
                Gesture3::Cup,
                PropKind::Cup,
                ["捧著熱飲", "両手でマグを持つ", "holding a mug"],
            ),
            (
                Gesture3::Umbrella,
                PropKind::Umbrella,
                ["打傘", "傘をさす", "holding an umbrella"],
            ),
        ] {
            for (pose, action) in [
                (Pose::Stand, ["站立", "立っている", "standing"]),
                (Pose::Sit, ["坐下", "座る", "sitting"]),
            ] {
                matrix.check(phrase(&[SOLO, action, activity]), |s| {
                    let [f] = s.figures.as_slice() else {
                        return false;
                    };
                    if f.pose != pose || f.gesture != gesture {
                        return false;
                    }
                    // A corresponding prop somewhere else in the scene is
                    // insufficient. Its origin must be within arm's reach.
                    let reach =
                        f.joint(Joint::ShoulderR).distance(f.joint(Joint::ElbowR)) * f.scale;
                    s.props.iter().any(|p| {
                        p.kind == prop
                            && [Joint::HandL, Joint::HandR]
                                .into_iter()
                                .any(|j| f.world(f.joint(j)).distance(p.position) < reach)
                    })
                });
            }
        }
    }
    let total = matrix.seen.len();
    let passed = total - matrix.errors.len();
    assert_eq!(total, 225);
    eprintln!(
        "Composition matrix {passed}/{total} ({:.1}%)",
        100. * passed as f64 / total as f64
    );
    assert!(
        matrix.errors.is_empty(),
        "{passed}/{total} passed. First mismatches\n{}",
        matrix
            .errors
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn seeded_exploration_replays_explicit_constraints() {
    let prompts = [
        "兩個人，穿長袖襯衫，步行，側面仰拍，不要下雨，不要桌子",
        "二人、長袖シャツ姿、歩いている、真横、ローアングル、雨なし、テーブルなし",
        "two people walking in long-sleeved shirts, side view, low angle, no rain, no table",
    ];
    let mut runs = 0;
    for (index, prompt) in prompts.into_iter().enumerate() {
        for seed in [0, 0xa15d_8349_u32.rotate_left(index as u32)] {
            let first = explore_scene(prompt, seed).unwrap_or_else(|e| panic!("{prompt} => {e:?}"));
            let replay = explore_scene(prompt, seed).unwrap();
            assert!(!first.scenes.is_empty());
            assert!(
                first.scenes == replay.scenes,
                "Replay diverged for {prompt} seed {seed}"
            );
            assert_eq!(first.exclusions, replay.exclusions);
            assert_eq!(first.unsupported, replay.unsupported);
            assert!(!first.free_direction && !first.free_elevation, "{prompt}");
            for scene in first.scenes {
                assert!(scene.valid() && scene.figures.len() == 2, "{prompt}");
                assert!(
                    scene
                        .figures
                        .iter()
                        .all(|f| f.pose == Pose::Walk && f.garment.kind == GarmentKind::LongSleeve),
                    "{prompt}"
                );
                assert!(framed(&scene, Height::Low, View::Side), "{prompt}");
                assert!(
                    !scene.rain && !scene.props.iter().any(|p| p.kind == PropKind::Table),
                    "{prompt}"
                );
            }
            runs += 1;
        }
    }
    eprintln!("Seeded composition replay {runs} pairs passed");
}
