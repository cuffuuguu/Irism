//! Native virtual list. Load only previews for visible rows, and keep all
//! material decoding and database writes off the Windows message thread.
use super::*;
mod creator;
mod reset;
pub(crate) use reset::{ACTIONS,action_name,editor_title,title as reset_title};
mod exchange;
pub(crate) mod details;
use std::{
    cell::Cell,
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_SELECTED};

const FILTER: i32 = 100;
const ONLY_STARS: i32 = 101;
const LIST: i32 = 102;
const INFO: i32 = 103;
const IMPORT: i32 = 104;
const RENAME: i32 = 105;
const REMOVE: i32 = 106;
const STAR: i32 = 107;
const IMPORT_CSP:i32=38268;
const RESET_MENU: i32 = 38267;
const PAIR: i32 = 38260;
const DETAILS: i32 = 38261;
const TUNE: i32 = 38263;
const CREATE: i32 = 38264;
const VARIANT: i32 = 38265;
const EXPORT_BRUSH: i32 = 38266;

struct Template(Vec<u16>);
impl Template {
    fn new(title: &str, w: u16, h: u16) -> Self {
        let style = WS_POPUP
            | WS_CAPTION
            | WS_SYSMENU
            | DS_SETFONT as u32
            | DS_CENTER as u32
            | DS_MODALFRAME as u32;
        let mut t = vec![
            style as u16,
            (style >> 16) as u16,
            0,
            0,
            0,
            0,
            0,
            w,
            h,
            0,
            0,
        ];
        t.extend(wide(title));
        t.push(10);
        t.extend(wide("Microsoft JhengHei UI"));
        Self(t)
    }
    fn item(&mut self, class: u16, id: i32, style: u32, area: [u16; 4], title: &str) {
        let t = &mut self.0;
        t[4] += 1;
        if !t.len().is_multiple_of(2) {
            t.push(0)
        }
        let bits = style | WS_VISIBLE | WS_CHILD;
        t.extend([bits as u16, (bits >> 16) as u16, 0, 0]);
        t.extend(area);
        t.extend([id as u16, 0xffff, class]);
        t.extend(wide(title));
        t.push(0);
    }
    fn button(&mut self, id: i32, x: u16, y: u16, width: u16, title: &str) {
        let style = WS_TABSTOP
            | if id == IDOK {
                BS_DEFPUSHBUTTON as u32
            } else {
                0
            };
        self.item(0x80, id, style, [x, y, width, 19], title)
    }
    unsafe fn show<T>(&self, h: HWND, proc: DLGPROC, data: &T) -> Result<i32, String> {
        let mut buf = vec![0u32; self.0.len().div_ceil(2)];
        std::ptr::copy_nonoverlapping(self.0.as_ptr(), buf.as_mut_ptr().cast(), self.0.len());
        let ret = DialogBoxIndirectParamW(
            GetModuleHandleW(null_mut()),
            buf.as_ptr().cast(),
            h,
            proc,
            (data as *const T) as _,
        );
        if ret < 0 {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(ret as i32)
        }
    }
}

