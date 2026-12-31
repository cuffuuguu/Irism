//! Render masks in a private dialog. Only a validated radius is returned to
//! normal command dispatch. No document mutation happens in the preview.
use super::*;
use crate::publishing::{Form, Panel, caption, enable, value};
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
const RADIUS: i32 = 510;
const LESS: i32 = 511;
const MORE: i32 = 512;
const BEFORE: i32 = 513;
const AFTER: i32 = 514;
const INFO: i32 = 515;

struct Proof<'a> {
    sel: &'a Selection,
    size: [usize; 2],
    mode: SelectionEdge,
    l: Lang,
    pixels: Vec<[u8; 2]>,
    radius: Option<usize>,
}
impl Proof<'_> {
    fn form(&self, initial: &str) -> Form {
        let l = self.l;
        let mut f = Form::new(self.mode.title(l), 350, 199);
        f.label(
            520,
            [10, 8, 160, 13],
            tr(l, ["原選區", "原选区", "変更前", "Before", "변경 전"]),
        );
        f.label(
            521,
            [178, 8, 160, 13],
            tr(
                l,
                [
                    "邊緣預覽",
                    "边缘预览",
                    "境界のプレビュー",
                    "Edge preview",
                    "경계 미리 보기",
                ],
            ),
        );
        f.control(0x82, BEFORE, 13, [10, 23, 162, 99], "");
        f.control(0x82, AFTER, 13, [178, 23, 162, 99], "");
        f.label(INFO, [10, 128, 330, 27], edge_hint(self.mode, l));
        f.edit(RADIUS, [37, 167, 42, 17], initial);
        f.button(LESS, [10, 166, 24, 19], "−");
        f.button(MORE, [82, 166, 24, 19], "+");
        f.label(522, [111, 169, 85, 14], "px  (1–256)");
        f.button(
            IDCANCEL,
            [198, 165, 68, 21],
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        f.button(
            IDOK,
            [272, 165, 68, 21],
            tr(l, ["套用", "应用", "確定", "Apply", "적용"]),
        );
        f
    }
    unsafe fn refresh(&mut self, h: HWND) {
        self.radius = value(h, RADIUS)
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=256).contains(n));
        enable(h, IDOK, self.radius.is_some());
        enable(h, LESS, self.radius.is_some_and(|n| n > 1));
        enable(h, MORE, self.radius.is_some_and(|n| n < 256));
        if let Some(n) = self.radius {
            self.pixels = self.sel.edge_proof(self.size, self.mode, n);
            let [x, y, right, bottom] = self.sel.bounds();
            let detail =
                if self.mode == SelectionEdge::Shrink && (right - x).min(bottom - y) <= n * 2 {
                    tr(
                        self.l,
                        [
                            "套用後選區會消失。",
                            "应用后选区将消失。",
                            "確定すると選択範囲がなくなります。",
                            "Applying will clear this selection.",
                            "적용하면 선택 영역이 사라집니다.",
                        ],
                    )
                } else if n > 24 {
                    tr(
                        self.l,
                        [
                            "縮小預覽",
                            "缩小预览",
                            "縮小表示",
                            "Reduced preview",
                            "축소 미리 보기",
                        ],
                    )
                } else {
                    tr(
                        self.l,
                        [
                            "局部預覽",
                            "局部预览",
                            "部分プレビュー",
                            "Detail preview",
                            "부분 미리 보기",
                        ],
                    )
                };
            caption(
                h,
                INFO,
                &format!("{}   ·   {detail}", edge_hint(self.mode, self.l)),
            );
        } else {
            self.pixels.clear();
            caption(
                h,
                INFO,
                tr(
                    self.l,
                    [
                        "請輸入 1–256 整數。",
                        "请输入 1–256 整数。",
                        "1～256の整数を入力してください。",
                        "Enter a whole number from 1 to 256.",
                        "1~256 사이의 정수를 입력하세요.",
                    ],
                ),
            );
        }
        for id in [BEFORE, AFTER] {
            InvalidateRect(GetDlgItem(h, id), null_mut(), 0);
        }
    }
    unsafe fn paint(&self, draw: &DRAWITEMSTRUCT, channel: usize) {
        let r = draw.rcItem;
        paint::fill(draw.hDC, r, 0x1c1e23);
        if self.pixels.is_empty() {
            return;
        }
        let bgra: Vec<u32> = self
            .pixels
            .iter()
            .map(|a| {
                let v = a[channel] as u32;
                let channel = |from: u32, to: u32| (from * (255 - v) + to * v + 127) / 255;
                (channel(34, 125) << 16) | (channel(39, 222) << 8) | channel(46, 241)
            })
            .collect();
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let scale = (w as f32 / 192.).min(h as f32 / 128.);
        let (x, y) = ((192. * scale).round() as i32, (128. * scale).round() as i32);
        paint::dib(
            draw.hDC,
            rect(r.left + (w - x) / 2, r.top + (h - y) / 2, x, y),
            192,
            128,
            bgra.as_ptr().cast(),
            true,
        );
    }
}
impl Panel for Proof<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
        let id = (w & 0xffff) as i32;
        match m {
            WM_INITDIALOG => self.refresh(h),
            WM_DRAWITEM if l != 0 && matches!(id, BEFORE | AFTER) => {
                self.paint(&*(l as *const DRAWITEMSTRUCT), usize::from(id == AFTER))
            }
            WM_COMMAND if id == RADIUS && w >> 16 == EN_CHANGE as usize => self.refresh(h),
            WM_COMMAND if w >> 16 == 0 => match id {
                IDOK if self.radius.is_some() => {
                    EndDialog(h, 1);
                }
                IDCANCEL => {
                    EndDialog(h, 0);
                }
                LESS | MORE => {
                    if let Some(n) = self.radius {
                        let next = if id == LESS {
                            n.saturating_sub(1)
                        } else {
                            n + 1
                        };
                        caption(h, RADIUS, &next.clamp(1, 256).to_string());
                        self.refresh(h);
                    }
                }
                _ => return 0,
            },
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            _ => return 0,
        }
        1
    }
}
impl App {
    pub(crate) unsafe fn edge_prompt(
        &self,
        h: HWND,
        mode: SelectionEdge,
        initial: &str,
    ) -> Result<Option<String>, String> {
        let Some(sel) = self.work.e.selection() else {
            return Ok(None);
        };
        let d = self.work.doc();
        let mut proof = Proof {
            sel,
            size: [d.width(), d.height()],
            mode,
            l: self.work.lang(),
            pixels: vec![],
            radius: None,
        };
        let ok = proof.form(initial).show(h, self.painter(), &mut proof)? == 1;
        Ok(proof.radius.filter(|_| ok).map(|v| v.to_string()))
    }
}
