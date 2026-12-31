//! Trial colours stay in document space. Compare the displayed mean swatch,
//! not the mean of all the pixels' individual OKLCH coordinates.
use super::*;
use crate::migration::tr;

impl Panel {
    pub(super) fn pick_colour(&self, picker: Picker) -> Rgb {
        let [h, s, v] = picker.hsv;
        let raw = hsv_rgb(h, s, v);
        picker
            .anchor
            .map_or(raw, |reference| self.pad.doc().glaze_color(raw, reference))
    }

    pub(super) fn refresh_tints(&mut self) {
        self.active_tint = 2;
        let base = self.pad.brush.rgb;
        self.trial_tints = [base; 5];
        if !self.allowed || !self.space.is_supported() {
            return;
        }
        let colours = glaze_candidates(self.space.to_display(base));
        for (i, c) in colours.into_iter().enumerate() {
            // The centre returns the exact document colour, even if the
            // preview of a wide-gamut sample had to be clipped for display.
            if i != 2 {
                let raw = self.space.to_working(c);
                self.trial_tints[i] = self
                    .picker
                    .anchor
                    .map_or(raw, |anchor| self.pad.doc().glaze_color(raw, anchor));
            }
        }
    }

    pub(super) fn compare_pick(&self, other: Rgb) -> String {
        let l = self.language;
        if !self.space.is_supported() {
            return tr(
                l,
                [
                    "此色彩描述檔無法比較感知明度。請看試色前後。",
                    "此色彩配置文件无法比较感知明度。请看试色前后。",
                    "このプロファイルでは知覚明度を比較できません。",
                    "This profile has no lightness comparison.",
                    "이 프로파일은 지각 명도 비교를 지원하지 않습니다.",
                ],
            )
            .into();
        }
        let display = |c| to_lch(self.space.to_display(c));
        relation(l, display(self.pad.brush.rgb), display(other))
    }

    pub(super) fn trial_step(&self, other: Rgb) -> &'static str {
        let pick = to_lch(self.space.to_display(self.pad.brush.rgb));
        let target = to_lch(self.space.to_display(other));
        let hint = if self.trial_tints.iter().all(|&v| v == self.trial_tints[2]) {
            [
                "先選中間調，再試著換色相。",
                "先选中间调，再试着换色相。",
                "中間色を選んで色相を変えてみましょう。",
                "Pick a midtone to explore hue.",
                "중간 명도에서 색상을 바꿔 보세요.",
            ]
        } else if self.active_tint != 2 {
            [
                "用藏色筆跨過亮暗，切到灰階看轉折。",
                "用藏色笔跨过明暗，切到灰阶看转折。",
                "色味を重ね、グレーで陰影を確認しましょう。",
                "Glaze across a fold. Check the shape in grey.",
                "명암 경계를 칠한 뒤 흑백으로 확인하세요.",
            ]
        } else if pick[1] < 0.02 {
            [
                "試試兩端的冷暖色，再切灰階比較。",
                "试试两端的冷暖色，再切灰阶比较。",
                "両端の寒色と暖色を試し、グレーで比較。",
                "Try both ends, then compare in grey.",
                "양 끝의 차갑고 따뜻한 색을 칠하고 흑백으로 비교하세요.",
            ]
        } else if (pick[0] - target[0]).abs() > 0.12 {
            [
                "想貼近原本的明暗，可先取底色再試兩側。",
                "想贴近原本的明暗，可先取底色再试两侧。",
                "陰影を保つには下色を拾い、左右の色を試します。",
                "Sample the base first to stay close in lightness.",
                "명암을 유지하려면 먼저 밑색을 추출해 보세요.",
            ]
        } else if pick[1] - target[1] > 0.04 {
            [
                "先薄塗一筆，縮小看顏色會不會太搶眼。",
                "先薄涂一笔，缩小看颜色会不会太抢眼。",
                "薄く塗って、縮小しても目立ちすぎないか確認。",
                "Try a thin stroke. Does it draw too much attention?",
                "얇게 칠한 뒤 너무 눈에 띄는지 축소해서 보세요.",
            ]
        } else {
            [
                "試試左右兩色，切到灰階看明暗是否仍分明。",
                "试试左右两色，切到灰阶看明暗是否仍分明。",
                "左右の色を試し、グレーでも陰影が残るか確認。",
                "Try two tints. Can you still see the folds in grey?",
                "두 색을 칠한 뒤 흑백으로 명암을 확인하세요.",
            ]
        };
        tr(self.language, hint)
    }
}

// A verbal cue rather than a quality score. Hide angular comparisons
// whenever either colour is too close to grey for hue to be meaningful.
fn relation(l: Lang, pick: [f32; 3], other: [f32; 3]) -> String {
    let dl = pick[0] - other[0];
    let dc = pick[1] - other[1];
    let angle = (pick[2] - other[2] + 180.).rem_euclid(360.) - 180.;
    let light = tr(
        l,
        if dl > 0.03 {
            ["較亮", "较亮", "明るめ", "Lighter", "더 밝음"]
        } else if dl < -0.03 {
            ["較暗", "较暗", "暗め", "Darker", "더 어두움"]
        } else {
            [
                "明暗接近",
                "明暗接近",
                "明度は近い",
                "Similar lightness",
                "명도 비슷",
            ]
        },
    );
    let chroma = tr(
        l,
        if dc > 0.02 {
            ["彩度較高", "彩度较高", "鮮やか", "more vivid", "더 선명함"]
        } else if dc < -0.02 {
            [
                "彩度較低",
                "彩度较低",
                "落ち着いた色",
                "more muted",
                "더 차분함",
            ]
        } else {
            [
                "彩度接近",
                "彩度接近",
                "彩度は近い",
                "similar chroma",
                "채도 비슷",
            ]
        },
    );
    let hue = tr(
        l,
        if pick[1].min(other[1]) < 0.02 {
            [
                "近灰，略過色相",
                "近灰，略过色相",
                "無彩色に近い",
                "near grey",
                "무채색에 가까움",
            ]
        } else if angle.abs() <= 30. {
            [
                "色相接近",
                "色相接近",
                "近い色相",
                "close hues",
                "색상 비슷",
            ]
        } else if angle.abs() >= 150. {
            [
                "接近互補色",
                "接近互补色",
                "補色に近い",
                "near opposite",
                "보색에 가까움",
            ]
        } else {
            [
                "色相不同",
                "色相不同",
                "異なる色相",
                "different hues",
                "색상 다름",
            ]
        },
    );
    format!("{light} · {chroma} · {hue}")
}
