//! Resolve the two pieces independently. When editing, an omitted piece
//! inherits both its pattern and its tailoring from the selected figure.
use super::*;

const LONG: &str = "長袖|长袖|long sleeves|long sleeve|long-sleeve|long sleeved|long-sleeved";
const SHORT: &str = "短袖|半袖|short sleeves|short sleeve|short-sleeve|short sleeved|short-sleeved";
const TEE: &str = "t恤|體恤衫|体恤衫|tee|tees";
const SHIRT: &str =
    "襯衫|衬衫|シャツ|ブラウス|ワイシャツ|shirt|shirts|blouse|button-up|button-down";
const TOP: &str = "上衣|トップス|sleeved top|sleeve top";
const SKIRT: &str = "百褶裙|裙子|短裙|長裙|长裙|半身裙|スカート|skirt|skirts|miniskirt";
const PLEATED: &str = "百褶裙";
const PANTS: &str = "褲子|裤子|長褲|短褲|長ズボン|半ズボン|短パン|ズボン|パンツ|トラウザーズ|trousers|pants|shorts|slacks";
const SHORT_BOTTOM: &str = "短百褶裙|短裙|ミニスカート|ショートスカート|短いスカート|short skirt|mini skirt|miniskirt|短褲|半ズボン|短パン|ショートパンツ|ハーフパンツ|short pants|short trousers|shorts";
const LONG_BOTTOM: &str = "長百褶裙|長裙|长裙|ロングスカート|長いスカート|long skirt|maxi skirt|長褲|長ズボン|ロングパンツ|長いズボン|long pants|long trousers|full-length trousers|full-length pants";
const DRESS: &str = "洋裝|洋装|連衣裙|连衣裙|連身裙|ワンピース|ドレス|dress|dresses";
const CAPE: &str = "披風|披风|斗篷|マント|ケープ|cape|cloak";

pub(super) fn normalize_outfit(input: String) -> String {
    let mut text = input
        .to_lowercase()
        .replace('ｔ', "t")
        .replace(['‐', '‑', '–'], "-");
    // Whitespace is otherwise normalized later by the scene parser.
    text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for (aliases, canonical) in [
        // Recognize individual pieces, leaving outfit names to user assets.
        (
            "百褶短裙|短款百褶裙|ミニプリーツスカート|ショートプリーツスカート|短いプリーツスカート|プリーツミニスカート|short pleated skirts|short pleated skirt|pleated mini skirt|pleated miniskirt|mini pleated skirt",
            "短百褶裙",
        ),
        (
            "长百褶裙|百褶長裙|百褶长裙|長款百褶裙|长款百褶裙|ロングプリーツスカート|長いプリーツスカート|プリーツロングスカート|long pleated skirts|long pleated skirt|pleated maxi skirt|maxi pleated skirt",
            "長百褶裙",
        ),
        // Korean standalone skirt names were already normalized by languages.
        (
            "プリーツスカート|pleated skirts|pleated skirt|百摺裙|百折裙|플리츠 裙子|주름 裙子|플리츠스커트|플리츠치마|주름치마|주름스커트",
            PLEATED,
        ),
        ("짧은 百褶裙|미니 百褶裙|짧은百褶裙|미니百褶裙", "短百褶裙"),
        ("긴 百褶裙|롱 百褶裙|긴百褶裙|롱百褶裙", "長百褶裙"),
        (
            "t-shirt衫|t-shirts|t shirts|tshirts|t-shirt|t shirt|tshirt|tee shirt|t シャツ|tシャツ|t 恤衫|t恤衫|t 恤",
            "t恤",
        ),
        ("dress shirt|button-down shirt|button-up shirt", "shirt"),
        ("slim fit|slim-fit", "fitted"),
    ] {
        for alias in aliases.split('|') {
            let positions: Vec<_> = text
                .match_indices(alias)
                .filter_map(|(i, _)| boundary(&text, i, alias).then_some(i))
                .collect();
            for i in positions.into_iter().rev() {
                text.replace_range(i..i + alias.len(), canonical);
            }
        }
    }
    text
}

