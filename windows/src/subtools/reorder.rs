use super::*;

impl App {
    // Positive IDs belong to the local brush database. Zero is the built-in
    // brush. Other palettes retain their original, stable enumerated slots.
    fn row_group(&self) -> String {
        Dock::subtools(self)[0].code().to_string()
    }
    fn natural_ids(&self) -> Vec<i64> {
        let t = self.brush_group();
        if t.paints() {
            let mut ids = vec![0];
            ids.extend(
                self.shelf.groups[group(t)]
                    .iter()
                    .map(|&i| self.shelf.entries[i].id),
            );
            ids
        } else {
            (0..Dock::subtools(self).len())
                .map(|i| -(i as i64) - 1)
                .collect()
        }
    }
    pub(crate) fn row_order(&self) -> Option<Vec<i64>> {
        if self.spaces.rows.is_empty() {
            return None;
        }
        let saved = self.spaces.rows.get(&self.row_group())?;
        let natural = self.natural_ids();
        let mut wanted = natural.iter().copied().collect::<HashSet<_>>();
        let mut out: Vec<_> = saved
            .iter()
            .copied()
            .filter(|id| wanted.remove(id))
            .collect();
        out.extend(natural.into_iter().filter(|id| wanted.contains(id)));
        Some(out)
    }
    pub(crate) fn start_subtool(&mut self, r: RECT, x: i32, y: i32, action: Click) {
        let d = self.dock();
        let count = self.subtool_count();
        let offset = self.sub_scroll.min(count.saturating_sub(d.brush_rows));
        let start = offset + ((r.top - d.area(Pane::Brush).top - self.subtool_top()) / d.sub_row).max(0) as usize;
        match action {
            Click::LibraryBrush(id) => {
                if !self.select_tip(id) {
                    return;
                }
            }
            Click::SubTool(t) => {
                self.choose_group(t, false);
                if t.comic() {
                    self.status = t.comic_hint(self.work.lang()).into();
                }
            }
            _ => return,
        }
        self.save_due = true;
        if count > 1 && start < count {
            self.sub_scroll = offset;
            self.drag = Drag::Subtool(start, x, y)
        }
    }
    pub(crate) fn insertion(&self) -> Option<(usize, i32)> {
        let Drag::Subtool(_, x0, y0) = self.drag else {
            return None;
        };
        let (x, y) = self.hover?;
        if (x - x0).abs() + (y - y0).abs() < 6 {
            return None;
        }
        let d = self.dock();
        let panel = d.area(Pane::Brush);
        let y1 = panel.top + self.subtool_top();
        let count = self.subtool_count();
        let offset = self.sub_scroll.min(count.saturating_sub(d.brush_rows));
        let n = count.min(d.brush_rows);
        if x < panel.left || x >= panel.right || y < y1 - 6 || y > y1 + n as i32 * d.sub_row + 6 {
            return None;
        }
        let slot = ((y - y1 + d.sub_row / 2) / d.sub_row).clamp(0, n as i32);
        Some((offset + slot as usize, y1 + d.sub_row * slot))
    }
    pub(crate) fn finish_subtool(&mut self, from: usize) {
        let Some((mut to, _)) = self.insertion() else {
            return;
        };
        let mut ids = self.row_order().unwrap_or_else(|| self.natural_ids());
        if from >= ids.len() || to > ids.len() {
            return;
        }
        if to > from {
            to -= 1;
        }
        if to == from {
            return;
        }
        let id = ids.remove(from);
        ids.insert(to, id);
        let key = self.row_group();
        let old = self.spaces.rows.insert(key.clone(), ids);
        if serde_json::to_vec_pretty(&self.spaces).map_or(true, |s| s.len() > 250 * 1024) {
            self.spaces.rows.remove(&key);
            if let Some(old) = old {
                self.spaces.rows.insert(key, old);
            }
            self.status = self
                .work
                .lang()
                .text(
                    "工作區設定已滿",
                    "保存領域が不足しています",
                    "Workspace settings full",
                )
                .into();
            return;
        }
        self.save_due = true;
        self.status = self
            .work
            .lang()
            .text(
                "已調整輔助工具順序",
                "サブツールを並べ替えました",
                "Sub tool order updated",
            )
            .into();
    }
    pub(crate) fn scroll_subtool_drag(&mut self) -> bool {
        if !matches!(self.drag, Drag::Subtool(..)) || self.insertion().is_none() {
            return false;
        }
        let d = self.dock();
        let max = self.subtool_count().saturating_sub(d.brush_rows);
        let top = d.area(Pane::Brush).top + self.subtool_top();
        let y = self.hover.unwrap().1;
        let old = self.sub_scroll;
        if y <= top + 7 {
            self.sub_scroll = old.saturating_sub(1);
        } else if y >= top + d.brush_rows as i32 * d.sub_row - 7 {
            self.sub_scroll = (old + 1).min(max);
        }
        old != self.sub_scroll
    }
}
