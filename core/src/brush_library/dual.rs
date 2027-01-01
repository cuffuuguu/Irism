//! Manual pairs retain synchronous multiplication. Imported CSP pairs can
//! carry a second independently spaced stamp stream and coverage operator.
use super::*;
mod dab;
mod settings;
pub(crate) use dab::DualDab;
pub(super) use settings::DualSettings;


#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(super) struct Geometry {
    pub aspect: f32,
    pub flip_x: bool,
    pub flip_y: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrushNotice {
    DualMissing,
    DualMultiply,
    DualScatter,
    Texture,
    Colour,
    Wet,
    Scatter,
    Size,
    Spacing,
    Mixer,
    Opacity,
    Flow,
    Pose,
    Roundness,
    Noise,
    Flip,
    Blend,
    TextureDynamics,
    Control,
    WaterEdgeOptions,
    ContinuousPlot,
    DualFirstTip,
    MissingPatterns,
    MaterialPreview,
    PostCorrection,
    Taper,
    PenRotation,
    DualRibbon,
    UnknownSizeUnit,
    ParticleSettings,
}
impl BrushNotice {
    pub fn label(self, l: Lang) -> &'static str {
        use BrushNotice::*;
        match self {
            DualMissing => l.text(
                "副筆尖無法解析，僅用主筆尖",
                "副先端を読めないため主先端のみ",
                "Secondary tip unavailable, primary only",
            ),
            DualMultiply => l.text(
                "雙筆尖採同步疊乘，間距依主筆尖",
                "副先端は主先端と同じ間隔で乗算",
                "Secondary tip multiplied at primary spacing",
            ),
            DualScatter => l.text(
                "未套用副筆尖散佈",
                "副先端の散布は未適用",
                "Secondary scatter omitted",
            ),
            Texture => l.text(
                "找不到紋理圖像",
                "テクスチャ画像がありません",
                "Missing texture",
            ),
            Colour => match l {
                Lang::Zh => "筆尖顏色或色彩動態可能有差異",
                Lang::ZhHans => "笔尖颜色或色彩动态可能有差异",
                Lang::Ja => "ブラシ先端の色や色の変化が異なる場合があります",
                Lang::En => "Tip colour or colour dynamics may differ",
                Lang::Ko => "펜촉 색상이나 색상 변화가 다를 수 있습니다",
            },
            Wet => l.text("未套用濕邊", "ウェットエッジは未適用", "Wet edges omitted"),
            Scatter => l.text("未套用散佈", "散布は未適用", "Scatter omitted"),
            UnknownSizeUnit => match l {
                Lang::Zh => "未辨識筆刷的尺寸單位，請確認筆徑",
                Lang::ZhHans => "无法识别笔刷尺寸单位，请检查笔径",
                Lang::Ja => "サイズの単位が不明です。ブラシ径を確認してください",
                Lang::En => "Unrecognized size unit. Check the brush diameter.",
                Lang::Ko => "크기 단위를 알 수 없습니다. 브러시 지름을 확인하세요.",
            },
            ParticleSettings => match l {
                Lang::Zh => "部分噴槍粒子設定採近似值",
                Lang::ZhHans => "部分喷枪粒子设置为近似值",
                Lang::Ja => "一部の粒子設定を近似しています",
                Lang::En => "Some spray particle settings are approximate",
                Lang::Ko => "일부 분사 입자 설정은 근삿값입니다",
            },
            Size => l.text(
                "直徑超出範圍，已限制",
                "直径を範囲内に調整",
                "Diameter limited",
            ),
            Spacing => l.text(
                "間距超出範圍，已限制",
                "間隔を範囲内に調整",
                "Spacing limited",
            ),
            Mixer => match l {
                Lang::Zh => "混色採近似計算，請在兩個顏色交界試筆",
                Lang::ZhHans => "混色采用近似计算，请在两种颜色交界处试笔",
                Lang::Ja => "混色は近似です。2色の境目で描き味をご確認ください",
                Lang::En => "Mixing is approximate. Try a stroke across two colours.",
                Lang::Ko => "혼색은 근삿값입니다. 두 색상의 경계에서 테스트해 보세요.",
            },
            Opacity => l.text(
                "未套用不透明度抖動",
                "不透明度ジッターは未適用",
                "Opacity jitter omitted",
            ),
            Flow => l.text(
                "未套用流量抖動",
                "流量ジッターは未適用",
                "Flow jitter omitted",
            ),
            Pose => l.text(
                "筆刷姿態僅近似",
                "ブラシの姿勢は近似",
                "Brush pose approximated",
            ),
            Roundness => l.text(
                "未套用圓度動態",
                "真円率の変化は未適用",
                "Roundness dynamics omitted",
            ),
            Noise => l.text("未套用雜訊", "ノイズは未適用", "Noise omitted"),
            Flip => l.text(
                "未套用隨機翻轉",
                "ランダム反転は未適用",
                "Random flips omitted",
            ),
            Blend => l.text(
                "混合模式僅近似",
                "合成モードは近似",
                "Blend mode approximated",
            ),
            TextureDynamics => l.text(
                "紋理動態僅近似",
                "テクスチャの変化は近似",
                "Texture dynamics approximated",
            ),
            Control => l.text(
                "未支援部分筆壓或方向控制",
                "一部の筆圧・方向制御は未対応",
                "Some pressure or direction controls omitted",
            ),
            WaterEdgeOptions => match l {
                Lang::Zh => "水彩邊界為近似效果，部分設定可能有差異",
                Lang::ZhHans => "水彩边缘为近似效果，部分设置可能有差异",
                Lang::Ja => "水彩境界は近似表示のため、一部の設定で仕上がりが異なります",
                Lang::En => "Watercolor edges are approximate. Some settings may differ.",
                Lang::Ko => "수채 경계는 근사 효과로 일부 설정이 다를 수 있습니다",
            },
            ContinuousPlot => match l {
                Lang::Zh => "停筆連續噴塗的速度為近似值。舊筆刷請重新匯入。",
                Lang::ZhHans => "停笔连续喷涂的速度为近似值。旧笔刷请重新导入。",
                Lang::Ja => {
                    "ペンを止めたときの連続吹き付け速度は近似値です。旧ブラシは再読み込みしてください。"
                }
                Lang::En => "Stationary spray rate is approximate. Reimport older brushes.",
                Lang::Ko => {
                    "펜을 멈췄을 때 연속 분사 속도는 근삿값입니다. 기존 브러시는 다시 가져오세요."
                }
            },
            DualFirstTip => match l {
                Lang::Zh => "副筆刷只採用第一個筆尖",
                Lang::ZhHans => "副笔刷只采用第一个笔尖",
                Lang::Ja => "副ブラシの先端は最初の1枚のみ使用",
                Lang::En => "Only the first secondary tip is used",
                Lang::Ko => "보조 브러시의 첫 번째 끝 모양만 사용",
            },
            MaterialPreview => match l {
                Lang::Zh => "僅取得素材預覽，筆尖或紙紋可能與原檔不同",
                Lang::ZhHans => "仅取得素材预览，笔尖或纸纹可能与原文件不同",
                Lang::Ja => "プレビュー画像を使用。ブラシ先端や紙質が元と異なる場合があります",
                Lang::En => "Preview image only. Tip or grain may differ from the original.",
                Lang::Ko => "미리 보기 이미지만 있어 펜촉이나 종이 질감이 다를 수 있습니다",
            },
            MissingPatterns => match l {
                Lang::Zh => "已略過無法讀取的筆尖",
                Lang::ZhHans => "已跳过无法读取的笔尖",
                Lang::Ja => "読み込めないブラシ先端をスキップ",
                Lang::En => "Unreadable brush tips skipped",
                Lang::Ko => "불러올 수 없는 브러시 끝 모양 건너뜀",
            },
            PostCorrection => match l {
                Lang::Zh => "描畫後修正為近似效果，筆速與下筆時的縮放倍率可能影響修正強度。",
                Lang::ZhHans => "绘制后修正为近似效果，笔速与下笔时的缩放倍率可能影响修正强度。",
                Lang::Ja => "後補正は近似です。筆速と描き始めの表示倍率によって補正の強さが変わる場合があります。",
                Lang::En => "Post-correction is approximate. Speed and zoom at pen-down may affect the result.",
                Lang::Ko => "후보정은 근사치입니다. 필기 속도와 그리기 시작할 때의 확대율에 따라 보정 강도가 달라질 수 있습니다.",
            },
            Taper => match l {
                Lang::Zh => "起收筆僅套用於筆徑及不透明度，漸變範圍和筆速反應為近似值。",
                Lang::ZhHans => "起收笔仅应用于笔径和不透明度，渐变范围和笔速响应为近似值。",
                Lang::Ja => "入り抜きはブラシサイズと不透明度のみ対応し、範囲と速度による変化は近似です。",
                Lang::En => "Taper affects size and opacity only. Its length and speed response are approximate.",
                Lang::Ko => "시작과 끝은 크기와 불투명도에만 적용되며 범위와 속도에 따른 변화는 근사치입니다.",
            },
            PenRotation => match l {
                Lang::Zh => "筆軸旋轉需硬體支援，未收到旋轉資料時沿用設定角度。角度校準尚待實測。",
                Lang::ZhHans => "笔轴旋转需硬件支持，未收到旋转数据时沿用设定角度。角度校准尚待实测。",
                Lang::Ja => "ペン軸の回転には対応機器が必要です。回転情報がない場合は設定角度を使います。角度の補正は実機で未検証です。",
                Lang::En => "Pen twist requires compatible hardware. Without rotation data the preset angle is used. Calibration is unverified.",
                Lang::Ko => "펜 축 회전은 지원 장치가 필요합니다. 회전 정보가 없으면 설정 각도를 사용합니다. 각도 보정은 실기기에서 검증되지 않았습니다.",
            },
            DualRibbon => match l {
                Lang::Zh => "副筆尖的緞帶效果為近似呈現",
                Lang::ZhHans => "副笔尖的丝带效果为近似呈现",
                Lang::Ja => "副ブラシのリボン効果は近似です。",
                Lang::En => "Secondary ribbon rendering is approximate.",
                Lang::Ko => "보조 브러시 리본 효과는 근사치입니다.",
            },
        }
    }
}

