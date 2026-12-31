//! Choose originals explicitly. A second provenance check happens in the
//! library while loading each material, before any destination is created.
use super::*;
use crate::migration::tr;
use crate::publishing::{Form, Panel, caption, enable};
const BRUSHES: i32 = 701;
const ALL: i32 = 702;
const COUNTER: i32 = 703;
pub(super) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "匯出筆刷或筆刷組…",
            "导出画笔或画笔组…",
            "ブラシ・セットを書き出す…",
            "Export brush or set…",
            "브러시 또는 세트 내보내기…",
        ],
    )
}
struct Choice<'a> {
    l: Lang,
    rows: Vec<&'a BrushSummary>,
    selected: Option<i64>,
    ids: Vec<i64>,
}
impl Choice<'_> {
    fn form(&self) -> Form {
        let l = self.l;
        let mut f = Form::new(title(l), 327, 268);
        f.label(7010,[10,8,307,24],tr(l,[
            "只列本機自製筆刷。選一支匯出 .irbrush，按住 Ctrl 或 Shift 選多支匯出 .irbrushset。",
            "只列本机自制画笔。选一支导出 .irbrush，按住 Ctrl 或 Shift 选多支导出 .irbrushset。",
            "自作ブラシのみ表示します。1 本なら .irbrush、Ctrl または Shift で複数選択すると .irbrushset で保存します。",
            "Only originals created here are listed. Select one for .irbrush or use Ctrl or Shift for a .irbrushset.",
            "직접 만든 브러시만 표시합니다. 하나는 .irbrush, Ctrl 또는 Shift로 여러 개를 선택하면 .irbrushset으로 저장됩니다.",
        ]));
        f.control(
            0x83,
            BRUSHES,
            WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | (LBS_NOTIFY | LBS_EXTENDEDSEL | LBS_NOINTEGRALHEIGHT) as u32,
            [10, 36, 307, 130],
            "",
        );
        f.button(
            ALL,
            [10, 172, 70, 19],
            tr(l, ["全選", "全选", "すべて選択", "Select all", "모두 선택"]),
        );
        f.label(COUNTER, [86, 175, 231, 15], "");
        f.label(7011,[10,197,307,33],tr(l,[
            "會包含筆尖、紙紋及動態。使用中的筆刷採目前設定。只分享有權散布的作品。若檔案同名會自動加編號。",
            "包含笔尖、纸纹与动态。正在使用的画笔采用当前设置。只分享有权分发的作品。同名文件会自动编号。",
            "先端・紙質・描き味を含み、使用中のブラシには現在の設定を反映します。配布できる素材だけを選んでください。同名のファイルには連番を付けます。",
            "Includes tips, grain and dynamics. The active brush uses its current settings. Share only work you may distribute. Existing files are kept.",
            "펜촉, 질감과 동적 설정이 포함되며 사용 중인 브러시는 현재 설정을 반영합니다. 배포할 권리가 있는 소재만 선택하세요. 같은 이름에는 번호가 붙습니다.",
        ]));
        f.button(
            IDCANCEL,
            [161, 237, 73, 20],
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        f.button(
            IDOK,
            [240, 237, 77, 20],
            tr(l, ["匯出…", "导出…", "書き出し…", "Export…", "내보내기…"]),
        );
        f
    }
    unsafe fn refresh(&mut self, h: HWND) {
        let n = SendDlgItemMessageW(h, BRUSHES, LB_GETSELCOUNT, 0, 0).max(0) as usize;
        let count = tr(self.l, ["已選", "已选", "選択中", "Selected", "선택"]);
        let suffix = if n == 0 {
            ""
        } else if n == 1 {
            ".irbrush"
        } else {
            ".irbrushset"
        };
        caption(
            h,
            COUNTER,
            &format!("{count}  {n} / {}   {suffix}", self.rows.len()),
        );
        enable(h, IDOK, (1..=2048).contains(&n));
    }
}
impl Panel for Choice<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, _: isize) -> isize {
        match m {
            WM_INITDIALOG => {
                let mut select = 0;
                for (i, b) in self.rows.iter().enumerate() {
                    if Some(b.id) == self.selected {
                        select = i;
                    }
                    let text = format!("{}   ·   {:.1} px", b.name, b.size);
                    if SendDlgItemMessageW(
                        h,
                        BRUSHES,
                        LB_ADDSTRING,
                        0,
                        wide(&text).as_ptr() as isize,
                    ) != i as isize
                    {
                        EndDialog(h, 0);
                        return 1;
                    }
                }
                SendDlgItemMessageW(h, BRUSHES, LB_SETSEL, 1, select as isize);
                SendDlgItemMessageW(h, BRUSHES, LB_SETTOPINDEX, select.saturating_sub(2), 0);
                self.refresh(h);
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND => match w as u16 as i32 {
                BRUSHES => self.refresh(h),
                ALL => {
                    SendDlgItemMessageW(h, BRUSHES, LB_SETSEL, 1, -1);
                    self.refresh(h);
                }
                IDCANCEL => {
                    EndDialog(h, 0);
                }
                IDOK => {
                    let mut idx = vec![0i32; self.rows.len()];
                    let n = SendDlgItemMessageW(
                        h,
                        BRUSHES,
                        LB_GETSELITEMS,
                        idx.len(),
                        idx.as_mut_ptr() as isize,
                    );
                    if (1..=2048).contains(&n) && n as usize <= idx.len() {
                        let ids: Option<Vec<i64>> = idx[..n as usize]
                            .iter()
                            .map(|&i| self.rows.get(i as usize).map(|b| b.id))
                            .collect();
                        if let Some(ids) = ids {
                            self.ids = ids;
                            EndDialog(h, 1);
                        }
                    }
                }
                _ => return 0,
            },
            _ => return 0,
        }
        1
    }
}

