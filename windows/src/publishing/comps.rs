//! Native, page-scoped layer comps. Only Apply writes visibility to the editor.
use super::*;
use std::collections::BTreeMap;

const RANGE: i32 = 38200;
const CURRENT: i32 = 38201;
const ALL: i32 = 38202;
const NAME: i32 = 38203;
const SAVE: i32 = 38204;
const LIST: i32 = 38205;
const APPLY: i32 = 38206;
const REMOVE: i32 = 38207;
const EXPORT: i32 = 38208;
const INFO: i32 = 38209;
const SELECT_ALL: i32 = 38210;

macro_rules! tr {
    ($l:expr, $zh:literal, $cn:literal, $ja:literal, $ko:literal, $en:literal) => {
        match $l {
            Lang::Zh => $zh,
            Lang::ZhHans => $cn,
            Lang::Ja => $ja,
            Lang::Ko => $ko,
            Lang::En => $en,
        }
    };
}

fn title(l: Lang) -> &'static str {
    tr!(
        l,
        "圖層構圖與批次輸出",
        "图层构图与批量导出",
        "レイヤーカンプと一括書き出し",
        "레이어 구성 및 일괄 내보내기",
        "Layer comps and batch export"
    )
}

fn form(l: Lang, current: usize) -> Form {
    let mut f = Form::new(title(l), 390, 254);
    f.label(
        -1,
        [10, 10, 91, 14],
        tr!(
            l,
            "頁面範圍",
            "页面范围",
            "ページ範囲",
            "페이지 범위",
            "Page range"
        ),
    );
    f.edit(RANGE, [102, 8, 121, 16], &(current + 1).to_string());
    f.button(
        CURRENT,
        [229, 7, 74, 18],
        tr!(
            l,
            "本頁",
            "当前页",
            "現在のページ",
            "현재 페이지",
            "Current page"
        ),
    );
    f.button(
        ALL,
        [307, 7, 73, 18],
        tr!(
            l,
            "全部頁面",
            "全部页面",
            "全ページ",
            "모든 페이지",
            "All pages"
        ),
    );
    f.label(
        -1,
        [10, 29, 370, 23],
        tr!(
            l,
            "例 1-3,5。儲存時逐頁記錄該頁現有的圖層可見性，不會複製其他頁的圖層。",
            "例 1-3,5。保存时分别记录各页当前的图层可见性，不会复制其他页的图层。",
            "例 1-3,5。各ページの現在のレイヤー表示状態を個別に保存します。",
            "예시 1-3,5. 각 페이지의 현재 레이어 표시 상태를 따로 저장합니다.",
            "Example 1-3,5. Save captures each page’s own layer visibility in the specified range."
        ),
    );
    f.label(
        -1,
        [10, 56, 91, 14],
        tr!(
            l,
            "構圖名稱",
            "构图名称",
            "カンプ名",
            "구성 이름",
            "Comp name"
        ),
    );
    f.edit(NAME, [102, 54, 162, 16], "");
    f.button(
        SAVE,
        [270, 53, 110, 18],
        tr!(
            l,
            "儲存可見性",
            "保存可见性",
            "表示状態を保存",
            "표시 상태 저장",
            "Save visibility"
        ),
    );
    f.label(
        -1,
        [10, 77, 370, 14],
        tr!(
            l,
            "全書構圖與已存頁數 · Ctrl / Shift 多選輸出",
            "全书构图与已存页数 · Ctrl / Shift 多选导出",
            "全カンプと保存ページ数 · Ctrl / Shift で複数選択",
            "전체 구성과 저장된 페이지 수 · Ctrl / Shift로 여러 항목 선택",
            "All comps and page counts · Ctrl / Shift to select multiple comps for export"
        ),
    );
    f.control(
        0x83,
        LIST,
        WS_TABSTOP
            | WS_BORDER
            | WS_VSCROLL
            | (LBS_NOTIFY | LBS_EXTENDEDSEL | LBS_NOINTEGRALHEIGHT) as u32,
        [10, 92, 254, 105],
        "",
    );
    f.button(
        APPLY,
        [270, 92, 110, 18],
        tr!(
            l,
            "套用至指定頁",
            "应用到指定页",
            "指定ページに適用",
            "지정 페이지에 적용",
            "Apply to range"
        ),
    );
    f.button(
        REMOVE,
        [270, 113, 110, 18],
        tr!(
            l,
            "從指定頁移除…",
            "从指定页移除…",
            "指定ページから削除…",
            "지정 페이지에서 제거…",
            "Remove from range…"
        ),
    );
    f.button(
        SELECT_ALL,
        [270, 154, 110, 18],
        tr!(
            l,
            "全選構圖",
            "全选构图",
            "全カンプを選択",
            "모든 구성 선택",
            "Select all comps"
        ),
    );
    f.button(
        EXPORT,
        [270, 176, 110, 21],
        tr!(
            l,
            "批次輸出 PNG…",
            "批量导出 PNG…",
            "PNG 一括書き出し…",
            "PNG 일괄 내보내기…",
            "Export PNGs…"
        ),
    );
    f.label(
        INFO,
        [10, 204, 370, 23],
        tr!(
            l,
            "輸出透明 PNG，不改變畫布。檔名含組別、構圖名稱與頁序。",
            "导出透明 PNG，不改变画布。文件名含组别、构图名称与页序。",
            "透明 PNG を組番号・カンプ名・ページ順で保存します。原稿は変更しません。",
            "캔버스를 변경하지 않고 순번, 구성 이름, 페이지 번호를 붙여 투명 PNG로 저장합니다.",
            "Transparent PNGs keep the canvas unchanged. Names include set number, comp and page."
        ),
    );
    f.button(
        IDCANCEL,
        [305, 229, 75, 18],
        l.text("關閉", "閉じる", "Close"),
    );
    f
}