#[derive(Default)]
struct Progress {
    stop: AtomicBool,
    done: AtomicUsize,
    total: AtomicUsize,
}
struct ImportResult {
    notices: Vec<BrushNotice>,
    collection: Option<String>,
    first: i64,
    count: usize,
    skipped: usize,
    partial: usize,
}
struct Job {
    lang: Lang,
    progress: Arc<Progress>,
    worker: thread::JoinHandle<Result<Option<ImportResult>, BrushIssue>>,
}
unsafe extern "system" fn progress_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
    if m == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l);
        if SetTimer(h, 1, 75, None) == 0 {
            EndDialog(h, 0);
        }
        return 1;
    }
    let Some(job) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Job).as_ref() else {
        return 0;
    };
    let p = &job.progress;
    if m == WM_TIMER {
        if job.worker.is_finished() {
            KillTimer(h, 1);
            EndDialog(h, 1);
        } else {
            let n = p.total.load(Ordering::Relaxed);
            if n > 0 && !p.stop.load(Ordering::Relaxed) {
                let msg = format!(
                    "{}   {} / {n}",
                    job.lang.text(
                        "儲存筆刷與預覽",
                        "ブラシとプレビューを保存中",
                        "Saving brushes and previews"
                    ),
                    p.done.load(Ordering::Relaxed)
                );
                SetDlgItemTextW(h, INFO, wide(&msg).as_ptr());
            }
        }
        return 1;
    }
    if m == WM_CLOSE || m == WM_COMMAND && w as u16 == IDCANCEL as u16 {
        p.stop.store(true, Ordering::Relaxed);
        SetDlgItemTextW(
            h,
            INFO,
            wide(job.lang.text("正在取消…", "キャンセル中…", "Cancelling…")).as_ptr(),
        );
        return 1;
    }
    0
}
fn run_import(
    mut db: BrushLibrary,
    path: PathBuf,
    p: &Progress,
) -> Result<Option<ImportResult>, BrushIssue> {
    let pack = import_brush_file(&path)?;
    let ids = db.add_pack_while(&pack, |done, total| {
        p.total.store(total, Ordering::Relaxed);
        p.done.store(done, Ordering::Relaxed);
        !p.stop.load(Ordering::Relaxed)
    })?;
    let mut notices = Vec::new();
    for notice in pack.brushes.iter().flat_map(|b| b.notices()) {
        if !notices.contains(notice) {
            notices.push(*notice);
        }
    }
    Ok(ids.map(|ids| ImportResult {
        notices,
        collection:pack.brushes[0].collection().map(str::to_owned),
        first: ids[0],
        count: ids.len(),
        skipped: pack.skipped,
        partial: pack.brushes.iter().filter(|b| b.partial).count(),
    }))
}
unsafe fn import(h: HWND, work: &Studio) -> Result<Option<ImportResult>, String> {
    let l = work.lang();
    let filter = format!(
        "{}\0*.irbrush;*.irbrushset;*.sut;*.abr;*.brush;*.brushset;*.png\0Irism (*.irbrush, *.irbrushset)\0*.irbrush;*.irbrushset\0Clip Studio Paint (*.sut)\0*.sut\0Photoshop (*.abr)\0*.abr\0Procreate (*.brush, *.brushset)\0*.brush;*.brushset\0PNG\0*.png\0",
        l.text("筆刷檔案", "ブラシファイル", "Brush files")
    );
    let Some(path) = dialogs::choose_file(h, true, &filter, "sut", "") else {
        return Ok(None);
    };
    import_path(h,work,path)
}
unsafe fn import_path(h: HWND,work:&Studio,path:PathBuf)->Result<Option<ImportResult>,String>{
    let l=work.lang();
    let db = work.brush_library().map_err(|e| e.message(l))?;
    let progress = Arc::new(Progress::default());
    let task = progress.clone();
    let worker = thread::Builder::new()
        .name("brush-import".into())
        .spawn(move || run_import(db, path, &task))
        .map_err(|e| e.to_string())?;
    let job = Job {
        lang: l,
        progress,
        worker,
    };
    let mut t = Template::new(
        l.text("匯入筆刷", "ブラシを読み込む", "Import brushes"),
        254,
        70,
    );
    t.item(
        0x82,
        INFO,
        0,
        [12, 13, 230, 19],
        l.text(
            "正在讀取本機筆刷…",
            "ブラシを読み込み中…",
            "Reading local brushes…",
        ),
    );
    t.button(
        IDCANCEL,
        180,
        40,
        62,
        l.text("取消", "キャンセル", "Cancel"),
    );
    let shown = t.show(h, Some(progress_proc), &job);
    if shown.is_err() {
        job.progress.stop.store(true, Ordering::Relaxed)
    }
    let result = job
        .worker
        .join()
        .map_err(|_| BrushIssue::Invalid.message(l))?;
    shown?;
    result.map_err(|e| e.message(l).to_owned())
}

