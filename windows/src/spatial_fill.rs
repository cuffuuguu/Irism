//! Editable, spatially anchored fill layers. The modal editor owns a draft
//! until OK. Its thumbnail is procedural and never paints a preview layer.
use super::*;
use irism_core::spectrum::ColourSpace;
use migration::tr;
use publishing::{Form, Panel, caption, enable, value};
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
mod preview;
mod stops;
mod style;

const SHAPE: i32 = 301;
const SPREAD: i32 = 302;
const RATIO: i32 = 303;
const COLOR: i32 = 310;
const ALPHA: i32 = 320;
const PICK: i32 = 330;
const X: i32 = 340;
const Y: i32 = 350;
const FLIP: i32 = 360;
const HORIZONTAL: i32 = 361;
const VERTICAL: i32 = 362;
const PREVIEW: i32 = 370;
const NOTE: i32 = 371;

fn names(l: Lang, solid: bool) -> &'static str {
    if solid {
        tr(
            l,
            [
                "單色填色",
                "纯色填充",
                "べた塗り",
                "Solid fill",
                "단색 채우기",
            ],
        )
    } else {
        tr(
            l,
            ["漸層", "渐变", "グラデーション", "Gradient", "그라데이션"],
        )
    }
}
fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "編輯填色與漸層…",
            "编辑填充与渐变…",
            "塗りとグラデーションを編集…",
            "Edit fill or gradient…",
            "채우기 및 그라데이션 편집…",
        ],
    )
}
pub(crate) fn menu(a: &App, m: &mut Menu) {
    style::menu(a, m);
    let l = a.work.lang();
    let d = a.work.doc();
    if m.key == "layer_new" {
        m.add(
            "spatial.solid",
            tr(
                l,
                [
                    "單色填色圖層…",
                    "纯色填充图层…",
                    "べた塗りレイヤー…",
                    "Solid fill layer…",
                    "단색 채우기 레이어…",
                ],
            ),
        );
        m.add(
            "spatial.gradient",
            tr(
                l,
                [
                    "漸層圖層…",
                    "渐变图层…",
                    "グラデーションレイヤー…",
                    "Gradient layer…",
                    "그라데이션 레이어…",
                ],
            ),
        );
    } else if m.key == "layer" && d.spatial_fill(d.active()).is_some() {
        m.add("spatial.edit", title(l)).enabled = d.editable(d.active()) && !d.current().alpha_lock;
        m.items.rotate_right(1);
    }
}

