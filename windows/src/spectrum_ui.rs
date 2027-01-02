//! Display-referred colour decisions. Only deliberate picks enter the document colour space.
use super::*;
use irism_core::spectrum_disc::{Disc, Hit};
use irism_core::{spectrum::*, spectrum_map::ColourCluster};
use migration::tr;
use serde::{Deserialize, Serialize};
mod actions;
mod compare;
mod light_sets;
mod proof;
pub(crate) use proof::proof_title;
mod rendering;
mod samples;
mod settings;
mod theory;
pub(crate) use settings::settings_name;
pub(crate) use theory::{Lighting, Model};


#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub lab: bool,
    pub harmony: u8,
    pub dots: bool,
    pub glaze: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            lab: true,
            harmony: 3,
            dots: true,
            glaze: true,
        }
    }
}
#[derive(Default)]
pub(super) struct Session {
    pub(super) lit: Option<theory::Selection>,
    samples: samples::Samples,
    gesture: Option<Gesture>,
    pub(super) direction: f32,
    // Retain the five original choices while comparing adjacent chips.
    audition: Option<(u128, Rgb, Rgb)>,
}
#[derive(Clone, Copy)]
struct Gesture {
    lit: Option<theory::Selection>,
    lch: [f32; 3],
    rim: bool,
    rgb: Rgb,
    tool: Tool,
    transparent: bool,
    hue: f32,
    direction: f32,
    audition: Option<(u128, Rgb, Rgb)>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Mode,
    Channels,
    Sliders,
    Settings,
    Reference(bool),
    ToneChip(usize),
    Readout,
    More,
    Wheel,
    Lock,
    ChromaLock,
    HueLock,
    LightSets,
    Compare,
    Light,
    Harmony,
    Dots,
    Glaze,
    GlazePen,
    Chip(usize),
}
use Control::*;
// Both wheels share the same physical hit surface, even in floating panes.
fn row_height(h: i32) -> i32 {
    if h >= 292 {
        26
    } else if h >= 256 {
        24
    } else {
        22
    }
}
pub(super) fn geometry(r: RECT, show: bool) -> (RECT, i32, i32, bool) {
    let h = r.bottom - r.top;
    let step = row_height(h);
    let lights = show && h >= 162;
    let usable = h - if lights { step * 2 } else { 0 };
    let rows = if usable >= 170 {
        3
    } else if usable >= 144 {
        2
    } else if usable >= 113 {
        1
    } else {
        0
    };
    let frame = r.bottom - 2 - rows * step - if lights { step * 2 } else { 0 };
    let start = r.top + 24 + step;
    let n = (r.right - r.left - 8).min(frame - start - 4).clamp(1, 2048);
    (
        rect(
            r.left + (r.right - r.left - n) / 2,
            start + (frame - start - n) / 2,
            n,
            n,
        ),
        frame,
        rows,
        lights,
    )
}
impl App {
    fn spectrum_display(&self) -> Rgb {
        ColourSpace::new(self.work.doc()).to_display(self.work.brush.rgb)
    }
    fn spectrum_lch(&self) -> [f32; 3] {
        let rgb = self.spectrum_display();
        let mut lch = to_lch(rgb);
        if rgb[0] == rgb[1] && rgb[1] == rgb[2] {
            lch[2] = self.spectrum_ui.direction;
        }
        if let Some(anchor) = self.work.lightness_lock {
            lch[0] = to_lch(anchor)[0];
        }
        if let Some(hue) = self.work.wheel_locks.hue {
            lch[2] = hue;
        }
        lch
    }
    fn spectrum_disc(&self, size: i32) -> Disc<'_> {
        let opt = self.spaces.colors.spectrum;
        Disc {
            size,
            lch: self.spectrum_lch(),
            harmony: opt.harmony,
            clusters: if opt.dots {
                self.spectrum_ui.samples.current(self)
            } else {
                &[]
            },
        }
    }
    fn chip_base(&self) -> Rgb {
        self.spectrum_ui
            .audition
            .filter(|&(id, _, last)| id == self.work.doc().id() && last == self.work.brush.rgb)
            .map(|(_, base, _)| base)
            .unwrap_or(self.work.brush.rgb)
    }
    fn spectrum_chips(&self) -> [Rgb; 5] {
        glaze_strip(ColourSpace::new(self.work.doc()).to_display(self.chip_base()), self.spaces.colors.glaze_tuning)
    }
    pub(super) fn spectrum_elements(&self, r: RECT, v: &mut Vec<Element>) -> bool {
        let o = self.spaces.colors.spectrum;
        let lab = o.lab && ColourSpace::new(self.work.doc()).is_supported();
        let (x, w, h) = (r.left + 4, r.right - r.left - 8, r.bottom - r.top);
        if w < 80 || h < 49 {
            return lab;
        }
        let mut put = |a, b, c, d, k| {
            v.push((
                rect(a, b, c, d),
                Click::Color(colors_panel::Control::Spectrum(k)),
            ))
        };
        let top = r.top + 24;
        let step = row_height(h);
        let row = step - 2;
        let mode = (w / 4).clamp(37, 60);
        let model = (w / 4).clamp(36, 58);
        put(x, top, mode, row, Mode);
        if w >= 115 {
            put(x + mode + 2, top, model, row, Channels);
            put(
                x + mode + model + 4,
                top,
                w - mode - model - 28,
                row,
                Readout,
            );
        } else {
            put(x + mode + 2, top, w - mode - 26, row, Channels);
        }
        put(x + w - 22, top, 22, row, More);
        if h < 85 {
            return lab;
        }
        let (circle, frame, rows, lights) = geometry(r, self.spaces.colors.lighting.show);
        if lights {
            let y = r.bottom - 2 - step * 2;
            let set_width = (w * 29 / 100).clamp(26, 65);
            let refs = w - set_width;
            for i in 0..2 {
                let a = i * refs / 2;
                put(x + a, y, (i + 1) * refs / 2 - a - 2, row, Reference(i == 0));
            }
            put(x + refs, y, set_width, row, LightSets);
            for i in 0..4 {
                let a = i * w / 4;
                put(
                    x + a,
                    y + step,
                    (i + 1) * w / 4 - a - 1,
                    row,
                    ToneChip(i as usize),
                );
            }
        }
        if lab {
            let n = circle.right - circle.left;
            put(circle.left, circle.top, n, n, Wheel);
        }
        let wanted = match self.work.lang() {
            Lang::Zh | Lang::ZhHans => 54,
            Lang::Ja => 94,
            Lang::Ko => 86,
            _ => 80,
        };
        let lead = wanted.min((w - 86).max(38));
        // Put the paint pair beside the first two rows, outside the disc.
        // The top square wins hit testing where the two overlap.
        let pair = rows >= 2 && w >= 126;
        let inset = if pair { 38 } else { 0 };
        if rows > 0 {
            let (x, w) = (x + inset, w - inset);
            let tab = ((w - 36) / 3).clamp(14, 27);
            for (i, control) in [Lock, ChromaLock, HueLock].into_iter().enumerate() {
                put(x + i as i32 * tab, frame, tab - 2, row, control);
            }
            put(x + 3 * tab, frame, w - 3 * tab, row, Light);
        }
        if rows > 1 {
            let (x, w) = (x + inset, w - inset);
            let split = w * 39 / 100;
            let compare = w * 71 / 100;
            put(
                x,
                frame + step,
                split - 1,
                row,
                if lab { Harmony } else { Sliders },
            );
            put(
                x + split + 1,
                frame + step,
                compare - split - 2,
                row,
                if lab { Dots } else { Settings },
            );
            put(x + compare, frame + step, w - compare, row, Compare);
        }
        if rows > 2 {
            let y = frame + step * 2;
            let fold = (w / 9).clamp(15, 22);
            let pen = if o.glaze { lead } else { w - fold - 2 };
            put(x, y, pen, row, GlazePen);
            put(x + w - fold, y, fold, row, Glaze);
            if o.glaze {
                let width = w - lead - fold - 3;
                for i in 0..5 {
                    let a = x + lead + 2 + i * width / 5;
                    let b = x + lead + 2 + (i + 1) * width / 5;
                    put(a, y, b - a - 1, row, Chip(i as usize));
                }
            }
        }
        if pair {
            let side = (step - 4).clamp(18, 22);
            let front = rect(x, frame, side, side);
            v.push((front, Click::Cmd("wheel.foreground")));
            v.push((paired_background(front), Click::Cmd("wheel.background")));
            v.push((rect(x, frame + 2 * step - 14, 34, 13), Click::Cmd("wheel.transparent")));
        }
        lab
    }
}

