//! Extract relative camera changes before the absolute scene composer can
//! interpret an isolated direction as a pose or a light. Each clause has its
//! own degree and polarity. Reject the whole edit if a second request remains.
use super::*;

const CAMERA: &str = "鏡頭|相機|机位|機位|取景|視角|視點|視線|構圖|畫面|画面|攝影機|摄影机|視野|カメラ|構図|視点|アングル|camera|shot|view|framing|composition|frame|lens|angle";
const MOTION: &str = "動態效果|动态效果|動態感|动态感|動態|动态|動感|动感|躍動感|張力|张力|臨場感|动势|動勢|力度|迫力|ダイナミック|躍動|動き|movement|dynamic effect|dynamic effects|dynamic|dynamism|sense of motion|motion|energy|energetic|역동감|역동적|역동적인|역동적으로|동적인|동작감";
const PERSPECTIVE: &str = "透視感|透视感|透視|透视|遠近感|远近感|透視效果|透视效果|パース|奥行き|perspective|foreshortening|원근감|원근법|원근";
const SPACE: &str = "留白|空白|空間|空间|空景|空間感|餘白|余白|余裕|negative space|white space|whitespace|empty space|space|breathing room|headroom|margin|margins|room|여백|공간";
const SMALL: &str = "一點點|一点点|一點|一点|一點兒|一点儿|一些|略微|稍微|微微|稍稍|稍|少し|ちょっと|やや|少々|a bit|a little|a touch|slightly|subtly|just a little|조금|살짝|약간";
const LARGE: &str = "大幅|明顯|明显|大大|大力|很多|多很多|非常|強烈|强烈|大きく|かなり|大幅に|ぐっと|ずっと|much|a lot|far more|very|substantially|significantly|dramatically|훨씬|아주|많이";
const UP: &str = "加強|加强|強化|强化|增強|增强|增加|加重|加大|放大|提高|誇張|夸张|強|强|大|多|濃|推強|強く|強め|強調|増や|広く|多め|大きく|強い|足す|exaggerate|exaggerated|enhance|increase|boost|stronger|strengthen|greater|bigger|dramatic|extreme|intense|pronounced|add|wider|intensify|heighten|emphasize|強調する|강하게|과장|강조|늘려|키워|크게|넓게";
const DOWN: &str = "減弱|减弱|減少|减少|減輕|减轻|弱化|削弱|降低|壓平|压平|拉平|收斂|收敛|縮小|缩小|淡化|平緩|平缓|平坦|平一|扁平|弱|小|少一|少留|更少|少些|少點|少点|少め|少なく|低調|穩定|稳定|弱め|弱く|小さく|抑え|控えめ|減ら|平ら|穏やか|フラット|relax|less|reduce|decrease|downplay|dampen|weaker|weaken|flatten|flatter|tone down|soften|milder|smaller|subtler|줄여|약하게|약화|낮춰|평평하게|덜";
const FILLER: &str = "請|请|幫我|帮我|麻煩|麻烦|想要|我想|讓|让|把|將|将|給|给|一下|些|點|点|地|的|有|一些|要|再來|改成|變得|变得|調整|调整|調|调|改|變|变|只|僅|更有|移動|移动|往|向|朝|邊|边|側|侧|移|挪|留|留下|出|做|拉|推|視野裡|周圍|周围|を|もう|に|で|の|へ|て|と|は|する|して|ください|たい|だけ|動かし|寄せ|す|上げて|下げて|please|the|a|an|of|it|this|make|give|me|change|adjust|just|only|to|for|by|around the subject|around it|move|bring|pull|push|shift|pan|leave|show|create|some|even|further|again|effect|effects|을|를|이|가|해|줘|주세요|해주세요|해줘|하게|으로|로|이동|효과";
const NEGATED: &str = "不要|不想|不必|不准|不需|不能|別|别|勿|禁止|避免|しない|ないで|せず|なくて|やめ|not|no|never|don't|don't make|don’t|without|avoid|금지|말아|말고|마세요|하지 마";

pub(super) fn space(w: &Words) -> bool {
    phrase(w, SPACE).is_some()
}
pub(super) fn camera_group(w: &Words) -> bool {
    [CAMERA, MOTION, PERSPECTIVE, SPACE]
        .iter()
        .any(|keys| phrase(w, keys).is_some())
}

#[derive(Default)]
struct Delta {
    motion: f32,
    perspective: f32,
    distance: f32,
    elevation: f32,
    pan: f32,
}
impl Delta {
    fn any(&self) -> bool {
        [
            self.motion,
            self.perspective,
            self.distance,
            self.elevation,
            self.pan,
        ]
        .iter()
        .any(|x| *x != 0.)
    }
    fn merge(&mut self, other: Self) -> Result<(), EditIssue> {
        for (target, v) in [
            (&mut self.motion, other.motion),
            (&mut self.perspective, other.perspective),
            (&mut self.distance, other.distance),
            (&mut self.elevation, other.elevation),
            (&mut self.pan, other.pan),
        ] {
            if *target * v < 0. {
                return Err(EditIssue::Ambiguous);
            }
            if v.abs() > target.abs() {
                *target = v;
            }
        }
        Ok(())
    }
}

