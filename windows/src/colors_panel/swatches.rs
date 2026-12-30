//! Group membership maps back to the stable RGB indices in Preferences.
//! Scroll offsets belong to the view, never to the imported set.
use super::*;

impl App {
    pub(crate) fn active_swatch_group(&self) -> Option<&SwatchGroup> {
        self.colors
            .swatch_group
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
        self.colors.swatch_row = 0;
    }
    pub(crate) unsafe fn choose_palette(&mut self, h: HWND) {
        let groups = &self.work.prefs.swatch_groups;
        if groups.is_empty() {
            self.own_palette = !self.own_palette;
            return;
        }
        let l = self.work.lang();
        let mut menu = Menu::new("palette_sets", "");
        menu.mark(
            "standard",
            l.text("標準色板  ▾", "標準セット  ▾", "Standard set  ▾")
                .trim_end_matches("  ▾"),
            !self.own_palette,
        );
        menu.mark(
            "all",
            l.text("自訂色板  ▾", "カスタム  ▾", "My swatches  ▾")
                .trim_end_matches("  ▾"),
            self.own_palette && self.active_swatch_group().is_none(),
        );
        for (i, g) in groups.iter().enumerate() {
            menu.mark(
                &i.to_string(),
                &format!("{}  ({})", g.name, g.indices.len()),
                self.own_palette && self.colors.swatch_group == Some(i),
            )
            .divider = i == 0;
        }
        let Some(item) = menu_tree::choose(h, &[menu], "palette_sets", None) else {
            return;
        };
        self.select_palette(item.key != "standard", item.key.parse().ok());
    }
}