struct Picker<'a> {
    previews: RefCell<std::collections::HashMap<i64, Arc<[u8]>>>,
    db: &'a BrushLibrary,
    entries: &'a [BrushSummary],
    favorites: HashSet<i64>,
    lang: Lang,
    dark: bool,
    selected: Cell<Option<i64>>,
    visible: RefCell<Vec<usize>>,
    query: RefCell<String>,
    stars: Cell<bool>,
}
impl Picker<'_> {
    fn preview(&self, id: i64) -> Option<Arc<[u8]>> {
        let mut recent = self.previews.borrow_mut();
        if let Some(bytes) = recent.get(&id) {
            return Some(bytes.clone());
        }
        let bytes = self.db.preview_cached(id).ok()?;
        if recent.len() >= 96 {
            recent.clear();
        }
        recent.insert(id, bytes.clone());
        Some(bytes)
    }
    fn filter(&self, query: &str, stars: bool) -> Vec<usize> {
        let text = query.trim().to_lowercase().replace(" px", "px");
        let terms: Vec<_> = text.split_whitespace().collect();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| !stars || self.favorites.contains(&e.id))
            .filter(|(_, e)| {
                if terms.is_empty() {
                    return true;
                }
                let name = e.name.to_lowercase();
                let format = e.format.label().to_ascii_lowercase();
                let group=e.collection.as_deref().unwrap_or_default().to_lowercase().replace(" px","px");
                terms.iter().all(|&term| {
                    if group.contains(term){return true;}
                    if let Some(size) = term.strip_suffix("px").and_then(|v| v.parse::<f32>().ok())
                    {
                        return (e.size - size).abs() < 0.05;
                    }
                    name.contains(term) || format.contains(term)
                })
            })
            .map(|(i, _)| i)
            .collect()
    }
    unsafe fn refresh(&self, h: HWND) {
        let mut buf = [0u16; 181];
        let n = GetDlgItemTextW(h, FILTER, buf.as_mut_ptr(), buf.len() as i32);
        let query = String::from_utf16_lossy(&buf[..n as usize]);
        let stars = SendDlgItemMessageW(h, ONLY_STARS, BM_GETCHECK, 0, 0) != 0;
        let filtered = self.filter(&query, stars);
        let pos = filtered
            .iter()
            .position(|&i| Some(self.entries[i].id) == self.selected.get())
            .unwrap_or(0);
        let count = filtered.len();
        *self.query.borrow_mut() = query;
        self.stars.set(stars);
        *self.visible.borrow_mut() = filtered;
        let list = GetDlgItem(h, LIST);
        SendMessageW(list, LB_SETCOUNT, count, 0);
        if count > 0 {
            SendMessageW(list, LB_SETCURSEL, pos, 0);
            SendMessageW(list, LB_SETTOPINDEX, pos.saturating_sub(2), 0);
        }
        let text = if self.entries.is_empty() {
            migration::tr(self.lang,[
                "可從圖層製作筆尖，或匯入 Irism、SUT、ABR、BRUSH、BRUSHSET 或 PNG。",
                "可从图层创建笔尖，或导入 Irism、SUT、ABR、BRUSH、BRUSHSET 或 PNG。",
                "レイヤーから先端を作成するか、Irism、SUT、ABR、BRUSH、BRUSHSET、PNG を読み込めます。",
                "Create a tip from a layer or import Irism, SUT, ABR, BRUSH, BRUSHSET or PNG.",
                "레이어에서 펜촉을 만들거나 Irism, SUT, ABR, BRUSH, BRUSHSET, PNG를 불러오세요.",
            ]).to_owned()
        } else if count == 0 {
            self.lang
                .text(
                    "沒有符合條件的筆刷。",
                    "一致するブラシがありません。",
                    "No matching brushes.",
                )
                .to_owned()
        } else if !self.query.borrow().is_empty() {
            let entry = &self.entries[self.visible.borrow()[pos]];
            format!(
                "{} / {}   ·   {}   ·   {:.1} px   ·   {}",
                count,
                self.entries.len(),
                entry.name,
                entry.size,
                entry.category().title(self.lang)
            )
        } else {
            format!(
                "{} / {}   ·   {}",
                count,
                self.entries.len(),
                subtools::location(self.lang)
            )
        };
        SetDlgItemTextW(h, INFO, wide(&text).as_ptr());
        for id in [IDOK, RENAME, REMOVE, STAR, PAIR, DETAILS, TUNE, VARIANT] {
            EnableWindow(GetDlgItem(h, id), i32::from(count > 0));
        }
        InvalidateRect(list, null_mut(), 1);
    }
    unsafe fn draw(&self, item: &DRAWITEMSTRUCT) {
        let Some(&index) = self.visible.borrow().get(item.itemID as usize) else {
            return;
        };
        let e = &self.entries[index];
        let r = item.rcItem;
        let dc = item.hDC;
        let selected = item.itemState & ODS_SELECTED != 0;
        let (bg, ink, muted): (u32, u32, u32) = if self.dark {
            (
                if selected { 0x525f79 } else { 0x3c3d40 },
                0xf4f5f7,
                0xc4c8d0,
            )
        } else {
            (
                if selected { 0xe3e5fc } else { 0xfafafd },
                0x22283a,
                0x565f77,
            )
        };
        let saved = SaveDC(dc);
        SetBkMode(dc, TRANSPARENT as _);
        paint::fill(dc, r, bg);
        let height = r.bottom - r.top;
        let width = r.right - r.left;
        let scale = |x: i32| x * height / 56;
        let indent = width * 42 / 100;
        if let Some(preview) = self.preview(e.id) {
            let tinted: Vec<u32> = preview
                .iter()
                .map(|&v| {
                    let a = v as u32;
                    let c = |shift: u32| {
                        ((((ink >> shift) & 255) * a + ((bg >> shift) & 255) * (255 - a) + 127)
                            / 255)
                            << shift
                    };
                    c(0) | c(8) | c(16)
                })
                .collect();
            paint::dib(
                dc,
                rect(
                    r.left + scale(5),
                    r.top + scale(4),
                    indent - scale(12),
                    height - scale(8),
                ),
                224,
                48,
                tinted.as_ptr().cast(),
                true,
            );
        }
        let left = r.left + indent;
        let name = if self.favorites.contains(&e.id) {
            format!("★  {}", e.name)
        } else {
            e.name.clone()
        };
        paint::label(
            dc,
            rect(left, r.top + scale(3), width - indent - scale(5), scale(27)),
            &name,
            ink,
            scale(15),
            selected,
            false,
        );
        let approx = if e.partial {
            self.lang
                .text("   ·   近似", "   ·   近似", "   ·   Approx.")
        } else {
            ""
        };
        let mixing = if e.csp_mixing { "   ·   CSP" } else { "" };
        let title=if e.format==BrushFormat::Irism {
            migration::tr(self.lang,["自製","自制","自作","Original","직접 제작"])
        }else{e.format.label()};
        let mut details=format!("{title}   ·   {:.1} px{mixing}{approx}",e.size);
        if let Some(group)=&e.collection{details.push_str("   ·   ");details.push_str(group);}
        paint::label(
            dc,
            rect(
                left,
                r.top + scale(28),
                width - indent - scale(5),
                scale(23),
            ),
            &details,
            muted,
            scale(13),
            false,
            false,
        );
        paint::fill(
            dc,
            rect(r.left, r.bottom - 1, width, 1),
            if self.dark { 0x313237 } else { 0xe0e3ea },
        );
        RestoreDC(dc, saved);
    }
    unsafe fn dialog(&self, h: HWND, primary: Option<&str>) -> Result<i32, String> {
        let l = self.lang;
        let mut d = Template::new(
            l.text(
                "本機筆刷庫",
                "ローカルのブラシライブラリ",
                "Local brush library",
            ),
            394,
            316,
        );
        d.item(
            0x82,
            110,
            0,
            [10, 12, 38, 15],
            l.text("搜尋", "検索", "Search"),
        );
        d.item(
            0x81,
            FILTER,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            [48, 8, 133, 18],
            &self.query.borrow(),
        );
        d.item(
            0x80,
            ONLY_STARS,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [187, 8, 92, 18],
            l.text("只顯示已收藏", "お気に入りのみ", "Favourites only"),
        );
        d.item(
            0x83,
            LIST,
            WS_BORDER
                | WS_TABSTOP
                | WS_VSCROLL
                | (LBS_OWNERDRAWFIXED | LBS_NODATA | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            [10, 32, 374, 149],
            "",
        );
        d.item(0x82, INFO, 0, [10, 185, 374, 21], "");
        d.button(IMPORT_CSP,10,287,120,migration::menu_title(l));
        d.button(RESET_MENU,282,7,102,reset::title(l));
        d.button(CREATE,10,212,120,creator::create_title(l));
        d.button(VARIANT,134,212,120,creator::variant_title(l));
        d.button(EXPORT_BRUSH,258,212,126,exchange::title(l));
        d.button(
            PAIR,
            10,
            262,
            106,
            if primary.is_some() {
                l.text("以此疊合另存…", "副先端として保存…", "Save with this tip…")
            } else {
                l.text("設為疊合主筆尖", "主先端に指定", "Set primary tip")
            },
        );
        d.item(
            0x82,
            38262,
            0,
            [120, 265, 79, 16],
            primary.unwrap_or_else(|| match l {
                Lang::Zh => "主筆刷 → 副筆尖",
                Lang::ZhHans => "主笔刷 → 副笔尖",
                Lang::Ja => "主先端 → 副先端",
                Lang::En => "Primary → second",
                Lang::Ko => "주 팁 → 보조 팁",
            }),
        );
        d.button(
            TUNE,
            203,
            262,
            87,
            match l {
                Lang::Zh => "筆刷編輯器…",
                Lang::ZhHans => "画笔编辑器…",
                Lang::Ja => "ブラシエディター…",
                Lang::En => "Brush editor…",
                Lang::Ko => "브러시 편집기…",
            },
        );
        d.button(
            DETAILS,
            294,
            262,
            90,
            l.text("匯入詳情", "読み込み詳細", "Import details"),
        );
        d.button(IMPORT, 10, 237, 56, l.text("匯入…", "読み込む…", "Import…"));
        d.button(
            RENAME,
            69,
            237,
            55,
            l.text("重新命名…", "名前変更…", "Rename…"),
        );
        d.button(REMOVE, 127, 237, 53, l.text("移除…", "削除…", "Remove…"));
        d.button(
            STAR,
            183,
            237,
            69,
            l.text("★ 收藏", "★ お気に入り", "★ Save"),
        );
        d.button(IDOK, 262, 237, 61, l.text("使用筆刷", "選択", "Use brush"));
        d.button(
            IDCANCEL,
            326,
            237,
            58,
            l.text("取消", "キャンセル", "Cancel"),
        );
        d.show(h, Some(picker_proc), self)
    }
}
unsafe extern "system" fn picker_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
    if m == WM_MEASUREITEM && w == LIST as usize {
        (*(l as *mut MEASUREITEMSTRUCT)).itemHeight = 56 * GetDpiForWindow(h).max(96) / 96;
        return 1;
    }
    if m == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l);
    }
    let Some(state) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Picker<'_>).as_ref() else {
        return 0;
    };
    match m {
        WM_INITDIALOG => {
            apply_frame_theme(h, state.dark);
            SendDlgItemMessageW(h, FILTER, 0x00c5, 180, 0);
            SendDlgItemMessageW(
                h,
                ONLY_STARS,
                BM_SETCHECK,
                usize::from(state.stars.get()),
                0,
            );
            state.refresh(h);
            SetFocus(GetDlgItem(h, FILTER));
            0
        }
        WM_DRAWITEM if w == LIST as usize => {
            state.draw(&*(l as *const DRAWITEMSTRUCT));
            1
        }
        WM_COMMAND => {
            let mut id = w as u16 as i32;
            let code = (w >> 16) as u16 as u32;
            if (id == FILTER && code == EN_CHANGE) || id == ONLY_STARS {
                state.refresh(h);
                return 1;
            }
            if id == LIST && code == LBN_DBLCLK {
                id = IDOK
            }
            if matches!(
                id,
                LIST | IDOK | STAR | REMOVE | RENAME | PAIR | DETAILS | TUNE | VARIANT
            ) {
                let pos = SendDlgItemMessageW(h, LIST, LB_GETCURSEL, 0, 0) as usize;
                let Some(&i) = state.visible.borrow().get(pos) else {
                    return 1;
                };
                state.selected.set(Some(state.entries[i].id));
                if id == LIST {
                    let entry = &state.entries[i];
                    let caption = format!(
                        "{}   ·   {:.1} px   ·   {}",
                        entry.name,
                        entry.size,
                        entry.category().title(state.lang)
                    );
                    SetDlgItemTextW(h, INFO, wide(&caption).as_ptr());
                    return 1;
                }
            }
            if matches!(
                id,
                IMPORT | IDOK | STAR | REMOVE | RENAME | IDCANCEL | PAIR | DETAILS | TUNE
                | CREATE | VARIANT | EXPORT_BRUSH | RESET_MENU | IMPORT_CSP
            ) {
                EndDialog(h, id as isize);
            }
            1
        }
        WM_CLOSE => {
            EndDialog(h, IDCANCEL as isize);
            1
        }
        _ => 0,
    }
}