// Ignore modifiers only inside a matched clause. Do not use the general
// composer's ignored words here: e.g. "figure" must not be treated as filler.
fn leftover(w: &Words) -> bool {
    let used = w.marked.borrow();
    w.char_indices()
        .any(|(i, c)| c.is_alphanumeric() && !used[i])
}

fn clause(s: &str) -> Result<Option<Delta>, EditIssue> {
    let w = Words::new(s.trim().to_owned());
    let has = |keys: &str| phrase(&w, keys).is_some();
    let camera = has(CAMERA);
    let motion = has(MOTION);
    let perspective = has(PERSPECTIVE);
    let margins = space(&w);
    let small = has(SMALL);
    let large = has(LARGE);
    let amount = if small {
        0.60
    } else if large {
        1.75
    } else {
        1.
    };
    let more = has("更|再|更加|比較|比较|較|较|多一點|多一点|もっと|さらに|より|more|더");
    let neg = has(NEGATED);
    let mut d = Delta::default();
    if motion || perspective || margins {
        let up = has(UP)
            && phrase(
                &Words::new(
                    s.replace("大幅", "")
                        .replace("大大", "")
                        .replace("強烈", "")
                        .replace("大力", ""),
                ),
                UP,
            )
            .is_some();
        // "少し" is a degree modifier, never a direction. A comparative
        // with a negative adjective ("更弱", "less dramatic") points down.
        let down = has(DOWN);

        if !up && !down && !more && !large && !small {
            return Ok(None);
        }
        if up
            && down
            && !has("less dramatic|less exaggerated|less energetic|less of|less intense|덜")
        {
            return Err(EditIssue::Ambiguous);
        }
        let sign = if down { -amount } else { amount };
        if motion {
            d.motion = sign;
        }
        if perspective {
            d.perspective = sign;
        }
        if margins {
            d.distance = sign;
        }
    } else {
        let closer = has(
            "靠近|接近|拉近|推近|推進|推进|靠前|往前|近些|近點|近点|近一|更近|再近|近づけ|近付け|近く|寄って|寄る|寄せて|closer|zoom in|push in|dolly in|move in|가까이|가깝게|당겨",
        );
        let farther = has(
            "拉遠|拉远|退遠|退远|後退|后退|退後|退后|往後|往后|遠些|远些|遠點|远点|遠一|远一|更遠|更远|再遠|再远|遠ざけ|遠く|引いて|引く|farther|further away|zoom out|pull back|pull out|dolly out|move back|멀리|멀게|뒤로",
        );
        let mut lower = has(
            "降低|放低|壓低|压低|往下|向下|下降|降一|再低|更低|低一|低く|下げ|lower|move down|pan down|낮게|낮춰|내려",
        );
        let mut higher = has(
            "抬高|升高|提高|往上|向上|上升|升一|再高|更高|高一|高く|上げ|higher|raise|lift|move up|pan up|높게|높여|올려",
        );
        let move_axis =
            has("移動|移动|往|向|朝|移|挪|偏|動かし|ずら|移動|move|shift|pan|slide|이동");
        if camera && move_axis {
            lower |= has("down");
            higher |= has("up");
        }
        let farther = farther || (camera && has("pull|move|dolly") && has("back|away"));
        let left = has("左|left|왼쪽") && (camera || move_axis || small || more);
        let right = has("右|right|오른쪽") && (camera || move_axis || small || more);
        if closer && farther || lower && higher || left && right {
            return Err(EditIssue::Ambiguous);
        }
        if closer || farther {
            d.distance = if closer { -amount } else { amount };
        }
        if higher || lower {
            d.elevation = if lower { -amount } else { amount };
        }
        if left || right {
            d.pan = if left { -amount } else { amount };
        }
    }
    if !d.any() {
        return Ok(None);
    }
    has(FILLER);
    if leftover(&w) {
        // Non-camera verbs such as "raise both hands" still go to the
        // existing figure/lighting grammar.
        if camera || motion || perspective || margins {
            return Err(EditIssue::Ambiguous);
        }
        return Ok(None);
    }
    if neg {
        return Err(EditIssue::Protected);
    }
    Ok(Some(d))
}

