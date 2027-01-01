//! Original, portable brush tips. All artwork is synthesized here from
//! geometry and seeded noise. No external material library is required.
use super::*;

#[derive(Clone, Copy)]
enum Shape {
    Round,
    Broken,
    Graphite,
    Mist,
    Wash,
    Dry,
    Bristle,
}

fn stamp(shape: Shape) -> Result<Mask> {
    const N: usize = 128;
    let mut pixels = Vec::with_capacity(N * N);
    let axis = |v: usize| (v as f32 + 0.5) / (N as f32 * 0.5) - 1.;
    let mut seed = 0x6587_3ae1u32;
    let mut noise = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / 16_777_216.
    };
    for y in 0..N {
        let v = axis(y);
        let hair = noise();
        for x in 0..N {
            let u = axis(x);
            let r = u.hypot(v);
            let n = noise();
            let edge = |radius: f32, slope: f32| ((radius - r) * slope).clamp(0., 1.);
            let alpha = match shape {
                Shape::Round => edge(1., 64.),
                Shape::Broken => edge(0.83 + n * 0.17, 25.) * (0.48 + 0.52 * noise()),
                Shape::Graphite => edge(1., 3.) * (0.22 + 0.78 * n * n),
                Shape::Mist => (1. - r * r).max(0.).powi(3),
                Shape::Wash => edge(0.98 + n * 0.02, 3.5) * (0.94 - r * 0.3),
                Shape::Dry => edge(0.86 + 0.14 * n, 10.) * (0.32 + 0.68 * hair),
                Shape::Bristle => {
                    let ends = (1. - u.abs().powi(4) - v.powi(6) - 0.26 * hair).max(0.);
                    (ends * 5.).min(1.) * (0.36 + 0.64 * hair) * (0.85 + 0.15 * n)
                }
            };
            pixels.push((alpha * 255.).round() as u8);
        }
    }
    Mask::new(N, N, pixels)
}

