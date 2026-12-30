use super::*;

const PRESETS: &[(BodyBase, &str)] = &[
    (
        BodyBase::Male,
        "男體|男体|男生|男人|男性|男子|男孩|男の人|男の子|man|men|male|boy|boys",
    ),
    (
        BodyBase::Female,
        "女體|女体|女生|女人|女性|女子|女孩|女の人|女の子|woman|women|female|girl|girls",
    ),
];

pub(super) fn pair(t: &Words) -> Option<usize> {
    let a = phrase(t, PRESETS[0].1)?;
    let b = phrase(t, PRESETS[1].1)?;
    Some(a.max(b))
}

pub(super) fn named_preset(t: &Words) -> Result<Option<BodyBase>, CompositionIssue> {
    one(t, PRESETS, CompositionIssue::Physique)
}

// Independent dimensions let a shared height combine with a per-figure build.
const HEIGHT: &[(f32, &str)] = &[
    (
        1.085,
        "高挑|高個子|身材高大|身材高|個子高|身高較高|身長が高い|背が高い|長身|tall",
    ),
    (
        0.88,
        "嬌小|娇小|矮小|矮個子|個子矮|身高較矮|小柄|背が低い|petite|short stature|short person",
    ),
];
const BUILD: &[(f32, &str)] = &[
    (
        0.82,
        "修長|纖細|纤细|纖瘦|瘦削|瘦|苗條|細身|痩せた|スリム|slim|thin person|thin man|thin woman|thin figure|slender",
    ),
    (
        1.19,
        "壯碩|壮硕|健壯|強壯|魁梧|結實|がっしり|筋肉質|muscular|stocky|strong build",
    ),
    (
        1.36,
        "胖|圓潤身材|豐滿|ふっくら|ぽっちゃり|plump|heavyset|plus-size",
    ),
];
const SHOULDERS: &[(f32, &str)] = &[
    (
        1.19,
        "肩膀較寬|肩膀很寬|肩膀寬|寬肩|肩寬|肩幅が広い|肩幅の広い|broad shoulders|broad-shouldered|wide shoulders",
    ),
    (0.85, "肩膀較窄|肩膀窄|窄肩|肩幅が狭い|narrow shoulders"),
];
const LEGS: &[(f32, &str)] = &[
    (
        1.15,
        "腿很長|腿較長|腿長|長腿|雙腿修長|脚が長い|足が長い|長い脚|long legs|long-legged",
    ),
    (
        0.88,
        "腿很短|腿較短|腿短|短腿|脚が短い|short legs|short-legged",
    ),
];