struct Comps<'a> {
    studio: &'a mut Studio,
    names: Vec<String>,
    ready: Option<DeliveryPlan>,
}

fn explain(l: Lang, error: LayerCompError) -> String {
    use LayerCompError::*;
    let page = tr!(l, "頁序", "页序", "ページ", "페이지", "Page");
    match error {
        Missing { page: i, name } => format!(
            "{page} {} · {name}\n{}",
            i + 1,
            tr!(
                l,
                "此頁尚未儲存該構圖。",
                "此页尚未保存该构图。",
                "このページにカンプがありません。",
                "이 페이지에 해당 구성이 없습니다.",
                "This comp is missing on this page."
            )
        ),
        LayersChanged { page: i, name } => format!(
            "{page} {} · {name}\n{}",
            i + 1,
            tr!(
                l,
                "圖層已增減，請核對後重新儲存構圖。",
                "图层已增减，请核对后重新保存构图。",
                "レイヤーの増減を確認し、カンプを保存し直してください。",
                "레이어가 추가되거나 삭제되었습니다. 확인 후 구성을 다시 저장하세요.",
                "Layers were added or removed. Check visibility and save this comp again."
            )
        ),
        Limit(i) => format!(
            "{page} {} · {}",
            i + 1,
            tr!(
                l,
                "每頁最多 32 組。",
                "每页最多 32 组。",
                "各ページ最大 32 件。",
                "페이지당 최대 32개입니다.",
                "Limit of 32 comps per page."
            )
        ),
        Names => tr!(
            l,
            "請使用可作檔名的構圖名稱，最長 48 字元。",
            "请使用可作为文件名的构图名称，最长 48 个字符。",
            "ファイル名に使える 48 文字以内の名前を入力してください。",
            "파일 이름에 쓸 수 있는 구성 이름을 48자 이내로 입력하세요.",
            "Enter a valid file name up to 48 characters."
        )
        .into(),
        Pages => tr!(
            l,
            "請檢查頁碼及重複頁面。",
            "请检查页码及重复页面。",
            "ページ番号と重複を確認してください。",
            "페이지 번호와 중복을 확인하세요.",
            "Check page numbers and duplicates."
        )
        .into(),
        Busy => tr!(
            l,
            "請先完成目前的操作。",
            "请先完成当前操作。",
            "現在の操作を完了してください。",
            "먼저 현재 작업을 마치세요.",
            "Finish the current operation first."
        )
        .into(),
        Delivery(e) => super::export::issue(l, e).into(),
    }
}

