//! Clothing is edited per figure. Each picker changes one piece, leaving
//! the fabric and the other piece's measurements intact.
use super::*;
use std::io::Read;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    #[default]
    Fabric,
    Top,
    Sleeve,
    Lower,
}
const TOPS: [GarmentKind; 3] = [
    GarmentKind::Off,
    GarmentKind::ShortSleeve,
    GarmentKind::LongSleeve,
];
const BOTTOMS: [(Bottom, bool); 5] = [
    (Bottom::Off, false),
    (Bottom::Skirt, false),
    (Bottom::Skirt, true),
    (Bottom::Trousers, false),
    (Bottom::Trousers, true),
];
const KEYS: [&str; GarmentCut::LEN] = [
    "cut_neck",
    "cut_shoulder",
    "cut_sleeve_length",
    "cut_sleeve_width",
    "cut_cuff",
    "cut_waist",
    "cut_top_length",
    "cut_hem",
    "cut_lower_length",
    "cut_flare",
    "cut_leg_width",
];
const RESET: [&str; GarmentCut::LEN] = [
    "zero_neck",
    "zero_shoulder",
    "zero_sleeve_length",
    "zero_sleeve_width",
    "zero_cuff",
    "zero_waist",
    "zero_top_length",
    "zero_hem",
    "zero_lower_length",
    "zero_flare",
    "zero_leg_width",
];
pub(super) fn index(key: &str) -> Option<usize> {
    KEYS.iter().position(|&k| k == key)
}
pub(super) fn reset_index(key: &str) -> Option<usize> {
    RESET.iter().position(|&k| k == key)
}
pub(super) fn title(i: usize, l: Lang) -> &'static str {
    match i {
        0 => l.text("領口", "襟ぐり", "Neckline"),
        1 => l.text("肩寬", "肩幅", "Shoulders"),
        2 => l.text("袖長", "袖丈", "Sleeve length"),
        3 => l.text("袖寬", "袖幅", "Sleeve width"),
        4 => l.text("袖口", "袖口", "Cuff"),
        5 => l.text("腰圍", "ウエスト", "Waist"),
        6 => l.text("衣長", "着丈", "Shirt length"),
        7 => l.text("下襬", "裾", "Hem"),
        8 => l.text("褲裙長度", "ボトム丈", "Lower length"),
        9 => l.text("展開幅度", "裾の広がり", "Flare"),
        10 => l.text("褲管寬", "パンツ幅", "Leg width"),
        _ => unreachable!(),
    }
}
fn top_name(top: GarmentKind, l: Lang) -> &'static str {
    match top {
        GarmentKind::Off => l.text("無上衣", "トップスなし", "No top"),
        GarmentKind::ShortSleeve => l.text("T 恤", "Tシャツ", "T-shirt"),
        GarmentKind::LongSleeve => l.text("襯衫", "シャツ", "Shirt"),
        _ => top.name(l),
    }
}
fn bottom_name((bottom, short): (Bottom, bool), l: Lang) -> &'static str {
    match (bottom, short) {
        (Bottom::Off, _) => l.text("無下身", "ボトムなし", "No bottom"),
        (Bottom::Skirt, false) => l.text("長裙", "ロングスカート", "Long skirt"),
        (Bottom::Skirt, true) => l.text("短裙", "ミニスカート", "Short skirt"),
        (Bottom::Trousers, false) => l.text("長褲", "ロングパンツ", "Trousers"),
        (Bottom::Trousers, true) => l.text("短褲", "ショートパンツ", "Shorts"),
    }
}
fn dress(top: GarmentKind) -> bool {
    matches!(top, GarmentKind::ShortDress | GarmentKind::LongDress)
}
pub(super) fn available(g: Garment, i: usize) -> bool {
    let (top, bottom, _) = g.pieces();
    let upper = top != GarmentKind::Off;
    let lower = bottom != Bottom::Off || dress(top);
    match i {
        0..=4 => upper,
        5 => upper || lower,
        6 => upper && !dress(top),
        7 => upper,
        8 | 9 => lower,
        10 => bottom == Bottom::Trousers,
        _ => false,
    }
}
pub(super) fn fabric_default(mut g: Garment) -> Garment {
    let baseline = Garment::default();
    g.looseness = baseline.looseness;
    g.length = baseline.length;
    g.thickness = baseline.thickness;
    g.stiffness = baseline.stiffness;
    g.wind = baseline.wind;
    g
}
pub(super) unsafe fn select(h: HWND, l: Lang, g: Garment, upper: bool) -> Option<Garment> {
    let (top, bottom, _) = g.pieces();
    if upper {
        let current = TOPS.iter().position(|&k| k == top).unwrap_or(usize::MAX);
        let i = actions::select_item(h, TOPS.map(|k| top_name(k, l)), current)?;
        choose(g, true, i)
    } else if !dress(top) {
        let current = BOTTOMS
            .iter()
            .position(|&(b, s)| b == bottom && (b == Bottom::Off || s == g.short_bottom()))
            .unwrap_or(usize::MAX);
        let i = actions::select_item(h, BOTTOMS.map(|b| bottom_name(b, l)), current)?;
        choose(g, false, i)
    } else {
        None
    }
}
pub(super) fn choose(g: Garment, upper: bool, index: usize) -> Option<Garment> {
    let (top, bottom, _) = g.pieces();
    if upper {
        Some(g.with_clothes(*TOPS.get(index)?, bottom, g.short_bottom()))
    } else if !dress(top) {
        let &(bottom, short) = BOTTOMS.get(index)?;
        let mut selected = g.with_clothes(top, bottom, short);
        selected.pleats = 0;
        Some(selected)
    } else {
        None
    }
}

