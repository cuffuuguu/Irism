//! Edit only the membership of named sets. Existing swatches may be shared
//! by imported palettes and shortcuts, so their indices never move.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::colors_panel) enum Edit<'a> {
    Create(&'a str, bool),
    Append,
    Rename(&'a str),
    Remove,
}

fn capacity(l: Lang) -> &'static str {
    tr(
        l,
        [
            "色組或偏好設定容量不足，未變更任何色票。",
            "色组或偏好设置容量不足，未更改任何色票。",
            "セットまたは設定の容量が不足しています。色は変更されませんでした。",
            "The set or preferences are full. No swatches were changed.",
            "세트 또는 설정 용량이 부족합니다. 색상은 변경되지 않았습니다.",
        ],
    )
}

fn set_name(l: Lang) -> &'static str {
    tr(
        l,
        [
            "色組名稱",
            "色组名称",
            "カラーセット名",
            "Colour set name",
            "색상 세트 이름",
        ],
    )
}

impl App {
    pub(in crate::colors_panel) fn edit_palette(
        &mut self,
        edit: Edit<'_>,
    ) -> Result<(), &'static str> {
        let l = self.work.lang();
        let current = self.swatch_group_index();
        let mut next = self.work.prefs.clone();
        let groups = &mut next.swatch_groups;
        if let Edit::Create(name, _) | Edit::Rename(name) = edit {
            let name = name.trim();
            if name.is_empty()
                || name.len() > 384
                || name.chars().any(char::is_control)
                || groups.iter().enumerate().any(|(i, g)| {
                    !(matches!(edit, Edit::Rename(_)) && Some(i) == current)
                        && g.name.eq_ignore_ascii_case(name)
                })
            {
                return Err(tr(
                    l,
                    [
                        "請輸入尚未使用的色組名稱，最多 384 位元組。",
                        "请输入未使用的色组名称，最多 384 字节。",
                        "未使用のセット名を384バイト以内で入力してください。",
                        "Enter an unused colour set name of up to 384 bytes.",
                        "사용하지 않은 세트 이름을 384바이트 이내로 입력하세요.",
                    ],
                ));
            }
        }
        let mut selected = current;
        if let Edit::Create(name, _) = edit {
            if groups.len() >= MAX_SWATCH_GROUPS {
                return Err(capacity(l));
            }
            selected = Some(groups.len());
            groups.push(SwatchGroup {
                name: name.trim().to_owned(),
                indices: Vec::new(),
            });
        }
        let index = selected.ok_or_else(|| capacity(l))?;
        match edit {
            Edit::Create(_, _) | Edit::Append => {
                let colors = if matches!(edit, Edit::Create(_, true)) {
                    self.spaces.colors.history.as_slice()
                } else {
                    std::slice::from_ref(&self.work.brush.rgb)
                };
                if colors.is_empty() {
                    return Err(tr(
                        l,
                        [
                            "尚未選色",
                            "尚未选色",
                            "履歴なし",
                            "No recent colours",
                            "최근 색상 없음",
                        ],
                    ));
                }
                let indices = &mut groups[index].indices;
                for &color in colors {
                    if indices.iter().any(|&i| next.swatches[i as usize] == color) {
                        continue;
                    }
                    let slot = if let Some(i) = next.swatches.iter().position(|&c| c == color) {
                        i
                    } else {
                        if next.swatches.len() >= MAX_SWATCHES {
                            return Err(capacity(l));
                        }
                        next.swatches.push(color);
                        next.swatches.len() - 1
                    };
                    indices.push(slot as u16);
                }
            }
            Edit::Rename(name) => groups[index].name = name.trim().to_owned(),
            Edit::Remove => {
                groups.remove(index);
                selected = None;
            }
        }
        // Use the same byte budget and validation as reopening preferences.
        // Do not stage a partial set or disturb the active selection on failure.
        let data = serde_json::to_vec_pretty(&next).map_err(|_| capacity(l))?;
        Preferences::parse(&data).ok_or_else(|| capacity(l))?;
        self.work.prefs.swatches = next.swatches;
        self.work.prefs.swatch_groups = next.swatch_groups;
        self.select_palette(true, selected);
        if edit == Edit::Append {
            let fg = self.work.brush.rgb;
            if let Some(pos) = self.active_swatch_group().and_then(|g| {
                g.indices
                    .iter()
                    .position(|&i| self.work.prefs.swatches[i as usize] == fg)
            }) {
                self.colors.swatch_row = (pos / 16).saturating_sub(7);
            }
        }
        Ok(())
    }
    unsafe fn apply_set(&mut self, h: HWND, edit: Edit<'_>) {
        if let Err(message) = self.edit_palette(edit) {
            msg(h, message, MB_ICONWARNING);
            return;
        }
        if matches!(edit, Edit::Create(_, _)) {
            let pane = Pane::Swatches;
            if self.spaces.current.hidden.contains(&pane) {
                self.spaces.current.dock(pane, pane.home(), None);
                self.workspace_changed();
            }
            if let Some(g) = self.active_swatch_group() {
                self.status = format!("{}   ·   {}", g.name, g.indices.len());
            }
        }
    }
    pub(super) unsafe fn new_colour_set(&mut self, h: HWND, history: bool) {
        let l = self.work.lang();
        let prefix = tr(
            l,
            ["色組", "色组", "カラーセット", "Colour set", "색상 세트"],
        );
        let groups = &self.work.prefs.swatch_groups;
        let initial = (1..=groups.len() + 1)
            .map(|i| format!("{prefix} {i:02}"))
            .find(|name| !groups.iter().any(|g| g.name.eq_ignore_ascii_case(name)))
            .unwrap_or_default();
        if let Some(name) = dialogs::prompt(h, l, set_name(l), &initial) {
            self.apply_set(h, Edit::Create(&name, history));
        }
    }
    pub(in crate::colors_panel) unsafe fn save_history_set(&mut self, h: HWND) {
        if !self.spaces.colors.history.is_empty() {
            self.new_colour_set(h, true)
        }
    }
    pub(crate) unsafe fn add_group_colour(&mut self, h: HWND) {
        self.apply_set(h, Edit::Append)
    }
    pub(super) unsafe fn change_group(&mut self, h: HWND, remove: bool) {
        let l = self.work.lang();
        let Some(set) = self.active_swatch_group() else {
            return;
        };
        if remove {
            let ask = tr(
                l,
                [
                    "移除此色組？個別顏色會保留在自訂色板中。",
                    "移除此色组？单个颜色仍保留在自定义色板中。",
                    "このセットを削除しますか？各色はカスタムに残ります。",
                    "Remove this set? Its colours will stay in My swatches.",
                    "이 세트를 삭제할까요? 각 색은 내 색상표에 남습니다.",
                ],
            );
            if msg(
                h,
                &format!("{}\n\n{ask}", set.name),
                MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2,
            ) == IDYES
            {
                self.apply_set(h, Edit::Remove)
            }
        } else if let Some(name) = dialogs::prompt(h, l, set_name(l), &set.name) {
            self.apply_set(h, Edit::Rename(&name))
        }
    }
}
