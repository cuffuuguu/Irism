//! Manual pairs retain synchronous multiplication. Imported CSP pairs can
//! carry a second independently spaced stamp stream and coverage operator.
use super::*;
mod dab;
mod settings;
pub(crate) use dab::DualDab;
pub(super) use settings::DualSettings;
#[cfg(test)]
mod tests;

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
            Colour => l.text(
                "未套用色彩動態",
                "色の変化は未適用",
                "Colour dynamics omitted",
            ),
            Wet => l.text("未套用濕邊", "ウェットエッジは未適用", "Wet edges omitted"),
            Scatter => l.text("未套用散佈", "散布は未適用", "Scatter omitted"),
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
            Mixer => l.text(
                "混色以水彩模擬",
                "水彩で混色を近似",
                "Mixer approximated with watercolour",
            ),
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
        }
    }
}

impl ImportedBrush {
    pub fn notices(&self) -> &[BrushNotice] {
        &self.mapping.notices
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
        b.preset.name = clean_name(name);
        b.preset.library_id = None;
        b.secondary = Some(mask.clone());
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
                BrushNotice::DualMissing | BrushNotice::DualMultiply | BrushNotice::DualScatter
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
