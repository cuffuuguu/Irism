use super::*;

pub(crate) fn layer_words(l: Lang, words: [&'static str; 5]) -> &'static str {
    words[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

/// Palette labels are editor metadata. They never tint the artwork.
pub const LAYER_COLORS: [Option<Rgb>; 9] = [
    None,
    Some([231, 92, 99]),
    Some([239, 147, 68]),
    Some([232, 199, 70]),
    Some([89, 185, 115]),
    Some([64, 184, 191]),
    Some([88, 144, 232]),
    Some([172, 119, 219]),
    Some([153, 157, 165]),
];

pub fn layer_color_names(l: Lang) -> [&'static str; 9] {
    match l {
        Lang::Ja => [
            "なし",
            "赤",
            "オレンジ",
            "黄",
            "緑",
            "青緑",
            "青",
            "紫",
            "グレー",
        ],
        Lang::Zh => ["無", "紅", "橘", "黃", "綠", "青", "藍", "紫", "灰"],
        Lang::ZhHans => ["无", "红", "橙", "黄", "绿", "青", "蓝", "紫", "灰"],
        Lang::En => [
            "None", "Red", "Orange", "Yellow", "Green", "Teal", "Blue", "Purple", "Grey",
        ],
        Lang::Ko => [
            "없음", "빨강", "주황", "노랑", "초록", "청록", "파랑", "보라", "회색",
        ],
    }
}

impl Page {
    /// Pixel hits in front-to-back order, including overlapped artwork. A cleanup
    /// rendition contributes to its editable source, never a separate hit.
    pub fn layers_at_pixel(&self, x: usize, y: usize, helpers: bool) -> Vec<usize> {
        if x >= self.w || y >= self.h {
            return vec![];
        }
        // Children precede folders in storage. Compute effective coverage at this
        // point first, then walk back down through visible folders only.
        let mut covered = vec![false; self.layers.len()];
        let mut bases = BTreeMap::new();
        let mut groups = BTreeSet::new();
        for (i, row) in self.layers.iter().enumerate() {
            if row.kind == Kind::Cleanup {
                continue;
            }
            let visible = !row.hidden
                && row.opacity > 0
                && (helpers || row.role == Role::Artwork && row.kind != Kind::Scene)
                && row.adjustment.is_none()
                && self.mask_at(i, x, y) != 0;
            let ink = visible
                && if row.kind == Kind::Group {
                    groups.contains(&row.id)
                } else {
                    self.visible_ink(i).read(self.cols(), x, y, 0)[3] > 0
                };
            if !row.clip {
                bases.insert(row.parent, ink);
            }
            covered[i] = ink && (!row.clip || bases.get(&row.parent) == Some(&true));
            if let Some(parent) = row.parent.filter(|_| covered[i]) {
                groups.insert(parent);
            }
        }
        groups.clear();
        let mut hits = Vec::new();
        for (i, row) in self.layers.iter().enumerate().rev() {
            if !covered[i] || row.parent.is_some_and(|id| !groups.contains(&id)) {
                continue;
            }
            if row.kind == Kind::Group {
                groups.insert(row.id);
            } else {
                hits.push(i);
            }
        }
        hits
    }

    pub fn has_layer_management_metadata(&self) -> bool {
        self.layers.iter().any(|l| {
            l.position_locked || l.mask_unlinked && l.info.mask || l.palette_color.is_some()
        })
    }
}

impl Engine {
    /// Apply only explicit changes. Names count from the top of the palette.
    /// Reject invalid input before changing anything, even in a mixed selection.
    pub fn update_selected_layers(&mut self, flags: &[LayerFlag], prefix: Option<&str>) -> bool {
        if self.quick_mask() || self.is_drawing() || flags.is_empty() && prefix.is_none() {
            return false;
        }
        let rows = self.selected_layers();
        let prefix = prefix.map(str::trim);
        let digits = rows.len().to_string().len().max(2);
        if prefix.is_some_and(|p| p.is_empty() || p.len() + digits + 1 > 1024 || p.contains('\0')) {
            return false;
        }
        self.edit(|d| {
            let mut changed = false;
            for (n, &i) in rows.iter().rev().enumerate() {
                let l = &mut d.page.layers[i].info;
                let old = l.clone();
                if let Some(prefix) = prefix {
                    l.name = format!("{prefix} {:0digits$}", n + 1);
                }
                for &flag in flags {
                    if l.kind == Kind::Cleanup
                        && matches!(
                            flag,
                            LayerFlag::Blend(_) | LayerFlag::Alpha(_) | LayerFlag::Role(_)
                        )
                    {
                        continue;
                    }
                    match flag {
                        LayerFlag::Lock(v) => l.locked = v,
                        LayerFlag::LockPosition(v) => l.position_locked = v,
                        LayerFlag::PaletteColor(v) => l.palette_color = v,
                        LayerFlag::Alpha(v) => l.alpha_lock = v,
                        LayerFlag::Hidden(v) => l.hidden = v,
                        LayerFlag::Role(v) if l.kind != Kind::Scene => l.role = v,
                        LayerFlag::Role(_) => continue,
                        LayerFlag::Opacity(v) => l.opacity = v,
                        LayerFlag::Blend(v) => {
                            l.blend = v;
                            l.pass_through = false;
                        }
                    }
                }
                changed |= old != *l;
            }
            changed
        })
    }

    pub fn independent_mask(&self) -> bool {
        let l = self.doc().current();
        self.target() == Target::Mask
            && l.mask
            && l.mask_unlinked
            && self.selected_layers().len() == 1
    }
}