impl App {
    pub(crate) unsafe fn drop_materials(&mut self,h:HWND,files:&[PathBuf],panel:bool){
        let (tips,images):(Vec<_>,Vec<_>)=files.iter().cloned().partition(|path|{
            let ext=path.extension().and_then(|v|v.to_str()).unwrap_or_default().to_ascii_lowercase();
            matches!(ext.as_str(),"irbrush"|"irbrushset"|"sut"|"abr"|"brush"|"brushset") || panel && ext=="png"
        });
        if !tips.is_empty() && self.painter() && !self.home.active && self.coach.is_none() && !self.work.busy() && self.transform_ui.is_none() && self.liquify.is_none(){
            let mut first=None;
            for path in tips {
                match import_path(h,&self.work,path){
                    Ok(Some(info))=>{
                        first.get_or_insert(info.first);
                        if info.partial+info.skipped>0{
                            let l=self.work.lang();
                            let details=info.notices.iter().map(|n|n.label(l)).collect::<Vec<_>>().join("\n");
                            msg(h,&format!("{} {} · {} {}\n{details}",l.text("近似","近似","Approx."),info.partial,l.text("略過","スキップ","Skipped"),info.skipped),MB_ICONINFORMATION);
                        }
                    }
                    Ok(None)=>break,
                    Err(e)=>{msg(h,&e,MB_ICONWARNING);break}
                }
            }
            if let Some(i)=first{
                if let Ok(entries)=self.work.brush_library().and_then(|db|db.catalogue()){self.shelf.install(entries);}
                self.select_tip(i);
                self.reload_subtools();
            }
        }
        if !images.is_empty(){self.drop_images(h,&images);}
    }
    pub(super) unsafe fn manage_brushes(
        &mut self,
        h: HWND,
        mut importing: bool,
    ) -> Result<(), String> {
        let l = self.work.lang();
        let error = |e: BrushIssue| e.message(l).to_owned();
        let mut selected = self.work.imported_id();
        let mut primary = None;
        let describe = |notes: &[BrushNotice]| {
            notes
                .iter()
                .map(|n| format!("• {}", n.label(l)))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut query = String::new();
        let mut stars = false;
        let mut first = true;
        loop {
            if importing {
                importing = false;
                if let Some(info) = import(h, &self.work)? {
                    selected = Some(info.first);
                    query=info.collection.unwrap_or_default();
                    stars = false;
                    self.status = format!(
                        "{} {}   ·   {} {}   ·   {} {}   ·   {}",
                        l.text("已匯入", "読み込み", "Imported"),
                        info.count,
                        l.text("近似", "近似", "Approx."),
                        info.partial,
                        l.text("略過", "スキップ", "Skipped"),
                        info.skipped,
                        subtools::location(l)
                    );
                    if info.skipped > 0 || info.partial > 0 {
                        let notice = migration::tr(l, [
                            "原檔保留。請在筆刷庫選取筆刷，查看匯入詳情並試筆。",
                            "原文件保留。请在笔刷库选中笔刷，查看导入详情并试笔。",
                            "元のファイルは変更しません。ライブラリからブラシを選び、読み込みの詳細と描き味をご確認ください。",
                            "Source files are unchanged. Select a brush in the library to check import details and try a stroke.",
                            "원본은 변경되지 않습니다. 보관함에서 브러시를 선택해 가져오기 세부 정보와 필감을 확인하세요.",
                        ]);
                        msg(
                            h,
                            &format!("{}\n\n{notice}\n{}", self.status, describe(&info.notices)),
                            MB_ICONINFORMATION,
                        );
                    }
                } else if first {
                    return Ok(());
                }
            }
            first = false;
            let mut library = self.work.brush_library().map_err(error)?;
            let entries = library.catalogue().map_err(error)?;
            self.shelf.install(entries.clone());
            let picker = Picker {
                previews: Default::default(),
                db: &library,
                entries: &entries,
                favorites: self
                    .work
                    .prefs
                    .favorites
                    .iter()
                    .filter_map(|b| b.library_id)
                    .collect(),
                lang: l,
                dark: self.painter(),
                selected: Cell::new(selected),
                visible: RefCell::new(vec![]),
                query: RefCell::new(query),
                stars: Cell::new(stars),
            };
            let base = entries.iter().find(|b| Some(b.id) == primary);
            let action = picker.dialog(h, base.map(|b| b.name.as_str()))?;
            stars = picker.stars.get();
            query = picker.query.into_inner();
            selected = picker.selected.get();
            if action == IMPORT_CSP {
                drop(library);
                migration::manual(self,h)?;
                self.reload_subtools();
                primary=None;query.clear();stars=false;
                continue;
            }
            if action == RESET_MENU {
                drop(library);
                if self.brush_reset_menu(h)? {
                    primary=None;
                    selected=self.work.imported_id();
                    query.clear();
                    stars=false;
                }
                continue;
            }
            if action == IMPORT {
                importing = true;
                continue;
            }
            if action == IDCANCEL {
                return Ok(());
            }
            if matches!(action, CREATE | VARIANT | EXPORT_BRUSH) {
                if action == EXPORT_BRUSH {
                    match exchange::export(h,&self.work,&entries,selected) {
                        Ok(Some(path))=>{
                            let label=migration::tr(l,["已匯出筆刷","已导出画笔","書き出しが完了しました","Brush export complete","브러시 내보내기 완료"]);
                            self.status=format!("{label}  ·  {}",path.display());
                            msg(h,&self.status,MB_ICONINFORMATION);
                        }
                        Ok(None)=>{}
                        Err(message)=>{msg(h,&message,MB_ICONWARNING);}
                    }
                }else{
                    let copy=if action==VARIANT{selected}else{None};
                    match creator::create(h,&self.work,&mut library,&entries,copy) {
                        Ok(Some(id))=>{
                            selected=Some(id);
                            primary=None;
                            query.clear();
                            stars=false;
                        }
                        Ok(None)=>{}
                        Err(message)=>{msg(h,&message,MB_ICONWARNING);}
                    }
                }
                continue;
            }
            let Some(entry) = entries.iter().find(|e| Some(e.id) == selected) else {
                return Ok(());
            };
            let id = entry.id;
            match action {
                TUNE => {
                    let selected = if self.work.imported_id() == Some(id) {
                        None
                    } else {
                        Some(library.get(id).map_err(error)?)
                    };
                    drop(library);
                    if self.edit_selected_brush(h, selected)? {
                        return Ok(());
                    }
                }
                PAIR => {
                    let Some(base) = base else {
                        primary = Some(id);
                        query.clear();
                        stars = false;
                        continue;
                    };
                    let title = l.text(
                        "疊乘副筆刷第一個筆尖，另存名稱",
                        "副ブラシの最初の先端を乗算して別名保存",
                        "Multiply by the first secondary tip · save as",
                    );
                    if let Some(name) =
                        dialogs::prompt(h, l, title, &format!("{} × {}", base.name, entry.name))
                    {
                        match library.pair_tips(base.id, id, &name) {
                            Ok(new_id) => {
                                selected = Some(new_id);
                                query.clear();
                                stars = false;
                            }
                            Err(e) => {
                                msg(h, e.message(l), MB_ICONWARNING);
                            }
                        }
                    }
                    primary = None;
                }
                DETAILS => {
                    let brush = library.get(id).map_err(error)?;
                    msg(h, &details::describe(l, &brush), MB_ICONINFORMATION);
                }
                IDOK => {
                    self.work
                        .select_brush(library.get(id).map_err(error)?)
                        .map_err(error)?;
                    self.transparent = false;
                    self.reveal_subtool();
                    self.status = format!(
                        "{}   ·   {:.1} px",
                        self.work.brush_title(),
                        self.work.brush.diameter
                    );
                    self.remember();
                    return Ok(());
                }
                STAR => {
                    let p = library.get(id).map_err(error)?.preset;
                    if !self
                        .work
                        .prefs
                        .favorites
                        .iter()
                        .any(|b| b.library_id == Some(id) && b.name == p.name)
                    {
                        if self.work.prefs.favorites.len() >= 64 {
                            msg(
                                h,
                                l.text(
                                    "最多收藏 64 支筆刷。",
                                    "お気に入りは 64 本までです。",
                                    "Up to 64 brush favourites.",
                                ),
                                MB_ICONINFORMATION,
                            );
                        } else {
                            self.work.prefs.favorites.push(p)
                        }
                    }
                }
                REMOVE => {
                    let prompt=l.text("從筆刷庫移除這支筆及相關收藏？原檔與畫布不變。","ライブラリと関連するお気に入りから削除しますか？元ファイルと作品はそのままです。","Remove this brush and its saved presets? Source files and artwork are unchanged.");
                    if msg(
                        h,
                        &format!("{}\n\n{prompt}", entry.name),
                        MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                    ) == IDYES
                    {
                        self.forget_tip(id).map_err(error)?;
                        selected = None;
                    }
                }
                RENAME => {
                    if let Some(name) = dialogs::prompt(
                        h,
                        l,
                        l.text("筆刷名稱", "ブラシ名", "Brush name"),
                        &entry.name,
                    ) && !name.trim().is_empty()
                    {
                        self.work.rename_library_brush(id, &name).map_err(error)?;
                        query.clear();
                    }
                }
                _ => return Ok(()),
            }
            self.remember();
        }
    }
}
