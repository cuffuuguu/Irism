//! Group membership maps back to the stable RGB indices in Preferences.
//! Scroll offsets belong to the view, never to the imported set.
use super::*;
use migration::tr;
pub(super) mod edit;

impl App {
    fn swatch_group_index(&self) -> Option<usize> {
        let groups = &self.work.prefs.swatch_groups;
        let name = self.spaces.colors.active_set.as_ref()?;
        self.colors
            .swatch_group
            .filter(|&i| groups.get(i).is_some_and(|g| &g.name == name))
            .or_else(|| groups.iter().position(|g| &g.name == name))
    }
    pub(crate) fn active_swatch_group(&self) -> Option<&SwatchGroup> {
        self.swatch_group_index()
            .and_then(|i| self.work.prefs.swatch_groups.get(i))
    }
    pub(crate) fn swatch_rows(&self) -> usize {
        self.active_swatch_group()
            .map_or(self.work.prefs.swatches.len(), |g| g.indices.len())
            .div_ceil(16)
    }
    pub(crate) fn visible_swatches(&self) -> impl Iterator<Item = usize> + '_ {
        let group = self.active_swatch_group();
        let count = group.map_or(self.work.prefs.swatches.len(), |g| g.indices.len());
        let first = self
            .colors
            .swatch_row
            .min(self.swatch_rows().saturating_sub(8))
            * 16;
        (first..count.min(first + 128)).map(move |i| group.map_or(i, |g| g.indices[i] as usize))
    }
    pub(crate) fn select_palette(&mut self, own: bool, group: Option<usize>) {
        self.own_palette = own;
        self.colors.swatch_group = group;
        self.spaces.colors.active_set = group
            .and_then(|i| self.work.prefs.swatch_groups.get(i))
            .map(|g| g.name.clone());
        self.colors.swatch_row = 0;
        self.save_due = true;
    }
    pub(crate) unsafe fn choose_palette(&mut self, h: HWND) {
        let groups = &self.work.prefs.swatch_groups;
        let l = self.work.lang();
        let mut menu = Menu::new("palette_sets", "");
        menu.mark(
            "standard",
            tr(
                l,
                [
                    "標準色板",
                    "标准色板",
                    "標準セット",
                    "Standard set",
                    "기본 색상표",
                ],
            ),
            !self.own_palette,
        );
        menu.mark(
            "all",
            tr(
                l,
                [
                    "自訂色板",
                    "自定义色板",
                    "カスタム",
                    "My swatches",
                    "내 색상표",
                ],
            ),
            self.own_palette && self.active_swatch_group().is_none(),
        );
        menu.add(
            "new",
            tr(
                l,
                [
                    "用前景色建立色組…",
                    "用前景色新建色组…",
                    "描画色からセットを作成…",
                    "New set from foreground…",
                    "전경색으로 새 세트 만들기…",
                ],
            ),
        )
        .divider = true;
        menu.add("register", palette::register_label(l)).enabled =
            !self.spaces.colors.history.is_empty();
        let selected = self.swatch_group_index();
        if self.own_palette && selected.is_some() {
            menu.add(
                "rename",
                tr(
                    l,
                    [
                        "重新命名色組…",
                        "重命名色组…",
                        "セット名を変更…",
                        "Rename colour set…",
                        "색상 세트 이름 바꾸기…",
                    ],
                ),
            );
            menu.add(
                "remove",
                tr(
                    l,
                    [
                        "移除目前色組…",
                        "移除当前色组…",
                        "現在のセットを削除…",
                        "Remove current set…",
                        "현재 세트 삭제…",
                    ],
                ),
            );
        }
        for (i, g) in groups.iter().enumerate() {
            menu.mark(
                &i.to_string(),
                &format!("{}  ({})", g.name, g.indices.len()),
                self.own_palette && selected == Some(i),
            )
            .divider = i == 0;
        }
        let Some(item) = menu_tree::choose(h, &[menu], "palette_sets", None) else {
            return;
        };
        match item.key.as_str() {
            "new" => self.new_colour_set(h, false),
            "register" => self.save_history_set(h),
            "remove" | "rename" => self.change_group(h, item.key == "remove"),
            _ => self.select_palette(item.key != "standard", item.key.parse().ok()),
        }
    }
}