impl Comps<'_> {
    unsafe fn selected(&self, h: HWND) -> Vec<String> {
        self.names
            .iter()
            .enumerate()
            .filter(|(i, _)| SendDlgItemMessageW(h, LIST, LB_GETSEL, *i, 0) > 0)
            .map(|(_, n)| n.clone())
            .collect()
    }

    unsafe fn sync(&self, h: HWND) {
        let names = self.selected(h);
        enable(h, APPLY, names.len() == 1);
        enable(h, REMOVE, names.len() == 1);
        enable(h, EXPORT, !names.is_empty());
        enable(h, SELECT_ALL, !self.names.is_empty());
        if let [name] = names.as_slice() {
            caption(h, NAME, name);
        }
    }

    unsafe fn reload(&mut self, h: HWND, select: Option<&str>) {
        let d = self.studio.doc();
        let mut counts = BTreeMap::new();
        for name in d.sheets().flat_map(Page::layer_comp_names) {
            *counts.entry(name).or_insert(0usize) += 1;
        }
        self.names = counts.keys().map(|name| (*name).to_owned()).collect();
        SendDlgItemMessageW(h, LIST, LB_RESETCONTENT, 0, 0);
        for (i, (name, count)) in counts.into_iter().enumerate() {
            let line = wide(&format!("{count}/{}     {name}", d.page_count()));
            SendDlgItemMessageW(h, LIST, LB_ADDSTRING, 0, line.as_ptr() as isize);
            if select == Some(name) {
                SendDlgItemMessageW(h, LIST, LB_SETSEL, 1, i as isize);
                SendDlgItemMessageW(h, LIST, LB_SETTOPINDEX, i, 0);
            }
        }
        self.sync(h);
    }

    unsafe fn action(&mut self, h: HWND, id: i32) -> Result<(), LayerCompError> {
        let l = self.studio.lang();
        let d = self.studio.doc();
        let pages =
            delivery_pages(&value(h, RANGE), d.page_count()).map_err(|_| LayerCompError::Pages)?;
        let names = self.selected(h);
        match id {
            SAVE => {
                let name = value(h, NAME);
                if pages
                    .iter()
                    .any(|&i| d.sheet(i).unwrap().layer_comp_names().any(|n| n == name))
                    && msg(
                        h,
                        tr!(
                            l,
                            "更新指定頁面已有的同名構圖？",
                            "更新指定页面中已有的同名构图？",
                            "指定ページの同名カンプを更新しますか？",
                            "지정한 페이지에서 같은 이름의 구성을 업데이트할까요?",
                            "Update existing comps with this name in the range?"
                        ),
                        MB_OKCANCEL | MB_ICONQUESTION,
                    ) != IDOK
                {
                    return Ok(());
                }
                self.studio.e.save_layer_comp(&pages, &name)?;
                self.reload(h, Some(&name));
                caption(
                    h,
                    INFO,
                    tr!(
                        l,
                        "已記錄可見性。請儲存 .irsp 以保留構圖。",
                        "已记录可见性。请保存 .irsp 以保留构图。",
                        "記録しました。.irsp を保存してカンプを保持してください。",
                        "표시 상태를 기록했습니다. 구성을 유지하려면 .irsp를 저장하세요.",
                        "Visibility captured. Save the .irsp project to keep the comps."
                    ),
                );
            }
            APPLY if names.len() == 1 => {
                self.studio.e.apply_layer_comp(&pages, &names[0])?;
                EndDialog(h, 1);
            }
            REMOVE if names.len() == 1 => {
                if msg(
                    h,
                    tr!(
                        l,
                        "從指定頁面移除選取的構圖？",
                        "从指定页面移除选中的构图？",
                        "指定ページからこのカンプを削除しますか？",
                        "지정한 페이지에서 선택한 구성을 제거할까요?",
                        "Remove the selected comp from these pages?"
                    ),
                    MB_OKCANCEL | MB_ICONQUESTION,
                ) == IDOK
                {
                    self.studio.e.remove_layer_comp(&pages, &names[0])?;
                    self.reload(h, None);
                    caption(h, NAME, "");
                    caption(h, INFO, "");
                }
            }
            EXPORT if !names.is_empty() => {
                let refs: Vec<_> = names.iter().map(String::as_str).collect();
                self.ready = Some(d.plan_layer_comps(&pages, &refs)?);
                EndDialog(h, 1);
            }
            _ => {}
        }
        Ok(())
    }
}