pub(super) fn exclude_clothes(t: &mut String, exclusions: &mut Vec<String>) {
    exclude(
        t,
        "長袖上衣|短袖上衣|長袖洋裝|短袖洋裝|長袖シャツ|半袖シャツ|長袖襯衫|短袖襯衫|長袖t恤|短袖t恤|long-sleeved shirt|short-sleeved shirt|long-sleeved dress|short-sleeved dress|long-sleeved t恤|short-sleeved t恤",
        exclusions,
    );
    for aliases in [
        DRESS,
        SHORT_BOTTOM,
        LONG_BOTTOM,
        SKIRT,
        PANTS,
        TEE,
        SHIRT,
        TOP,
        CAPE,
        LONG,
        SHORT,
    ] {
        exclude(t, aliases, exclusions);
    }
}

pub(super) fn describe(g: Garment, l: Lang) -> String {
    let (top, bottom, cape) = g.pieces();
    if cape {
        return g.kind.name(l).into();
    }
    let mut names = Vec::new();
    let label = |zh: &'static str,
                 hans: &'static str,
                 ja: &'static str,
                 en: &'static str,
                 ko: &'static str| match l {
        Lang::Zh => zh,
        Lang::ZhHans => hans,
        Lang::Ja => ja,
        Lang::En => en,
        Lang::Ko => ko,
    };
    if top != GarmentKind::Off {
        names.push(match (top, g.cut.sleeve_length) {
            (GarmentKind::ShortSleeve, v) if v >= 0.95 => label(
                "長袖 T 恤",
                "长袖 T 恤",
                "長袖Tシャツ",
                "Long-sleeve T-shirt",
                "긴팔 티셔츠",
            ),
            (GarmentKind::LongSleeve, v) if v <= -0.95 => label(
                "短袖襯衫",
                "短袖衬衫",
                "半袖シャツ",
                "Short-sleeve shirt",
                "반팔 셔츠",
            ),
            (GarmentKind::LongSleeve, _) => label("襯衫", "衬衫", "シャツ", "Shirt", "셔츠"),
            (GarmentKind::ShortSleeve, _) => label("T 恤", "T 恤", "Tシャツ", "T-shirt", "티셔츠"),
            _ => top.name(l),
        });
    }
    match (bottom, g.short_bottom()) {
        (Bottom::Skirt, true) if g.pleats > 0 => names.push(label(
            "短百褶裙",
            "短百褶裙",
            "ミニプリーツスカート",
            "Short pleated skirt",
            "짧은 주름치마",
        )),
        (Bottom::Skirt, false) if g.pleats > 0 => names.push(label(
            "長百褶裙",
            "长百褶裙",
            "ロングプリーツスカート",
            "Long pleated skirt",
            "긴 주름치마",
        )),
        (Bottom::Skirt, true) => names.push(label(
            "短裙",
            "短裙",
            "ミニスカート",
            "Short skirt",
            "짧은 치마",
        )),
        (Bottom::Skirt, false) => names.push(label(
            "長裙",
            "长裙",
            "ロングスカート",
            "Long skirt",
            "긴 치마",
        )),
        (Bottom::Trousers, true) => {
            names.push(label("短褲", "短裤", "ショートパンツ", "Shorts", "반바지"))
        }
        (Bottom::Trousers, false) => {
            names.push(label("長褲", "长裤", "長ズボン", "Trousers", "긴 바지"))
        }
        _ => (),
    }
    names.join(" + ")
}

pub(super) fn parse(t: &Words) -> Result<Option<Garment>, CompositionIssue> {
    parse_on(t, Garment::default())
}