fn essentials(lang: Lang) -> Result<BrushPack> {
    let locale = match lang {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    };
    let mut pack = BrushPack::default();
    let mut add = |names: [&str; 5], tool, size, shape, dynamics: Dynamics| -> Result<()> {
        let mut tip = ImportedBrush::new(names[locale], BrushFormat::Irism);
        tip.mapping.created_here = true;
        tip.mapping.collection = Some("Irism Essentials".into());
        tip.preset.tool = tool;
        tip.preset.size = size;
        tip.preset.dynamics = dynamics;
        tip.shapes.push(stamp(shape)?);
        pack.push(tip)
    };
    let ink = Dynamics {
        tilt: false,
        min_size: 0.025,
        spacing: 0.065,
        stabilizer: 0.12,
        ..Dynamics::preset(Nib::Round)
    };
    let mut g = ink;
    g.feel.antialias = 3;
    g.gamma = 1.04;
    add(
        ["G 筆", "G 笔", "Gペン", "G pen", "G펜"],
        Tool::Ink,
        15.,
        Shape::Round,
        g,
    )?;
    let fine = Dynamics {
        gamma: 1.9,
        min_size: 0.07,
        stabilizer: 0.18,
        ..g
    };
    add(
        ["圓筆", "圆笔", "丸ペン", "Maru pen", "둥근 펜"],
        Tool::Ink,
        9.,
        Shape::Round,
        fine,
    )?;
    let mut rough = Dynamics {
        min_size: 0.16,
        spacing: 0.11,
        stabilizer: 0.06,
        ..ink
    };
    rough.feel.grain = 0.28;
    rough.feel.period = 2.6;
    add(
        [
            "粗糙沾水筆",
            "粗糙蘸水笔",
            "ざらつきペン",
            "Rough pen",
            "거친 펜",
        ],
        Tool::Ink,
        22.,
        Shape::Broken,
        rough,
    )?;
    let mut graphite = Dynamics {
        tilt: true,
        min_size: 0.4,
        opacity_pressure: 0.88,
        flow: 0.42,
        spacing: 0.08,
        build_up: true,
        stabilizer: 0.04,
        ..ink
    };
    graphite.feel.grain = 0.55;
    graphite.feel.period = 3.4;
    add(
        ["2B 鉛筆", "2B 铅笔", "2B鉛筆", "2B pencil", "2B 연필"],
        Tool::Pencil,
        14.,
        Shape::Graphite,
        graphite,
    )?;
    let lead = Dynamics {
        min_size: 0.7,
        opacity_pressure: 0.7,
        flow: 0.34,
        spacing: 0.09,
        build_up: true,
        stabilizer: 0.07,
        ..g
    };
    add(
        [
            "自動鉛筆",
            "自动铅笔",
            "シャープペンシル",
            "Mechanical pencil",
            "샤프펜슬",
        ],
        Tool::Pencil,
        3.,
        Shape::Round,
        lead,
    )?;
    let liner = Dynamics {
        min_size: 1.,
        stabilizer: 0.08,
        ..g
    };
    add(
        ["代針筆", "针管笔", "ミリペン", "Fineliner", "밀리펜"],
        Tool::Marker,
        4.,
        Shape::Round,
        liner,
    )?;
    let mist = Dynamics {
        tilt: false,
        flow: 0.085,
        min_size: 0.82,
        spacing: 0.049,
        opacity_pressure: 0.96,
        hardness: 1.,
        ..Dynamics::preset(Nib::Airbrush)
    };
    add(
        [
            "柔邊噴槍",
            "柔边喷枪",
            "ソフトエアブラシ",
            "Soft airbrush",
            "부드러운 에어브러시",
        ],
        Tool::Airbrush,
        120.,
        Shape::Mist,
        mist,
    )?;
    let mut wash = Dynamics {
        min_size: 0.22,
        opacity_pressure: 0.78,
        flow: 0.56,
        spacing: 0.07,
        hardness: 1.,
        ..Dynamics::preset(Nib::Water)
    };
    wash.feel.native_paint = Some(CspPaint {
        amount: 0.64,
        density: 0.66,
        stretch: 0.46,
        bleed: 0.23,
    });
    wash.feel.grain = 0.17;
    wash.feel.period = 5.;
    wash.feel.edge = 1.2;
    wash.feel.edge_power = 0.18;
    add(
        [
            "濕潤水彩",
            "湿润水彩",
            "にじみ水彩",
            "Wet wash",
            "번지는 수채",
        ],
        Tool::Water,
        72.,
        Shape::Wash,
        wash,
    )?;
    let mut dry = Dynamics {
        min_size: 0.35,
        flow: 0.92,
        opacity_pressure: 0.48,
        spacing: 0.1,
        aspect: 0.72,
        angle: -24.,
        ..Dynamics::preset(Nib::Water)
    };
    dry.feel.native_paint = Some(CspPaint {
        amount: 0.91,
        density: 0.97,
        stretch: 0.12,
        bleed: 0.01,
    });
    dry.feel.grain = 0.45;
    dry.feel.period = 3.;
    add(
        [
            "乾筆不透明水彩",
            "干笔不透明水彩",
            "かすれ不透明水彩",
            "Dry opaque watercolour",
            "건식 불투명 수채",
        ],
        Tool::Water,
        48.,
        Shape::Dry,
        dry,
    )?;
    let flat = Dynamics {
        build_up: true,
        opacity_pressure: 0.39,
        flow: 0.94,
        angle: -32.,
        aspect: 0.43,
        min_size: 0.34,
        spacing: 0.045,
        ..Dynamics::preset(Nib::Flat)
    };
    add(
        [
            "厚塗平筆",
            "厚涂平笔",
            "厚塗り平筆",
            "Bristle flat",
            "채색 평붓",
        ],
        Tool::Flat,
        56.,
        Shape::Bristle,
        flat,
    )?;
    if pack.skipped != 0 {
        return Err(BrushIssue::Invalid);
    }
    Ok(pack)
}

impl BrushLibrary {
    /// The experimental hosts render the same stock materials without
    /// installing them or opening the desktop user's brush database.
    #[cfg(feature = "experimental-workspace")]
    pub(crate) fn workspace_essentials() -> Result<BrushPack> {
        essentials(Lang::Zh)
    }

    /// Seed each workspace once. The marker and all brush rows commit together.
    /// Deleting or editing a preset is permanent, including across upgrades.
    pub fn install_essentials(&mut self, lang: Lang) -> Result<Vec<i64>> {
        self.0
            .execute_batch("CREATE TABLE IF NOT EXISTS irism_stock(series TEXT PRIMARY KEY)")?;
        if self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM irism_stock WHERE series='essentials-1')",
            [],
            |r| r.get::<_, bool>(0),
        )? {
            return Ok(vec![]);
        }
        let pack = essentials(lang)?;
        let tx = self.0.transaction()?;
        if tx.execute(
            "INSERT OR IGNORE INTO irism_stock VALUES('essentials-1')",
            [],
        )? == 0
        {
            return Ok(vec![]);
        }
        Self::write_pack(tx, &pack, |_, _| true)?.ok_or(BrushIssue::Storage)
    }
}