pub(crate) fn paired_background(front: RECT) -> RECT {
    let side = front.right - front.left;
    rect(front.left + 34 - side, front.top + side / 2, side, side)
}
fn harmony(l: Lang, i: u8) -> &'static str {
    tr(
        l,
        match i {
            1 => ["互補色", "互补色", "補色", "Opposite", "보색"],
            2 => ["類似色", "类似色", "類似色", "Analogous", "유사색"],
            3 => [
                "分裂互補",
                "分裂互补",
                "分裂補色",
                "Split pair",
                "분할 보색",
            ],
            4 => ["三角色", "三角色", "三色配色", "Triad", "삼색"],
            5 => ["四方色", "四方色", "正方形", "Square", "사각형"],
            _ => ["配色關閉", "配色关闭", "配色オフ", "Harmony", "배색 끔"],
        },
    )
}
impl Control {
    pub(crate) fn tip(self, a: &App) -> (String, &'static str) {
        let l = a.work.lang();
        let (name, help) = match self {
            ChromaLock => (
                tr(
                    l,
                    [
                        "鎖定彩度",
                        "锁定彩度",
                        "彩度を固定",
                        "Lock chroma",
                        "채도 고정",
                    ],
                ),
                tr(
                    l,
                    [
                        "保持 OKLCH 彩度。超出色域時暫時降低，回到可呈現範圍時復原。",
                        "保持 OKLCH 彩度。超出色域时暂时降低，回到可显示范围时恢复。",
                        "OKLCH の彩度を固定します。色域外では一時的に彩度を下げ、色域内に戻ると復元します。",
                        "Hold OKLCH chroma. Out-of-gamut colours use the highest available chroma until the original fits again.",
                        "OKLCH 채도를 고정합니다. 색역을 벗어나면 일시적으로 채도를 낮춥니다。",
                    ],
                ),
            ),
            HueLock => (
                tr(
                    l,
                    [
                        "鎖定色相",
                        "锁定色相",
                        "色相を固定",
                        "Lock hue",
                        "색상 고정",
                    ],
                ),
                tr(
                    l,
                    [
                        "固定目前色相，調整明度與彩度。",
                        "固定当前色相，调整明度和彩度。",
                        "色相を保ったまま明度と彩度を調整できます。",
                        "Keep hue while adjusting lightness and chroma.",
                        "색상을 유지하면서 명도와 채도를 조절합니다.",
                    ],
                ),
            ),
            LightSets => (
                light_sets::title(l),
                tr(
                    l,
                    [
                        "儲存或切換光源色、環境色與強度，只更新候選色。",
                        "保存或切换光源色、环境色和强度，仅更新候选色。",
                        "光源色と環境色、強さをまとめて保存・切り替えます。描画色は変わりません。",
                        "Save or recall both light colours and strengths. Only suggestions change.",
                        "광원색과 환경색 및 강도를 함께 저장합니다. 추천 색만 바뀝니다.",
                    ],
                ),
            ),
            Compare => (
                compare::title(l),
                tr(
                    l,
                    [
                        "比較配色、光影、藏色和歷史色的差異，確認後才換筆色。",
                        "比较配色、光影、藏色和历史色，确认后才更改画笔颜色。",
                        "配色や光と影の候補、色の履歴を比較できます。確定するまで描画色は変わりません。",
                        "Compare harmonies, lighting, glaze and history. Confirm a swatch to change the brush colour.",
                        "배색, 빛과 그림자, 색상 기록을 비교하고 적용할 색을 선택합니다.",
                    ],
                ),
            ),
            Sliders => (
                "RGB / HSV / HSL / OKLCH",
                tr(
                    l,
                    [
                        "開啟顏色滑桿。",
                        "打开颜色滑块。",
                        "カラースライダーを開きます。",
                        "Show colour sliders.",
                        "색상 슬라이더를 엽니다.",
                    ],
                ),
            ),
            Settings => (
                settings_name(l),
                tr(
                    l,
                    [
                        "設定光源色、環境色和光影強度。",
                        "设置光源色、环境色和光影强度。",
                        "光源色と環境色を調整します。",
                        "Adjust light colours and strengths.",
                        "광원색과 환경색, 빛의 세기를 조절합니다.",
                    ],
                ),
            ),
            Mode => (
                "OKLCH / HSV",
                tr(
                    l,
                    [
                        "切換 OKLCH 與 HSV，切換時解除 L、C、H 鎖定。",
                        "切换 OKLCH 和 HSV，切换时解除 L、C、H 锁定。",
                        "OKLCH と HSV を切り替えます。L・C・H の固定は解除されます。",
                        "Switch wheels and release L, C and H locks.",
                        "OKLCH와 HSV를 전환하고 L, C, H 잠금을 해제합니다.",
                    ],
                ),
            ),
            Channels => (
                "RGB / HSV / HSL / OKLCH",
                tr(
                    l,
                    [
                        "切換數值與滑桿，不會轉換畫稿。",
                        "切换数值和滑块，不会转换画稿。",
                        "数値とスライダーの表示を変更します。",
                        "Switch the readout and sliders without converting artwork.",
                        "색상 표시와 슬라이더만 변경합니다.",
                    ],
                ),
            ),
            Reference(key) => (
                theory::source(l, key),
                tr(
                    l,
                    [
                        "用前景色或色碼設定光源或環境，然後選固有色。",
                        "用前景色或色码设定光源或环境，再选固有色。",
                        "描画色またはカラーコードで光を指定し、固有色を選びます。",
                        "Set lighting from the foreground or a hex code, then pick a local colour.",
                        "전경색이나 색상 코드로 조명을 지정한 뒤 고유색을 고르세요.",
                    ],
                ),
            ),
            ToneChip(i) => (
                theory::role(l, i),
                tr(
                    l,
                    [
                        "取用這個顏色。左邊的固有色保留不變，鎖定明度時會套用鎖定值。",
                        "取色时保留固有色，明度锁定仍生效。",
                        "選択しても元の固有色は保持されます。",
                        "Pick a colour without changing the local swatch. Lightness locks still apply.",
                        "고유색은 유지됩니다. 명도 잠금도 적용됩니다.",
                    ],
                ),
            ),
            Readout => (
                a.spaces.colors.model().title(),
                tr(
                    l,
                    [
                        "按目前色彩模型輸入前景色。",
                        "按当前色彩模型输入前景色。",
                        "選択中の色空間で描画色を入力します。",
                        "Enter foreground colour using this model.",
                        "현재 색상 모델로 전경색을 입력합니다.",
                    ],
                ),
            ),
            More => (
                tr(
                    l,
                    [
                        "色環選項",
                        "色环选项",
                        "色相環の設定",
                        "Wheel options",
                        "색상환 옵션",
                    ],
                ),
                tr(
                    l,
                    [
                        "儲存選色、建立藏色層，或比較明暗小稿。",
                        "保存选色、新建藏色图层或比较明暗小稿。",
                        "色を登録、重ね塗りレイヤーを作成、明暗ラフと比較。",
                        "Save the colour, add a glaze layer or compare value studies.",
                        "색 저장, 글레이즈 레이어 추가, 명암 비교.",
                    ],
                ),
            ),
            Wheel => (
                "OKLCH",
                tr(
                    l,
                    [
                        "外圈選色相，向外拖增加彩度。菱形選配色，圓點取畫中顏色。",
                        "外圈选色相，向外拖增加饱和度。菱形选配色，圆点取画面颜色。",
                        "外周で色相、中心から外へ彩度を調整。菱形は配色、丸は画面の色。",
                        "Rim for hue, radius for chroma. Pick a harmony diamond or a sampled dot.",
                        "바깥쪽은 색상, 반경은 채도입니다. 마름모는 배색, 점은 그림의 색입니다.",
                    ],
                ),
            ),
            Lock => (
                tr(
                    l,
                    [
                        "鎖定感知明度",
                        "锁定感知明度",
                        "知覚明度を固定",
                        "Lock lightness",
                        "지각 명도 잠금",
                    ],
                ),
                tr(
                    l,
                    [
                        "讓換色與吸色維持目前 OKLCH 明度。與灰階鎖定互斥。",
                        "选色和吸色时保持 OKLCH 明度，与灰度锁定互斥。",
                        "選色とスポイトで L を維持。グレー固定とは併用不可。",
                        "Keep OKLCH L when picking or sampling. Replaces the grayscale lock.",
                        "색을 고르거나 찍을 때 OKLCH 명도를 고정합니다. 회색조 잠금과 중복되지 않습니다.",
                    ],
                ),
            ),
            Light => (
                "L",
                tr(
                    l,
                    [
                        "拖動調整感知明度。若已鎖定，請先解除。",
                        "拖动调整感知明度，若已锁定请先解锁。",
                        "ドラッグで知覚明度を変更。固定中は先に解除。",
                        "Drag for lightness. Release any active lock first.",
                        "잠금을 해제한 다음 드래그해 명도를 조절하세요.",
                    ],
                ),
            ),
            Harmony => (
                harmony(l, a.spaces.colors.spectrum.harmony),
                tr(
                    l,
                    [
                        "選擇配色關係。點色環上的菱形換色。",
                        "选择配色关系，点菱形换色。",
                        "配色を選び、菱形で色を切替。",
                        "Choose a hue relationship, then pick a diamond.",
                        "배색을 선택하고 마름모를 눌러 색을 바꾸세요.",
                    ],
                ),
            ),
            Dots => (
                tr(
                    l,
                    [
                        "畫面用色",
                        "画面用色",
                        "画面の色",
                        "Sample artwork",
                        "작품의 색상",
                    ],
                ),
                tr(
                    l,
                    [
                        "圓點大小代表畫面或選區內的用色比例近似值。",
                        "圆点大小表示画面或选区中的用色占比。",
                        "丸の大きさは画面または選択範囲での色の割合の目安。",
                        "Dots approximate colour shares in the artwork or selection.",
                        "점 크기는 그림 또는 선택 영역의 색상 비율입니다.",
                    ],
                ),
            ),
            GlazePen => (
                tr(
                    l,
                    [
                        "藏色筆",
                        "藏色笔",
                        "明度固定ブラシ",
                        "Value glaze",
                        "명도 유지 붓",
                    ],
                ),
                tr(
                    l,
                    [
                        "切換至藏色筆，保留目前筆色。",
                        "切换到藏色笔，保留当前颜色。",
                        "描画色を変えずに明度固定ブラシを選択します。",
                        "Select the glaze brush without changing the current color.",
                        "현재 색을 유지한 채 명도 유지 붓을 선택합니다.",
                    ],
                ),
            ),
            Glaze => (
                tr(
                    l,
                    ["藏色", "藏色", "色の変化", "Colour variations", "색 변주"],
                ),
                tr(
                    l,
                    [
                        "顯示或收合五格藏色。",
                        "显示或收起五格藏色。",
                        "5色の表示を切り替えます。",
                        "Show or hide the five swatches.",
                        "다섯 색 견본을 표시하거나 접습니다.",
                    ],
                ),
            ),
            Chip(_) => (
                tr(
                    l,
                    ["藏色", "藏色", "色の変化", "Colour variations", "색 변주"],
                ),
                tr(
                    l,
                    [
                        "中間是原色，兩側是相近明度的變化。點選只更換前景色。",
                        "中间是原色，两侧是明度相近的变化。",
                        "中央は元色。左右は明度を保った変化。描画色のみ変更。",
                        "Centre is the original. Compare similar-lightness alternatives without painting.",
                        "가운데는 원색, 양옆은 명도가 비슷한 색입니다.",
                    ],
                ),
            ),
        };
        let title = match self {
            ChromaLock => format!(
                "{name} · C {:.3}",
                a.work
                    .wheel_locks
                    .chroma
                    .unwrap_or_else(|| a.spectrum_lch()[1])
            ),
            HueLock => format!("{name} · H {:.0}°", a.spectrum_lch()[2]),
            Lock => format!("{name} · L {:.0}%", a.spectrum_lch()[0] * 100.),
            ToneChip(i) if i < 4 => format!(
                "{name} · {}",
                hex_color(a.resolve_swatch(a.lit_colours()[i]))
            ),
            Chip(i) if i < 5 => format!(
                "{name} · {}",
                hex_color(a.resolve_swatch(a.spectrum_chips()[i]))
            ),
            _ => name.to_owned(),
        };
        (title, help)
    }
}
