//! Selection in the layer panel is independent of the canvas selection.
//! Fold selected subtrees to their roots before any operation. No operation
//! may remove a locked descendant or leave a surviving source link dangling.
use crate::*;
mod management;
pub use management::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Default, Clone)]
pub(crate) struct LayerSet {
    ids: BTreeSet<u32>,
    anchor: Option<u32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerFilter {
    Any,
    Visible,
    Hidden,
    Locked,
    Masked,
    Clipped,
    Group,
    Raster,
    Adjustment,
    Reference,
    Draft,
    Practice,
    PositionLocked,
    Tagged,
    Vector,
    Lettering,
    MaskUnlinked,
}
impl LayerFilter {
    pub const ALL: [Self; 17] = [
        Self::Any,
        Self::Visible,
        Self::Hidden,
        Self::Locked,
        Self::Masked,
        Self::Clipped,
        Self::Group,
        Self::Raster,
        Self::Adjustment,
        Self::Reference,
        Self::Draft,
        Self::Practice,
        Self::PositionLocked,
        Self::Tagged,
        Self::Vector,
        Self::Lettering,
        Self::MaskUnlinked,
    ];
    pub fn title(self, l: Lang) -> &'static str {
        match self {
            Self::Any => l.text("所有圖層", "全レイヤー", "All layers"),
            Self::Visible => l.text("顯示", "表示", "Visible"),
            Self::Hidden => l.text("隱藏", "非表示", "Hidden"),
            Self::Locked => l.text("已鎖定", "ロック済み", "Locked"),
            Self::Masked => l.text("含蒙版", "マスクあり", "With mask"),
            Self::Clipped => l.text("剪裁至下層", "クリッピング", "Clipped"),
            Self::Group => l.text("資料夾", "フォルダー", "Folders"),
            Self::Raster => l.text("點陣圖層", "ラスターレイヤー", "Raster"),
            Self::Adjustment => l.text("色調補償", "色調補正", "Adjustments"),
            Self::Reference => l.text("參考圖層", "参照レイヤー", "Reference"),
            Self::Draft => l.text("草稿圖層", "下描きレイヤー", "Draft"),
            Self::Practice => l.text("練習圖層", "練習レイヤー", "Practice"),
            Self::PositionLocked => layer_words(l, ["位置鎖定","位置锁定","位置ロック","Position locked","위치 잠금"]),
            Self::Tagged => layer_words(l, ["有色標","有色标","パレットカラーあり","Colour tagged","팔레트 컬러 있음"]),
            Self::Vector => layer_words(l, ["向量圖層","矢量图层","ベクターレイヤー","Vector","벡터"]),
            Self::Lettering => layer_words(l, ["文字與漫畫","文字与漫画","テキスト・マンガ","Text and comics","텍스트 및 만화"]),
            Self::MaskUnlinked => layer_words(l, ["未連動蒙版","未链接蒙版","マスクのリンクなし","Unlinked mask","마스크 연결 해제"]),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerMerge {
    Down,
    Selected,
    Visible,
    Stamp,
    Flatten,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerOrder {
    Front,
    Back,
    Up,
    Down,
    Name,
    Reverse,
}
#[derive(Clone, Copy)]
pub enum LayerFlag {
    Lock(bool),
    LockPosition(bool),
    PaletteColor(Option<Rgb>),
    Alpha(bool),
    Hidden(bool),
    Role(Role),
    Opacity(u8),
    Blend(Blend),
}
#[derive(Clone)]
pub struct LayerProperties {
    pub name: String,
    pub opacity: u8,
    pub blend: Blend,
    pub pass_through: bool,
    pub role: Role,
    pub visible: bool,
    pub locked: bool,
    pub position_locked: bool,
    pub palette_color: Option<Rgb>,
    pub mask_linked: Option<bool>,
    pub alpha_lock: bool,
}
impl From<&LayerInfo> for LayerProperties {
    fn from(l: &LayerInfo) -> Self {
        Self {
            name: l.name.clone(),
            opacity: l.opacity,
            blend: l.blend,
            pass_through: l.pass_through,
            role: l.role,
            visible: !l.hidden,
            locked: l.locked,
            position_locked: l.position_locked,
            palette_color: l.palette_color,
            mask_linked: l.mask.then_some(!l.mask_unlinked),
            alpha_lock: l.alpha_lock,
        }
    }
}

pub fn through_title(l: Lang) -> &'static str {
    match l {
        Lang::Zh => "穿透",
        Lang::ZhHans => "穿透",
        Lang::Ja => "通過",
        Lang::En => "Through",
        Lang::Ko => "통과",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThroughIssue {
    Folder,
    Opacity,
    Mask,
    Clipping,
    Locked,
}

impl ThroughIssue {
    pub fn title(self, l: Lang) -> &'static str {
        let words = match self {
            Self::Folder => ["請單選資料夾", "请单选文件夹", "フォルダーを1つ選択", "Select one folder", "폴더 하나 선택"],
            Self::Opacity => ["不透明度需為 100%", "不透明度须为 100%", "不透明度を100%に", "Requires 100% opacity", "불투명도 100% 필요"],
            Self::Mask => ["不支援蒙版", "不支持蒙版", "マスク併用不可", "Unavailable with a mask", "마스크와 함께 사용 불가"],
            Self::Clipping => ["不支援剪裁", "不支持剪贴", "クリッピング併用不可", "Unavailable with clipping", "클리핑과 함께 사용 불가"],
            Self::Locked => ["資料夾已鎖定", "文件夹已锁定", "フォルダーはロック中", "Folder locked", "폴더 잠김"],
        };
        words[match l { Lang::Zh => 0, Lang::ZhHans => 1, Lang::Ja => 2, Lang::En => 3, Lang::Ko => 4 }]
    }
}

impl Page {
    // Same sibling order and isolation conditions as the layer compositor.
    fn through_issue(&self, i: usize, opacity: u8) -> Option<ThroughIssue> {
        let Some(row) = self.info(i).filter(|row| row.kind == Kind::Group) else {
            return Some(ThroughIssue::Folder);
        };
        if opacity != 255 {
            return Some(ThroughIssue::Opacity);
        }
        if row.mask {
            return Some(ThroughIssue::Mask);
        }
        if row.clip || self.layers[i + 1..].iter()
            .find(|other| other.kind != Kind::Cleanup && other.parent == row.parent)
            .is_some_and(|other| other.clip)
        {
            return Some(ThroughIssue::Clipping);
        }
        None
    }
    pub fn blend_title(&self, i: usize, l: Lang) -> &'static str {
        let row = &self.layers[i];
        if row.kind != Kind::Group || !row.pass_through {
            return row.blend.title(l);
        }
        if self.through_issue(i, row.opacity).is_some() {
            return match l {
                Lang::Zh => "穿透暫停",
                Lang::ZhHans => "穿透暂停",
                Lang::Ja => "通過停止中",
                Lang::En => "Through paused",
                Lang::Ko => "통과 일시 중지",
            };
        }
        through_title(l)
    }
    pub fn find_layers(&self, name: &str, attr: LayerFilter) -> Vec<usize> {
        let query = name.trim().to_lowercase();
        (0..self.layer_count())
            .rev()
            .filter(|&i| {
                let row = &self.layers[i];
                (query.is_empty() || row.name.to_lowercase().contains(&query))
                    && match attr {
                        LayerFilter::Any => true,
                        LayerFilter::Visible => self.visible(i),
                        LayerFilter::Hidden => !self.visible(i),
                        LayerFilter::Locked => !self.unlocked(i),
                        LayerFilter::Masked => row.info.mask,
                        LayerFilter::Clipped => row.clip,
                        LayerFilter::Group => row.kind == Kind::Group,
                        LayerFilter::Raster => row.kind == Kind::Paint,
                        LayerFilter::Adjustment => row.kind == Kind::Adjustment,
                        LayerFilter::Reference => row.role == Role::Reference,
                        LayerFilter::Draft => row.role == Role::Guide,
                        LayerFilter::Practice => row.role == Role::Practice,
                        LayerFilter::PositionLocked => self.position_locked(i),
                        LayerFilter::Tagged => row.palette_color.is_some(),
                        LayerFilter::Vector => row.kind == Kind::Vector,
                        LayerFilter::Lettering => row.kind == Kind::Lettering,
                        LayerFilter::MaskUnlinked => row.info.mask && row.mask_unlinked,
                    }
            })
            .collect()
    }
    pub(crate) fn parent_unlocked(&self, i: usize) -> bool {
        self.chain(i)
            .is_some_and(|v| v.iter().skip(1).all(|&j| !self.layers[j].locked))
    }
    pub fn unlocked(&self, i: usize) -> bool {
        self.parent_unlocked(i) && !self.layers[i].locked
    }
    /// Position locks are inherited but never prevent painting or mask edits.
    /// Use alongside editable/unlocked when moving existing artwork.
    pub fn position_locked(&self, i: usize) -> bool {
        self.chain(i)
            .is_none_or(|rows| rows.iter().any(|&j| self.layers[j].position_locked))
    }
    fn roots(&self, rows: &[usize]) -> Vec<usize> {
        let mut end = self.layer_count();
        let mut roots = Vec::new();
        for &i in rows.iter().rev() {
            if i < end {
                roots.push(i);
                end = self.start(i);
            }
        }
        roots.reverse();
        roots
    }
    fn blocks(&self, roots: &[usize]) -> BTreeSet<usize> {
        roots.iter().flat_map(|&i| self.start(i)..=i).collect()
    }
    // Dragging, grouping or duplicating either member operates on the pair.
    // Deleting just the effect must still leave the source in place.
    fn paired_roots(&self, rows: &[usize]) -> Vec<usize> {
        let mut normalized: Vec<_> = rows
            .iter()
            .map(|&i| {
                if self.layers[i].kind == Kind::Cleanup {
                    i - 1
                } else {
                    i
                }
            })
            .collect();
        normalized.dedup();
        self.roots(&normalized)
    }
    fn paired_blocks(&self, roots: &[usize]) -> BTreeSet<usize> {
        roots
            .iter()
            .flat_map(|&i| {
                let (a, b) = self.cleanup_block(i);
                a..=b
            })
            .collect()
    }
    fn removable(&self, rows: &BTreeSet<usize>, keep_id: Option<u32>) -> bool {
        if rows.is_empty() || rows.iter().any(|&i| !self.unlocked(i)) {
            return false;
        }
        let ids: BTreeSet<_> = rows.iter().map(|&i| self.layers[i].id).collect();
        self.layers.iter().enumerate().all(|(i, l)| {
            rows.contains(&i)
                || l.extra.has_pigment // glaze keeps its resolved pixels and can reconnect
                || l.source == keep_id
                || l.source.is_none_or(|src| !ids.contains(&src))
        })
    }
    // The alpha channel for a folder comes from an isolated subtree.
    fn isolated(&self, roots: &[usize], rows: &BTreeSet<usize>) -> Self {
        let mut isolated = self.clone();
        isolated.layers = rows
            .iter()
            .map(|&i| {
                let mut l = self.layers[i].clone();
                if roots.contains(&i) {
                    l.parent = None
                }
                l
            })
            .collect();
        isolated.active = 0;
        isolated
    }
    fn visible_artwork(&self, i: usize) -> bool {
        self.chain(i).is_some_and(|chain| {
            chain.into_iter().all(|j| {
                let visible = |l: &Layer| {
                    !l.hidden && l.opacity > 0 && l.role == Role::Artwork && l.kind != Kind::Scene
                };
                let row = &self.layers[j];
                visible(row)
                    && (!row.clip
                        || self.layers[..j]
                            .iter()
                            .rev()
                            .find(|l| l.parent == row.parent && !l.clip && l.kind != Kind::Cleanup)
                            .is_some_and(|l| visible(l) && l.adjustment.is_none()))
            })
        })
    }
    fn merge_plan(&self, mode: LayerMerge, selected: &[usize]) -> Option<MergePlan> {
        use LayerMerge::*;
        match mode {
            Down | Selected => {
                let roots = if mode == Down {
                    let lower = self.start(self.active).checked_sub(1)?;
                    vec![lower, self.active]
                } else {
                    self.roots(selected)
                };
                if roots.len() < 2 {
                    return None;
                }
                let first = &self.layers[roots[0]];
                let rows = self.blocks(&roots);
                if first.clip
                    || first.adjustment.is_some()
                    || roots.iter().any(|&i| self.layers[i].parent != first.parent)
                    || rows.iter().any(|&i| {
                        !self.editable(i)
                            || self.layers[i].kind == Kind::Scene
                            || self.cleanup_index(i).is_some()
                            || self.layers[i].role != first.role
                    })
                    || !self.removable(&rows, Some(first.id))
                {
                    return None;
                }
                // Do not silently reattach a clipped layer to an unrelated base.
                for &i in &roots {
                    let l = &self.layers[i];
                    if l.clip
                        && !(0..i)
                            .rev()
                            .find(|&j| {
                                self.layers[j].parent == l.parent
                                    && !self.layers[j].clip
                                    && self.layers[j].kind != Kind::Cleanup
                            })
                            .is_some_and(|j| roots.contains(&j))
                    {
                        return None;
                    }
                }
                Some(MergePlan { roots, rows })
            }
            Stamp => (self.layer_count() < MAX_LAYERS
                && (0..self.layer_count()).any(|i| {
                    self.visible_artwork(i)
                        && !matches!(
                            self.layers[i].kind,
                            Kind::Group | Kind::Adjustment | Kind::Cleanup
                        )
                }))
            .then_some(MergePlan::default()),
            Flatten => {
                let rows = (0..self.layer_count()).collect();
                if !self.removable(&rows, None)
                    || self
                        .layers
                        .iter()
                        .any(|l| l.role != Role::Artwork || l.kind == Kind::Scene)
                {
                    return None;
                }
                Some(MergePlan {
                    roots: Vec::new(),
                    rows,
                })
            }
            Visible => {
                // Keep hidden descendants and helpers in place, including all
                // their parent folders. They remain editable after the merge.
                let mut rows = BTreeSet::new();
                for (i, l) in self.layers.iter().enumerate() {
                    if l.kind == Kind::Cleanup {
                        continue;
                    }
                    if self.visible_artwork(i)
                        && (l.kind != Kind::Group || (self.start(i)..i).all(|j| rows.contains(&j)))
                    {
                        rows.insert(i);
                    }
                }
                if rows.len() < 2 || !self.removable(&rows, None) {
                    return None;
                }
                Some(MergePlan {
                    rows,
                    roots: Vec::new(),
                })
            }
        }
    }
}
#[derive(Default)]
struct MergePlan {
    roots: Vec<usize>,
    rows: BTreeSet<usize>,
}

impl Engine {
    pub fn add_colour_layer(&mut self, rgb: Rgb) -> bool {
        let selection = self.selection.clone();
        self.edit(|d| {
            let p = &mut d.page;
            if !p.parent_unlocked(p.active) || p.layer_count() >= MAX_LAYERS {
                return false;
            }
            let mut layer = p.fresh(hex_color(rgb));
            layer.parent = p.current().parent;
            let [r, g, b] = rgb;
            if let Some(sel) = selection {
                let cols = p.cols();
                for (x, y, a) in sel.pixels(p.w, p.h) {
                    layer.tiles.set(cols, x, y, [r, g, b, a], 0);
                }
            } else {
                layer.tiles = Ink::solid(p.w, p.h, [r, g, b, 255]);
            }
            p.insert_new_layer(p.active + 1, layer);
            true
        })
    }
    pub fn layer_selected(&self, index: usize) -> bool {
        index == self.state.active
            || self
                .state
                .info(index)
                .is_some_and(|i| self.layer_set.ids.contains(&i.id))
    }
    pub fn selected_layers(&self) -> Vec<usize> {
        (0..self.state.layer_count())
            .filter(|&i| self.layer_selected(i))
            .collect()
    }
    pub fn select_layer_rows(&mut self, rows: &[usize]) -> bool {
        if rows.is_empty()
            || self.is_drawing()
            || rows.iter().any(|&i| i >= self.state.layer_count())
        {
            return false;
        }
        self.layer_set.ids = rows.iter().map(|&i| self.state.layers[i].id).collect();
        self.state.active = rows[0];
        self.layer_set.anchor = Some(self.state.current().id);
        self.target = self.state.current().default_target();
        true
    }
    pub fn select_layer_modified(&mut self, index: usize, ctrl: bool, shift: bool) -> bool {
        if !ctrl && !shift {
            return self.select(index);
        }
        if self.is_drawing() || index >= self.state.layer_count() {
            return false;
        }
        let p = &mut self.state.page;
        let set = &mut self.layer_set;
        let id = p.layers[index].id;
        set.ids.insert(p.current().id);
        if shift {
            let anchor = set.anchor.and_then(|id| p.find(id)).unwrap_or(p.active);
            set.anchor = Some(p.layers[anchor].id);
            if !ctrl {
                set.ids.clear()
            }
            set.ids
                .extend((index.min(anchor)..=index.max(anchor)).map(|i| p.layers[i].id));
            p.active = index;
        } else {
            if set.ids.contains(&id) && set.ids.len() > 1 {
                set.ids.remove(&id);
                if index == p.active {
                    p.active = (0..p.layer_count())
                        .filter(|&j| set.ids.contains(&p.layers[j].id))
                        .min_by_key(|j| j.abs_diff(index))
                        .unwrap_or(index);
                }
            } else {
                set.ids.insert(id);
                p.active = index;
            }
            set.anchor = Some(p.current().id);
        }
        self.target = self.state.current().default_target();
        true
    }
    pub fn pass_through_issue(&self) -> Option<ThroughIssue> {
        self.pass_through_issue_at_opacity(self.state.current().opacity)
    }
    pub fn pass_through_issue_at_opacity(&self, opacity: u8) -> Option<ThroughIssue> {
        let p = &self.state.page;
        if self.selected_layers().len() != 1 || p.current().kind != Kind::Group {
            return Some(ThroughIssue::Folder);
        }
        if !p.unlocked(p.active) {
            return Some(ThroughIssue::Locked);
        }
        p.through_issue(p.active, opacity)
    }
    pub fn enable_pass_through(&mut self) -> bool {
        if self.pass_through_issue().is_some() {
            return false;
        }
        self.edit(|d| {
            let row = &mut d.page.layers[d.page.active];
            if row.pass_through {
                return false;
            }
            row.blend = Blend::Normal;
            row.pass_through = true;
            true
        })
    }
    pub fn set_layer_properties(&mut self, props: LayerProperties) -> bool {
        let name = props.name.trim();
        if name.is_empty() || name.len() > 1024 || name.contains('\0') {
            return false;
        }
        if props.pass_through && !self.state.current().pass_through
            && (self.pass_through_issue_at_opacity(props.opacity).is_some() || props.blend != Blend::Normal)
        {
            return false;
        }
        self.edit(|d| {
            let p = &mut d.page;
            let l = &mut p.layers[p.active].info;
            let old = l.clone();
            l.name = name.to_owned();
            l.hidden = !props.visible;
            l.locked = props.locked;
            l.position_locked = props.position_locked;
            l.palette_color = props.palette_color;
            if l.mask && let Some(linked) = props.mask_linked {
                l.mask_unlinked = !linked;
            }
            if l.kind == Kind::Cleanup {
                l.opacity = props.opacity;
                return *l != old;
            }
            l.alpha_lock = props.alpha_lock;
            l.opacity = props.opacity;
            l.pass_through = props.pass_through && props.blend == Blend::Normal;
            l.blend = props.blend;
            if l.kind != Kind::Scene {
                l.role = props.role;
            }
            *l != old
        })
    }
    pub fn set_layer_flag(&mut self, flag: LayerFlag) -> bool {
        self.update_selected_layers(&[flag], None)
    }
    pub fn add_empty_group(&mut self, name: &str) -> bool {
        self.edit(|d| {
            let p = &mut d.page;
            if name.trim().is_empty()
                || p.layer_count() >= MAX_LAYERS
                || !p.parent_unlocked(p.active)
            {
                return false;
            }
            let mut group = p.fresh(name.trim());
            group.kind = Kind::Group;
            group.parent = p.current().parent;
            p.insert_new_layer(p.active + 1, group);
            true
        })
    }
    pub fn group_selected(&mut self, name: &str) -> bool {
        let roots = self.state.paired_roots(&self.selected_layers());
        self.edit(|d| {
            let p = &mut d.page;
            let parent = p.current().parent;
            if name.trim().is_empty()
                || p.layer_count() >= MAX_LAYERS
                || roots
                    .iter()
                    .any(|&i| p.layers[i].parent != parent || !p.unlocked(i))
            {
                return false;
            }
            let mut group = p.fresh(name.trim());
            group.kind = Kind::Group;
            group.parent = parent;
            group.clip = p.layers[roots[0]].clip;
            p.layers[roots[0]].clip = false;
            let mut insert = p.cleanup_block(*roots.last().unwrap()).1 + 1;
            let mut parts = Vec::new();
            for &i in roots.iter().rev() {
                let (start, end) = p.cleanup_block(i);
                p.layers[i].parent = Some(group.id);
                parts.push(p.layers.drain(start..=end).collect::<Vec<_>>());
                insert -= end - start + 1;
            }
            p.active = insert + parts.iter().map(Vec::len).sum::<usize>();
            p.layers.splice(
                insert..insert,
                parts.into_iter().rev().flatten().chain([group]),
            );
            true
        })
    }
    pub fn duplicate_selected(&mut self) -> bool {
        let roots = self.state.paired_roots(&self.selected_layers());
        let mut copies = Vec::new();
        let ok = self.edit(|d| {
            let p = &mut d.page;
            let rows = p.paired_blocks(&roots);
            if p.layer_count() + rows.len() > MAX_LAYERS
                || roots.iter().any(|&i| !p.parent_unlocked(i))
            {
                return false;
            }
            let mut ids = BTreeMap::new();
            for &i in &rows {
                ids.insert(p.layers[i].id, p.next);
                p.next += 1;
            }
            for &i in roots.iter().rev() {
                let (start, end) = p.cleanup_block(i);
                let mut part = p.layers[start..=end].to_vec();
                for l in &mut part {
                    l.id = ids[&l.id];
                    if let Some(new) = l.parent.and_then(|v| ids.get(&v)) {
                        l.parent = Some(*new)
                    }
                    if let Some(new) = l.source.and_then(|v| ids.get(&v)) {
                        l.source = Some(*new)
                    }
                }
                let top = &mut part[i - start];
                top.name = format!("{} ②", top.name.chars().take(240).collect::<String>());
                copies.push(top.id);
                p.layers.splice(end + 1..end + 1, part);
            }
            p.active = p.find(copies[0]).unwrap();
            true
        });
        if ok {
            self.layer_set.ids = copies.into_iter().collect();
            self.layer_set.anchor = Some(self.state.current().id);
        }
        ok
    }
    pub fn can_remove_selected(&self) -> bool {
        let p = &self.state.page;
        let rows = p.blocks(&p.roots(&self.selected_layers()));
        rows.len() < p.layer_count() && p.removable(&rows, None)
    }
    pub fn remove_selected_layers(&mut self) -> bool {
        if !self.can_remove_selected() {
            return false;
        }
        let p = &self.state.page;
        let rows = p.blocks(&p.roots(&self.selected_layers()));
        self.edit(|d| {
            let p = &mut d.page;
            let first = *rows.first().unwrap();
            for &i in rows.iter().rev() {
                p.layers.remove(i);
            }
            p.active = first.saturating_sub(1);
            true
        })
    }
    pub fn can_combine_layers(&self, mode: LayerMerge) -> bool {
        self.state
            .merge_plan(mode, &self.selected_layers())
            .is_some()
    }
    pub fn combine_layers(&mut self, mode: LayerMerge, name: &str) -> bool {
        let Some(plan) = self.state.merge_plan(mode, &self.selected_layers()) else {
            return false;
        };
        let ok = self.edit(|d| {
            let paper = (mode == LayerMerge::Flatten).then_some(d.settings.paper);
            let p = &mut d.page;
            let local = !plan.roots.is_empty();
            let mut merged = if local {
                let bottom = &p.layers[plan.roots[0]];
                let mut m = Layer::new(bottom.id, bottom.name.clone());
                m.parent = bottom.parent;
                m.role = bottom.role;
                let pair = p.isolated(&plan.roots, &plan.rows);
                let Some(outer) = pair.bake_outside(View::DISPLAY) else { return false };
                Arc::make_mut(&mut m.outside).tiles = outer;
                m.tiles = pair.baked_pixels(None, View::DISPLAY);
                m
            } else {
                p.fresh(name)
            };
            if !local {
                if mode != LayerMerge::Stamp {
                    let Some(outer) = p.bake_outside(View::EXPORT) else { return false };
                    Arc::make_mut(&mut merged.outside).tiles = outer;
                }
                merged.tiles = p.baked_pixels(paper, View::EXPORT);
            }
            let insert = if local {
                *plan.rows.last().unwrap() + 1 - plan.rows.len()
            } else {
                p.layer_count() - plan.rows.len()
            };
            for &i in plan.rows.iter().rev() {
                p.layers.remove(i);
            }
            p.layers.insert(insert, merged);
            p.active = insert;
            true
        });
        if ok {
            self.layer_set = LayerSet::default();
            self.target = Target::Pixels;
        }
        ok
    }
    /// Drop onto a folder to move the selected subtrees inside. For a normal
    /// row, choose above or below based on the drag direction.
    pub fn drop_selected_layers(&mut self, from: usize, to: usize) -> bool {
        let p = &self.state.page;
        let Some(target) = p.info(to) else {
            return false;
        };
        if !self.layer_selected(from) {
            return false;
        }
        let roots = p.paired_roots(&self.selected_layers());
        let folder = target.kind == Kind::Group;
        let target_id = target.id;
        let dest = if folder {
            Some(target.id)
        } else {
            target.parent
        };
        if p.paired_blocks(&roots).contains(&to)
            || folder && !p.unlocked(to)
            || roots
                .iter()
                .any(|&i| !p.unlocked(i) || !folder && p.layers[i].parent != dest)
        {
            return false;
        }
        self.edit(|d| {
            let p = &mut d.page;
            let active = p.current().id;
            let mut parts = Vec::new();
            for &i in roots.iter().rev() {
                let (start, end) = p.cleanup_block(i);
                let mut block: Vec<_> = p.layers.drain(start..=end).collect();
                block[i - start].parent = dest;
                parts.push(block);
            }
            let Some(index) = p.find(target_id) else {
                return false;
            };
            let insert = if folder {
                index
            } else if to > from {
                p.cleanup_block(index).1 + 1
            } else {
                p.cleanup_block(index).0
            };
            p.layers
                .splice(insert..insert, parts.into_iter().rev().flatten());
            p.active = p.find(active).unwrap();
            true
        })
    }
    pub fn can_transfer_down(&self) -> bool {
        let p = &self.state.page;
        let i = p.active;
        i > 0
            && self.selected_layers().len() == 1
            && p.layers[i - 1..=i]
                .iter()
                .all(|l| l.kind == Kind::Paint && !l.alpha_lock)
            && (!p.layers[i].tiles.is_empty() || !p.layers[i].outside.tiles.is_empty())
            && self.can_combine_layers(LayerMerge::Down)
    }
    /// Merge the pair but retain an empty upper layer, its mask and settings.
    pub fn transfer_down(&mut self) -> bool {
        if !self.can_transfer_down() {
            return false;
        }
        self.edit(|d| {
            let p = &mut d.page;
            let i = p.active;
            let roots = [i - 1, i];
            let pair = p.isolated(&roots, &BTreeSet::from(roots));
            let lower = &p.layers[i - 1];
            let mut merged = Layer::new(lower.id, lower.name.clone());
            merged.parent = lower.parent;
            merged.role = lower.role;
            merged.tiles = pair.baked_pixels(None, View::DISPLAY);
            let Some(outer) = pair.bake_outside(View::DISPLAY) else { return false };
            Arc::make_mut(&mut merged.outside).tiles = outer;
            p.layers[i - 1] = merged;
            p.layers[i].tiles.clear();
            Arc::make_mut(&mut p.layers[i].outside).tiles.clear();
            Arc::make_mut(&mut p.layers[i].extra).traces.clear();
            true
        })
    }
    pub fn can_rasterize_folder(&self) -> bool {
        let p = &self.state.page;
        if p.current().kind != Kind::Group
            || self.selected_layers().len() != 1
            || p.current().pass_through
        {
            return false;
        }
        let rows = p.blocks(&[p.active]);
        rows.iter().all(|&i| {
            p.editable(i) && p.layers[i].role == p.current().role && p.layers[i].kind != Kind::Scene
        }) && p.removable(&rows, Some(p.current().id))
    }
    /// Preserve the folder's mask, opacity and blend settings on the raster.
    pub fn rasterize_folder(&mut self) -> bool {
        if !self.can_rasterize_folder() {
            return false;
        }
        self.edit(|d| {
            let p = &mut d.page;
            let i = p.active;
            let start = p.start(i);
            let mut content = p.isolated(&[i], &p.blocks(&[i]));
            let root = content.layers.last_mut().unwrap();
            root.opacity = 255;
            root.mask_enabled = false;
            root.clip = false;
            root.blend = Blend::Normal;
            let pixels = content.baked_pixels(None, View::DISPLAY);
            let Some(outer) = content.bake_outside(View::DISPLAY) else { return false };
            Arc::make_mut(&mut p.layers[i].outside).tiles = outer;
            p.layers[i].tiles = pixels;
            p.layers[i].kind = Kind::Paint;
            p.layers.drain(start..i);
            p.active = start;
            true
        })
    }
    pub fn order_layers(&mut self, order: LayerOrder) -> bool {
        let roots = self.state.paired_roots(&self.selected_layers());
        self.edit(|d| {
            let p = &mut d.page;
            let parent = p.current().parent;
            let active = p.current().id;
            if roots
                .iter()
                .any(|&i| p.layers[i].parent != parent || !p.unlocked(i))
            {
                return false;
            }
            let mut rows: Vec<_> = (0..p.layer_count())
                .filter(|&i| p.layers[i].parent == parent && p.layers[i].kind != Kind::Cleanup)
                .collect();
            let old = rows.clone();
            let selected = |i: &usize| roots.binary_search(i).is_ok();
            match order {
                LayerOrder::Front => rows.sort_by_key(selected),
                LayerOrder::Back => rows.sort_by_key(|i| !selected(i)),
                LayerOrder::Up => {
                    for j in (1..rows.len()).rev() {
                        if selected(&rows[j - 1]) && !selected(&rows[j]) {
                            rows.swap(j - 1, j)
                        }
                    }
                }
                LayerOrder::Down => {
                    for j in 1..rows.len() {
                        if selected(&rows[j]) && !selected(&rows[j - 1]) {
                            rows.swap(j - 1, j)
                        }
                    }
                }
                LayerOrder::Name | LayerOrder::Reverse => {
                    if rows.iter().any(|&i| p.layers[i].locked || p.layers[i].clip) {
                        return false;
                    }
                    if order == LayerOrder::Reverse {
                        rows.reverse()
                    } else {
                        rows.sort_by_cached_key(|&i| {
                            std::cmp::Reverse(p.layers[i].name.to_lowercase())
                        })
                    }
                }
            }
            if rows == old {
                return false;
            }
            let start = p.start(old[0]);
            let end = p.cleanup_block(*old.last().unwrap()).1;
            let sorted = rows
                .iter()
                .flat_map(|&i| {
                    let (a, b) = p.cleanup_block(i);
                    p.layers[a..=b].iter().cloned()
                })
                .collect::<Vec<_>>();
            p.layers.splice(start..=end, sorted);
            p.active = p.find(active).unwrap();
            true
        })
    }
    pub fn invert_layer_mask(&mut self) -> bool {
        self.edit(|d| {
            let p = &mut d.page;
            if !p.current().mask || !p.unlocked(p.active) {
                return false;
            }
            let l = &mut p.layers[p.active];
            l.mask_default = 255 - l.mask_default;
            for data in l.mask.values_mut().chain(Arc::make_mut(&mut l.outside).mask.values_mut()) {
                for v in Arc::make_mut(data) {
                    *v = 255 - *v;
                }
            }
            true
        })
    }
    pub fn select_layer_mask(&mut self, mode: Combine) -> bool {
        let p = &self.state.page;
        let l = &p.layers[p.active];
        if !l.info.mask {
            return false;
        }
        let bytes = l.mask.bytes(p.w, p.h, l.mask_default);
        self.set_selection(Selection::from_mask(p.w, p.h, bytes), mode)
    }
    pub fn select_layer_coverage(&mut self, mode: Combine) -> bool {
        let p = &self.state.page;
        let roots = p.roots(&self.selected_layers());
        if roots.len() == 1
            && !matches!(p.layers[roots[0]].kind, Kind::Group | Kind::Adjustment)
            && p.active == roots[0]
        {
            return self.select_opacity(mode);
        }
        if roots.iter().all(|&i| p.layers[i].kind == Kind::Adjustment) {
            return self.select_layer_mask(mode);
        }
        let mut isolated = p.isolated(&roots, &p.blocks(&roots));
        for row in &mut isolated.layers {
            if row.parent.is_none() {
                row.hidden = false;
                row.clip = false;
                row.opacity = 255;
            }
        }
        let mut alpha = vec![0; p.w * p.h];
        let mut tile = vec![0; BYTES];
        let keys: BTreeSet<_> = isolated
            .layers
            .iter()
            .flat_map(|l| l.tiles.keys().copied())
            .collect();
        for k in keys {
            let (x, y) = (k as usize % p.cols() * SIDE, k as usize / p.cols() * SIDE);
            isolated.compose(k, &mut tile, None, View::DISPLAY);
            for dy in 0..(p.h - y).min(SIDE) {
                let start = (y + dy) * p.w + x;
                for dx in 0..(p.w - x).min(SIDE) {
                    alpha[start + dx] = tile[(dy * SIDE + dx) * 4 + 3];
                }
            }
        }
        self.set_selection(Selection::from_mask(p.w, p.h, alpha), mode)
    }
}
