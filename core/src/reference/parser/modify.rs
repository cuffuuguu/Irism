//! Conservative single-change interpretation. Only the named property may
//! change. The editor shows the proposed delta before applying the command.
use super::*;
mod relative;
mod revision;
pub use revision::interpret_revision;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditIssue {
    Parse(CompositionIssue),
    Ambiguous,
    Locked,
    Protected,
    NoChange,
    Figure,
    Unsupported,
}
impl EditIssue {
    pub fn message(self, l: Lang) -> &'static str {
        match self {
            Self::Parse(e) => e.message(l),
            Self::Ambiguous => l.text(
                "一次請調整一項。可以分開調整燈、鏡頭、姿勢或鎖定。",
                "照明、カメラ、ポーズ、ロックは一つずつ調整してください。",
                "Change one setting at a time. Try lighting, camera, pose or locks.",
            ),
            Self::Locked => l.text(
                "這個項目已鎖定。請先到參考視窗解鎖。",
                "対象がロックされています。参照ウィンドウで解除してください。",
                "The requested setting is locked. Unlock it in the reference window.",
            ),
            Self::Protected => l.text(
                "這個調整會影響指定保留的內容。請修改要求。",
                "この操作は保持する指定と矛盾します。条件を修正してください。",
                "The change affects something you asked to keep. Revise the request.",
            ),
            Self::NoChange => l.text(
                "目前場景已符合條件。",
                "現在のシーンは既に条件を満たしています。",
                "This setting is already in place.",
            ),
            Self::Figure => l.text(
                "請在姿勢面板選擇要調整的人偶。",
                "ポーズパネルで変更する人形を選んでください。",
                "Choose the mannequin to edit in the pose panel.",
            ),
            Self::Unsupported => l.text(
                "無法確定要調整什麼。可試「只改成逆光」或「鎖定姿勢」。",
                "変更内容を確認できません。「逆光に変更」や「ポーズをロック」を試してください。",
                "No clear edit found. Try “change to backlight” or “lock pose”.",
            ),
        }
    }
}
#[derive(Debug, Clone)]
pub struct SceneAdjustment {
    pub original: Scene,
    pub preview: Scene,
    pub edit: SceneEdit,
    pub preserved: Vec<String>,
    pub unsupported: Vec<String>,
}
impl SceneAdjustment {
    pub fn summary(&self, l: Lang) -> String {
        let locks = |lck: Locks| {
            let mut fields = vec![];
            if lck.pose {
                fields.push(l.text("姿勢與衣著", "ポーズと衣装", "pose and clothes"))
            }
            if lck.objects {
                fields.push(l.text("物件", "物体", "props"))
            }
            if lck.camera {
                fields.push(l.text("構圖鏡頭", "カメラ", "framing"))
            }
            if lck.light {
                fields.push(l.text("光源", "光源", "light"))
            }
            if fields.is_empty() {
                l.text("無", "なし", "none").into()
            } else {
                fields.join(" · ")
            }
        };
        let title = match self.edit {
            SceneEdit::WalkTogether => l.text("並肩同行", "肩を並べて歩く", "Walk side by side").into(),
            SceneEdit::Bust(i, v) => format!(
                "#{} · {} · {:.0}%",
                i + 1,
                l.text("胸部", "胸部", "Bust"),
                v * 100.
            ),
            SceneEdit::Body(i, body) if body == BodyShape::MALE || body == BodyShape::FEMALE => {
                format!(
                    "#{} · {}",
                    i + 1,
                    if body == BodyShape::MALE {
                        l.text("男體", "男性", "Male")
                    } else {
                        l.text("女體", "女性", "Female")
                    }
                )
            }
            SceneEdit::Style(i, style) => format!("#{} · {}", i + 1, style.name(l)),
            SceneEdit::SimpleFace(i, simple) => format!(
                "#{} · {}",
                i + 1,
                if simple {
                    l.text("簡化五官", "顔を簡略化", "Simple face")
                } else {
                    l.text("完整五官", "通常の顔", "Detailed face")
                }
            ),
            SceneEdit::Figure(i, _, _, height) => format!(
                "#{} · {} · {:.0} cm",
                i + 1,
                l.text("身高", "身長", "Height"),
                height * 177.
            ),
            SceneEdit::Build(i, width) => format!(
                "#{} · {} · {:.0}%",
                i + 1,
                l.text("體格寬度", "体格の幅", "Build width"),
                width * 100.
            ),
            SceneEdit::Body(i, body) => format!(
                "#{} · {} · {:.0}% / {:.0}%",
                i + 1,
                l.text("肩寬／腿長", "肩幅／脚の長さ", "Shoulders / legs"),
                body.shoulders * 100.,
                body.legs * 100.
            ),
            SceneEdit::Garment(i, g) => format!(
                "#{} · {} · {}",
                i + 1,
                l.text("衣著", "衣装", "Clothes"),
                dress::describe(g, l)
            ),
            SceneEdit::Light(_) => l
                .text(
                    "只調整主光源。人偶、物件與鏡頭不變。",
                    "主光源のみ変更。人形、物体、カメラを保持。",
                    "Only the key light changes. Figures, props and camera stay fixed.",
                )
                .into(),
            SceneEdit::Environment(e) => {
                format!("{} · {}", l.text("環境", "環境", "Environment"), e.name(l))
            }
            SceneEdit::Joint(i, Joint::Head, _) => format!(
                "#{} · {}",
                i + 1,
                l.text("頭部角度", "頭の角度", "Head tilt")
            ),
            SceneEdit::Pose(i, pose) => format!(
                "#{} · {} · {}",
                i + 1,
                l.text("姿勢", "ポーズ", "Pose"),
                pose.name(l)
            ),
            SceneEdit::Arms(i, g) => format!(
                "#{} · {} · {}",
                i + 1,
                l.text("手勢", "手の動作", "Gesture"),
                g.name(l)
            ),
            SceneEdit::Camera(c) => format!(
                "{} · {} · {} {:.1}° · {} {:+.1}° · {} {:+.1}°",
                l.text("構圖鏡頭", "カメラ", "Framing"),
                self.preview.framing(l),
                l.text("視野", "画角", "FOV"),
                c.fov,
                l.text("仰俯", "仰俯", "Pitch"),
                c.pitch,
                l.text("傾斜", "傾き", "Roll"),
                c.roll
            ),
            SceneEdit::Rain(on) => if on {
                l.text("開啟雨景", "雨を表示", "Enable rain")
            } else {
                l.text("關閉雨景", "雨を非表示", "Disable rain")
            }
            .into(),
            SceneEdit::Locks(_) => l
                .text("變更鎖定狀態", "ロックを変更", "Change locks")
                .into(),
            _ => String::new(),
        };
        let mut lines = vec![
            title,
            format!(
                "{} · {}",
                l.text("鎖定", "ロック", "Locked"),
                locks(self.preview.locks)
            ),
        ];
        if self.original.props != self.preview.props {
            lines.push(
                l.text(
                    "手持物件會隨動作調整。",
                    "手に持つ物体も変更されます。",
                    "Handheld props will follow this change.",
                )
                .into(),
            );
        }
        if !self.preserved.is_empty() {
            lines.push(format!(
                "{} · {}",
                l.text("保留", "保持", "Keep"),
                self.preserved.join(" · ")
            ))
        }
        if !self.unsupported.is_empty() {
            lines.push(format!(
                "{} · {}",
                l.text("未套用", "未適用", "Not applied"),
                self.unsupported.join(" · ")
            ))
        }
        lines.join("\n")
    }
}
const CLOTHES: &str = "衣著|衣服|衣装|clothing|clothes|outfit";
fn groups(w: &Words) -> Locks {
    Locks{
        pose:phrase(w,"姿勢|手|姿态|人偶|角色|動作|人形|ポーズ|腕|pose|figure|mannequin|body|hands|hand|arms|gesture|joints").is_some(),
        objects:phrase(w,"杯|物件|物體|道具|長椅|傘|オブジェクト|物体|小物|カップ|props|prop|objects|object|cup|mug|bench|umbrella").is_some(),
        camera:relative::camera_group(w),
        light:phrase(w,"燈|光|打光|照明|ライト|雨|lamp|lighting|light|lights|rain|weather").is_some(),
    }
}