struct Editor {
    space: ColourSpace,
    bar: stops::Bar,
    lang: Lang,
    size: [i32; 2],
    spec: SpatialFill,
    presets: [u32; 16],
    dragging: Option<usize>,
}
fn rgb([r, g, b, _]: Rgba) -> Rgb {
    [r, g, b]
}
fn checker(c: Rgba, x: i32, y: i32) -> u32 {
    let a = c[3] as u32;
    let bg = if (x / 8 + y / 8) % 2 == 0 { 192 } else { 232 };
    paint::hex(rgb(c).map(|n| ((n as u32 * a + bg * (255 - a) + 127) / 255) as u8))
}
unsafe fn pick_rgb(h: HWND, c: Rgb, space: &ColourSpace, presets: &mut [u32; 16]) -> Option<Rgb> {
    let initial = paint::cr(paint::hex(space.try_to_display(c)?));
    let mut picker = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: h,
        rgbResult: initial,
        lpCustColors: presets.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    if ChooseColorW(&mut picker) == 0 || picker.rgbResult == initial {
        return None;
    }
    let [r, g, b, _] = picker.rgbResult.to_le_bytes();
    space.try_to_working([r, g, b])
}
fn presets(a: &App, space: &ColourSpace) -> [u32; 16] {
    let mut result = [0xffffff; 16];
    for (dest, c) in result
        .iter_mut()
        .zip(a.spaces.colors.history.iter().chain(&a.work.prefs.swatches))
    {
        *dest = paint::cr(paint::hex(space.to_display(*c)));
    }
    result
}
fn endpoints(size: [i32; 2], vertical: bool) -> [[i32; 2]; 2] {
    let [x, y] = size.map(|n| n - 1);
    if vertical {
        [[x / 2, 0], [x / 2, y.max(1)]]
    } else {
        [[0, y / 2], [x.max(1), y / 2]]
    }
}
impl Editor {
    fn new(a: &App, id: &str) -> Option<Self> {
        let d = a.work.doc();
        let size = [d.width() as i32, d.height() as i32];
        let [start, end] = endpoints(size, size[0] < 2);
        let space = ColourSpace::new(d);
        let presets = presets(a, &space);
        let mut bar = stops::Bar::default();
        if id == "spatial.edit" {
            bar.stops = d.spatial_stops(d.active())?.clone();
            bar.selected = (!bar.stops.is_empty()).then_some(0);
        }
        let spec = match id {
            "spatial.solid" | "spatial.gradient" => SpatialFill {
                shape: if id == "spatial.solid" {
                    FillShape::Solid
                } else {
                    FillShape::Linear
                },
                start,
                end,
                spread: FillSpread::Extend,
                colors: [a.work.brush.rgb, a.work.bg].map(|[r, g, b]| [r, g, b, 255]),
            },
            "spatial.edit" => d.spatial_fill(d.active())?,
            _ => return None,
        };
        Some(Self {
            bar,
            space,
            spec,
            size,
            lang: a.work.lang(),
            presets,
            dragging: None,
        })
    }
    fn form(&self) -> Form {
        let l = self.lang;
        let mut f = Form::new(title(l).trim_end_matches('…'), 369, 265);
        f.control(0x82, PREVIEW, WS_DISABLED | 0x000d, [9, 10, 143, 130], "");
        f.label(
            201,
            [9, 146, 143, 30],
            tr(
                l,
                [
                    "拖曳兩端調整方向及範圍。預覽僅顯示填色本身。",
                    "拖动两端调整方向和范围。预览只显示填充本身。",
                    "両端をドラッグして方向と範囲を調整。塗りのみを表示します。",
                    "Drag the endpoints to set direction and extent. Preview shows the fill alone.",
                    "양 끝점을 끌어 방향과 범위를 조절합니다. 채우기만 표시됩니다.",
                ],
            ),
        );
        let style = WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32;
        f.control(0x85, SHAPE, style, [161, 10, 94, 90], "");
        f.control(0x85, SPREAD, style, [260, 10, 100, 90], "");
        f.label(
            202,
            [161, 33, 149, 14],
            tr(
                l,
                [
                    "橢圓軸比 (%)",
                    "椭圆轴比 (%)",
                    "楕円の軸比 (%)",
                    "Ellipse axis ratio (%)",
                    "타원 축 비율 (%)",
                ],
            ),
        );
        f.edit(RATIO, [311, 30, 49, 16], "50");
        f.label(203, [161, 52, 65, 12], "HEX");
        f.label(
            204,
            [231, 52, 43, 12],
            tr(
                l,
                ["不透明 %", "不透明 %", "不透明 %", "Alpha %", "불투명 %"],
            ),
        );
        f.label(205, [276, 52, 40, 12], "X  px");
        f.label(206, [319, 52, 40, 12], "Y  px");
        for i in 0..2 {
            let y = 67 + i as u16 * 26;
            f.control(
                0x80,
                PICK + i,
                WS_TABSTOP | BS_OWNERDRAW as u32,
                [161, y, 17, 16],
                "",
            );
            f.edit(COLOR + i, [181, y, 48, 16], "");
            f.edit(ALPHA + i, [231, y, 39, 16], "");
            f.edit(X + i, [275, y, 40, 16], "");
            f.edit(Y + i, [319, y, 41, 16], "");
        }
        f.button(
            FLIP,
            [161, 120, 64, 18],
            tr(
                l,
                [
                    "交換顏色",
                    "交换颜色",
                    "色を反転",
                    "Swap colours",
                    "색상 교환",
                ],
            ),
        );
        f.button(
            HORIZONTAL,
            [229, 120, 63, 18],
            tr(l, ["水平", "水平", "水平", "Horizontal", "가로"]),
        );
        f.button(
            VERTICAL,
            [296, 120, 64, 18],
            tr(l, ["垂直", "垂直", "垂直", "Vertical", "세로"]),
        );
        f.label(NOTE, [161, 146, 199, 30], "");
        stops::fields(&mut f, l);
        f.button(
            IDCANCEL,
            [230, 237, 62, 18],
            l.text("取消", "キャンセル", "Cancel"),
        );
        f.button(IDOK, [298, 237, 62, 18], l.text("確定", "決定", "OK"));
        f
    }
    unsafe fn init(&mut self, h: HWND) {
        let l = self.lang;
        let combo = |id, items: [&str; 4], selected| {
            for text in items {
                SendDlgItemMessageW(h, id, CB_ADDSTRING, 0, wide(text).as_ptr() as isize);
            }
            SendDlgItemMessageW(h, id, CB_SETCURSEL, selected, 0);
        };
        combo(
            SHAPE,
            [
                names(l, true),
                tr(l, ["直線", "直线", "直線", "Linear", "선형"]),
                tr(l, ["圓形", "圆形", "円", "Radial", "원형"]),
                tr(l, ["橢圓", "椭圆", "楕円", "Ellipse", "타원"]),
            ],
            match self.spec.shape {
                FillShape::Solid => 0,
                FillShape::Linear => 1,
                FillShape::Radial => 2,
                FillShape::Ellipse(_) => 3,
            },
        );
        combo(
            SPREAD,
            [
                tr(l, ["延伸", "延伸", "繰り返しなし", "Extend", "연장"]),
                tr(l, ["重複", "重复", "繰り返し", "Repeat", "반복"]),
                tr(
                    l,
                    ["鏡像重複", "镜像重复", "折り返し", "Reflect", "반전 반복"],
                ),
                tr(
                    l,
                    [
                        "外側透明",
                        "外侧透明",
                        "範囲外は透明",
                        "Transparent outside",
                        "바깥쪽 투명",
                    ],
                ),
            ],
            self.spec.spread as usize,
        );
        if let FillShape::Ellipse(k) = self.spec.shape {
            caption(h, RATIO, &k.to_string());
        }
        self.fields(h);
        self.refresh(h);
    }
    unsafe fn fields(&self, h: HWND) {
        self.stop_fields(h);
        for i in 0..2 {
            let c = self.spec.colors[i as usize];
            caption(h, COLOR + i, &hex_color(rgb(c)));
            caption(h, ALPHA + i, &format!("{:.1}", c[3] as f64 * 100. / 255.));
        }
        self.position(h);
    }
    unsafe fn position(&self, h: HWND) {
        for (i, [x, y]) in [self.spec.start, self.spec.end].into_iter().enumerate() {
            caption(h, X + i as i32, &x.to_string());
            caption(h, Y + i as i32, &y.to_string());
        }
    }
    unsafe fn read(&self, h: HWND) -> Option<SpatialFill> {
        let mut spec = self.spec;
        let selected = |id| SendDlgItemMessageW(h, id, CB_GETCURSEL, 0, 0);
        spec.shape = match selected(SHAPE) {
            0 => FillShape::Solid,
            1 => FillShape::Linear,
            2 => FillShape::Radial,
            3 => FillShape::Ellipse(value(h, RATIO).parse().ok()?),
            _ => return None,
        };
        spec.spread = match selected(SPREAD) {
            0 => FillSpread::Extend,
            1 => FillSpread::Repeat,
            2 => FillSpread::Reflect,
            3 => FillSpread::Transparent,
            _ => return None,
        };
        for i in 0..2 {
            if i == 1 && spec.shape == FillShape::Solid {
                break;
            }
            let [r, g, b] = rgb_hex(&value(h, COLOR + i))?;
            let a = value(h, ALPHA + i).parse::<f64>().ok()?;
            if !(0.0..=100.).contains(&a) {
                return None;
            }
            spec.colors[i as usize] = [r, g, b, (a * 255. / 100.).round() as u8];
            if spec.shape != FillShape::Solid {
                let at = if i == 0 {
                    &mut spec.start
                } else {
                    &mut spec.end
                };
                *at = [value(h, X + i).parse().ok()?, value(h, Y + i).parse().ok()?];
            }
        }
        spec.valid().then_some(spec)
    }
    unsafe fn refresh(&mut self, h: HWND) {
        let shape = SendDlgItemMessageW(h, SHAPE, CB_GETCURSEL, 0, 0);
        for id in [
            SPREAD,
            X,
            Y,
            X + 1,
            Y + 1,
            COLOR + 1,
            ALPHA + 1,
            PICK + 1,
            FLIP,
            HORIZONTAL,
            VERTICAL,
        ] {
            enable(h, id, shape != 0);
        }
        enable(h, RATIO, shape == 3);
        let spec = self.read_stop(h, shape != 0).and_then(|_| self.read(h));
        enable(h, IDOK, spec.is_some());
        if let Some(s) = spec {
            self.spec = s;
            caption(
                h,
                NOTE,
                tr(
                    self.lang,
                    [
                        "選區會成為蒙版。請畫在蒙版上，直接改像素將無法再編輯填色。",
                        "选区会成为蒙版。请在蒙版上绘制，直接改像素将无法再编辑填充。",
                        "選択範囲をマスクにします。画素を直接描き変えると塗りは再編集できません。",
                        "The selection becomes a mask. Paint on the mask to keep the fill editable.",
                        "선택 영역이 마스크가 됩니다. 채우기를 다시 편집하려면 마스크에 그리세요.",
                    ],
                ),
            );
            for id in [PREVIEW, PICK, PICK + 1, stops::STRIP, stops::SWATCH] {
                InvalidateRect(GetDlgItem(h, id), null_mut(), 0);
            }
        } else {
            caption(
                h,
                NOTE,
                tr(
                    self.lang,
                    [
                        "請檢查色碼、數值及端點位置。兩端不能重疊。",
                        "请检查色值、数值与端点位置。两端不能重合。",
                        "色・数値・位置を確認してください。両端は重ねられません。",
                        "Check colours and values. The two endpoints must differ.",
                        "색상과 수치를 확인하세요. 두 끝점이 달라야 합니다.",
                    ],
                ),
            );
        }
    }
    unsafe fn pick(&mut self, h: HWND, i: i32) {
        if let Some(c) = pick_rgb(
            h,
            rgb(self.spec.colors[i as usize]),
            &self.space,
            &mut self.presets,
        ) {
            caption(h, COLOR + i, &hex_color(c));
        }
    }
}
impl Panel for Editor {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => self.init(h),
            WM_DRAWITEM if l != 0 => return self.draw(&*(l as *const DRAWITEMSTRUCT)) as isize,
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE => {
                return (self.bar_pointer(h, m, l) || self.pointer(h, m, l)) as isize;
            }
            WM_CAPTURECHANGED => {
                self.dragging = None;
                self.bar.drag_x = None;
            }
            WM_COMMAND => {
                let id = (w & 65535) as i32;
                match id {
                    stops::ADD | stops::REMOVE | stops::SWATCH => self.stop_command(h, id),
                    IDOK => {
                        if let Some(spec) = self.read(h)
                            && self.read_stop(h, spec.shape != FillShape::Solid).is_some()
                        {
                            self.spec = spec;
                            EndDialog(h, 1);
                        }
                    }
                    IDCANCEL => {
                        EndDialog(h, 0);
                    }
                    FLIP => {
                        if self.read(h).is_none() {
                            return 1;
                        }
                        self.spec.colors.swap(0, 1);
                        self.bar.stops.reverse();
                        self.bar.selected = self
                            .bar
                            .selected
                            .map(|i| self.bar.stops.points().len() - 1 - i);
                        self.fields(h);
                        self.refresh(h);
                    }
                    HORIZONTAL | VERTICAL => {
                        [self.spec.start, self.spec.end] = endpoints(self.size, id == VERTICAL);
                        self.position(h);
                        self.refresh(h)
                    }
                    n if n == PICK || n == PICK + 1 => {
                        self.pick(h, n - PICK);
                        self.refresh(h)
                    }
                    _ if w >> 16 == EN_CHANGE as usize || w >> 16 == CBN_SELCHANGE as usize => {
                        self.refresh(h)
                    }
                    _ => return 0,
                }
            }
            _ => return 0,
        }
        1
    }
}

