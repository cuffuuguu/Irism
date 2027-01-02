use super::*;
use crate::migration::tr;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write};

pub(crate) const ACTIONS: [&str; 6] = [
    "brush.new","brush.duplicate","brush.import","brush.export","brush.studio","brush.delete"
];
pub(crate) fn action_name(l:Lang,id:&str)->&'static str {
    tr(l, match id {
        "brush.new"=>["新增自訂筆刷…","新建自定义画笔…","カスタムブラシを作成…","New custom brush…","사용자 지정 브러시 만들기…"],
        "brush.duplicate"=>["複製筆刷…","复制画笔…","ブラシを複製…","Duplicate brush…","브러시 복제…"],
        "brush.import"=>["匯入筆刷…","导入画笔…","ブラシを読み込み…","Import brushes…","브러시 가져오기…"],
        "brush.export"=>["匯出筆刷…","导出画笔…","ブラシを書き出し…","Export brushes…","브러시 내보내기…"],
        "brush.delete"=>["刪除筆刷…","删除画笔…","ブラシを削除…","Delete brush…","브러시 삭제…"],
        _=>return editor_title(l),
    })
}

impl App {
    pub(crate) fn forget_tip(&mut self,id:i64)->Result<(),BrushIssue>{
        let dir=self.session.parent().ok_or(BrushIssue::Storage)?.to_path_buf();
        let mut db=self.work.brush_library()?;
        let state=Snapshot::capture(self,&dir)?.update(BrushResetChange::Removed([id].into()))?;
        db.remove_with_settings(id,&state)?;
        if self.work.imported_id()==Some(id){self.work.choose(self.work.tool);}
        self.reload_subtools();
        self.apply_brush_state(&dir,&db,&state)
    }
    pub(crate) unsafe fn quick_brush(&mut self,h:HWND,command:&str,id:Option<i64>)->Result<(),String>{
        let l=self.work.lang();
        if self.work.busy() || self.transform_ui.is_some() || self.liquify.is_some(){return Ok(())}
        if command=="brush.import"{return self.manage_brushes(h,true)}
        let error=|e:BrushIssue|e.message(l).to_owned();
        let mut db=self.work.brush_library().map_err(error)?;
        let entries=db.catalogue().map_err(error)?;
        let active=self.work.brush_snapshot().filter(|p| p.library_id==id);
        let name=entries.iter().find(|b|Some(b.id)==id).map(|b|b.name.as_str()).unwrap_or(self.work.brush_title());
        let next=match command{
            "brush.new"=>creator::create(h,&self.work,&mut db,&entries,None)?,
            "brush.duplicate"=>{
                let suffix=tr(l,["副本","副本","コピー","copy","사본"]);
                let Some(label)=dialogs::prompt(h,l,action_name(l,command),&format!("{name} {suffix}"))else{return Ok(())};
                let tip=if let Some(i)=id{
                    db.get(i).map_err(error)?.duplicate_named(label.trim(),active.as_ref())
                }else{
                    ImportedBrush::from_tool_settings(label.trim(),active.as_ref().ok_or_else(||error(BrushIssue::Invalid))?)
                }.map_err(error)?;
                let mut pack=BrushPack::default();
                pack.brushes.push(tip);
                db.add_pack(&pack).map_err(error)?.first().copied()
            }
            "brush.export"=>{
                if let Some(i)=id && !db.get(i).map_err(error)?.is_local_original(){return Err(creator::original_only(l).into())}
                if let Some(path)=exchange::export(h,&self.work,&entries,id)?{self.status=path.display().to_string();}
                return Ok(())
            }
            "brush.delete"=>{
                let Some(i)=id else{return Err(tr(l,["無法刪除基本工具。","无法删除基本工具。","基本ツールは削除できません。","The base tool cannot be deleted.","기본 도구는 삭제할 수 없습니다."]).into())};
                let prompt=tr(l,["刪除這支筆刷與相關收藏？","删除此画笔及相关收藏？","このブラシと関連するお気に入りを削除しますか？","Delete this brush and its favourites?","이 브러시와 관련 즐겨찾기를 삭제할까요?"]);
                if msg(h,&format!("{name}\n\n{prompt}"),MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)==IDYES{
                    self.forget_tip(i).map_err(error)?;
                }
                return Ok(())
            }
            _=>return Ok(())
        };
        if let Some(i)=next{
            self.shelf.install(db.catalogue().map_err(error)?);
            self.select_tip(i);
            self.reload_subtools();
        }
        Ok(())
    }
}

