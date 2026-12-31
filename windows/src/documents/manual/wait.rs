//! Only destructive transitions need a barrier. Cancelling this dialog
//! cancels the close or reload, never an already requested save.
use super::*;
use publishing::{Form, Panel};

struct Wait<'a> {
    app: &'a mut App,
    all: bool,
}
impl Panel for Wait<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                if SetTimer(h, 1, 60, None) == 0 {
                    EndDialog(h, 0);
                }
            }
            WM_TIMER if w == 1 => {
                self.app.tick_documents();
                if !self.app.save_pending(self.all) {
                    KillTimer(h, 1);
                    EndDialog(h, 1);
                }
            }
            WM_CLOSE | WM_COMMAND if m == WM_CLOSE || w == IDCANCEL as usize => {
                KillTimer(h, 1);
                EndDialog(h, 0);
            }
            _ => return 0,
        }
        1
    }
}

impl App {
    pub(crate) fn pending_manual(&self) -> bool {
        self.documents.saves.targets().next().is_some()
    }
    fn save_pending(&self, all: bool) -> bool {
        if all {
            self.pending_manual()
                || self.checkpoint.worker.is_some()
                || self
                    .documents
                    .parked
                    .iter()
                    .any(|t| t.checkpoint.worker.is_some())
        } else {
            self.documents.saves.holds(&self.session) || self.checkpoint.worker.is_some()
        }
    }
    pub(crate) unsafe fn save_notices(&mut self, h: HWND) -> bool {
        let mut ok = true;
        while let Some((failed, note)) = self.documents.saves.notices.pop_front() {
            if !h.is_null() {
                msg(
                    h,
                    &note,
                    if failed {
                        MB_ICONWARNING
                    } else {
                        MB_ICONINFORMATION
                    },
                );
            }
            ok &= !failed;
        }
        ok
    }
    pub(crate) unsafe fn wait_for_saves(&mut self, h: HWND, all: bool) -> bool {
        if all && !self.home.active {
            // Submit the trailing coalesced edits before waiting for exit.
            self.checkpoint.dispatched = false;
            for t in &mut self.documents.parked {
                t.checkpoint.dispatched = false;
            }
            self.tick_documents();
        }
        if self.save_pending(all) {
            if h.is_null() {
                return false;
            }
            let l = self.work.lang();
            let mut f = Form::new(saving(l), 244, 69);
            f.label(
                90,
                [10, 9, 224, 25],
                tr(
                    l,
                    [
                        "正在完成儲存。返回畫布後仍會繼續儲存。",
                        "正在完成保存。返回画布后仍会继续保存。",
                        "保存中です。キャンバスに戻っても保存は続きます。",
                        "Finishing the save. You can go back to the canvas while it continues.",
                        "저장 중입니다. 캔버스로 돌아가도 저장은 계속됩니다.",
                    ],
                ),
            );
            f.button(
                IDCANCEL,
                [120, 40, 114, 20],
                tr(
                    l,
                    [
                        "返回畫布",
                        "返回画布",
                        "キャンバスに戻る",
                        "Back to canvas",
                        "캔버스로 돌아가기",
                    ],
                ),
            );
            if !matches!(f.show(h, true, &mut Wait { app: self, all }), Ok(1)) {
                return false;
            }
        }
        self.save_notices(h)
    }
}