struct ExportTask {
    l: Lang,
    state: Arc<Progress>,
    worker: thread::JoinHandle<Result<Option<PathBuf>, BrushIssue>>,
}
impl Panel for ExportTask {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, _: isize) -> isize {
        match m {
            WM_INITDIALOG => {
                if SetTimer(h, 1, 75, None) == 0 {
                    EndDialog(h, 0);
                }
            }
            WM_TIMER if self.worker.is_finished() => {
                KillTimer(h, 1);
                EndDialog(h, 1);
            }
            WM_TIMER => {
                let stage = if self.state.stop.load(Ordering::Relaxed) {
                    tr(
                        self.l,
                        ["取消中…", "正在取消…", "中止中…", "Cancelling…", "취소 중…"],
                    )
                } else {
                    tr(
                        self.l,
                        [
                            "正在打包…",
                            "正在打包…",
                            "書き出し中…",
                            "Packing…",
                            "내보내는 중…",
                        ],
                    )
                };
                let n = self.state.done.load(Ordering::Relaxed);
                let total = self.state.total.load(Ordering::Relaxed);
                caption(h, COUNTER, &format!("{stage}   {n} / {total}"));
            }
            WM_CLOSE => self.state.stop.store(true, Ordering::Relaxed),
            WM_COMMAND if w as u16 as i32 == IDCANCEL => {
                self.state.stop.store(true, Ordering::Relaxed)
            }
            _ => return 0,
        }
        1
    }
}

pub(super) unsafe fn export(
    h: HWND,
    work: &Studio,
    entries: &[BrushSummary],
    selected: Option<i64>,
) -> Result<Option<PathBuf>, String> {
    let l = work.lang();
    let rows: Vec<_> = entries
        .iter()
        .filter(|b| b.format == BrushFormat::Irism)
        .collect();
    if rows.is_empty() {
        return Err(creator::original_only(l).into());
    }
    let mut c = Choice {
        l,
        rows,
        selected,
        ids: vec![],
    };
    if c.form().show(h, true, &mut c)? != 1 || c.ids.is_empty() {
        return Ok(None);
    }
    let ext = if c.ids.len() == 1 {
        "irbrush"
    } else {
        "irbrushset"
    };
    let filter = format!("Irism (*.{ext})\0*.{ext}\0\0");
    let Some(path) = dialogs::pick_file(h, false, &filter, ext, &format!("Irism.{ext}"), false)
    else {
        return Ok(None);
    };
    let db = work.brush_library().map_err(|e| e.message(l))?;
    let state = Arc::new(Progress::default());
    let p = state.clone();
    let ids = c.ids;
    let active = work.brush_snapshot();
    let worker = thread::Builder::new()
        .name("irism-brush-export".into())
        .spawn(move || {
            db.export_originals_while(&path, &ids, active.as_ref(), |done, total| {
                p.total.store(total, Ordering::Relaxed);
                p.done.store(done, Ordering::Relaxed);
                !p.stop.load(Ordering::Relaxed)
            })
        })
        .map_err(|e| e.to_string())?;
    let mut task = ExportTask { l, state, worker };
    let mut form = Form::new(title(l), 227, 65);
    form.label(COUNTER, [10, 9, 209, 18], title(l));
    form.button(
        IDCANCEL,
        [143, 35, 73, 19],
        tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
    );
    let shown = form.show(h, true, &mut task);
    if !matches!(shown, Ok(1)) {
        task.state.stop.store(true, Ordering::Relaxed);
    }
    let result = task
        .worker
        .join()
        .map_err(|_| BrushIssue::Storage.message(l))?;
    shown?;
    result.map_err(|e| {
        if e == BrushIssue::Invalid {
            creator::original_only(l).into()
        } else {
            e.message(l).to_string()
        }
    })
}
