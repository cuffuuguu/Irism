//! Relative edits are made against a fixed frame. A dialog only proposes a
//! quad. Enter or Apply on the canvas remains the single document edit.
use super::*;
use publishing::{Form, Panel, caption, enable, value};

const DX: i32 = 301;
const DY: i32 = 302;
const ANGLE: i32 = 303;
const W: i32 = 304;
const H: i32 = 305;
const PX_W: i32 = 306;
const PX_H: i32 = 307;
const LINK: i32 = 308;
const SUMMARY: i32 = 309;
const PIVOT_X: i32 = 310;
const PIVOT_Y: i32 = 311;
const CENTER: i32 = 312;

fn tr(lang: Lang, labels: [&'static str; 5]) -> &'static str {
    labels[match lang {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

pub(super) fn button(l: Lang) -> &'static str {
    tr(l, ["數值…", "数值…", "数値…", "Values…", "수치…"])
}

pub(super) fn mesh_notice(l: Lang) -> &'static str {
    tr(
        l,
        [
            "請先將畫布外的內容移回，或選取要變形的範圍",
            "请先将画布外的内容移回，或选择要变形的范围",
            "描画をキャンバス内に戻すか、変形したい範囲を選択してください",
            "Move off-canvas artwork back or select an area to warp",
            "캔버스 밖의 그림을 다시 옮기거나 변형할 영역을 선택하세요",
        ],
    )
}

pub(super) fn numbers<const N: usize>(input: &str) -> Option<[f64; N]> {
    let mut parts = input
        .split(|c: char| {
            c.is_whitespace() || matches!(c, ',' | '，' | '、' | '×' | 'x' | '%' | '°')
        })
        .filter(|part| !part.is_empty());
    let mut result = [0.; N];
    for v in &mut result {
        *v = parts
            .next()?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())?;
    }
    parts.next().is_none().then_some(result)
}

fn decimal(v: f64) -> String {
    format!("{v:.6}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

struct Adjust {
    pivot: Option<P>,
    next_pivot: Option<P>,
    lang: Lang,
    bounds: [usize; 4],
    start: Quad,
    size: P,
    // Keep full precision even when the paired field is rounded for display.
    percent: [Option<f64>; 2],
    axis: usize,
    result: Option<Quad>,
}

impl Adjust {
    fn new(lang: Lang, s: &TransformUi) -> Self {
        let [w, h, _] = geometry::measures(s.quad);
        Self {
            pivot: s.pivot,
            next_pivot: s.pivot,
            lang,
            bounds: s.bounds,
            start: s.quad,
            size: [w, h],
            percent: [Some(100.); 2],
            axis: 0,
            result: None,
        }
    }
    fn form(&self) -> Form {
        let l = self.lang;
        let mut f = Form::new(
            tr(
                l,
                [
                    "數值變形",
                    "数值变形",
                    "数値で変形",
                    "Numeric transform",
                    "수치 변형",
                ],
            ),
            288,
            207,
        );
        for (id, x, title) in [
            (
                DX,
                12,
                tr(l, ["位移 X", "位移 X", "X移動量", "Offset X", "X 이동"]),
            ),
            (
                DY,
                102,
                tr(l, ["位移 Y", "位移 Y", "Y移動量", "Offset Y", "Y 이동"]),
            ),
            (
                ANGLE,
                192,
                tr(l, ["旋轉", "旋转", "回転角度", "Rotate by", "회전"]),
            ),
        ] {
            f.label(id + 100, [x, 9, 84, 13], title);
            f.edit(id, [x, 23, 65, 17], "0");
            f.label(
                id + 200,
                [x + 68, 25, 16, 13],
                if id == ANGLE { "°" } else { "px" },
            );
        }
        for (id, y, title) in [
            (W, 51, tr(l, ["寬度", "宽度", "幅", "Width", "너비"])),
            (H, 74, tr(l, ["高度", "高度", "高さ", "Height", "높이"])),
        ] {
            f.label(id + 100, [12, y + 2, 52, 14], title);
            f.edit(id, [66, y, 76, 17], "100");
            f.label(id + 200, [146, y + 2, 15, 14], "%");
            f.edit(
                id + 2,
                [170, y, 86, 17],
                &decimal(self.size[(id - W) as usize]),
            );
            f.label(id + 202, [260, y + 2, 16, 14], "px");
        }
        f.control(
            0x80,
            LINK,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [12, 96, 258, 15],
            tr(
                l,
                [
                    "鎖定比例",
                    "锁定比例",
                    "縦横比を固定",
                    "Lock aspect ratio",
                    "가로 세로 비율 고정",
                ],
            ),
        );
        let [x, y] = self.pivot.unwrap_or_else(|| center(self.start));
        f.label(
            PIVOT_X + 100,
            [12, 118, 53, 14],
            tr(
                l,
                ["旋轉中心", "旋转中心", "回転中心", "Pivot", "회전 중심"],
            ),
        );
        for (id, x0, axis, num) in [(PIVOT_X, 66, "X", x), (PIVOT_Y, 146, "Y", y)] {
            f.label(id + 200, [x0, 118, 12, 14], axis);
            f.edit(id, [x0 + 12, 115, 63, 17], &decimal(num));
        }
        f.button(
            CENTER,
            [225, 114, 51, 19],
            tr(l, ["置中", "居中", "中央", "Center", "중앙"]),
        );
        f.label(SUMMARY, [12, 145, 264, 18], "");
        f.button(
            IDCANCEL,
            [140, 175, 64, 20],
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        f.button(
            IDOK,
            [212, 175, 64, 20],
            tr(l, ["預覽", "预览", "プレビュー", "Preview", "미리 보기"]),
        );
        f
    }
    unsafe fn resize(&mut self, h: HWND, id: i32) {
        if id != LINK {
            self.axis = usize::from(matches!(id, H | PX_H));
            self.percent[self.axis] = numbers::<1>(&value(h, id)).map(|[v]| {
                if id >= PX_W {
                    v * 100. / self.size[self.axis]
                } else {
                    v
                }
            });
        }
        let Some(p) = self.percent[self.axis] else {
            return;
        };
        let linked = SendDlgItemMessageW(h, LINK, BM_GETCHECK, 0, 0) != 0;
        for axis in 0..2 {
            if axis != self.axis {
                if !linked {
                    continue;
                }
                self.percent[axis] = Some(p.abs().copysign(self.percent[axis].unwrap_or(100.)));
            }
            let percent = self.percent[axis].unwrap();
            let field = W + axis as i32;
            if field != id {
                caption(h, field, &decimal(percent));
            }
            if field + 2 != id {
                caption(h, field + 2, &decimal(percent * self.size[axis] / 100.));
            }
        }
    }
    unsafe fn update(&mut self, h: HWND) {
        let read = |id| numbers::<1>(&value(h, id)).map(|[v]| v);
        let [w, height] = self.percent;
        self.result = (|| {
            let old = self.pivot.unwrap_or_else(|| center(self.start));
            let coordinate = |id, initial: f64| {
                if value(h, id) == decimal(initial) {
                    Some(initial)
                } else {
                    read(id)
                }
            };
            let p = [coordinate(PIVOT_X, old[0])?, coordinate(PIVOT_Y, old[1])?];
            let delta = [read(DX)?, read(DY)?];
            let next = add(p, delta);
            if next.iter().any(|v| v.abs() > 1_000_000.) {
                return None;
            }
            self.next_pivot = (p != center(self.start)).then_some(next);
            let q = geometry::adjust_about(
                self.start,
                [delta[0], delta[1], w?, height?, read(ANGLE)?],
                p,
            )?;
            Transform::quad(self.bounds, q).map(|_| q)
        })();
        let text = if let Some(q) = self.result {
            let [w, h, angle] = geometry::measures(q);
            let [x, y] = center(q);
            format!("{w:.2} × {h:.2} px    ·    {angle:.2}°    ·    X {x:.2}   Y {y:.2}")
        } else {
            tr(
                self.lang,
                [
                    "請檢查數值和縮放比例",
                    "请检查数值和缩放比例",
                    "数値と倍率を確認してください",
                    "Check values and scale",
                    "값과 배율을 확인하세요",
                ],
            )
            .into()
        };
        caption(h, SUMMARY, &text);
        enable(h, IDOK, self.result.is_some());
    }
}

impl Panel for Adjust {
    unsafe fn event(&mut self, h: HWND, message: u32, w: WPARAM, _: LPARAM) -> isize {
        let id = w as u16 as i32;
        match message {
            WM_INITDIALOG => self.update(h),
            WM_COMMAND if id == CENTER => {
                let [x, y] = center(self.start);
                self.pivot = None;
                caption(h, PIVOT_X, &decimal(x));
                caption(h, PIVOT_Y, &decimal(y));
                self.update(h);
            }
            WM_COMMAND if matches!(id, PIVOT_X | PIVOT_Y) && w >> 16 == EN_CHANGE as usize => {
                self.update(h)
            }
            WM_COMMAND
                if (id == LINK || (DX..=PX_H).contains(&id) && w >> 16 == EN_CHANGE as usize) =>
            {
                // Preserve the original five-value paste workflow in the
                // first field without rounding through the display strings.
                if id == DX
                    && let Some([x, y, w, height, angle]) = numbers::<5>(&value(h, DX))
                {
                    self.percent = [Some(w), Some(height)];
                    for (field, v) in [(DX, x), (DY, y), (W, w), (H, height), (ANGLE, angle)] {
                        caption(h, field, &v.to_string());
                    }
                    for axis in 0..2 {
                        caption(
                            h,
                            PX_W + axis as i32,
                            &decimal(self.size[axis] * [w, height][axis] / 100.),
                        );
                    }
                    if w.abs() != height.abs() {
                        SendDlgItemMessageW(h, LINK, BM_SETCHECK, 0, 0);
                    }
                }
                if id >= W {
                    self.resize(h, id);
                }
                self.update(h);
            }
            WM_COMMAND if id == IDOK => {
                self.update(h);
                if self.result.is_some() {
                    EndDialog(h, 1);
                }
            }
            WM_COMMAND if id == IDCANCEL => {
                EndDialog(h, 0);
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            _ => return 0,
        }
        1
    }
}

impl App {
    pub(super) unsafe fn transform_parameters(&mut self, h: HWND, id: &str) {
        let started = self.transform_ui.is_none();
        let mode = if id == "warp" {
            TransformMode::Free
        } else {
            TransformMode::ScaleRotate
        };
        if started && !self.transform_start(mode, false) {
            return;
        }
        let s = self.transform_ui.as_ref().unwrap();
        if s.mesh.is_some() || s.moving {
            self.transform_notice();
            return;
        }
        let l = self.work.lang();
        if id == "warp" {
            let initial = s
                .quad
                .iter()
                .flatten()
                .map(f64::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            let title = tr(
                l,
                [
                    "四角 XY，左上起順時針",
                    "四角 XY，从左上顺时针",
                    "四隅のX・Y座標を左上から時計回りに入力",
                    "Four XY pairs, clockwise from top left",
                    "왼쪽 위부터 시계 방향으로 네 모서리 XY",
                ],
            );
            if let Some(value) = dialogs::prompt(h, l, title, &initial) {
                if self.transform_ui.as_mut().unwrap().numeric(id, &value) {
                    return;
                }
                msg(
                    h,
                    tr(
                        l,
                        [
                            "請檢查四角座標",
                            "请检查四角坐标",
                            "四隅の座標を確認してください",
                            "Check the corner coordinates",
                            "모서리 좌표를 확인하세요",
                        ],
                    ),
                    MB_ICONWARNING,
                );
            }
        } else {
            let mut panel = Adjust::new(l, s);
            match panel.form().show(h, self.painter(), &mut panel) {
                Ok(1) => {
                    if let Some(q) = panel.result {
                        self.transform_ui
                            .as_mut()
                            .unwrap()
                            .propose_frame(q, panel.next_pivot);
                        return;
                    }
                }
                Err(err) => {
                    msg(h, &err, MB_ICONERROR);
                }
                _ => {}
            }
        }
        if started {
            self.end_transform(false);
        }
    }
}
