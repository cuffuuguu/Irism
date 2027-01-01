//! A private preview. Neither the active brush nor the library changes
//! until the artist names and explicitly registers a new tip.
use super::*;
use crate::migration::tr;
use crate::publishing::{Form, Panel, caption, enable, value};

const NAME: i32 = 501;
const SOURCE: i32 = 502;
const PAPER: i32 = 503;
const PREVIEW: i32 = 504;
const NOTE: i32 = 505;
const USE_ACTIVE: i32 = 506;

pub(super) fn create_title(l: Lang) -> &'static str {
    super::action_name(l,"brush.new")
}
pub(super) fn variant_title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "另存設定與紙紋…",
            "另存设置与纸纹…",
            "設定・紙質を別名保存…",
            "Save settings & grain…",
            "설정 및 질감 별도 저장…",
        ],
    )
}
pub(super) fn original_only(l: Lang) -> &'static str {
    tr(
        l,
        [
            "僅限在這台電腦建立的自製筆刷。無法匯出外來筆刷或含外來副筆尖的組合。",
            "只适用于本机创建的自制画笔。不能导出外来画笔或含外来副笔尖的组合。",
            "この端末で作成したブラシのみ対象です。読み込んだブラシや、その先端を含む組み合わせは書き出せません。",
            "Only brushes made here are eligible. Imported brushes and pairs using imported tips cannot be exported.",
            "이 기기에서 직접 만든 브러시만 해당됩니다. 가져온 브러시나 외부 펜촉을 포함하는 조합은 내보낼 수 없습니다.",
        ],
    )
}
fn issue(l: Lang, e: BrushIssue) -> &'static str {
    match e {
        BrushIssue::TooLarge => tr(
            l,
            [
                "請選取較小範圍。每邊最多 8192 px，總計 24 Mpx。",
                "请选择较小的范围。每边最多 8192 px，共 24 Mpx。",
                "選択範囲を小さくしてください。各辺 8192 px、合計 24 Mpx までです。",
                "Select a smaller area, at most 8192 px per side and 24 Mpx in all.",
                "선택 영역을 줄이세요. 한 변 8192 px, 전체 24 Mpx까지 가능합니다.",
            ],
        ),
        BrushIssue::MissingTip => tr(
            l,
            [
                "筆尖是空的。請選取有內容的範圍或更改取樣方式。",
                "笔尖为空。请选择有内容的区域或更改取样方式。",
                "先端が空です。描画のある範囲または別の抽出方法を選んでください。",
                "The tip is empty. Choose painted pixels or another extraction mode.",
                "펜촉이 비어 있습니다. 그린 부분을 선택하거나 추출 방식을 바꾸세요.",
            ],
        ),
        BrushIssue::Invalid => tr(
            l,
            [
                "請只選一個可見、未剪裁的點陣圖層，退出蒙版編輯。",
                "请只选一个可见、未剪裁的像素图层，退出蒙版编辑。",
                "クリッピングしていない表示中のラスターレイヤーを1枚選び、マスク編集を終了してください。",
                "Select one visible, unclipped raster layer and exit mask editing.",
                "클리핑되지 않은 보이는 래스터 레이어 하나를 선택하고 마스크 편집을 종료하세요.",
            ],
        ),
        _ => e.message(l),
    }
}
enum Origin {
    Artwork(Result<Clipboard,BrushIssue>),
    Copy(Box<ImportedBrush>),
}
struct Draft<'a> {
    l: Lang,
    origin: Origin,
    active: Option<StoredBrush>,
    db: &'a BrushLibrary,
    papers: Vec<&'a BrushSummary>,
    tip: Option<ImportedBrush>,
    preview: Vec<u32>,
}
impl Draft<'_> {
    fn form(&self) -> Form {
        let l = self.l;
        let copy = matches!(self.origin, Origin::Copy(_));
        let mut f = Form::new(
            if copy {
                variant_title(l)
            } else {
                create_title(l)
            },
            333,
            246,
        );
        f.label(510,[10,9,312,27],if copy{
            tr(l,["保留原筆刷。另存後可在筆刷庫中重新命名、試畫或匯出。","保留原画笔。另存后可在画笔库中重命名、试画或导出。","元のブラシを残し、新しいブラシとして登録します。登録後に試し描きや書き出しができます。","The original stays intact. Register a separate brush to test, rename or export.","원본을 보존하고 별도 브러시로 등록합니다. 등록 후 테스트하거나 내보낼 수 있습니다."])
        }else{
            tr(l,["選擇筆尖形狀，或從目前圖層的選取範圍取樣。","选择笔尖形状，或从当前图层的选区取样。","ブラシ先端の形を選ぶか、現在のレイヤーの選択範囲から取り込みます。","Choose a tip shape or sample the selection on the current layer.","브러시 끝 모양을 선택하거나 현재 레이어의 선택 영역을 사용하세요."])
        });
        let name = match &self.origin {
            Origin::Artwork(_) => tr(
                l,
                [
                    "我的筆刷",
                    "我的画笔",
                    "マイブラシ",
                    "My brush",
                    "내 브러시",
                ],
            )
            .to_owned(),
            Origin::Copy(b) => format!("{} 2", b.preset.name),
        };
        f.label(
            511,
            [10, 41, 68, 14],
            tr(l, ["名稱", "名称", "名前", "Name", "이름"]),
        );
        f.edit(NAME, [81, 38, 241, 18], &name);
        f.label(
            512,
            [10, 64, 68, 14],
            tr(l, ["筆尖", "笔尖", "ブラシ先端", "Tip", "브러시 끝"]),
        );
        f.label(
            513,
            [10, 87, 68, 14],
            tr(l, ["紙紋", "纸纹", "紙質", "Grain", "종이 질감"]),
        );
        for (id, y) in [(SOURCE, 61), (PAPER, 84)] {
            f.control(
                0x85,
                id,
                WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                [81, y, 241, 126],
                "",
            );
        }
        f.control(
            0x80,
            USE_ACTIVE,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [10, 106, 312, 16],
            tr(
                l,
                [
                    "使用目前筆刷的尺寸、不透明度與動態",
                    "使用当前画笔的尺寸、不透明度和动态",
                    "現在のブラシサイズ・不透明度・描き味を使用",
                    "Use current size, opacity and dynamics",
                    "현재 크기, 불투명도 및 동적 설정 사용",
                ],
            ),
        );
        f.control(0x82, PREVIEW, 0x0d, [10, 126, 312, 58], "");
        f.label(NOTE, [10, 188, 312, 24], "");
        f.button(
            IDCANCEL,
            [176, 217, 70, 20],
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        f.button(
            IDOK,
            [252, 217, 70, 20],
            tr(l, ["建立筆刷", "创建画笔", "登録", "Register", "등록"]),
        );
        f
    }
    unsafe fn setup(&mut self, h: HWND) {
        let l = self.l;
        let add = |id: i32, s: &str| {
            SendDlgItemMessageW(h, id, CB_ADDSTRING, 0, wide(s).as_ptr() as isize);
        };
        let copy = matches!(self.origin, Origin::Copy(_));
        if copy {
            add(
                SOURCE,
                tr(
                    l,
                    [
                        "保留自製筆尖",
                        "保留自制笔尖",
                        "作成済みの先端を保持",
                        "Keep original tip",
                        "기존 펜촉 유지",
                    ],
                ),
            );
        } else {
            for labels in [
                ["圓頭","圆头","丸型","Round","원형"],
                ["扁頭","扁头","平型","Flat","평붓"],
                ["榛形","榛形","フィルバート","Filbert","필버트"],
                ["斜切","斜切","斜め平型","Angled","사선"],
                [
                    "自動（透明度或明暗）",
                    "自动（透明度或明暗）",
                    "自動（透明度または明暗）",
                    "Auto (alpha or value)",
                    "자동 (투명도 또는 명암)",
                ],
                [
                    "透明度，套用前景色",
                    "透明度，使用前景色",
                    "透明度を使い描画色で描く",
                    "Alpha, use drawing colour",
                    "투명도, 그리기 색 사용",
                ],
                [
                    "白底黑線，白色轉透明",
                    "白底黑线，白色转透明",
                    "黒い線を抽出（白を透明に）",
                    "Dark ink on white",
                    "흰 배경의 검은 선",
                ],
                [
                    "彩色圖章，保留原色",
                    "彩色图章，保留原色",
                    "カラー（元の色を保持）",
                    "Colour stamp, keep original colours",
                    "컬러 스탬프, 원래 색 유지",
                ],
            ] {
                add(SOURCE, tr(l, labels));
            }
        }
        enable(h, SOURCE, !copy);
        add(
            PAPER,
            tr(
                l,
                [
                    "不使用紙紋",
                    "不使用纸纹",
                    "紙質なし",
                    "No grain",
                    "질감 없음",
                ],
            ),
        );
        let existing = matches!(&self.origin,Origin::Copy(t) if t.grain_size().is_some());
        if existing {
            add(
                PAPER,
                tr(
                    l,
                    [
                        "保留原紙紋",
                        "保留原纸纹",
                        "元の紙質を保持",
                        "Keep current grain",
                        "기존 질감 유지",
                    ],
                ),
            );
        }
        for p in &self.papers {
            add(PAPER, &p.name);
        }
        SendDlgItemMessageW(h, SOURCE, CB_SETCURSEL, 0, 0);
        SendDlgItemMessageW(h, PAPER, CB_SETCURSEL, usize::from(existing), 0);
        enable(h, USE_ACTIVE, self.active.is_some());
        SendDlgItemMessageW(
            h,
            USE_ACTIVE,
            BM_SETCHECK,
            usize::from(self.active.is_some()),
            0,
        );
        self.refresh(h);
    }
    unsafe fn build(&self, h: HWND) -> Result<ImportedBrush, BrushIssue> {
        let current = self
            .active
            .as_ref()
            .filter(|_| SendDlgItemMessageW(h, USE_ACTIVE, BM_GETCHECK, 0, 0) == 1);
        let (brush, has_grain) = match &self.origin {
            Origin::Artwork(art) => {
                let index=(SendDlgItemMessageW(h, SOURCE, CB_GETCURSEL, 0, 0)+4)%8;
                let source = match index {
                    1 => TipSource::Alpha,
                    2 => TipSource::DarkInk,
                    3 => TipSource::Colour,
                    _ => TipSource::Auto,
                };
                (
                    if (4..=7).contains(&index) {
                        ImportedBrush::from_shape("draft",(index-4) as u8,current)?
                    } else {
                        ImportedBrush::from_artwork("draft",art.as_ref().map_err(|e|e.clone())?,source,current)?
                    },
                    false,
                )
            }
            Origin::Copy(b) => (b.local_variant("draft", current)?, b.grain_size().is_some()),
        };
        let n = SendDlgItemMessageW(h, PAPER, CB_GETCURSEL, 0, 0) as usize;
        if has_grain && n == 1 {
            return Ok(brush);
        }
        if n == 0 {
            return brush.with_local_grain(None, "draft");
        }
        let choice = self
            .papers
            .get(n - 1 - usize::from(has_grain))
            .ok_or(BrushIssue::Invalid)?;
        brush.with_local_grain(Some(&self.db.get(choice.id)?), "draft")
    }
    unsafe fn refresh(&mut self, h: HWND) {
        self.tip = None;
        self.preview.clear();
        match self.build(h) {
            Ok(b) => {
                let Ok(pixels) = b.original_preview() else {
                    caption(h, NOTE, original_only(self.l));
                    self.validate(h);
                    return;
                };
                self.preview = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&[r, g, b, a]| {
                        let on_white = |c| 255 - ((255 - u32::from(c)) * u32::from(a) + 127) / 255;
                        on_white(r) << 16 | on_white(g) << 8 | on_white(b)
                    })
                    .collect();
                let [w, ht] = b.tip_size().unwrap_or_default();
                let note = tr(
                    self.l,
                    [
                        "紙紋可選已登記的自製筆尖。",
                        "纸纹可选已登记的自制笔尖。",
                        "紙質には登録済みの自作先端を選べます。",
                        "Any registered original tip can act as grain.",
                        "등록된 직접 만든 펜촉을 종이 질감으로 쓸 수 있습니다.",
                    ],
                );
                caption(h, NOTE, &format!("{w} × {ht} px   ·   {note}"));
                self.tip = Some(b);
            }
            Err(e) => caption(h, NOTE, issue(self.l, e)),
        }
        self.validate(h);
        InvalidateRect(GetDlgItem(h, PREVIEW), null_mut(), 0);
    }
    unsafe fn validate(&self, h: HWND) {
        let name = value(h, NAME);
        enable(
            h,
            IDOK,
            self.tip.is_some()
                && !name.is_empty()
                && name.len() <= 180
                && !name.chars().any(char::is_control),
        );
    }
}
impl Panel for Draft<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, l: isize) -> isize {
        let (id, notify) = (w as u16 as i32, (w >> 16) as u32);
        match m {
            WM_INITDIALOG => self.setup(h),
            WM_DRAWITEM if id == PREVIEW && l != 0 => {
                let d = &*(l as *const DRAWITEMSTRUCT);
                paint::fill(d.hDC, d.rcItem, 0xffffff);
                if self.preview.len() == 224 * 48 {
                    let r = d.rcItem;
                    let width = ((r.bottom - r.top) * 224 / 48).min(r.right - r.left);
                    let area = rect(
                        (r.left + r.right - width) / 2,
                        r.top,
                        width,
                        r.bottom - r.top,
                    );
                    paint::dib(d.hDC, area, 224, 48, self.preview.as_ptr().cast(), true);
                }
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND if id == IDCANCEL => {
                EndDialog(h, 0);
            }
            WM_COMMAND if id == IDOK => {
                if IsWindowEnabled(GetDlgItem(h, IDOK)) != 0
                    && let Some(b) = &mut self.tip
                {
                    b.preset.name = value(h, NAME);
                    EndDialog(h, 1);
                }
            }
            WM_COMMAND if id == NAME && notify == EN_CHANGE => self.validate(h),
            WM_COMMAND
                if (matches!(id, SOURCE | PAPER) && notify == CBN_SELCHANGE)
                    || id == USE_ACTIVE =>
            {
                self.refresh(h)
            }
            _ => return 0,
        }
        1
    }
}
pub(super) unsafe fn create(
    h: HWND,
    work: &Studio,
    db: &mut BrushLibrary,
    entries: &[BrushSummary],
    copy: Option<i64>,
) -> Result<Option<i64>, String> {
    let l = work.lang();
    let mut active = work.brush_snapshot();
    let origin = if let Some(id) = copy {
        let base = db.get(id).map_err(|e| e.message(l))?;
        if !base.is_local_original() {
            return Err(original_only(l).into());
        }
        if work.imported_id() != Some(id) {
            active = None;
        }
        Origin::Copy(Box::new(base))
    } else {
        // New artwork can reuse built-in dynamics, but never carry over
        // third-party metadata, grain, masks or brush identities.
        if work.imported_id().is_some_and(|id| {
            !entries
                .iter()
                .any(|e| e.id == id && e.format == BrushFormat::Irism)
        }) {
            active = None;
        }
        Origin::Artwork(work.brush_artwork())
    };
    let mut draft = Draft {
        l,
        origin,
        active,
        db,
        papers: entries
            .iter()
            .filter(|e| e.format == BrushFormat::Irism)
            .collect(),
        preview: vec![],
        tip: None,
    };
    if draft.form().show(h, true, &mut draft)? != 1 {
        return Ok(None);
    }
    let Some(tip) = draft.tip else {
        return Ok(None);
    };
    db.add_local_original(tip)
        .map(Some)
        .map_err(|e| e.message(l).to_owned())
}
