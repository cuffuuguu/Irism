//! Decode constraints in source order, then assemble the shared stage and
//! distinct alternatives. Record unknown spans only after all stages run.
use super::*;
use framing::Framing;
use lighting::Lighting;
use staging::Cues;

pub(super) fn interpret_expanded(
    original: &str,
    expanded: &str,
) -> Result<Interpretation, CompositionIssue> {
    let mut t = expanded
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("完全正面", "正面平視")
        .replace("鏡頭從後方拍", "背面")
        .replace("從後方拍", "背面")
        .replace("從後方看", "背面")
        .replace("後面拍攝", "背面")
        .replace("從地面往上拍", "貼地仰拍")
        .replace("看月亮", "看著月光")
        .replace("仰望月亮", "看著月光")
        .replace("正面打光", "順光")
        .replace("正面光", "順光")
        .replace("後ろからの光", "逆光")
        .replace("light from behind", "backlight")
        .replace("from above lighting", "top light");
    for (j, ch) in "０１２３４５６７８９".chars().enumerate() {
        t = t.replace(ch, &j.to_string())
    }
    let mut exclusions = Vec::<String>::new();
    let mut dry = false;
    for word in [
        "不要下雨",
        "下雨なし",
        "沒有下雨",
        "雨が降っていない",
        "不下雨",
        "無雨",
        "沒有雨",
        "雨なし",
        "雨が降らない",
        "dry weather",
    ] {
        if t.contains(word) {
            dry = true;
            t = t.replace(word, " ");
            exclusions.push(word.into())
        }
    }
    let no_knock = exclude(&mut t, KNOCK, &mut exclusions);
    let no_turn = exclude(&mut t, TURN, &mut exclusions);
    let no_lean = exclude(&mut t, LEAN_WALL, &mut exclusions);
    let dry = exclude(
        &mut t,
        "雨|下雨|rain|raining|rainy|drizzle|downpour",
        &mut exclusions,
    ) || dry;
    for phrases in [
        interaction::HANDS,
        interaction::TALK,
        interaction::BACK,
        interaction::SHOULDER,
        blocking::DIVERGE,
    ] {
        exclude(&mut t, phrases, &mut exclusions);
    }
    // NEAR can share the action verb with a pose. A negative spacing cue
    // should leave the verb available for casting and pose recognition.
    let avoid_near = exclude(
        &mut t,
        "靠近|緊挨|紧挨|靠在一起|close together|close to each other|寄り添う",
        &mut exclusions,
    );
    let no_roll = direction::Direction::exclusions(&mut t, &mut exclusions);
    let no_key = bans(&mut t, KEY_ALIASES, &mut exclusions);
    let no_env = bans(&mut t, ENV, &mut exclusions);
    let no_yaw = bans(&mut t, YAW, &mut exclusions);
    let no_pitch = bans(&mut t, PITCH, &mut exclusions);
    let no_framing = bans(&mut t, FRAMING, &mut exclusions);
    let no_warmth = bans(&mut t, WARMTH, &mut exclusions);
    let no_moods = bans(&mut t, semantic::MOODS, &mut exclusions);
    let banned_poses = bans(&mut t, POSES, &mut exclusions);
    let mut banned_gestures = bans(&mut t, GESTURES, &mut exclusions);
    if exclude(&mut t, "揮手|手を振|wave|waves|waving", &mut exclusions) {
        banned_gestures.extend([Gesture3::Wave, Gesture3::WaveLeft])
    }
    dress::exclude_clothes(&mut t, &mut exclusions);
    physique::exclude_traits(&mut t, &mut exclusions);
    let excluded = bans(&mut t, PROPS, &mut exclusions);
    let no_down = exclude(&mut t, actors::DOWN, &mut exclusions);
    let no_up = exclude(&mut t, actors::UP, &mut exclusions);
    let (mut moods, estimated_mood, literal) = semantic::classify(&Words::new(t));
    let t = Words::new(literal);
    terms(&t, semantic::MOODS);
    let has = |group: &str| phrase(&t, group).is_some();
    let mut direction = direction::Direction::read(&t, no_roll);
    let walking =
        side_by_side_walk(original) && !direction.fight && !direction.cabin && !direction.shoulder;
    if walking {
        walking::mark(&t);
        if has(walking::SCHOOL)
            && !has("室內|室内|教室|屋內|indoors|classroom|教室|실내")
            && !exclusions
                .iter()
                .any(|s| s.contains("街") || s.contains("street"))
        {
            direction.street = true;
        }
    }
    let rain = has("雨|rain|rainy|raining|downpour|drizzle|drizzling|rainstorm");
    if dry && rain {
        return Err(CompositionIssue::Weather);
    }
    let env = allowed(
        one(&t, ENV, CompositionIssue::Time)?,
        &no_env,
        &Environment::ALL,
        CompositionIssue::Time,
    )?;
    let forest = has("林蔭|森林|樹蔭|木陰|森|forest|woods");
    let overcast = has("陰天|曇り|曇天|overcast|cloudy");
    let mut environment = env.unwrap_or(if forest {
        Environment::Forest
    } else if rain || overcast {
        Environment::Overcast
    } else {
        Environment::Studio
    });
    if no_env.contains(&environment) {
        environment = Environment::Overcast
    }

    moods.retain(|m| !no_moods.contains(m));
    if (no_down && has(actors::DOWN)) || (no_up && has(actors::UP)) {
        return Err(CompositionIssue::Pose);
    }
    let mut contact = interaction::choose(&t)?;
    if walking && contact == Some(interaction::Interaction::Talk) {
        contact = None;
    }
    if direction.shoulder && contact.is_none() {
        contact = Some(interaction::Interaction::Talk);
    }
    let mut cast = actors::cast(&t)?;
    if (walking || direction.fight || contact.is_some()) && cast.count.is_none() {
        cast.count = Some(2);
        cast.actors.resize(2, actors::Actor::default());
    }
    let count = cast.count;
    if direction.fight && count != Some(2) || direction.shoulder && count.unwrap_or(1) < 2 {
        return Err(CompositionIssue::Count);
    }
    if direction.moon && env.is_none() {
        environment = Environment::Night;
    }
    let mut poses = terms(&t, POSES);
    if walking && poses.is_empty() {
        poses.push(Pose::Walk);
    }
    if direction.cabin && !poses.is_empty() && !poses.contains(&Pose::Sit) {
        return Err(CompositionIssue::Pose);
    }
    let mut gestures = actors::gestures(&t);
    let looking_back = has(TURN);
    let knocking = has(KNOCK);
    let leaning_wall = has(LEAN_WALL);
    if looking_back && no_turn || leaning_wall && no_lean {
        return Err(CompositionIssue::Pose);
    }
    if knocking && no_knock {
        return Err(CompositionIssue::Gesture);
    }
    if leaning_wall {
        if has("leaning against a wall|leaning against the wall") {
            poses.retain(|p| *p != Pose::Lean)
        }
        if poses.is_empty() && !banned_poses.contains(&Pose::Balance) {
            poses.push(Pose::Balance)
        }
    }
    if knocking {
        has("猶豫|要不要|ためらう|迷う|hesitating|whether to|hesitates to");
        if !gestures.contains(&Gesture3::Point) {
            gestures.push(Gesture3::Point)
        }
    }
    has("地上|地面|地べた|on the ground|歩|跑步|低頭等");
    let props = terms(&t, PROPS);
    let waiting =
        has("末班車|末班公車|末班|等車|等待|終バス|最終バス|待つ|待って|waiting|last bus");
    let n = count.unwrap_or(1);
    if banned_poses.iter().any(|x| poses.contains(x)) {
        return Err(CompositionIssue::Pose);
    }
    if banned_gestures.iter().any(|x| gestures.contains(x)) {
        return Err(CompositionIssue::Gesture);
    }
    if poses.len() > n {
        return Err(CompositionIssue::Pose);
    }
    if gestures.len() > n {
        return Err(CompositionIssue::Gesture);
    }
    if props.iter().any(|kind| excluded.contains(kind)) {
        return Err(CompositionIssue::Gesture);
    }
    if gestures.contains(&Gesture3::Cup) && excluded.contains(&PropKind::Cup)
        || gestures.contains(&Gesture3::Umbrella) && excluded.contains(&PropKind::Umbrella)
        || gestures.contains(&Gesture3::Read) && excluded.contains(&PropKind::Book)
    {
        return Err(CompositionIssue::Gesture);
    }

    let lens = Framing::read(&t, direction, no_yaw, no_pitch, no_framing)?;
    let light = Lighting::read(&t, environment, no_key, no_warmth)?;
    let mono = has("黑白|灰階|單色|モノクロ|グレー|black and white|monochrome|grayscale");
    let grid = has(direction::GRID);
    let marks = has("結構線|輔助線|アタリ|construction lines|guidelines");
    let generic_actor = has(
        "少女|少年|女孩|男孩|女性|男性|女人|男人|女の子|男の子|girl|girls|boy|boys|woman|man|young woman|young man",
    );
    let vague = has(
        "要不要|大概|可能|也許|或許|隨意|不確定|かもしれない|たぶん|maybe|perhaps|possibly|not sure",
    );
    let actor = generic_actor
        || has(
            "人|角色|人形|人物|マネキン|男性|女性|person|figure|mannequin|man|woman|adult|model|someone|somebody",
        );
    if count.is_none()
        && poses.is_empty()
        && gestures.is_empty()
        && props.is_empty()
        && !rain
        && !waiting
        && !looking_back
        && env.is_none()
        && !forest
        && !overcast
        && lens.yaw.is_none()
        && lens.pitch.is_none()
        && lens.framing.is_none()
        && light.key.is_none()
        && light.warmth.is_none()
        && !mono
        && !grid
        && !marks
        && !actor
        && !direction.known()
        && !cast.actors.iter().any(|a| a.garment.is_some())
        && !cast
            .actors
            .iter()
            .any(|a| a.appearance != appearance::Appearance::default())
        && !cast
            .actors
            .iter()
            .any(|a| a.physique != physique::Traits::default())
        && !has(actors::DOWN)
        && !has(actors::UP)
        && exclusions.is_empty()
        && moods.is_empty()
    {
        return Err(CompositionIssue::Unknown);
    }
    let base = Scene {
        description: original.into(),
        figures: Vec::new(),
        environment,
        rain,
        grid,
        construction: marks,
        monochrome: mono,
        ..Scene::default()
    };

    let cues = Cues {
        cast: &cast,
        poses: &poses,
        gestures: &gestures,
        banned_poses: &banned_poses,
        banned_gestures: &banned_gestures,
        direction,
        contact,
        no_up,
        waiting,
        leaning_wall,
        looking_back,
        knocking,
    };
    let near = !avoid_near
        && n > 1
        && contact.is_none()
        && !direction.fight
        && !direction.cabin
        && !direction.shoulder
        && has(blocking::NEAR);
    let diverge = n > 1 && has(blocking::DIVERGE);
    if diverge
        && (has("對視|对视|見つめ合|looking at each other|互相看著|互相看着") || direction.moon)
    {
        return Err(CompositionIssue::Pose);
    }
    let mut layout = cues.arrange(base, &t, props.contains(&PropKind::Shelter))?;
    if near && !walking {
        layout.spread = blocking::place_row(&mut layout.base.figures, true);
    }
    if diverge {
        blocking::fan_out(&mut layout.base.figures);
    }
    let mut options = Vec::new();
    for i in 0..3 {
        let mut s = layout.base.clone();
        s.camera = lens.camera(&layout, i);
        light.apply(&mut s, &layout, &moods, i);
        if !options.contains(&s) {
            options.push(s)
        }
    }
    Ok(Interpretation {
        scenes: options,
        unsupported: t.remaining(),
        exclusions,
        moods,
        free_direction: lens.yaw.is_none() && !direction.shoulder,
        free_elevation: lens.pitch.is_none()
            && !direction.low
            && !direction.bird
            && !direction.shoulder,
        free_distance: lens.free.distance,
        free_roll: lens.free.roll,
        inferred: Vec::new(),
        meanings: Vec::new(),
        plan: explore::Plan {
            actors: layout.flexibility,
            poses: banned_poses,
            gestures: banned_gestures,
            framing: direction,
            relational: contact.is_some() || near,
            free_staging: !cast.scoped
                && direction.varied
                && contact.is_none()
                && !waiting
                && !leaning_wall
                && !looking_back
                && poses.is_empty()
                && gestures.is_empty()
                && !cast
                    .actors
                    .iter()
                    .any(|a| a.yaw != 0 || a.depth != 0 || a.tilt.is_some()),
        },
        free_light: light.key.is_none(),
        free_warmth: light.warmth.is_none() && environment != Environment::Sunset,
        default_pose: poses.is_empty()
            && n > 0
            && !direction.fight
            && !gestures.contains(&Gesture3::DrawCut),
        generic_actor,
        estimated_mood,
        leaning_wall,
        looking_back,
        knocking,
        uncertain: vague
            || knocking
            || (n > 1 && (looking_back || leaning_wall))
            || cast.uncertain
            || (n > 1 && !cast.scoped && (poses.len() > 1 || gestures.len() > 1))
            || (cast.scoped && !poses.is_empty() && cast.actors.iter().any(|a| a.pose.is_none())),
        default_count: count.is_none(),
        waiting,
    })
}