pub(super) fn parse_on(t: &Words, old: Garment) -> Result<Option<Garment>, CompositionIssue> {
    use GarmentKind::*;
    let has = |keys| phrase(t, keys).is_some();
    let sleeve = one(
        t,
        &[(true, LONG), (false, SHORT)],
        CompositionIssue::Garment,
    )?;
    let style = one(
        t,
        &[(ShortSleeve, TEE), (LongSleeve, SHIRT)],
        CompositionIssue::Garment,
    )?;
    let pleated = has(PLEATED);
    let top = has(TOP) || style.is_some();
    let bottom = one(
        t,
        &[(Bottom::Skirt, SKIRT), (Bottom::Trousers, PANTS)],
        CompositionIssue::Garment,
    )?;
    let short = one(
        t,
        &[(true, SHORT_BOTTOM), (false, LONG_BOTTOM)],
        CompositionIssue::Garment,
    )?;
    let dress = has(DRESS);
    let cape = has(CAPE);
    if !dress && !cape && !top && sleeve.is_none() && bottom.is_none() {
        return Ok(None);
    }
    if (dress || cape) && (top || bottom.is_some()) || cape && (dress || sleeve.is_some()) {
        return Err(CompositionIssue::Garment);
    }
    has(
        "她|他|穿著|穿着|穿上|穿|身著|着た|着て|着る|履く|履いて|はいて|wearing|wears|wear|布料|布地|生地|fabric|cloth|而|又|搭配|配上|搭|配|加上|加|セット|合わせて|合わせた|paired with",
    );
    let mut g = if dress || cape {
        let kind = if cape {
            Cape
        } else if sleeve == Some(true) {
            LongDress
        } else {
            ShortDress
        };
        let mut g = old.with_clothes(kind, Bottom::Off, false);
        g.pleats = 0;
        if let Some(v) = one(
            t,
            &[
                (0.92, "長洋裝|長披風|long dress|long cape"),
                (0.2, "短洋裝|短披風|short dress|short cape"),
            ],
            CompositionIssue::Garment,
        )? {
            g.length = v;
        }
        g
    } else {
        let (prior, lower, cloak) = old.pieces();
        let single = cloak || matches!(prior, LongDress | ShortDress);
        let change_top = top || sleeve.is_some();
        let upper = if change_top {
            style.unwrap_or(if sleeve == Some(true) {
                LongSleeve
            } else {
                ShortSleeve
            })
        } else if single {
            Off
        } else {
            prior
        };
        let lower = bottom.unwrap_or(if single { Bottom::Off } else { lower });
        let short = short.unwrap_or(
            (bottom.is_none() || pleated && lower == old.pieces().1)
                && !single
                && old.short_bottom(),
        );
        let mut g = old.with_clothes(upper, lower, short);
        if bottom.is_some() {
            g.pleats = if pleated { 16 } else { 0 };
        }
        if change_top && (upper != prior || sleeve.is_some()) {
            g.cut.sleeve_length = match (upper, sleeve) {
                (ShortSleeve, Some(true)) => 1.,
                (LongSleeve, Some(false)) => -1.,
                _ => 0.,
            };
        }
        g
    };
    fabric(t, &mut g)?;
    Ok(Some(g))
}

pub(super) fn fabric(t: &Words, g: &mut Garment) -> Result<bool, CompositionIssue> {
    let fit = one(
        t,
        &[
            (
                0.85,
                "寬鬆|宽松|ゆったり|だぶだぶ|オーバーサイズ|loose|baggy|oversized|relaxed fit",
            ),
            (
                0.12,
                "貼身|紧身|緊身|ぴったり|タイト|tight|skinny|skin-tight",
            ),
            (0.32, "合身|ジャストサイズ|フィット|fitted|regular fit"),
        ],
        CompositionIssue::Garment,
    )?;
    if let Some(v) = fit {
        g.looseness = v;
    }
    let stiffness = one(
        t,
        &[
            (
                0.15,
                "柔軟|柔软|柔らかい|柔らかく|やわらかい|軟一點|軟布|柔らかくして|soft t恤|soft shorts|soft pants|soft trousers|soft fabric|soft cloth|soft shirt|soft cape|soft skirt|soft dress|softer|soft and thick|soft and thin|thick and soft|thin and soft|soft long-sleeved|soft long sleeve|soft short-sleeved",
            ),
            (
                0.85,
                "硬挺|挺括|硬一點|硬い|硬く|かたい|stiff|stiffer|rigid",
            ),
        ],
        CompositionIssue::Garment,
    )?;
    let thickness = one(
        t,
        &[
            (
                0.83,
                "厚實|厚重|厚一點|厚手|厚い|厚く|厚|thick|thicker|heavy fabric|heavyweight",
            ),
            (
                0.05,
                "輕薄|薄一點|薄手|薄い|薄く|薄|lightweight|thinner|thin t恤|thin shorts|thin pants|thin trousers|thin fabric|thin cloth|thin shirt|thin dress|thin cape|thin skirt|thin and stiff|thin and soft",
            ),
        ],
        CompositionIssue::Garment,
    )?;
    if let Some(v) = stiffness {
        g.stiffness = v;
    }
    if let Some(v) = thickness {
        g.thickness = v;
    }
    Ok(fit.is_some() || stiffness.is_some() || thickness.is_some())
}
