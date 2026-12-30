//! User-authored desk presets and commands. These are local preferences.
//! They do not open or replace documents or contact external services.
use super::*;
use serde::{Deserialize, Serialize};
use std::fs;
mod guide;
pub(crate) use guide::narrative;
#[cfg(test)]
pub(crate) use guide::preview::export_dib;
#[cfg(test)]
pub(crate) use guide::preview::workspace as preview_workspace;
mod scene_picker;

#[derive(Serialize, Deserialize, Clone)]
pub struct Desk {
    pub name: String,
    pub layout: Arrangement,
    pub prefs: Preferences,
    pub toolbar: Vec<usize>,
    pub quick: Vec<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct FlowBook {
    guide: guide::Guide,
    pub cursor: pointer_preview::Style,
    pub desks: Vec<Desk>,
    pub quick: Vec<String>,
    pub bar: Vec<usize>,
    pub recipes: Vec<ActionSet>,
    pub tools: bool,
    pub commands: bool,
    pub tabs: bool,
    pub last_brush: [Option<i64>; Tool::BRUSHES.len()],
    #[serde(skip)]
    pub recording: Option<ActionSet>,
    #[serde(skip)]
    pub last: Option<Box<Desk>>,
    #[serde(skip)]
    pub borderless: bool,
}
impl Default for FlowBook {
    fn default() -> Self {
        Self {
            guide: guide::Guide::default(),
            cursor: Default::default(),
            desks: vec![],
            quick: [
                "layer.add",
                "layer.duplicate",
                "layer.clip",
                "sel.none",
                "transform",
                "view.flip",
                "view.grey",
                "brush.library",
                "file.saveas",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            bar: (0..CMD_ROW.len()).collect(),
            recipes: vec![],
            tools: true,
            commands: true,
            tabs: true,
            last_brush: [None; Tool::BRUSHES.len()],
            recording: None,
            last: None,
            borderless: false,
        }
    }
}
fn commands_valid(bar: &[usize], buttons: &[String]) -> bool {
    bar.len() <= CMD_ROW.len()
        && bar.iter().all(|&i| i < CMD_ROW.len())
        && buttons.len() <= 32
        && buttons.iter().all(|s| {
            s.len() <= 70
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
        })
}
fn valid_name(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 180 && !s.contains(['\0', '\n', '\r'])
}
impl FlowBook {
    pub fn open(folder: &Path) -> Self {
        let path = folder.join("flows.json");
        Self::decode(&path)
            .or_else(|| Self::decode(&folder.join("flows.json.bak")))
            .unwrap_or_default()
    }
    fn decode(path: &Path) -> Option<Self> {
        if fs::metadata(path).ok()?.len() > 16 * 1024 * 1024 {
            return None;
        }
        let mut b: Self = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        if !commands_valid(&b.bar, &b.quick)
            || b.desks.len() > 24
            || b.recipes.len() > 64
            || !b.recipes.iter().all(ActionSet::valid)
        {
            return None;
        }
        for d in &mut b.desks {
            if !commands_valid(&d.toolbar, &d.quick)
                || !valid_name(&d.name)
                || Preferences::parse(&serde_json::to_vec(&d.prefs).ok()?).is_none()
            {
                return None;
            }
            let ws = Workspaces {
                current: d.layout.clone(),
                ..Default::default()
            };
            d.layout = Workspaces::from_data(&serde_json::to_vec(&ws).ok()?)?.current
        }
        Some(b)
    }
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        let dest = dir.join("flows.json");
        let part = dir.join("flows.json.part");
        if fs::read(&dest).ok().as_ref() == Some(&bytes) {
            return Ok(());
        }
        fs::write(&part, bytes)?;
        if dest.exists() && Self::decode(&dest).is_some() {
            fs::copy(&dest, dir.join("flows.json.bak"))?;
        }
        fs::rename(part, dest)
    }
    pub fn record(&mut self, id: &str, arg: &str) {
        if let Some(set) = &mut self.recording
            && set.actions.len() < 64
        {
            let op = RecordedAction {
                command: id.to_owned(),
                argument: arg.to_owned(),
            };
            if op.allowed() {
                set.actions.push(op)
            }
        }
    }
}
impl App {
    fn desk(&mut self, name: &str) -> Desk {
        self.work.settings_bytes();
        Desk {
            name: name.into(),
            layout: self.spaces.current.clone(),
            prefs: self.work.prefs.clone(),
            toolbar: self.flow.bar.clone(),
            quick: self.flow.quick.clone(),
        }
    }
    fn install_desk(&mut self, desk: Desk, all: bool) {
        self.spaces.current = desk.layout;
        if all {
            let mut prefs = desk.prefs;
            prefs.gamma = self.work.prefs.gamma;
            prefs.lang = self.work.lang();
            self.work.apply_prefs(prefs);
            self.sync_color();
            self.transparent = false;
            self.flow.bar = desk.toolbar;
            self.flow.quick = desk.quick;
        } else {
            self.work.prefs.painter = true
        }
        self.workspace_changed()
    }
    pub(super) unsafe fn flow_command(&mut self, h: HWND, id: &str) -> Result<(), String> {
        if id.starts_with("desk.guide.") {
            return self.guide_command(h, id);
        }
        let l = self.work.lang();
        let pos = id
            .rsplit('.')
            .next()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(usize::MAX);
        let error = || {
            l.text(
                "請檢查名稱、項目或數量上限。",
                "名前と項目数を確認してください。",
                "Check the name or item limit.",
            )
            .to_string()
        };
        let confirm = |title: &str| msg(h, title, MB_OKCANCEL | MB_ICONQUESTION) == IDOK;
        match id {
            "desk.add" => {
                let Some(v) = dialogs::prompt(
                    h,
                    l,
                    l.text("工作流程名稱", "ワークフロー名", "Workflow name"),
                    "",
                ) else {
                    return Ok(());
                };
                let v = v.trim();
                if !valid_name(v) {
                    return Err(error());
                }
                let desk = self.desk(v);
                if let Some(i) = self.flow.desks.iter().position(|d| d.name == v) {
                    if confirm(l.text(
                        "更新同名工作流程？",
                        "上書きしますか？",
                        "Update the existing workflow?",
                    )) {
                        self.flow.desks[i] = desk
                    }
                } else if self.flow.desks.len() < 24 {
                    self.flow.desks.push(desk)
                } else {
                    return Err(error());
                }
            }
            "desk.back" => {
                if let Some(d) = self.flow.last.take() {
                    let old = self.desk("");
                    self.install_desk(*d, true);
                    self.flow.last = Some(Box::new(old))
                }
            }
            s if s.starts_with("desk.all.") || s.starts_with("desk.layout.") => {
                let d = self.flow.desks.get(pos).cloned().ok_or_else(error)?;
                self.flow.last = Some(Box::new(self.desk("")));
                self.install_desk(d, s.starts_with("desk.all."));
            }
            s if s.starts_with("desk.delete.") => {
                if pos < self.flow.desks.len()
                    && confirm(l.text(
                        "移除這個工作流程？",
                        "ワークフローを削除しますか？",
                        "Remove this workflow?",
                    ))
                {
                    self.flow.desks.remove(pos);
                }
            }
            "desk.bar" => self.flow.commands = !self.flow.commands,
            "desk.tools" => self.flow.tools = !self.flow.tools,
            "desk.tabs" => self.flow.tabs = !self.flow.tabs,
            "desk.title" => {
                if !h.is_null() {
                    self.flow.borderless = !self.flow.borderless;
                    let original = GetWindowLongPtrW(h, GWL_STYLE);
                    SetWindowLongPtrW(
                        h,
                        GWL_STYLE,
                        if self.flow.borderless {
                            original & !(WS_CAPTION as isize)
                        } else {
                            original | WS_CAPTION as isize
                        },
                    );
                    SetWindowPos(
                        h,
                        null_mut(),
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            "desk.bar.reset" => self.flow.bar = (0..CMD_ROW.len()).collect(),
            s if s.starts_with("desk.bar.") && pos < CMD_ROW.len() => {
                if let Some(i) = self.flow.bar.iter().position(|&n| n == pos) {
                    self.flow.bar.remove(i);
                } else {
                    self.flow.bar.push(pos)
                }
            }
            s if s.starts_with("desk.quick.") => {
                let key = &s["desk.quick.".len()..];
                if let Some(i) = self.flow.quick.iter().position(|v| v == key) {
                    self.flow.quick.remove(i);
                } else if self.flow.quick.len() < 32
                    && self
                        .work
                        .menus()
                        .iter()
                        .flat_map(|m| m.items.iter())
                        .any(|i| i.key == key && !i.key.starts_with("menu."))
                {
                    self.flow.quick.push(key.to_owned())
                } else {
                    return Err(error());
                }
            }
            "desk.rec.start" => {
                let Some(title) = dialogs::prompt(
                    h,
                    l,
                    l.text(
                        "動作名稱。僅記錄支援的編輯選單操作。",
                        "アクション名。対象の編集操作のみを記録します。",
                        "Action name. Records supported editing commands only.",
                    ),
                    "",
                ) else {
                    return Ok(());
                };
                if !valid_name(&title) || self.flow.recipes.len() >= 64 {
                    return Err(error());
                }
                self.flow.recording = Some(ActionSet {
                    name: title.trim().to_owned(),
                    actions: vec![],
                });
            }
            "desk.rec.abort" => self.flow.recording = None,
            "desk.rec.stop" => {
                if self.flow.recording.as_ref().is_some_and(ActionSet::valid) {
                    let set = self.flow.recording.take().unwrap();
                    self.flow.recipes.push(set)
                } else {
                    return Err(l
                        .text(
                            "尚未記錄可重做的編輯指令。",
                            "記録可能な操作がありません。",
                            "No supported edits have been recorded.",
                        )
                        .into());
                }
            }
            s if s.starts_with("desk.rec.play.") => {
                let set = self.flow.recipes.get(pos).ok_or_else(error)?;
                let all = self.work.menus();
                let record = set
                    .actions
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let name = all
                            .iter()
                            .flat_map(|m| m.items.iter())
                            .find(|a| a.key == c.command)
                            .map_or(c.command.as_str(), |a| a.title.as_str());
                        format!("{}  {}  {}", i + 1, name, c.argument)
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let title = l.text(
                    "套用至目前的畫布？完成後可一次復原。",
                    "現在の原稿に適用しますか？一度で取り消せます。",
                    "Apply to this canvas? Undo will revert the entire action.",
                );
                if confirm(&format!("{}\n\n{}\n\n{}", set.name, record, title)) {
                    self.work.run_actions(set).map_err(|i| {
                        format!(
                            "{} {i}  ·  {}",
                            set.name,
                            l.text(
                                "步驟未完成，原稿保留。",
                                "失敗。原稿は変更していません。",
                                "Step failed. Original preserved."
                            )
                        )
                    })?;
                    self.sync_color()
                }
            }
            s if s.starts_with("desk.rec.remove.") && pos < self.flow.recipes.len() => {
                if confirm(l.text(
                    "移除這個自動動作？",
                    "このアクションを削除しますか？",
                    "Remove the recorded action?",
                )) {
                    self.flow.recipes.remove(pos);
                }
            }
            _ => return Err(error()),
        }
        self.remember();
        apply_frame_theme(h, self.painter());
        Ok(())
    }
    pub(super) fn flow_menus(&self, menus: &mut Vec<Menu>) {
        let l = self.work.lang();
        let mut home = Menu::new("flow", l.text("工作流程", "ワークフロー", "Workflows"));
        let guide = self.guide_menu();
        self.add_workflow_choices(&mut home);
        home.add("menu.guide", &guide.title).enabled = self.work.doc().workflow() != WorkflowKind::Blank;
        home.add(
            "desk.add",
            l.text(
                "儲存目前工作流程…",
                "現在のワークフローを保存…",
                "Save current workflow…",
            ),
        );
        home.add(
            "desk.back",
            l.text("回到前一組設定", "前の設定に戻す", "Return to prior setup"),
        )
        .enabled = self.flow.last.is_some();
        let mut layout = Menu::new(
            "flow.layout",
            l.text("只套用布局", "配置のみ適用", "Layout only"),
        );
        let mut remove = Menu::new(
            "flow.remove",
            l.text("移除工作流程", "ワークフローを削除", "Remove workflow"),
        );
        for (i, d) in self.flow.desks.iter().enumerate() {
            home.add(&format!("desk.all.{i}"), &d.name).divider = i == 0;
            layout.add(&format!("desk.layout.{i}"), &d.name);
            remove.add(&format!("desk.delete.{i}"), &d.name);
        }
        if !layout.items.is_empty() {
            home.add("menu.flow.layout", &layout.title).divider = true;
            home.add("menu.flow.remove", &remove.title);
        }
        home.add(
            "menu.workspaces",
            l.text("工作區布局", "ワークスペース", "Workspaces"),
        )
        .divider = true;
        home.add(
            "menu.quick",
            l.text("快速存取", "クイックアクセス", "Quick access"),
        );
        home.add(
            "menu.actions",
            l.text("自動動作", "オートアクション", "Auto actions"),
        );
        let mut bar = Menu::new(
            "bar",
            l.text("設定命令列", "コマンドバー設定", "Command bar settings"),
        );
        bar.add(
            "desk.bar.reset",
            l.text("恢復預設排列", "初期状態に戻す", "Restore default order"),
        );
        let mut quick = Menu::new(
            "quick",
            l.text("快速存取", "クイックアクセス", "Quick access"),
        );
        let find = |id: &str| {
            menus
                .iter()
                .flat_map(|m| m.items.iter())
                .find(|v| v.key == id)
        };
        for (i, id) in CMD_ROW.iter().enumerate() {
            if let Some(item) = find(id) {
                bar.mark(
                    &format!("desk.bar.{i}"),
                    &item.title,
                    self.flow.bar.contains(&i),
                )
                .divider = i == 0
            }
        }
        for id in &self.flow.quick {
            if let Some(item) = find(id) {
                quick.items.push(item.clone())
            }
        }
        let mut customize = Menu::new(
            "quick.custom",
            l.text("調整快速存取", "クイックアクセス設定", "Edit quick access"),
        );
        let mut groups = vec![];
        for m in menus.iter().filter(|m| {
            matches!(
                m.key.as_str(),
                "tools"
                    | "layer"
                    | "select"
                    | "brush"
                    | "edit"
                    | "view"
                    | "export"
                    | "color"
                    | "filter.color"
                    | "transform"
                    | "file"
            )
        }) {
            let mut group = Menu::new(&format!("quick.{}", m.key), &m.title);
            for v in &m.items {
                if !v.key.starts_with("menu.")
                    && !v.key.starts_with("desk.")
                    && v.key != "file.exit"
                {
                    group.mark(
                        &format!("desk.quick.{}", v.key),
                        &v.title,
                        self.flow.quick.contains(&v.key),
                    );
                }
            }
            if !group.items.is_empty() {
                customize.add(&format!("menu.{}", group.key), &m.title);
                groups.push(group)
            }
        }
        quick.add("menu.quick.custom", &customize.title).divider = true;
        let mut actions = Menu::new(
            "actions",
            l.text("自動動作", "オートアクション", "Auto actions"),
        );
        if let Some(rec) = &self.flow.recording {
            actions
                .add(
                    "desk.rec.stop",
                    &format!(
                        "{}   ·   {}  ({})",
                        l.text("結束並儲存", "記録を終了", "Stop and save"),
                        rec.name,
                        rec.actions.len()
                    ),
                )
                .enabled = !rec.actions.is_empty();
            actions.add(
                "desk.rec.abort",
                l.text("放棄錄製", "記録を破棄", "Discard recording"),
            );
        } else {
            actions.add(
                "desk.rec.start",
                l.text(
                    "錄製編輯指令…",
                    "編集操作を記録…",
                    "Record editing commands…",
                ),
            );
        }
        let mut trash = Menu::new(
            "actions.remove",
            l.text("移除自動動作", "アクションを削除", "Remove action"),
        );
        for (i, act) in self.flow.recipes.iter().enumerate() {
            actions
                .add(
                    &format!("desk.rec.play.{i}"),
                    &format!("{} · {}", act.name, act.actions.len()),
                )
                .divider = i == 0;
            trash.add(&format!("desk.rec.remove.{i}"), &act.name);
        }
        if !trash.items.is_empty() {
            actions.add("menu.actions.remove", &trash.title).divider = true
        }
        menus.extend([home, layout, remove, quick, customize, bar, actions, trash, guide]);
        menus.extend(groups)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workflow_preserves_drawing_history_and_local_calibration() {
        let path = std::env::temp_dir().join(format!("irism-flow-{}", blank().doc().id()));
        let mut a = App::init(path.clone());
        a.work.install(Engine::new(128, 110, 1).unwrap());
        a.work.prefs.gamma = 1.7;
        a.work.brush.diameter = 53.;
        a.work.bg = [50, 60, 10];
        a.work.e.fill([20, 53, 61, 144]);
        let art = a.work.doc().encode();
        let d = a.desk("構圖");
        a.flow.desks.push(d.clone());
        a.work.brush.diameter = 16.;
        a.work.prefs.gamma = 1.4;
        a.work.prefs.lang = Lang::Ja;
        a.install_desk(d.clone(), false);
        assert_eq!(a.work.brush.diameter, 16.);
        a.install_desk(d, true);
        assert_eq!(a.work.brush.diameter, 53.);
        assert_eq!(a.work.prefs.gamma, 1.4);
        assert_eq!(a.work.lang(), Lang::Ja);
        assert_eq!(a.work.doc().encode(), art);
        assert!(a.work.e.undo());
        assert_eq!(a.work.doc().tile_count(), 0);
        fs::create_dir_all(&path).unwrap();
        a.flow.save(&path).unwrap();
        assert_eq!(FlowBook::open(&path).desks.len(), 1);
        for p in fs::read_dir(&path).unwrap().flatten() {
            let _ = fs::remove_file(p.path());
        }
        let _ = fs::remove_dir(path);
    }
}