pub fn interpret_edit(scene: &Scene, text: &str) -> Result<SceneAdjustment, EditIssue> {
    if text.contains('\0') || text.len() > 4096 {
        return Err(EditIssue::Parse(CompositionIssue::Length));
    }
    let mut preserved = Vec::new();
    let mut constraints = Locks::default();
    let mut changes = Vec::new();
    let mut preserve_weather = false;
    let mut preserve_hands = false;
    let mut preserve_clothes = false;
    let mut preserve_top = false;
    let mut preserve_bottom = false;
    let mut preserve_style = false;
    let mut preserve_face = false;
    let mut preserve_bust = false;
    let lower = meaning::resolve(&crate::knowledge::expand_scene(text.trim()))
        .0
        .to_lowercase()
        .replace(" and change ", ",change ")
        .replace(" and switch ", ",switch ")
        .replace(" and use ", ",use ")
        .replace(" and swap ", ",swap ")
        .replace(" and keep ", ",keep ")
        .replace(" but keep ", ",keep ")
        .replace("유지하고 ", "유지하고, ")
        .replace("그대로 두고 ", "그대로 두고, ")
        .replace("바꾸지 말고 ", "바꾸지 말고, ")
        .replace("고정하고 ", "고정하고, ")
        .replace("只调整", ",只调整")
        .replace("只改", ",只改")
        .replace("只調整", ",只調整");
    for part in lower
        .split(['，', ',', '。', '、', ';', '；', '\n', '.'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let words = Words::new(languages::normalize(part));
        if phrase(&words,"別動|不要動|別改|不要改|不變|不動|不动|保持|保留|維持|そのまま|変えず|変えない|動かさず|変更しない|keep|unchanged|stay still|leave unchanged|preserve|do not change|don't change|without changing").is_some() || (phrase(&words,"leave").is_some() && !relative::space(&words))
            || (relative::camera_group(&words) && phrase(&words,"固定|fixed|stationary|고정").is_some() && !signs::has_correction(&words))
        {
            let g=groups(&words);
            let hands=phrase(&words,"手|腕|hands|hand|arms|gesture|wrists").is_some();
            preserve_hands |= hands;
            preserve_style |= appearance::preserve_style(&words);
            preserve_face |= appearance::preserve_face(&words);
            preserve_bust |= phrase(&words,physique::BUST_KEYS).is_some();
            preserve_clothes |= phrase(&words, CLOTHES).is_some();
            preserve_top |= phrase(&words,"top|tops|上半身衣物").is_some();
            preserve_bottom |= phrase(&words,"下身|下裝|下装|ボトムス|bottoms|bottom").is_some();
            if let Some(outfit)=dress::parse(&words).map_err(EditIssue::Parse)?{
                let (upper,lower,cape)=outfit.pieces();
                preserve_clothes |= cape || matches!(upper,GarmentKind::LongDress|GarmentKind::ShortDress);
                preserve_top |= upper!=GarmentKind::Off;
                preserve_bottom |= lower!=Bottom::Off;
            }
            constraints.pose|=g.pose && (!hands || phrase(&words,"姿勢|姿态|人偶|角色|動作|人形|ポーズ|pose|figure|mannequin|body|joints").is_some());
            constraints.camera|=g.camera;
            constraints.objects|=g.objects;
            let weather=phrase(&words,"雨|weather|rain|天氣|天候").is_some();
            preserve_weather|=weather;
            constraints.light|=g.light && (!weather || phrase(&words,"燈|光|打光|照明|ライト|lamp|light|lighting").is_some());
            preserved.push(part.to_string());
        }else{changes.push(words.plain)}
    }
    if changes.is_empty() {
        return Err(EditIssue::Unsupported);
    }
    let request = changes.join(" ");
    let words = Words::new(request.clone());
    let has = |keys: &str| phrase(&words, keys).is_some();
    let mut edits = Vec::<SceneEdit>::new();
    let mut unsupported = Vec::new();
    let unlock = has("解鎖|解除鎖定|ロックを解除|ロック解除|unlock");
    let lock = has("鎖定|全鎖|鎖住|ロック|lock");
    if lock && unlock && has("lock|鎖住|全鎖") {
        return Err(EditIssue::Ambiguous);
    }
    if !lock && !unlock && let Some(gesture)=signs::revision(scene,&request) {
        edits.extend(gesture?);
    } else if !lock && !unlock && side_by_side_walk(&request) {
        if scene.figures.len()<2 {return Err(EditIssue::Figure);}
        if relative::adjust(scene, &changes)?.is_some() {return Err(EditIssue::Ambiguous);}
        edits.push(SceneEdit::WalkTogether);
    } else if let Some(camera) = relative::adjust(scene, &changes)? {
        if lock || unlock {
            return Err(EditIssue::Ambiguous);
        }
        edits.push(SceneEdit::Camera(camera));
    } else if lock || unlock {
        let selected = if has("全部|全鎖|全解鎖|所有|すべて|全ロック|all|everything")
        {
            Locks::all(true)
        } else {
            let mut selected = groups(&words);
            selected.pose |=
                has(CLOTHES) || dress::parse(&words).map_err(EditIssue::Parse)?.is_some();
            selected
        };
        if selected == Locks::default() {
            return Err(EditIssue::Unsupported);
        }
        let mut next = scene.locks;
        if selected.pose {
            next.pose = !unlock
        }
        if selected.objects {
            next.objects = !unlock
        }
        if selected.camera {
            next.camera = !unlock
        }
        if selected.light {
            next.light = !unlock
        }
        edits.push(SceneEdit::Locks(next));
        has("only|just|只|僅|だけ|please|請|を|と|してください");
        unsupported = words.remaining();
    } else {
        let brighter =
            has("亮一點|提高亮度|更亮|調亮|明るく|brighter|brighten|increase brightness");
        let dimmer = has("暗一點|降低亮度|更暗|調暗|暗く|dimmer|dim|decrease brightness");
        if brighter && dimmer {
            return Err(EditIssue::Ambiguous);
        }
        let clean = request
            .replace("把燈移到人物身後", "逆光")
            .replace("把燈移到身後", "逆光")
            .replace("move the light behind the figure", "backlight")
            .replace("人物の後ろに光源", "逆光");
        let is_power = brighter || dimmer;
        let mut lamp = scene.light;
        if brighter {
            lamp.power = (lamp.power * 1.28).clamp(0.15, 8.)
        }
        if dimmer {
            lamp.power *= 0.78
        }
        let parsed = interpret_expanded(&request, &clean);
        // A material-only edit has no cut to compose. Use the named figure's
        // current garment, including when a role marker already forms a scene.
        let fabric_only = match &parsed {
            Ok(study) => study.scenes[0]
                .figures
                .iter()
                .all(|f| f.garment.kind == GarmentKind::Off),
            Err(CompositionIssue::Unknown) => true,
            _ => false,
        } && dress::fabric(&words, &mut Garment::default())
            .map_err(EditIssue::Parse)?;
        if fabric_only {
            let i = actors::edit_target(scene, &words)?;
            let mut g = scene.figures[i].garment;
            if g.kind == GarmentKind::Off {
                return Err(EditIssue::Unsupported);
            }
            dress::fabric(&words, &mut g).map_err(EditIssue::Parse)?;
            edits.push(SceneEdit::Garment(i, g));
            has("布料|布地|生地|fabric|cloth|改成|改|調整|make|thickness|stiffness");
        }
        if let Ok(study) = parsed {
            let suggested = &study.scenes[0];
            let look = appearance::Appearance::parse(&words).map_err(EditIssue::Parse)?;
            if let Some(style) = look.style {
                edits.push(SceneEdit::Style(actors::edit_target(scene, &words)?, style));
            }
            if let Some(simple) = look.simple_face {
                edits.push(SceneEdit::SimpleFace(
                    actors::edit_target(scene, &words)?,
                    simple,
                ));
            }
            // The default female figure does not tell us whether the user
            // explicitly requested that base. Read the named dimensions only.
            let mut dimensions = words.plain.clone();
            physique::exclude_traits(&mut dimensions, &mut Vec::new());
            let traits = physique::parse(&Words::new(dimensions)).map_err(EditIssue::Parse)?;
            if traits != physique::Traits::default() {
                let i = actors::edit_target(scene, &words)?;
                let old = &scene.figures[i];
                let mut next = old.clone();
                traits.apply(&mut next);
                if next.scale != old.scale {
                    edits.push(SceneEdit::Figure(i, next.position, old.yaw, next.scale));
                }
                if next.build != old.build {
                    edits.push(SceneEdit::Build(i, next.build));
                }
                if let Some(shape) = traits.shape_edit(old)? {
                    edits.push(SceneEdit::Body(i, shape));
                }
                if let Some(bust) = traits.bust {
                    if old.base != BodyBase::Female {
                        return Err(EditIssue::Figure);
                    }
                    edits.push(SceneEdit::Bust(i, bust));
                }
            }
            if suggested
                .figures
                .iter()
                .any(|f| f.garment.kind != GarmentKind::Off)
            {
                let i = actors::edit_target(scene, &words)?;
                // Reapply the explicit request to the selected figure. A
                // newly composed figure would lose its unmentioned piece.
                let mut positive = words.plain.clone();
                dress::exclude_clothes(&mut positive, &mut Vec::new());
                let garment = dress::parse_on(&Words::new(positive), scene.figures[i].garment)
                    .map_err(EditIssue::Parse)?
                    .ok_or(EditIssue::Unsupported)?;
                edits.push(SceneEdit::Garment(i, garment));
            }
            if !study.free_light {
                // Express the requested beam in the existing framing. Preserve
                // radius, intensity, warmth, falloff, aim and local environment.
                let delta = suggested.light.position - suggested.light.aim;
                let angle = if has("頂燈|頂光|トップライト|overhead|top light") {
                    0.
                } else {
                    scene.camera.yaw - suggested.camera.yaw
                };
                let unit = Quat::from_rotation_y(angle.to_radians()) * delta.normalize_or_zero();
                lamp.position = lamp.aim + unit * lamp.aim.distance(lamp.position).max(0.36);
            }
            if !study.free_warmth && suggested.environment != Environment::Sunset {
                lamp.warmth = suggested.light.warmth
            }
            if !study.free_direction
                || !study.free_elevation
                || !study.free_distance
                || !study.free_roll
            {
                let mut camera = scene.camera;
                if !study.free_roll {
                    camera.roll = suggested.camera.roll;
                }
                if !study.free_direction {
                    camera.yaw = suggested.camera.yaw
                }
                if !study.free_elevation {
                    camera.pitch = suggested.camera.pitch
                }
                if !study.free_distance {
                    camera.distance = suggested.camera.distance;
                    camera.fov = suggested.camera.fov
                }
                edits.push(SceneEdit::Camera(camera))
            }
            if !terms(&words, ENV).is_empty()
                && !study
                    .exclusions
                    .iter()
                    .any(|v| !terms(&Words::new(v.clone()), ENV).is_empty())
            {
                edits.push(SceneEdit::Environment(suggested.environment))
            }
            if suggested.rain {
                edits.push(SceneEdit::Rain(true))
            }
            if study
                .exclusions
                .iter()
                .any(|s| s.contains('雨') || s.contains("rain") || s.contains("dry"))
            {
                edits.push(SceneEdit::Rain(false))
            }
            if let Some(f) = suggested
                .figures
                .iter()
                .find(|f| f.gesture != Gesture3::Relax)
                .or_else(|| suggested.figures.iter().find(|f| f.pose != Pose::Stand))
                .or_else(|| suggested.figures.first())
            {
                if !study.default_pose {
                    edits.push(SceneEdit::Pose(actors::edit_target(scene, &words)?, f.pose))
                }
                if f.gesture != Gesture3::Relax {
                    edits.push(SceneEdit::Arms(
                        actors::edit_target(scene, &words)?,
                        f.gesture,
                    ))
                }
            }
            let down = has(actors::DOWN);
            let up = has(actors::UP);
            if (down || up)
                && !study.exclusions.iter().any(|v| {
                    phrase(&Words::new(v.clone()), actors::DOWN).is_some()
                        || phrase(&Words::new(v.clone()), actors::UP).is_some()
                })
            {
                let i = actors::edit_target(scene, &words)?;
                let f = &scene.figures[i];
                let neck = f[Joint::Neck];
                let up_axis = (neck - f[Joint::Pelvis]).normalize_or_zero();
                let sideways = (f[Joint::ShoulderL] - f[Joint::ShoulderR]).normalize_or_zero();
                let axis =
                    Quat::from_axis_angle(sideways, if down { 0.54 } else { -0.36 }) * up_axis;
                edits.push(SceneEdit::Joint(
                    i,
                    Joint::Head,
                    neck + axis * neck.distance(f[Joint::Head]),
                ));
            }
            if !study.free_light
                || (!study.free_warmth && suggested.environment != Environment::Sunset)
                || is_power
            {
                edits.push(SceneEdit::Light(lamp))
            }
            unsupported = study
                .unsupported
                .into_iter()
                .filter(|s| {
                    ![
                        "change",
                        "switch",
                        "swap",
                        "replace",
                        "換成",
                        "换成",
                        "換",
                        "换",
                        "make",
                        "to",
                        "only",
                        "just",
                        "please",
                        "adjust",
                        "set",
                        "it",
                        "the",
                        "更改",
                        "只改成",
                        "只改",
                        "改成",
                        "修改",
                        "調整",
                        "変更",
                        "変更して",
                        "変更する",
                        "に変更",
                        "だけ",
                        "して",
                        "只",
                        "亮一點",
                        "暗一點",
                        "brighter",
                        "dimmer",
                    ]
                    .contains(&s.as_str())
                })
                .collect();
        } else if !is_power && fabric_only {
            unsupported = words.remaining();
        } else if is_power && matches!(parsed, Err(CompositionIssue::Unknown)) {
            edits.push(SceneEdit::Light(lamp))
        } else {
            return Err(EditIssue::Parse(parsed.unwrap_err()));
        }
    }
    if edits.len() > 1 {
        return Err(EditIssue::Ambiguous);
    }
    let Some(edit) = edits.pop() else {
        return Err(EditIssue::Unsupported);
    };
    let touches = |locks: Locks| match edit {
        SceneEdit::Light(_) | SceneEdit::Environment(_) | SceneEdit::Rain(_) => locks.light,
        SceneEdit::Camera(_) => locks.camera,
        SceneEdit::WalkTogether | SceneEdit::Pose(..)
        | SceneEdit::Sign(..) | SceneEdit::AdjustLimb(..)
        | SceneEdit::Arms(..)
        | SceneEdit::Joint(..)
        | SceneEdit::Garment(..)
        | SceneEdit::Style(..)
        | SceneEdit::SimpleFace(..)
        | SceneEdit::Figure(..)
        | SceneEdit::Build(..)
        | SceneEdit::Bust(..)
        | SceneEdit::Body(..) => locks.pose,
        _ => false,
    };
    if touches(scene.locks) {
        return Err(EditIssue::Locked);
    }
    let protected = match edit {
        SceneEdit::Garment(i, g) => {
            let old = scene.figures[i].garment;
            let (upper, lower, _) = old.pieces();
            let (new_upper, new_lower, _) = g.pieces();
            preserve_clothes
                || preserve_top
                    && (upper != new_upper || old.cut.sleeve_length != g.cut.sleeve_length)
                || preserve_bottom
                    && (lower != new_lower || old.cut.lower_length != g.cut.lower_length || old.pleats != g.pleats)
                || (preserve_top || preserve_bottom)
                    && (old.looseness != g.looseness
                        || old.thickness != g.thickness
                        || old.stiffness != g.stiffness)
        }
        SceneEdit::Style(..) => preserve_style,
        SceneEdit::SimpleFace(..) => preserve_face,
        SceneEdit::Bust(..) => preserve_bust,
        SceneEdit::Rain(_) => preserve_weather || constraints.light,
        _ => touches(constraints),
    };
    if protected {
        return Err(EditIssue::Protected);
    }
    let mut preview = scene.clone();
    if scene.locks.objects
        && matches!(
            edit,
            SceneEdit::WalkTogether | SceneEdit::Arms(..) | SceneEdit::Pose(..) | SceneEdit::Body(..) | SceneEdit::Figure(..)
        )
    {
        let mut probe = scene.clone();
        probe.locks.objects = false;
        if probe.apply(edit) && probe.props != scene.props {
            return Err(EditIssue::Locked);
        }
    }
    if !preview.apply(edit) {
        return Err(EditIssue::NoChange);
    }
    if preserve_hands
        && scene.figures.iter().zip(&preview.figures).any(|(a, b)| {
            use Joint::*;
            a.gesture != b.gesture || a.peace!=b.peace
                || [
                    ShoulderR, ShoulderL, ElbowR, ElbowL, WristR, WristL, HandR, HandL,
                ]
                .iter()
                .any(|&j| a.world(a[j]) != b.world(b[j]))
        })
    {
        return Err(EditIssue::Protected);
    }
    if preview.props != scene.props && constraints.objects {
        return Err(EditIssue::Protected);
    }
    Ok(SceneAdjustment {
        original: scene.clone(),
        preview,
        edit,
        preserved,
        unsupported,
    })
}