pub(super) fn adjust(scene: &Scene, changes: &[String]) -> Result<Option<Camera>, EditIssue> {
    let mut delta = Delta::default();
    let mut unmatched = false;
    for part in changes {
        let split = part
            .replace(" and ", ",")
            .replace(" then ", ",")
            .replace("並且", ",")
            .replace("并且", ",")
            .replace("同時", ",")
            .replace("同时", ",")
            .replace("そして", ",");
        for s in split.split(',').map(str::trim).filter(|v| !v.is_empty()) {
            match clause(s)? {
                Some(d) => delta.merge(d)?,
                None => unmatched = true,
            }
        }
    }
    if !delta.any() {
        return Ok(None);
    }
    if unmatched {
        return Err(EditIssue::Ambiguous);
    }
    Ok(Some(apply(scene, delta)))
}

fn half_fov(fov: f32) -> f32 {
    (0.5 * fov.to_radians()).tan()
}

// Keep intentional close-ups. A dynamic tilt can require a small amount of
// extra room for a raised wrist or foot that used to be inside the viewport.
fn minimum_distance(scene: &Scene, c: Camera, fit: bool) -> f32 {
    let (right, up, forward) = c.basis();
    let mut min = 0.25f32;
    for f in &scene.figures {
        for joint in Joint::ALL {
            let point = f.world(f[joint]);
            let off = point - c.focus;
            let z = off.dot(forward);
            let radius = f.scale
                * match joint {
                    Joint::Head => 0.137,
                    Joint::Pelvis | Joint::Chest => 0.14,
                    Joint::HandL | Joint::HandR => 0.08,
                    _ => 0.048,
                };
            min = min.max(0.055 + radius - z);
            if fit
                && scene
                    .camera
                    .project(point, 1000, 1000)
                    .is_some_and(|[x, y, _]| {
                        (0.0..=1000.).contains(&x) && (0.0..=1000.).contains(&y)
                    })
            {
                let edge = off.dot(right).abs().max(off.dot(up).abs());
                min = min.max((edge + radius) / half_fov(c.fov) - z);
            }
        }
    }
    min.min(50.)
}

fn apply(scene: &Scene, d: Delta) -> Camera {
    let old = scene.camera;
    let mut c = old;
    if d.motion != 0. {
        // Work in the nearest signed representation. A right-leaning camera
        // should not first pass through level when the user asks for more.
        let roll = (old.roll + 180.).rem_euclid(360.) - 180.;
        let sign = if roll < 0. { -1. } else { 1. };
        let magnitude = (roll.abs() + d.motion * 9.).clamp(0., 42f32.max(roll.abs()));
        c.roll = sign * magnitude;
        let pitch_sign = if c.pitch > 0. { 1. } else { -1. };
        let min = if c.pitch.abs() >= 7. { 7. } else { 0. };
        c.pitch =
            pitch_sign * (c.pitch.abs() + 2.6 * d.motion).clamp(min, 48f32.max(c.pitch.abs()));
    }
    if d.elevation != 0. {
        c.pitch = (c.pitch + 6. * d.elevation).clamp(-85., 89.);
    }
    if d.pan != 0. {
        let shift = 0.15 * d.pan * c.distance * half_fov(c.fov);
        // Truck along the horizontal camera axis even after a Dutch tilt.
        // Repeated lateral edits must not walk the eye below the ground.
        let mut level = Camera { roll: 0., ..c };
        level.pan(shift, 0.);
        c.focus = level.focus;
    }
    let span = old.distance * half_fov(old.fov);
    if d.perspective != 0. {
        c.fov = (old.fov + 10. * d.perspective).clamp(12., 105.);
        if c.fov != old.fov {
            // Dolly zoom: keep projected scale at the original focus plane.
            c.distance = span / half_fov(c.fov);
        }
    }
    c.distance = (c.distance * (0.16 * d.distance).exp()).clamp(0.25, 50.);
    let fit = d.motion != 0. && d.distance == 0. && d.pan == 0.;
    // Pitch and depth are coupled for low shots. Constrain the eye, not
    // the focus: moving the focus would drift away from the subject.
    for _ in 0..5 {
        let prev = c;
        if c.eye().y < 0.064 {
            let floor = ((0.0641 - c.focus.y) / c.distance)
                .clamp(-1., 1.)
                .asin()
                .to_degrees();
            c.pitch = c.pitch.max(floor).clamp(-85., 89.);
        }
        c.distance = c.distance.max(minimum_distance(scene, c, fit));
        if c == prev {
            break;
        }
    }
    if d.perspective != 0. && d.distance == 0. && !fit {
        // Near-plane and maximum-distance limits may truncate a lens change.
        // Avoid changing the framing once that physical limit has been hit.
        let limited = 2. * (span / c.distance).atan().to_degrees();
        if (limited - c.fov).abs() > 0.0001 {
            c.fov = limited.clamp(12., 105.);
        }
    }
    c
}
