//! Single-page delivery. A dialog only describes the copy and never edits the canvas.
use super::*;
use migration::tr;
use publishing::{Form, Panel, caption, enable, value};

const EDGE: i32 = 201;
const QUALITY: i32 = 202;
const SRGB: i32 = 203;
const SUMMARY: i32 = 204;
const FULL: i32 = 205;
const QUALITY_LABEL: i32 = 206;

struct CopyDialog {
    l: Lang,
    kind: Raster,
    white: bool,
    dims: (usize, usize),
    dpi: u16,
    profile: String,
    result: Option<RasterCopyOptions>,
}
impl CopyDialog {
    fn new(d: &Snapshot, kind: Raster, white: bool, l: Lang) -> Self {
        Self {
            l,
            kind,
            white,
            dims: (d.width(), d.height()),
            dpi: d.settings().dpi,
            profile: if kind.print() {
                d.proof_name().to_owned()
            } else {
                d.settings().profile_name.clone()
            },
            result: None,
        }
    }
    fn jpeg(&self) -> bool {
        matches!(self.kind, Raster::Jpeg | Raster::CmykJpeg)
    }
    fn limit(&self) -> usize {
        self.dims.0.max(self.dims.1).min(self.kind.max_edge())
    }
    fn form(&self) -> Form {
        let l = self.l;
        let mut f = Form::new(
            tr(
                l,
                [
                    "匯出點陣副本",
                    "导出栅格副本",
                    "画像の書き出し",
                    "Export image copy",
                    "이미지 사본 내보내기",
                ],
            ),
            342,
            212,
        );
        let space = if self.kind.print() {
            "CMYK"
        } else if self.white {
            "RGB"
        } else {
            "RGBA"
        };
        f.label(
            -1,
            [12, 10, 318, 17],
            &format!(
                "{}   ·   {space}      {} × {} px",
                self.kind.ext().to_uppercase(),
                self.dims.0,
                self.dims.1
            ),
        );
        f.label(
            -1,
            [12, 35, 86, 15],
            tr(
                l,
                [
                    "長邊（像素）",
                    "长边（像素）",
                    "長辺（px）",
                    "Long edge (px)",
                    "긴 변 (px)",
                ],
            ),
        );
        f.edit(EDGE, [103, 32, 65, 17], &self.limit().to_string());
        let full = if self.dims.0.max(self.dims.1) > self.limit() {
            tr(
                l,
                [
                    "格式上限",
                    "格式上限",
                    "形式の上限",
                    "Format limit",
                    "최대 크기",
                ],
            )
        } else {
            tr(
                l,
                ["原尺寸", "原尺寸", "原寸", "Original size", "원본 크기"],
            )
        };
        f.button(FULL, [175, 31, 90, 19], full);
        f.label(
            QUALITY_LABEL,
            [12, 59, 86, 15],
            tr(
                l,
                [
                    "JPEG 品質",
                    "JPEG 质量",
                    "JPEG 画質",
                    "JPEG quality",
                    "JPEG 품질",
                ],
            ),
        );
        f.edit(
            QUALITY,
            [103, 56, 65, 17],
            &RasterCopyOptions::default().jpeg_quality.to_string(),
        );
        f.label(
            -1,
            [178, 59, 105, 15],
            if self.jpeg() { "1 – 100" } else { "—" },
        );
        f.control(
            0x80,
            SRGB,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [12, 82, 318, 16],
            tr(
                l,
                [
                    "只將副本轉換為 sRGB（適合網路）",
                    "仅将副本转换为 sRGB（适合网络）",
                    "書き出す画像だけを sRGB に変換（Web 用）",
                    "Convert the copy to sRGB for web",
                    "사본만 sRGB로 변환 (웹용)",
                ],
            ),
        );
        f.label(SUMMARY, [12, 106, 318, 30], "");
        f.label(-1,[12,139,318,34],tr(l,[
            "只合併本頁，排除參考與練習層。遇到同名檔會自動編號，保留原檔。",
            "仅合并本页，排除参考和练习图层。遇到同名文件会自动编号，保留原文件。",
            "現在のページのキャンバス内だけを統合します。参考資料・下描き・練習用レイヤーは除きます。同名のファイルがある場合は連番を付けます。",
            "Flattens this page without reference or practice layers. Existing files are kept and copies are numbered automatically.",
            "현재 페이지만 병합하고 참조 및 연습 레이어는 제외합니다. 이름이 같으면 원본을 보존하고 번호를 붙입니다."]));
        f.button(
            IDCANCEL,
            [176, 180, 67, 20],
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        f.button(
            IDOK,
            [249, 180, 81, 20],
            tr(
                l,
                [
                    "選擇檔名…",
                    "选择文件名…",
                    "保存先…",
                    "Choose file…",
                    "저장 위치…",
                ],
            ),
        );
        f
    }
    unsafe fn refresh(&self, h: HWND) -> Option<RasterCopyOptions> {
        let l = self.l;
        let long_edge = value(h, EDGE).parse::<usize>().unwrap_or(0);
        let quality = if self.jpeg() {
            value(h, QUALITY).parse::<u8>().unwrap_or(0)
        } else {
            RasterCopyOptions::default().jpeg_quality
        };
        let options = RasterCopyOptions {
            long_edge: Some(long_edge),
            jpeg_quality: quality,
            to_srgb: !self.kind.print() && SendDlgItemMessageW(h, SRGB, BM_GETCHECK, 0, 0) == 1,
        };
        let dimensions = options.dimensions(self.kind, self.dims.0, self.dims.1);
        let text = if let Some((w, h)) = dimensions {
            let icc = if options.to_srgb {
                "sRGB"
            } else {
                &self.profile
            };
            let density = if self.kind == Raster::WebP {
                String::new()
            } else {
                format!("   ·   {} dpi", self.dpi)
            };
            format!("{w} × {h} px{density}\r\nICC   ·   {icc}")
        } else if !(1..=self.limit()).contains(&long_edge) {
            format!(
                "{}  1 – {} px",
                tr(
                    l,
                    [
                        "請輸入長邊範圍",
                        "请输入长边范围",
                        "長辺の指定範囲",
                        "Long edge range",
                        "긴 변 범위"
                    ]
                ),
                self.limit()
            )
        } else {
            tr(
                l,
                [
                    "JPEG 品質請填 1 至 100。",
                    "JPEG 质量请输入 1 至 100。",
                    "JPEG の画質を 1～100 で指定してください。",
                    "Enter a JPEG quality from 1 to 100.",
                    "JPEG 품질은 1~100으로 지정하세요.",
                ],
            )
            .to_owned()
        };
        caption(h, SUMMARY, &text);
        enable(h, IDOK, dimensions.is_some());
        dimensions.map(|_| options)
    }
}

impl Panel for CopyDialog {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        let id = w as u16 as i32;
        match m {
            WM_INITDIALOG => {
                enable(h, QUALITY, self.jpeg());
                enable(h, QUALITY_LABEL, self.jpeg());
                enable(h, SRGB, !self.kind.print());
                if !self.jpeg() {
                    caption(h, QUALITY, "");
                }
                self.refresh(h);
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND if id == IDCANCEL => {
                EndDialog(h, 0);
            }
            WM_COMMAND if id == IDOK => {
                self.result = self.refresh(h);
                if self.result.is_some() {
                    EndDialog(h, 1);
                }
            }
            WM_COMMAND if id == FULL => {
                caption(h, EDGE, &self.limit().to_string());
                self.refresh(h);
            }
            WM_COMMAND
                if id == SRGB || matches!(id, EDGE | QUALITY) && w >> 16 == EN_CHANGE as usize =>
            {
                self.refresh(h);
            }
            _ => return 0,
        }
        1
    }
}

pub(super) unsafe fn export(
    app: &mut App,
    h: HWND,
    kind: Raster,
    white: bool,
) -> Result<(), String> {
    let l = app.work.lang();
    let d = app.work.doc();
    let mut ui = CopyDialog::new(d, kind, white, l);
    if ui.form().show(h, app.painter(), &mut ui)? != 1 {
        return Ok(());
    }
    let Some(options) = ui.result else {
        return Ok(());
    };
    let ext = kind.ext();
    let filter = format!("{}\0*.{}\0", ext.to_ascii_uppercase(), ext);
    let tag = if kind.print() {
        "CMYK"
    } else if options.to_srgb {
        "sRGB"
    } else {
        "export"
    };
    // Imported paintings intentionally have no native save target. Use just
    // the visible file stem, never the source directory, to name the copy.
    let stem = if app.origin.is_none() && Path::new(&app.title).extension().is_some() {
        Path::new(&app.title)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.contains([':', '*', '?', '"', '<', '>', '|']))
            .map(str::to_owned)
            .unwrap_or_else(|| app.stem())
    } else {
        app.stem()
    };
    let default = format!("{stem}-{tag}.{ext}");
    // The OS overwrite question would be misleading: the final publish is exclusive.
    let Some(path) = pick_file(h, false, &filter, ext, &default, false) else {
        return Ok(());
    };
    if app.copy_name_reserved(&path) {
        return Err(tr(
            l,
            [
                "請另外命名，保留原稿。",
                "请另取文件名，保留原稿。",
                "元のファイルに上書きできません。別の名前を指定してください。",
                "Choose a different name to protect the original.",
                "원본 보호를 위해 다른 이름을 지정하세요.",
            ],
        )
        .into());
    }
    let actual = d
        .save_raster_copy(&path, kind, white, options)
        .map_err(|e| file_message(l, "export", &e))?;
    app.status = format!(
        "{}  ·  {}",
        tr(
            l,
            [
                "已匯出",
                "已导出",
                "書き出しました",
                "Exported",
                "내보내기 완료"
            ]
        ),
        actual.display()
    );
    Ok(())
}