impl Panel for Comps<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => self.reload(h, None),
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND => match w as u16 as i32 {
                IDCANCEL => {
                    EndDialog(h, 0);
                }
                CURRENT => caption(h, RANGE, &(self.studio.doc().page_index() + 1).to_string()),
                ALL => caption(h, RANGE, "*"),
                LIST if w >> 16 == LBN_SELCHANGE as usize => self.sync(h),
                SELECT_ALL => {
                    SendDlgItemMessageW(h, LIST, LB_SETSEL, 1, -1);
                    self.sync(h);
                }
                id @ (SAVE | APPLY | REMOVE | EXPORT) => {
                    if let Err(e) = self.action(h, id) {
                        msg(h, &explain(self.studio.lang(), e), MB_ICONWARNING);
                    }
                }
                _ => return 0,
            },
            _ => return 0,
        }
        1
    }
}

impl App {
    pub(super) unsafe fn manage_comps(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        let dark = self.painter();
        let dialog = form(l, self.work.doc().page_index());
        let mut panel = Comps {
            studio: &mut self.work,
            names: vec![],
            ready: None,
        };
        dialog.show(h, dark, &mut panel)?;
        let Some(plan) = panel.ready else {
            return Ok(());
        };
        let Some(base) = dialogs::pick_file(
            h,
            false,
            "PNG\0*.png\0",
            "png",
            &format!("{}-comps.png", self.stem()),
            false,
        ) else {
            return Ok(());
        };
        let paths = plan.output_paths(&base).map_err(|e| e.to_string())?;
        let question = format!(
            "{} ({} PNG)\n\n{}\n…\n{}",
            tr!(
                l,
                "開始匯出？",
                "开始导出？",
                "書き出しますか？",
                "내보낼까요?",
                "Start export?"
            ),
            paths.len(),
            paths[0].display(),
            paths.last().unwrap().display()
        );
        if msg(h, &question, MB_OKCANCEL | MB_ICONQUESTION) == IDOK {
            self.run_delivery(h, title(l), plan, base)?;
        }
        Ok(())
    }
}

#[test]
fn native_comps_dialog_captures_range_and_allows_multiple_selections() {
    for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::Ko, Lang::En] {
        let mut studio = Studio::new(Engine::new(16, 16, 1).unwrap());
        studio.prefs.lang = l;
        assert!(studio.e.add_page(false));
        studio.e.save_layer_comp(&[0, 1], "A").unwrap();
        let mut panel = Comps {
            studio: &mut studio,
            names: Vec::new(),
            ready: None,
        };
        unsafe {
            test_form(form(l, 1), &mut panel, l != Lang::En, |h, ctx| {
                assert_eq!(value(h, RANGE), "2");
                assert_eq!(IsWindowEnabled(GetDlgItem(h, APPLY)), 0);
                SendDlgItemMessageW(h, ALL, BM_CLICK, 0, 0);
                assert_eq!(value(h, RANGE), "*");
                caption(h, NAME, "B");
                SendDlgItemMessageW(h, SAVE, BM_CLICK, 0, 0);
                assert_eq!(ctx.panel.borrow().selected(h), ["B"]);
                assert_ne!(IsWindowEnabled(GetDlgItem(h, APPLY)), 0);
                SendDlgItemMessageW(h, SELECT_ALL, BM_CLICK, 0, 0);
                assert_eq!(ctx.panel.borrow().selected(h), ["A", "B"]);
                assert_eq!(IsWindowEnabled(GetDlgItem(h, APPLY)), 0);
                assert_ne!(IsWindowEnabled(GetDlgItem(h, EXPORT)), 0);
                let message = explain(
                    l,
                    LayerCompError::Missing {
                        page: 1,
                        name: "alt".into(),
                    },
                );
                assert!(message.contains('2') && message.contains("alt"));
            });
        }
        assert_eq!(
            studio
                .doc()
                .plan_layer_comps(&[0, 1], &["A", "B"])
                .unwrap()
                .file_count(),
            4
        );
    }
}