pub(super) fn panel(p: &mut Panel, a: &App, s: &Scene, editable: bool) {
    let o = &a.observer;
    let l = a.work.lang();
    let h = p.h;
    let fig = s.figures.get(o.figure);
    let g = fig.map_or_else(Garment::default, |f| f.garment);
    let (top, bottom, cape) = g.pieces();
    let can = editable && !s.locks.pose && fig.is_some();
    let dressed = can && (top != GarmentKind::Off || bottom != Bottom::Off || cape);
    let group = o.pattern;
    let shirt = if cape {
        GarmentKind::Cape.name(l)
    } else {
        top_name(top, l)
    };
    let lower = if dress(top) {
        l.text("洋裝裙襬", "ワンピース裾", "Dress skirt").to_owned()
    } else {
        format!("{} ▾", bottom_name((bottom, g.short_bottom()), l))
    };
    p.view.bottom -= 60;
    p.row(
        h - 184,
        &[
            (
                "actor",
                &format!(
                    "{} {} / {} ▾",
                    l.text("人偶", "人形", "Figure"),
                    if fig.is_some() { o.figure + 1 } else { 0 },
                    s.figures.len()
                ),
                false,
                !s.figures.is_empty(),
            ),
            (
                "outfit",
                &format!("{shirt} ▾"),
                top != GarmentKind::Off,
                can,
            ),
            ("bottom", &lower, bottom != Bottom::Off, can && !dress(top)),
        ],
    );
    p.row(
        h - 154,
        &[
            (
                "fabric",
                l.text("布料", "生地", "Fabric"),
                group == Group::Fabric,
                true,
            ),
            (
                "cut_top",
                l.text("上衣紙樣", "身頃", "Top pattern"),
                group == Group::Top,
                true,
            ),
            (
                "cut_sleeves",
                l.text("袖子紙樣", "袖", "Sleeves"),
                group == Group::Sleeve,
                true,
            ),
            (
                "cut_lower",
                l.text("腰與下身", "腰とボトム", "Waist & legs"),
                group == Group::Lower,
                true,
            ),
        ],
    );
    if group == Group::Fabric {
        p.row(
            h - 124,
            &[
                (
                    "looseness",
                    &format!(
                        "{} {:.0}%",
                        l.text("寬鬆度", "ゆとり", "Looseness"),
                        g.looseness * 100.
                    ),
                    false,
                    dressed,
                ),
                (
                    "hem",
                    &format!("{} {:.0}%", l.text("長度", "丈", "Length"), g.length * 100.),
                    false,
                    dressed,
                ),
                (
                    "wind",
                    &format!("{} {:+.0}%", l.text("側風", "横風", "Wind"), g.wind * 100.),
                    false,
                    dressed,
                ),
            ],
        );
        p.row(
            h - 94,
            &[
                (
                    "thickness",
                    &format!(
                        "{} {:.0}%",
                        l.text("厚度", "厚さ", "Thickness"),
                        g.thickness * 100.
                    ),
                    false,
                    dressed,
                ),
                (
                    "stiffness",
                    &format!(
                        "{} {:.0}%",
                        l.text("硬度", "硬さ", "Stiffness"),
                        g.stiffness * 100.
                    ),
                    false,
                    dressed,
                ),
                (
                    "fabric_reset",
                    l.text("重設布料", "布をリセット", "Reset fabric"),
                    false,
                    dressed && fabric_default(g) != g,
                ),
            ],
        );
    } else {
        let indices: &[usize] = match group {
            Group::Top => &[0, 1, 6, 7],
            Group::Sleeve => &[2, 3, 4],
            Group::Lower => &[5, 8, 9, 10],
            Group::Fabric => unreachable!(),
        };
        for (row, items) in indices.chunks(2).enumerate() {
            let labels: Vec<_> = items
                .iter()
                .map(|&i| format!("{} {:+.0}", title(i, l), g.cut[i] * 100.))
                .collect();
            let sliders: Vec<_> = items
                .iter()
                .zip(&labels)
                .map(|(&i, text)| (KEYS[i], text.as_str(), false, can && available(g, i)))
                .collect();
            p.row(h - 124 + row as i32 * 30, &sliders);
            for &i in items {
                p.reset_button(KEYS[i], RESET[i], g.cut[i] != 0.);
            }
        }
    }
    p.row(
        h - 64,
        &[
            (
                "cut_reset",
                l.text("重設全部紙樣", "型紙をリセット", "Reset all cuts"),
                false,
                can && g.cut != GarmentCut::default(),
            ),
            (
                "outfit_load",
                l.text("匯入衣著…", "衣装を読込…", "Import outfit…"),
                false,
                can,
            ),
            (
                "outfit_save",
                l.text("匯出衣著…", "衣装を保存…", "Export outfit…"),
                false,
                fig.is_some(),
            ),
            (
                "lockpose",
                if p.w < 600 {
                    l.text("鎖姿勢衣著", "姿勢・衣装", "Pose + outfit")
                } else {
                    l.text("鎖姿勢與衣著", "姿勢・衣装固定", "Lock pose + outfit")
                },
                s.locks.pose,
                editable,
            ),
        ],
    );
    p.row(
        h - 33,
        &[
            (
                "undo",
                l.text("復原", "元に戻す", "Undo"),
                false,
                a.work.e.can_undo(),
            ),
            (
                "redo",
                l.text("重做", "やり直す", "Redo"),
                false,
                a.work.e.can_redo(),
            ),
            (
                "reset",
                l.text("回到構圖", "構図へ戻る", "Reset view"),
                false,
                true,
            ),
            (
                "layers",
                if p.w < 465 {
                    l.text("圖層 ▾", "レイヤー ▾", "Layers ▾")
                } else {
                    l.text("切換參考層 ▾", "参照レイヤー ▾", "Switch layer ▾")
                },
                false,
                true,
            ),
        ],
    );
}
#[cfg(test)]
pub(super) fn read(path: &Path, l: Lang) -> Result<Garment,String>{ read_on(path,l,Garment::default()) }
pub(super) fn read_on(path:&Path,l:Lang,base:Garment)->Result<Garment, String> {
    let err = l.text(
        "無法讀取衣著預設。",
        "衣装プリセットを読み込めません。",
        "Cannot read this outfit preset.",
    );
    const MAX: u64 = 64 * 1024;
    let mut text = String::new();
    std::fs::File::open(path)
        .map_err(|_| err)?
        .take(MAX + 1)
        .read_to_string(&mut text)
        .map_err(|_| err)?;
    if text.len() > MAX as usize {
        return Err(err.into());
    }
    base.wear_json(&text).map_err(|e|format!("{err}  ·  {e}"))
}
pub(super) unsafe fn file(
    h: HWND,
    l: Lang,
    open: bool,
    g: Garment,
) -> Result<Option<Garment>, String> {
    let slot=if open {"outfit"}else{
        let labels=[l.text("整套衣著","衣装全体","Outfit"),l.text("上衣","トップス","Top"),l.text("下身","ボトムス","Bottom"),l.text("布料","生地","Fabric")];
        let Some(i)=actions::select_item(h,labels,0)else{return Ok(None);};
        ["outfit","top","bottom","fabric"][i]
    };
    let name=format!("irism-{slot}.json");
    let Some(path) = dialogs::choose_file(
        h,
        open,
        "Irism Outfit (*.json)\0*.json\0",
        "json",
        if open { "" } else { &name },
    ) else {
        return Ok(None);
    };
    if open {
        return read_on(&path, l,g).map(Some);
    }
    let err = l.text(
        "無法儲存衣著預設。",
        "衣装プリセットを保存できません。",
        "Cannot save the outfit preset.",
    );
    let text = g.export_json(slot).map_err(|e|format!("{err}  ·  {e}"))?;
    std::fs::write(path, text).map_err(|_| err)?;
    Ok(None)
}