const BUST: &[(f32, &str)] = &[
    (0., "平胸|胸部平坦|胸部最小|胸を最小|胸が平ら|flat chest|flat-chested|minimum bust|가슴 최소"),
    (1., "巨乳|胸部最大|胸部非常豐滿|胸部非常丰满|胸を最大|バスト最大|maximum bust|fullest bust|가슴 최대"),
    (
        0.2,
        "胸部較小|胸部较小|胸部小一點|胸部小一点|胸部偏小|小胸|小さめの胸|胸を小さく|胸が小さい|バスト小さめ|small bust|smaller bust",
    ),
    (
        0.5,
        "胸部適中|胸部适中|胸部中等|標準胸部|标准胸部|標準の胸|標準のバスト|medium bust|average bust|default bust",
    ),
    (
        0.8,
        "胸部較大|胸部较大|胸部大一點|胸部大一点|胸部偏大|大胸|大きめの胸|胸を大きく|胸が大きい|バスト大きめ|large bust|larger bust",
    ),
];
pub(super) const BUST_KEYS: &str = "胸部大小|胸部|胸型|バスト|胸の大きさ|bust size|bust";
fn bust_value(t: &Words) -> Result<Option<f32>, CompositionIssue> {
    let mut value = one(t, BUST, CompositionIssue::Physique)?;
    for key in BUST_KEYS.split('|') {
        for (i, _) in t.match_indices(key) {
            if !boundary(t, i, key) {
                continue;
            }
            let mut tail = t[i + key.len()..].trim_start();
            for verb in [
                "調整為",
                "调整为",
                "調成",
                "调成",
                "改成",
                "設為",
                "设为",
                "改為",
                "改为",
                "to ",
                "at ",
                "為",
                "为",
                "を",
                "に",
                ":",
                "：",
                "=",
            ] {
                if let Some(rest) = tail.strip_prefix(verb) {
                    tail = rest.trim_start();
                    break;
                }
            }
            let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                continue;
            }
            let remaining = tail[digits..].trim_start();
            let Some(after) = remaining.strip_prefix(['%', '％']) else {
                continue;
            };
            let n = tail[..digits]
                .parse::<u8>()
                .map_err(|_| CompositionIssue::Physique)?;
            if n > 100 || value.is_some_and(|v| v != n as f32 / 100.) {
                return Err(CompositionIssue::Physique);
            }
            t.note(i, t.len() - after.len() - i);
            value = Some(n as f32 / 100.);
        }
    }
    Ok(value)
}
pub(super) fn exclude_traits(t: &mut String, exclusions: &mut Vec<String>) {
    bans(t, PRESETS, exclusions);
    for keys in [HEIGHT, BUILD, SHOULDERS, LEGS, BUST] {
        bans(t, keys, exclusions);
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Traits {
    preset: Option<BodyBase>,
    pub bust: Option<f32>,
    height: Option<f32>,
    build: Option<f32>,
    shoulders: Option<f32>,
    legs: Option<f32>,
}
// Only treat lengths as height when the input also names a figure or height.
fn height_cm(t: &Words, preset: Option<BodyBase>) -> Result<Option<f32>, CompositionIssue> {
    let mut result = None;
    for unit in ["cm", "公分", "厘米", "センチ", "센티미터", "센티"] {
        for (i, _) in t.match_indices(unit) {
            let before = t[..i].trim_end();
            let start = before
                .trim_end_matches(|c: char| c.is_ascii_digit() || c == '.')
                .len();
            let Ok(cm) = before[start..].parse::<f32>() else {
                continue;
            };
            if phrase(t, "身高|身長|height|tall|키가|키는|키").is_none() && preset.is_none()
            {
                continue;
            }
            if !(44.25..=708.).contains(&cm) || result.is_some_and(|other| other != cm) {
                return Err(CompositionIssue::Physique);
            }
            t.note(start, i + unit.len() - start);
            result = Some(cm);
        }
    }
    Ok(result.map(|cm| cm / 177.))
}
pub(super) fn parse(t: &Words) -> Result<Traits, CompositionIssue> {
    let read = |pairs: &[(f32, &str)]| one(t, pairs, CompositionIssue::Physique);
    let preset = named_preset(t)?;
    let traits = Traits {
        preset,
        bust: bust_value(t)?,
        height: height_cm(t, preset)?.or(read(HEIGHT)?),
        build: read(BUILD)?,
        shoulders: read(SHOULDERS)?,
        legs: read(LEGS)?,
    };
    if traits.preset == Some(BodyBase::Male) && traits.bust.is_some() {
        return Err(CompositionIssue::Physique);
    }
    if traits != Traits::default() {
        phrase(t, "她|他|身材|身形|體型|體態|體格|体格|体型|build|physique");
    }
    Ok(traits)
}

impl Traits {
    pub(super) fn merge(&mut self, rhs: Self) -> Result<(), CompositionIssue> {
        if let Some(shape) = rhs.preset {
            if self.preset.is_some_and(|old| old != shape) {
                return Err(CompositionIssue::Physique);
            }
            self.preset = Some(shape);
        }
        for (field, value) in [
            (&mut self.height, rhs.height),
            (&mut self.build, rhs.build),
            (&mut self.shoulders, rhs.shoulders),
            (&mut self.legs, rhs.legs),
            (&mut self.bust, rhs.bust),
        ] {
            if let Some(v) = value {
                if field.is_some_and(|prev| prev != v) {
                    return Err(CompositionIssue::Physique);
                }
                *field = Some(v);
            }
        }
        if self.preset == Some(BodyBase::Male) && self.bust.is_some() {
            return Err(CompositionIssue::Physique);
        }
        Ok(())
    }
    pub(super) fn apply(self, f: &mut Figure) {
        if let Some(height) = self.height {
            if f.pose == Pose::Sit {
                f.position.y += f[Joint::Pelvis].y * (f.scale - height);
            }
            f.scale = height;
        }
        if let Some(build) = self.build {
            f.build = build
        }
        if let Some(bust) = self.bust {
            f.bust = bust;
        }
        if let Some(base) = self.preset {
            f.base = base;
        }
        let mut shape = self
            .preset
            .map(BodyBase::shape)
            .unwrap_or_else(|| f.shape());
        if let Some(width) = self.shoulders {
            shape.shoulders = width
        }
        if let Some(length) = self.legs {
            shape.legs = length
        }
        f.set_shape(shape);
    }
    pub(super) fn shape_edit(self, old: &Figure) -> Result<Option<BodyShape>, EditIssue> {
        let mut shape = old.shape();
        if let Some(base) = self.preset.filter(|base| *base != old.base) {
            if self.shoulders.is_some() || self.legs.is_some() {
                return Err(EditIssue::Ambiguous);
            }
            shape = base.shape();
        }
        if let Some(v) = self.shoulders {
            shape.shoulders = v;
        }
        if let Some(v) = self.legs {
            shape.legs = v;
        }
        Ok((shape != old.shape()).then_some(shape))
    }
}
