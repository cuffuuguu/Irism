//! Auto actions only record the menu commands delivered to FlowBook. Editing
//! a list never runs it, and disabled steps stay out of the legacy action list.
use super::*;
use crate::migration::tr;
mod editor;

const MAX_STEPS: usize = 64;

pub(super) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "自動動作",
            "自动动作",
            "オートアクション",
            "Auto actions",
            "오토 액션",
        ],
    )
}
fn edit_title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "編輯步驟",
            "编辑步骤",
            "手順を編集",
            "Edit steps",
            "단계 편집",
        ],
    )
}
fn short(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(48).collect()
}
fn label<'a>(menus: &'a [Menu], command: &'a str) -> &'a str {
    menus
        .iter()
        .flat_map(|m| &m.items)
        .find(|i| i.key == command)
        .map_or(command, |i| i.title.as_str())
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Recipe {
    #[serde(flatten)]
    active: ActionSet,
    // Positions refer to the full, unfiltered list and must be strictly sorted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    disabled: Vec<(usize, RecordedAction)>,
}
impl Recipe {
    pub(super) fn valid(&self) -> bool {
        let n = self.active.actions.len() + self.disabled.len();
        self.active.valid()
            && n <= MAX_STEPS
            && self
                .disabled
                .iter()
                .all(|(i, step)| *i < n && step.allowed())
            && self.disabled.windows(2).all(|w| w[0].0 < w[1].0)
    }
    fn steps(&self) -> Vec<(bool, RecordedAction)> {
        let mut steps: Vec<_> = self
            .active
            .actions
            .iter()
            .cloned()
            .map(|a| (true, a))
            .collect();
        for (i, step) in &self.disabled {
            steps.insert(*i, (false, step.clone()));
        }
        steps
    }
    fn from_steps(name: String, steps: Vec<(bool, RecordedAction)>) -> Option<Self> {
        let mut active = ActionSet {
            name,
            actions: vec![],
        };
        let mut disabled = vec![];
        for (i, (on, step)) in steps.into_iter().enumerate() {
            if on {
                active.actions.push(step)
            } else {
                disabled.push((i, step))
            }
        }
        let recipe = Self { active, disabled };
        recipe.valid().then_some(recipe)
    }
    fn play(&self, studio: &mut Studio) -> Result<(), usize> {
        if !self.valid() || studio.e.quick_mask() {
            return Err(0);
        }
        // Map failures back to the step numbers displayed by the editor.
        studio.run_actions(&self.active).map_err(|n| {
            if n == 0 {
                return 0;
            }
            self.disabled
                .iter()
                .fold(n, |pos, (i, _)| pos + usize::from(*i < pos))
        })
    }
}

pub(crate) struct Recording {
    // The status bar reads these two fields. Keep the actual name separate
    // so no transient warning is ever copied into the saved recipe.
    pub(crate) name: String,
    pub(crate) actions: Vec<RecordedAction>,
    original: String,
    lang: Lang,
    unsupported: usize,
    overflow: usize,
    examples: Vec<String>,
}
impl Recording {
    fn new(name: String, lang: Lang) -> Self {
        Self {
            name: name.clone(),
            actions: vec![],
            original: name,
            lang,
            unsupported: 0,
            overflow: 0,
            examples: vec![],
        }
    }
    fn skipped(&self) -> usize {
        self.unsupported.saturating_add(self.overflow)
    }
    pub(super) fn record(&mut self, id: &str, arg: &str) {
        let step = RecordedAction {
            command: id.into(),
            argument: arg.into(),
        };
        if !step.allowed() {
            self.unsupported = self.unsupported.saturating_add(1);
        } else if self.actions.len() == MAX_STEPS {
            self.overflow = self.overflow.saturating_add(1);
        } else {
            self.actions.push(step);
            return;
        }
        // Never retain arguments from unsupported commands.
        if self.examples.len() < 8 && !self.examples.iter().any(|s| s == id) {
            self.examples.push(short(id));
        }
        self.name = format!(
            "⚠ {} {} · {}",
            tr(
                self.lang,
                ["未錄製", "未录制", "記録対象外", "Skipped", "기록 제외"]
            ),
            self.skipped(),
            self.original
        );
    }
    fn report(&self, l: Lang, menus: &[Menu]) -> String {
        let mut lines = vec![];
        if self.unsupported > 0 {
            lines.push(format!(
                "{} · {}",
                tr(
                    l,
                    [
                        "不支援的指令或參數",
                        "不支持的命令或参数",
                        "非対応の操作・設定",
                        "Unsupported commands or settings",
                        "지원하지 않는 명령 또는 설정",
                    ]
                ),
                self.unsupported
            ));
        }
        if self.overflow > 0 {
            lines.push(format!(
                "{} · {}",
                tr(
                    l,
                    [
                        "超過 64 步",
                        "超过 64 步",
                        "64 ステップを超過",
                        "Over the 64-step limit",
                        "64단계 초과",
                    ]
                ),
                self.overflow
            ));
        }
        if !self.examples.is_empty() {
            lines.push(
                tr(
                    l,
                    [
                        "未錄製項目（最多列出 8 種）",
                        "未录制项目（最多列出 8 种）",
                        "記録されなかった操作（最大8種類）",
                        "Skipped commands (up to 8 types)",
                        "기록되지 않은 명령 (최대 8종)",
                    ],
                )
                .into(),
            );
            lines.extend(self.examples.iter().map(|id| short(label(menus, id))));
        }
        lines.join("\n")
    }
}

impl App {
    pub(super) unsafe fn action_command(
        &mut self,
        h: HWND,
        id: &str,
        pos: usize,
    ) -> Result<(), String> {
        let l = self.work.lang();
        let unavailable = || {
            tr(
                l,
                [
                    "動作無法使用。",
                    "动作不可用。",
                    "操作できません。",
                    "Action unavailable.",
                    "사용할 수 없는 액션입니다.",
                ],
            )
            .to_owned()
        };
        match id {
            "desk.rec.start" if self.flow.recording.is_none() && self.flow.recipes.len() < 64 => {
                let prompt = tr(
                    l,
                    [
                        "動作名稱（只錄支援的選單指令，不錄筆跡與互動變形）",
                        "动作名称（只录制支持的菜单命令，不录制笔迹和交互变形）",
                        "名前（対応メニューのみ記録。描画・対話変形は対象外）",
                        "Name · Supported menu commands only. Strokes and interactive transforms excluded.",
                        "이름 · 지원하는 메뉴 명령만 기록합니다. 펜 획과 대화형 변형은 제외됩니다.",
                    ],
                );
                let Some(name) = dialogs::prompt(h, l, prompt, "") else {
                    return Ok(());
                };
                if !valid_name(&name) {
                    return Err(unavailable());
                }
                self.flow.recording = Some(Recording::new(name.trim().into(), l));
            }
            "desk.rec.abort" => self.flow.recording = None,
            "desk.rec.stop" | "desk.rec.report" => {
                let rec = self.flow.recording.as_ref().ok_or_else(unavailable)?;
                let mut report = rec.report(l, &self.work.menus());
                if id == "desk.rec.report" || rec.actions.is_empty() {
                    if rec.actions.is_empty() {
                        report.push_str(tr(
                            l,
                            [
                                "\n尚無已錄製步驟。",
                                "\n尚无已录制步骤。",
                                "\n記録済みの操作はありません。",
                                "\nNo recorded steps.",
                                "\n기록된 단계가 없습니다.",
                            ],
                        ));
                    }
                    msg(h, &report, MB_OK | MB_ICONINFORMATION);
                    return Ok(());
                }
                if rec.skipped() > 0 {
                    report.push_str(&format!(
                        "\n\n{} ({})",
                        tr(
                            l,
                            [
                                "只儲存已錄製的步驟？",
                                "仅保存已录制的步骤？",
                                "記録できた操作だけを保存しますか？",
                                "Save only the recorded steps?",
                                "기록된 단계만 저장할까요?",
                            ]
                        ),
                        rec.actions.len()
                    ));
                    if msg(h, &report, MB_OKCANCEL | MB_ICONWARNING) != IDOK {
                        return Ok(());
                    }
                }
                let active = ActionSet {
                    name: rec.original.clone(),
                    actions: rec.actions.clone(),
                };
                if !active.valid() || self.flow.recipes.len() >= 64 {
                    return Err(unavailable());
                }
                self.flow.recipes.push(Recipe {
                    active,
                    disabled: vec![],
                });
                self.flow.recording = None;
            }
            s if s.starts_with("desk.rec.edit.") || s.starts_with("desk.rec.play.") => {
                let set = self
                    .flow
                    .recipes
                    .get(pos)
                    .filter(|r| r.valid())
                    .ok_or_else(unavailable)?;
                let play = s.starts_with("desk.rec.play.");
                if play
                    && (self.flow.recording.is_some()
                        || self.work.e.quick_mask()
                        || self.work.busy())
                {
                    return Err(unavailable());
                }
                let mut dialog = editor::Editor::new(l, set, self.work.menus(), play);
                if !dialog.show(h, self.painter())? {
                    return Ok(());
                }
                if play {
                    set.play(&mut self.work).map_err(|n| {
                        format!(
                            "{} · {} {n}",
                            set.active.name,
                            tr(
                                l,
                                [
                                    "未套用，失敗步驟",
                                    "未应用，失败步骤",
                                    "変更なし。失敗した手順",
                                    "No changes. Failed step",
                                    "변경 없음. 실패한 단계",
                                ]
                            )
                        )
                    })?;
                    self.sync_color();
                } else {
                    self.flow.recipes[pos] = dialog.recipe().ok_or_else(unavailable)?;
                }
            }
            s if s.starts_with("desk.rec.remove.") && pos < self.flow.recipes.len() => {
                let question = tr(
                    l,
                    [
                        "移除這個自動動作？",
                        "移除此自动动作？",
                        "アクションを削除しますか？",
                        "Remove this action?",
                        "이 액션을 삭제할까요?",
                    ],
                );
                if msg(h, question, MB_OKCANCEL | MB_ICONQUESTION) == IDOK {
                    self.flow.recipes.remove(pos);
                }
            }
            _ => return Err(unavailable()),
        }
        Ok(())
    }

    pub(super) fn action_menus(&self, menus: &mut Vec<Menu>) {
        let l = self.work.lang();
        let mut actions = Menu::new("actions", title(l));
        if let Some(rec) = &self.flow.recording {
            let stop = tr(
                l,
                [
                    "結束並儲存",
                    "结束并保存",
                    "記録を終了して保存",
                    "Stop and save",
                    "기록 종료 및 저장",
                ],
            );
            actions
                .add(
                    "desk.rec.stop",
                    &format!("{stop} · {} / 64", rec.actions.len()),
                )
                .enabled = !rec.actions.is_empty();
            if rec.skipped() > 0 {
                let report = tr(
                    l,
                    [
                        "查看未錄製項目",
                        "查看未录制项目",
                        "未記録の操作を確認",
                        "Review skipped commands",
                        "기록되지 않은 명령 보기",
                    ],
                );
                actions.add(
                    "desk.rec.report",
                    &format!("⚠ {report} ({})…", rec.skipped()),
                );
            }
            actions.add(
                "desk.rec.abort",
                tr(
                    l,
                    [
                        "放棄錄製",
                        "放弃录制",
                        "記録を破棄",
                        "Discard recording",
                        "기록 취소",
                    ],
                ),
            );
        } else {
            actions
                .add(
                    "desk.rec.start",
                    tr(
                        l,
                        [
                            "錄製編輯指令…",
                            "录制编辑命令…",
                            "編集操作を記録…",
                            "Record editing commands…",
                            "편집 명령 기록…",
                        ],
                    ),
                )
                .enabled = self.flow.recipes.len() < 64;
        }
        let mut edit = Menu::new("actions.edit", edit_title(l));
        let mut trash = Menu::new(
            "actions.remove",
            tr(
                l,
                [
                    "移除自動動作",
                    "移除自动动作",
                    "アクションを削除",
                    "Remove action",
                    "액션 삭제",
                ],
            ),
        );
        for (i, set) in self.flow.recipes.iter().enumerate() {
            let name = &set.active.name;
            let count = set.active.actions.len();
            let total = count + set.disabled.len();
            let item = actions.add(
                &format!("desk.rec.play.{i}"),
                &format!("{name} · {count}/{total}…"),
            );
            item.enabled = self.flow.recording.is_none() && !self.work.e.quick_mask();
            item.divider = i == 0;
            edit.add(&format!("desk.rec.edit.{i}"), &format!("{name}…"));
            trash.add(&format!("desk.rec.remove.{i}"), name);
        }
        if !edit.items.is_empty() {
            actions.add("menu.actions.edit", &edit.title).divider = true;
            actions.add("menu.actions.remove", &trash.title);
        }
        menus.extend([actions, edit, trash]);
    }
}
