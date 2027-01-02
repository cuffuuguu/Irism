//! Session-only reference pictures. A single worker reads a user-selected
//! batch; the canvas and floating palette share the same deck.
use super::*;
use crate::colors_panel::Control;
use crate::migration::tr;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
mod labels;
mod panel;
mod reference;
use self::reference::Picture;
pub(crate) use self::reference::Reference;
pub(crate) use labels::tooltip;
pub(crate) use panel::view_area;


const MAX_COUNT: usize = 32;
const MAX_PIXELS_BYTES: usize = 384 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Prev,
    Next,
    List,
    Earlier,
    Later,
    Left,
    Right,
    Upright,
    FlipX,
    FlipY,
    Reset,
    Cancel,
}

#[derive(Default)]
pub(crate) struct State {
    job: Option<Job>,
}
struct Job {
    stop: Arc<AtomicBool>,
    worker: JoinHandle<Batch>,
}
impl Drop for State {
    fn drop(&mut self) {
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Relaxed);
        }
    }
}

#[derive(Default)]
struct Batch {
    pages: Vec<Picture>,
    skipped: usize,
    limited: bool,
}
fn read_batch(files: Vec<PathBuf>, mut slots: usize, mut bytes: usize, stop: &AtomicBool) -> Batch {
    let mut result = Batch {
        skipped: files.len(),
        ..Default::default()
    };
    for path in files {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if slots == 0 || bytes < 4 {
            result.limited = true;
            break;
        }
        let Ok(p) = Picture::load(&path) else {
            continue;
        };
        if p.bgra.len() > bytes {
            result.limited = true;
            continue;
        }
        slots -= 1;
        bytes -= p.bgra.len();
        result.skipped -= 1;
        result.pages.push(p);
    }
    result
}

impl App {
    pub(crate) fn subview_cursor(&self) -> *const u16 {
        if self.colors.sample_view && self.colors.reference.is_some() {
            IDC_CROSS
        } else {
            IDC_HAND
        }
    }
    pub(crate) fn subview_import(&mut self, files: Vec<PathBuf>) {
        let l = self.work.lang();
        if files.is_empty() {
            return;
        }
        if self.colors.subview.job.is_some() {
            self.status = tr(
                l,
                [
                    "前一批參考圖載入中，請稍後再拖入。",
                    "上一批参考图正在加载，请稍后再拖入。",
                    "読み込み中です。完了後に再度ドロップしてください。",
                    "References are still loading. Drop these files again when ready.",
                    "참조 이미지를 불러오는 중입니다. 완료되면 다시 놓으세요.",
                ],
            )
            .into();
            return;
        }
        let (count, used) = self.colors.reference.as_ref().map_or((0, 0), |deck| {
            (
                deck.pages.len(),
                deck.pages.iter().map(|p| p.bgra.len()).sum(),
            )
        });
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        let started = thread::Builder::new()
            .name("irism-subview".into())
            .spawn(move || {
                read_batch(
                    files,
                    MAX_COUNT.saturating_sub(count),
                    MAX_PIXELS_BYTES.saturating_sub(used),
                    &cancel,
                )
            });
        if let Ok(worker) = started {
            self.colors.subview.job = Some(Job { worker, stop });
            self.status = loading(l).into();
        } else {
            self.status = failed(l).into();
        }
    }

    pub(crate) fn loading_reference(&self) -> bool {
        self.colors.subview.job.is_some()
    }

    pub(crate) fn poll_subview(&mut self) -> bool {
        if matches!(self.drag, Drag::Color(Control::View, _))
            || !self
                .colors
                .subview
                .job
                .as_ref()
                .is_some_and(|job| job.worker.is_finished())
        {
            return false;
        }
        let job = self.colors.subview.job.take().unwrap();
        let l = self.work.lang();
        let result = job.worker.join();
        if job.stop.load(Ordering::Relaxed) {
            self.status = tr(
                l,
                [
                    "已取消載入參考圖",
                    "已取消加载参考图",
                    "読み込みをキャンセルしました",
                    "Reference import cancelled",
                    "참조 이미지 불러오기를 취소했습니다",
                ],
            )
            .into();
            return true;
        }
        let Ok(batch) = result else {
            self.status = failed(l).into();
            return true;
        };
        let n = batch.pages.len();
        if n != 0 {
            if let Some(deck) = &mut self.colors.reference {
                let first = deck.pages.len();
                deck.pages.extend(batch.pages);
                deck.select(first);
            } else {
                self.colors.reference = Some(Reference::new(batch.pages));
            }
        }
        self.status = if n == 0 && !batch.limited {
            failed(l).into()
        } else {
            let mut s = format!(
                "{} {n}",
                tr(
                    l,
                    [
                        "已新增參考圖",
                        "已添加参考图",
                        "追加した参考画像",
                        "References added",
                        "추가된 참조 이미지"
                    ]
                )
            );
            if batch.skipped > 0 {
                s.push_str(&format!(
                    " · {} {}",
                    tr(l, ["略過", "跳过", "スキップ", "Skipped", "건너뜀"]),
                    batch.skipped
                ));
            }
            if batch.limited {
                s.push_str(tr(
                    l,
                    [
                        "（最多 32 張，解碼後共 384 MiB）",
                        "（最多 32 张，解码后共 384 MiB）",
                        "（最大32枚、展開後合計384 MiB）",
                        " (limit: 32 images, 384 MiB decoded)",
                        " (최대 32장, 디코딩 후 총 384 MiB)",
                    ],
                ));
            }
            s
        };
        true
    }