pub(crate) fn editor_title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "筆刷編輯器…",
            "画笔编辑器…",
            "ブラシエディター…",
            "Brush editor…",
            "브러시 편집기…",
        ],
    )
}
pub(crate) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "重設與復原…",
            "重置与恢复…",
            "初期化と復元…",
            "Reset & restore…",
            "초기화 및 복원…",
        ],
    )
}
fn label(l: Lang, op: BrushReset) -> &'static str {
    tr(
        l,
        match op {
            BrushReset::Current(_) => [
                "重設目前筆刷",
                "重置当前画笔",
                "現在のブラシを初期化",
                "Reset current brush",
                "현재 브러시 초기화",
            ],
            BrushReset::Builtins => [
                "還原所有內建筆刷",
                "恢复全部内置画笔",
                "初期ブラシをすべて復元",
                "Restore all built-in brushes",
                "기본 브러시 모두 복원",
            ],
            BrushReset::Imports => [
                "移除所有匯入筆刷",
                "移除所有导入画笔",
                "読み込んだブラシをすべて削除",
                "Remove all imported brushes",
                "가져온 브러시 모두 삭제",
            ],
            BrushReset::Factory => [
                "筆刷庫恢復原廠設定",
                "画笔库恢复出厂设置",
                "ブラシライブラリを出荷時に戻す",
                "Factory reset brush library",
                "브러시 라이브러리 초기화",
            ],
            BrushReset::Restore => [
                "復原上次筆刷庫變更",
                "恢复上次画笔库更改",
                "初期化前のバックアップを復元",
                "Restore last brush backup",
                "최근 브러시 백업 복원",
            ],
        },
    )
}
#[derive(Serialize, Deserialize)]
struct Presets {
    brushes: BTreeMap<String, StoredBrush>,
    favorites: Vec<StoredBrush>,
    active: Option<StoredBrush>,
    tool: Tool,
}
impl Presets {
    fn read(p: &Preferences) -> Self {
        Self {
            brushes: p.brushes.clone(),
            favorites: p.favorites.clone(),
            active: p.active_imported.clone(),
            tool: p.tool,
        }
    }
    fn valid(&self) -> bool {
        self.brushes.len() <= 64
            && self.favorites.len() <= 64
            && self
                .brushes
                .values()
                .chain(&self.favorites)
                .chain(self.active.iter())
                .all(StoredBrush::valid)
    }
    fn install(self, p: &mut Preferences) {
        p.brushes = self.brushes;
        p.favorites = self.favorites;
        p.active_imported = self.active;
        p.tool = self.tool;
    }
}
#[derive(Serialize, Deserialize)]
struct Snapshot {
    current: Presets,
    desks: BTreeMap<String, Presets>,
    rows: BTreeMap<String, Vec<i64>>,
    last: [Option<i64>; Tool::BRUSHES.len()],
    #[serde(rename = "stages")]
    groups: stage_brushes::Book,
}
impl Snapshot {
    fn capture(a: &mut App, dir: &Path) -> Result<Self, BrushIssue> {
        let groups = a
            .stage_brushes
            .snapshot(dir)
            .map_err(|_| BrushIssue::Storage)?;
        if a.work.settings_bytes().is_empty() {
            return Err(BrushIssue::Invalid);
        }
        Ok(Self {
            current: Presets::read(&a.work.prefs),
            desks: a
                .flow
                .desks
                .iter()
                .map(|d| (d.name.clone(), Presets::read(&d.prefs)))
                .collect(),
            rows: a.spaces.rows.clone(),
            last: a.flow.last_brush,
            groups,
        })
    }
    fn bytes(&self) -> Result<Vec<u8>, BrushIssue> {
        if !self.current.valid()
            || !self.desks.values().all(Presets::valid)
            || self.groups.values().flatten().any(|b| !b.valid())
        {
            return Err(BrushIssue::Invalid);
        }
        serde_json::to_vec(self).map_err(|_| BrushIssue::Invalid)
    }
    fn update(mut self, change: BrushResetChange) -> Result<Vec<u8>, BrushIssue> {
        use BrushResetChange::*;
        match change {
            Restore(raw) => {
                self = serde_json::from_slice(&raw).map_err(|_| BrushIssue::Invalid)?;
            }
            Current(preset) => {
                if let Some(b) = preset {
                    if self.current.active.as_ref().and_then(|p| p.library_id) == b.library_id {
                        self.current.tool = b.tool;
                        self.current.active = Some(b);
                    }
                } else {
                    self.current.brushes.remove(self.current.tool.code());
                    self.current.active = None;
                }
            }
            Builtins(stock) => {
                for p in std::iter::once(&mut self.current).chain(self.desks.values_mut()) {
                    p.brushes.retain(|_, b| b.library_id.is_some());
                    if let Some(active) = &mut p.active
                        && let Some(t) = stock.iter().find(|b| b.library_id == active.library_id)
                    {
                        *active = t.clone();
                    }
                }
            }
            Removed(ids) => {
                let keep = |b: &StoredBrush| b.library_id.is_none_or(|id| !ids.contains(&id));
                for p in std::iter::once(&mut self.current).chain(self.desks.values_mut()) {
                    p.brushes.retain(|_, b| keep(b));
                    p.favorites.retain(keep);
                    if p.active.as_ref().is_some_and(|b| !keep(b)) {
                        p.active = None
                    }
                }
                self.groups.retain(|_, v| {
                    v.retain(keep);
                    !v.is_empty()
                });
                self.rows.retain(|_, v| {
                    v.retain(|id| !ids.contains(id));
                    !v.is_empty()
                });
                for id in &mut self.last {
                    if id.is_some_and(|i| ids.contains(&i)) {
                        *id = None;
                    }
                }
            }
            Factory => {
                for p in std::iter::once(&mut self.current).chain(self.desks.values_mut()) {
                    p.brushes.clear();
                    p.favorites.clear();
                    p.active = None;
                    if p.tool.paints() {
                        p.tool = Tool::Ink
                    }
                }
                self.rows.retain(|_, v| v.iter().all(|&i| i < 0));
                self.last.fill(None);
                self.groups.clear();
            }
        }
        self.bytes()
    }
}
fn store(dir: &Path, file: &str, bytes: &[u8]) -> std::io::Result<()> {
    let path = dir.join(file);
    let tmp = dir.join(format!("{file}.{}.part", std::process::id()));
    let mut f = fs::File::create_new(&tmp)?;
    let result = (|| {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
impl App {
    fn apply_brush_state(
        &mut self,
        dir: &Path,
        db: &BrushLibrary,
        data: &[u8],
    ) -> Result<(), BrushIssue> {
        let state: Snapshot = serde_json::from_slice(data).map_err(|_| BrushIssue::Invalid)?;
        state.bytes()?;
        let mut prefs = self.work.prefs.clone();
        state.current.install(&mut prefs);
        let encoded = serde_json::to_vec(&prefs).map_err(|_| BrushIssue::Storage)?;
        if Preferences::parse(&encoded).is_none() {
            return Err(BrushIssue::Invalid);
        }
        for desk in &mut self.flow.desks {
            if let Some(b) = state.desks.get(&desk.name) {
                desk.prefs.brushes = b.brushes.clone();
                desk.prefs.favorites = b.favorites.clone();
                desk.prefs.active_imported = b.active.clone();
                desk.prefs.tool = b.tool;
            }
        }
        self.flow.last = None;
        self.flow.last_brush = state.last;
        self.spaces.rows = state.rows;
        self.work.apply_prefs(prefs);
        self.sub_scroll = 0;
        self.stage_brushes
            .replace(dir, state.groups)
            .map_err(|_| BrushIssue::Storage)?;
        self.flow.save(dir).map_err(|_| BrushIssue::Storage)?;
        store(
            dir,
            "workspace.json",
            &serde_json::to_vec(&self.spaces).map_err(|_| BrushIssue::Storage)?,
        )
        .map_err(|_| BrushIssue::Storage)?;
        store(dir, "preferences.json", &encoded).map_err(|_| BrushIssue::Storage)?;
        db.synced_brush_settings(data)
    }
    pub(crate) fn recover_brush_settings(&mut self, dir: &Path) {
        if !dir.join("brushes.sqlite3").is_file() {
            return;
        }
        let mut restore = || -> Result<(), BrushIssue> {
            let db = self.work.brush_library()?;
            if let Some(data) = db.pending_brush_settings()? {
                self.apply_brush_state(dir, &db, &data)?;
            }
            Ok(())
        };
        if let Err(e) = restore() {
            self.status = e.message(self.work.lang()).into()
        }
    }
    fn change_brushes(&mut self, op: BrushReset) -> Result<(), BrushIssue> {
        if self.work.busy() {
            return Err(BrushIssue::Invalid);
        }
        let dir = self
            .session
            .parent()
            .ok_or(BrushIssue::Storage)?
            .to_path_buf();
        let mut db = self.work.brush_library()?;
        if let Some(pending) = db.pending_brush_settings()? {
            self.apply_brush_state(&dir, &db, &pending)?;
        }
        if op == BrushReset::Current(None)
            && (!self.work.tool.paints() || self.work.imported_id().is_some())
        {
            return Err(BrushIssue::Invalid);
        }
        let snapshot = Snapshot::capture(self, &dir)?;
        let before = snapshot.bytes()?;
        let after = db.reset_brushes(self.work.lang(), op, &before, |change| {
            snapshot.update(change)
        })?;
        let result = self.apply_brush_state(&dir, &db, &after);
        self.reload_subtools();
        result
    }
    pub(crate) unsafe fn confirm_reset(&mut self, h: HWND, op: BrushReset) -> Result<bool, String> {
        let l = self.work.lang();
        let what = label(l, op);
        let detail = tr(
            l,
            match op {
                BrushReset::Current(_) => [
                    "還原這支筆的筆尖與筆觸設定。",
                    "恢复这支笔的笔尖和笔触设置。",
                    "このブラシの設定を元に戻します。",
                    "Restore this brush’s original settings.",
                    "현재 브러시 설정을 복원합니다.",
                ],
                BrushReset::Builtins => [
                    "補回缺少的內建筆刷。保留自製及匯入筆刷。",
                    "补回缺少的内置画笔。保留自制和导入画笔。",
                    "削除した初期ブラシも復元します。自作・読み込みブラシは残ります。",
                    "Includes missing built-ins. Custom and imported brushes stay.",
                    "삭제한 기본 브러시도 복원하고 직접 만든 브러시와 가져온 브러시는 유지합니다.",
                ],
                BrushReset::Imports => [
                    "一併移除相關收藏。保留自製筆刷和原始檔案。",
                    "同时移除相关收藏。保留自制画笔和原始文件。",
                    "関連するお気に入りも削除します。自作ブラシと元ファイルは残ります。",
                    "Also removes their favourites. Custom brushes and source files stay.",
                    "관련 즐겨찾기도 삭제합니다. 직접 만든 브러시와 원본 파일은 유지합니다.",
                ],
                BrushReset::Factory => [
                    "移除自製與匯入筆刷、所有筆刷收藏及排序。",
                    "移除自制和导入画笔、所有画笔收藏及排序。",
                    "自作・読み込みブラシ、すべてのお気に入りと並び順を消去します。",
                    "Removes custom and imported brushes, all brush favourites and ordering.",
                    "사용자 브러시, 가져온 브러시, 모든 즐겨찾기와 정렬 순서를 삭제합니다.",
                ],
                BrushReset::Restore => [
                    "以備份取代目前的整個筆刷庫和收藏。再次復原可切回。",
                    "用备份替换当前整个画笔库和收藏。再次恢复可切回。",
                    "ライブラリとお気に入りをバックアップと入れ替えます。再度復元すると元に戻せます。",
                    "Swap the entire library and favourites with the backup. Restore again to switch back.",
                    "전체 라이브러리와 즐겨찾기를 백업과 맞바꿉니다. 다시 복원하면 되돌릴 수 있습니다.",
                ],
            },
        );
        let note = tr(
            l,
            [
                "先自動備份，僅保留上一份。",
                "先自动备份，仅保留上一份。",
                "実行前に自動バックアップします。保存は直前の1件です。",
                "The latest automatic backup replaces the previous one.",
                "실행 전에 자동 백업합니다. 최근 백업 한 개만 보관합니다.",
            ],
        );
        let brush = match op {
            BrushReset::Current(Some(id)) => {
                self.work
                    .brush_library()
                    .and_then(|db| db.get(id))
                    .map_err(|e| e.message(l).to_owned())?
                    .preset
                    .name
            }
            BrushReset::Current(None) => self.work.brush_title().to_owned(),
            _ => String::new(),
        };
        if msg(
            h,
            &format!("{what}  {brush}\n\n{detail}\n{note}"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) != IDYES
        {
            return Ok(false);
        }
        self.change_brushes(op).map_err(|e| {
            if op == BrushReset::Imports && e == BrushIssue::MissingTip {
                tr(
                    l,
                    [
                        "沒有匯入的筆刷。",
                        "没有导入的画笔。",
                        "読み込んだブラシはありません。",
                        "No imported brushes.",
                        "가져온 브러시가 없습니다.",
                    ],
                )
                .to_string()
            } else {
                e.message(l).to_owned()
            }
        })?;
        self.status = what.into();
        Ok(true)
    }
    pub(crate) unsafe fn brush_reset_menu(&mut self, h: HWND) -> Result<bool, String> {
        let l = self.work.lang();
        let mut m = Menu::new("brush.reset_menu", title(l));
        let ops = [
            BrushReset::Current(self.work.imported_id()),
            BrushReset::Builtins,
            BrushReset::Imports,
            BrushReset::Factory,
            BrushReset::Restore,
        ];
        let backup = self
            .work
            .brush_library()
            .and_then(|b| b.has_brush_backup())
            .map_err(|e| e.message(l).to_owned())?;
        for (i, op) in ops.iter().copied().enumerate() {
            let item = m.add(&i.to_string(), label(l, op));
            item.enabled = match op {
                BrushReset::Current(_) => self.work.tool.paints(),
                BrushReset::Restore => backup,
                _ => true,
            };
            item.divider = i == 3 || i == 4;
        }
        let Some(idx) = dialogs::popup(h, &m, None).and_then(|v| v.key.parse::<usize>().ok())
        else {
            return Ok(false);
        };
        self.confirm_reset(h, ops[idx])
    }

    pub(crate) unsafe fn brush_row_menu(&mut self, h: HWND, x: i32, y: i32) -> bool {
        if self.home.active
            || !self.painter()
            || self.in_view(x, y)
            || self.work.busy()
            || self.liquify.is_some()
            || self.transform_ui.is_some()
        {
            return false;
        }
        let Some((_, hit)) = self.layout().into_iter().find(|(r, c)| {
            hit(*r, x, y) && matches!(c, Click::LibraryBrush(_) | Click::SubTool(_))
        }) else {
            return false;
        };
        let (id, tool) = match hit {
            Click::LibraryBrush(id) => (Some(id), None),
            Click::SubTool(t) if t.paints() => (None, Some(t)),
            _ => return false,
        };
        let l = self.work.lang();
        let mut m = Menu::new("brush.row", editor_title(l));
        for key in ACTIONS { if key!="brush.studio" {m.add(key,action_name(l,key));} }
        m.add(
            "edit",
            tr(
                l,
                [
                    "設定工具…",
                    "设置工具…",
                    "サブツール設定…",
                    "Tool settings…",
                    "도구 설정…",
                ],
            ),
        );
        m.add(
            "reset",
            tr(
                l,
                [
                    "返回初始設定…",
                    "恢复初始设置…",
                    "初期設定に戻す…",
                    "Reset this brush…",
                    "초기 설정으로 복원…",
                ],
            ),
        );
        m.add(
            "library",
            l.text("筆刷庫…", "ブラシライブラリ…", "Brush library…"),
        )
        .divider = true;
        m.add("backups", title(l));
        let Some(item) = dialogs::popup(h, &m, None) else {
            return true;
        };
        let result = (|| -> Result<(), String> {
            match item.key.as_str() {
                key if ACTIONS.contains(&key) => {
                    if key=="brush.duplicate" && let Some(t)=tool {self.choose_group(t,false);}
                    self.quick_brush(h,key,id)?;
                }
                "library" => self.invoke(h, "brush.library"),
                "backups" => {
                    self.brush_reset_menu(h)?;
                }
                "edit" => {
                    if let Some(t) = tool {
                        self.choose_group(t, false);
                    }
                    let target = if let Some(i) = id
                        && self.work.imported_id() != Some(i)
                    {
                        Some(
                            self.work
                                .brush_library()
                                .and_then(|db| db.get(i))
                                .map_err(|e| e.message(l).to_owned())?,
                        )
                    } else {
                        None
                    };
                    self.edit_selected_brush(h, target)?;
                    self.reload_subtools();
                }
                "reset" => {
                    if let Some(t) = tool {
                        self.choose_group(t, false);
                    }
                    self.confirm_reset(h, BrushReset::Current(id))?;
                }
                _ => {}
            }
            Ok(())
        })();
        if let Err(e) = result {
            msg(h, &e, MB_ICONWARNING);
        }
        true
    }
}