pub(crate) unsafe fn run(a: &mut App, h: HWND, id: &str) -> Result<(), String> {
    if matches!(id, "spatial.style" | "spatial.tint" | "spatial.reset") {
        return style::run(a, h, id);
    }
    let l = a.work.lang();
    let mut editor = Editor::new(a, id).ok_or_else(|| title(l).to_owned())?;
    let old = editor.spec;
    let old_stops = editor.bar.stops.clone();
    if !editor.space.is_supported() {
        return Err(profile_error(l).to_owned());
    }
    if editor.form().show(h, a.painter(), &mut editor)? != 1 {
        return Ok(());
    }
    let fill = editor.spec;
    let ok = if id == "spatial.edit" {
        fill == old && old_stops == editor.bar.stops
            || a.work.e.edit_spatial_gradient(fill, editor.bar.stops)
    } else {
        a.work.e.add_spatial_gradient(
            names(l, fill.shape == FillShape::Solid),
            fill,
            editor.bar.stops,
        )
    };
    if ok {
        Ok(())
    } else {
        Err(tr(l,[
            "未變更圖層。請確認圖層未鎖定、容量足夠，且沒有直接修改填色像素或裁切至畫布外。",
            "图层未更改。请确认图层未锁定、容量足够，且未直接修改填充像素或裁切至画布外。",
            "変更できません。ロック、容量、塗りの直接編集、キャンバス外の画素を確認してください。",
            "No layer was changed. Check locks, capacity, direct pixel edits and off-canvas pixels.",
            "레이어를 변경하지 않았습니다. 잠금, 용량, 직접 수정한 픽셀과 캔버스 밖의 픽셀을 확인하세요."
        ]).to_owned())
    }
}
fn profile_error(l: Lang) -> &'static str {
    tr(
        l,
        [
            "無法轉換文件色彩描述檔。",
            "无法转换文档颜色配置文件。",
            "原稿のカラープロファイルを変換できません。",
            "Cannot convert the document colour profile.",
            "문서의 색상 프로파일을 변환할 수 없습니다.",
        ],
    )
}