    pub(crate) unsafe fn drop_to_subview(&mut self, w: WPARAM) -> bool {
        use windows_sys::Win32::UI::Shell::{DragQueryPoint, HDROP};
        if !self.painter() || self.home.active || self.focus || self.coach.is_some() || w == 0 {
            return false;
        }
        // Ask HDROP before DragFinish. The mouse may have crossed from the
        // sub view onto the document before this message is dispatched.
        let mut pt = POINT::default();
        if DragQueryPoint(w as HDROP, &mut pt) == 0 || !self.subview_contains(pt) {
            return false;
        }
        self.subview_import(file_drop::take(w));
        true
    }
    fn subview_contains(&self, pt: POINT) -> bool {
        let logical = |v: i32| (v as f32 * 96. / self.dpi.max(1) as f32).floor() as i32;
        self.regions()
            .area(Pane::SubView)
            .is_some_and(|r| hit(r, logical(pt.x), logical(pt.y)))
    }

    pub(crate) unsafe fn subview_action(&mut self, h: HWND, c: Control) {
        let l = self.work.lang();
        use Action::*;
        let action = match c {
            Control::Load => {
                if self.colors.subview.job.is_some() {
                    self.status = loading(l).into();
                    return;
                }
                if !h.is_null() {
                    match choose(h, l) {
                        Ok(paths) => self.subview_import(paths),
                        Err(()) => {
                            self.status = tr(
                                l,
                                [
                                    "無法選取參考圖，請分批選取。",
                                    "无法选择参考图，请分批选择。",
                                    "画像を選択できません。枚数を減らしてください。",
                                    "Could not select images. Try a smaller batch.",
                                    "이미지를 선택하지 못했습니다. 나눠서 선택하세요.",
                                ],
                            )
                            .into()
                        }
                    }
                }
                return;
            }
            Control::Remove => {
                if let Some(deck) = &mut self.colors.reference {
                    deck.pages.remove(deck.index);
                    if deck.pages.is_empty() {
                        self.colors.reference = None;
                    } else {
                        deck.select(deck.index.min(deck.pages.len() - 1));
                    }
                }
                return;
            }
            Control::SubView(List) => {
                if !h.is_null() {
                    self.subview_menu(h);
                }
                return;
            }
            Control::SubView(Cancel) => {
                if let Some(job) = &self.colors.subview.job {
                    job.stop.store(true, Ordering::Relaxed);
                }
                return;
            }
            Control::SubView(action) => action,
            _ => return,
        };
        let Some(deck) = &mut self.colors.reference else {
            return;
        };
        let (i, n) = (deck.index, deck.pages.len());
        match action {
            Prev => deck.select((i + n - 1) % n),
            Next => deck.select((i + 1) % n),
            Earlier | Later => {
                let next = if action == Earlier {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(n - 1)
                };
                deck.pages.swap(i, next);
                deck.select(next);
            }
            Reset => {
                deck.fit();
                let view = &mut deck.change().view;
                view.angle = 0;
                view.flip = [false; 2];
            }
            Left | Right | Upright => {
                let view = &mut deck.change().view;
                let d = match action {
                    Left => -5,
                    Right => 5,
                    _ => -view.angle,
                };
                view.angle = (view.angle + d + 180).rem_euclid(360) - 180;
            }
            FlipX | FlipY => {
                let view = &mut deck.change().view;
                view.flip[usize::from(action == FlipY)] ^= true;
                // A screen-axis reflection reverses the current angle.
                view.angle = (180 - view.angle).rem_euclid(360) - 180;
            }
            List | Cancel => {}
        }
    }
}

fn loading(l: Lang) -> &'static str {
    tr(
        l,
        [
            "載入參考圖中…",
            "正在加载参考图…",
            "参考画像を読み込み中…",
            "Loading references…",
            "참조 이미지 불러오는 중…",
        ],
    )
}
fn failed(l: Lang) -> &'static str {
    tr(
        l,
        [
            "參考圖未載入。請選擇 128 MiB 以內的 PNG、JPEG、TIFF 或 WebP。",
            "参考图未加载。请选择 128 MiB 以内的 PNG、JPEG、TIFF 或 WebP。",
            "読み込めません。128 MiB 以下の PNG、JPEG、TIFF、WebP を選択してください。",
            "No image loaded. Choose PNG, JPEG, TIFF or WebP up to 128 MiB per file.",
            "불러오지 못했습니다. 파일당 128 MiB 이하의 PNG, JPEG, TIFF, WebP를 선택하세요.",
        ],
    )
}

fn selected_paths(buf: &[u16]) -> Vec<PathBuf> {
    use std::ffi::OsString;
    let mut parts = buf
        .split(|&v| v == 0)
        .take_while(|part| !part.is_empty())
        .map(OsString::from_wide);
    let Some(first) = parts.next() else {
        return Vec::new();
    };
    let base = PathBuf::from(first);
    let rest: Vec<_> = parts.map(|name| base.join(name)).collect();
    if rest.is_empty() { vec![base] } else { rest }
}
unsafe fn choose(h: HWND, l: Lang) -> Result<Vec<PathBuf>, ()> {
    let mut files = vec![0u16; 256 * 1024];
    let title = wide(tr(
        l,
        [
            "加入參考圖（可多選）",
            "添加参考图（可多选）",
            "参考画像を追加（複数選択可）",
            "Add reference images (multiple selection)",
            "참조 이미지 추가 (여러 개 선택 가능)",
        ],
    ));
    let filter = wide("PNG / JPEG / TIFF / WebP\0*.png;*.jpg;*.jpeg;*.tif;*.tiff;*.webp\0\0");
    let mut options = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: h,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        lpstrFile: files.as_mut_ptr(),
        nMaxFile: files.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_ALLOWMULTISELECT
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if GetOpenFileNameW(&mut options) != 0 {
        Ok(selected_paths(&files))
    } else if CommDlgExtendedError() == 0 {
        Ok(Vec::new())
    } else {
        Err(())
    }
}