impl ImportedBrush {
    pub fn notices(&self) -> &[BrushNotice] {
        &self.mapping.notices
    }
    /// Number of imported secondary bitmaps. A procedural circle has none.
    pub fn secondary_tip_count(&self) -> usize {
        usize::from(self.secondary.is_some()) + self.dual_frames.len()
    }
    pub fn secondary_tip_size(&self, index: usize) -> Option<[usize; 2]> {
        if index == 0 {
            self.secondary.as_ref()
        } else {
            self.dual_frames.get(index - 1)
        }
        .map(Mask::size)
    }
    pub fn secondary_grain_size(&self) -> Option<[usize; 2]> {
        self.dual_grain.as_ref().map(Mask::size)
    }
    pub fn has_secondary(&self) -> bool {
        self.secondary.is_some() || self.mapping.dual.is_some()
    }
    pub fn with_secondary(&self, other: &Self, name: &str) -> Result<Self> {
        if self.shapes.is_empty() {
            return Err(BrushIssue::MissingTip);
        }
        let mask = other.shapes.first().ok_or(BrushIssue::MissingTip)?;
        let mut b = self.clone();
        b.mapping.stock_slot = None;
        b.mapping.paired_here = true;
        if b.format == BrushFormat::Irism && !other.is_local_original() {
            // Pairing must not make an imported secondary redistributable.
            b.format = BrushFormat::IrismImport;
            b.mapping.created_here = false;
        }
        b.preset.name = clean_name(name);
        b.preset.library_id = None;
        b.secondary = Some(mask.clone());
        b.dual_frames.clear();
        b.dual_grain = None;
        b.mapping.dual = None;
        let second = other.controls();
        b.mapping.secondary = Some(Geometry {
            aspect: other.preset.dynamics.aspect,
            flip_x: second.reverse_x,
            flip_y: second.reverse_y,
        });
        let mut controls = b.controls();
        controls.dual_depth = 1.;
        controls.dual_scale = 1.;
        controls.dual_angle = 0.;
        b.mapping.controls = controls;
        b.preset.tip_controls = None;
        b.mapping.notices.retain(|v| {
            !matches!(
                v,
                BrushNotice::DualMissing
                    | BrushNotice::DualMultiply
                    | BrushNotice::DualScatter
                    | BrushNotice::DualFirstTip
            )
        });
        if !b.valid() {
            return Err(BrushIssue::Invalid);
        }
        if b.memory() > MAX_BITMAPS {
            return Err(BrushIssue::TooLarge);
        }
        Ok(b)
    }
}

impl BrushLibrary {
    /// Both input records are read-only. No dependency on either ID remains.
    pub fn pair_tips(&mut self, primary: i64, secondary: i64, name: &str) -> Result<i64> {
        let brush = self
            .get(primary)?
            .with_secondary(&self.get(secondary)?, name)?;
        let mut pack = BrushPack::default();
        pack.push(brush)?;
        Ok(self.add_pack(&pack)?[0])
    }
}
