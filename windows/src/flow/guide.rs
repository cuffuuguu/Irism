//! Optional per-document steps. Painting and hit testing only inspect the
//! current page. Changes are dispatched exclusively by an explicit action.
use super::*;
use irism_core::reference::{Scene, SceneEdit};
mod contact;
mod ink_strip;
mod studies;
mod model_pose;
pub(crate) mod narrative;

const WORKFLOWS: [(&str, WorkflowKind); 3] = [
    ("desk.guide.illustration", WorkflowKind::Illustration),
    ("desk.guide.comic", WorkflowKind::Comic),
    ("desk.guide.blank", WorkflowKind::Blank),
];
const COMIC: [&str; 6] = [
    "desk.guide.pages",
    "desk.guide.frames",
    "desk.guide.draft",
    "desk.guide.cleanup",
    "desk.guide.dialogue",
    "desk.guide.tone",
];
fn steps(kind: WorkflowKind) -> &'static [&'static str] {
    match kind {
        WorkflowKind::Blank => &[],
        WorkflowKind::Illustration => &ILLUSTRATION,
        WorkflowKind::Comic => &COMIC,
    }
}
fn five(l: Lang, labels: [&'static str; 5]) -> &'static str {
    labels[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

const ILLUSTRATION: [&str; 7] = [
    "desk.guide.compose",
    "desk.guide.draft",
    "desk.guide.cleanup",
    "desk.guide.flats",
    "desk.guide.color",
    "desk.guide.lighting",
    "desk.guide.polish",
];
const OPTIONS: [&str; 7] = [
    "desk.guide.step.0",
    "desk.guide.step.1",
    "desk.guide.step.2",
    "desk.guide.step.3",
    "desk.guide.step.4",
    "desk.guide.step.5",
    "desk.guide.step.6",
];

#[derive(Default, Clone, Copy)]
struct Progress {
    page: (u128, usize, bool),
    next: usize,
    explicit: bool,
    draft: Option<u32>,
    scene: Option<u32>,
    painting: [Option<u32>; 3],
    layers: [Option<u32>; 7],
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Guide {
    #[serde(skip)]
    hidden: Vec<(u128, PathBuf)>,
    steps: [bool; 5],
    // Keep the old five-element array intact in saved workspace settings.
    values: bool,
    painting: [bool; 3],
    #[serde(skip)]
    narrative: narrative::Input,
    #[serde(skip)]
    study_tray: studies::Tray,
    comic_steps: [bool; 6],
    strength: u8,
    #[serde(skip)]
    pages: Vec<Progress>,
}
impl Default for Guide {
    fn default() -> Self {
        Self {
            hidden: Vec::new(),
            steps: [true; 5],
            values: true,
            painting: [true; 3],
            narrative: Default::default(),
            study_tray: Default::default(),
            comic_steps: [true; 6],
            strength: 65,
            pages: Vec::new(),
        }
    }
}
impl Guide {
    fn brush_stage(&self, d:&Snapshot)->usize {
        let p=self.resolve(d);
        let last=steps(d.workflow()).len().saturating_sub(1);
        if p.explicit{return p.next.min(last);}
        let row=Self::artwork_row(d,&p);
        let id=d.info(row).map(|v|v.id);
        if let Some(i)=p.layers.iter().rposition(|&x| x.is_some()&&x==id){
            return i.min(last);
        }
        if d.workflow()==WorkflowKind::Illustration{
            if d.flat_data(row).is_some(){return 3;}
            if d.cleanup_index(row).is_some(){return 2;}
            if p.draft==id && id.is_some()&&p.next>1{return 1;}
        }
        self.suggested(d).unwrap_or(last+1).saturating_sub(1).min(last)
    }
    fn previous(&self, d: &Snapshot) -> Option<usize> {
        let enabled = self.enabled(d.workflow());
        let from = self.suggested(d).unwrap_or(enabled.len());
        (0..from).rev().find(|&i| enabled[i])
    }
    fn enabled(&self, kind: WorkflowKind) -> Vec<bool> {
        match kind {
            WorkflowKind::Blank => vec![],
            WorkflowKind::Illustration => {
                let mut flags = vec![self.values || self.steps[0] || self.steps[1]];
                flags.extend_from_slice(&self.steps[2..]);
                flags.extend_from_slice(&self.painting);
                flags
            }
            WorkflowKind::Comic => self.comic_steps.to_vec(),
        }
    }
    fn hide(&mut self, id: u128, session: &Path, hide: bool) {
        self.hidden
            .retain(|(doc, slot)| *doc != id || slot != session);
        if hide {
            self.hidden.push((id, session.to_owned()));
        }
    }
    fn resolve(&self, d: &Snapshot) -> Progress {
        let page = (d.id(), d.page_index(), d.workflow() == WorkflowKind::Comic);
        let mut progress = self
            .pages
            .iter()
            .find(|p| p.page == page)
            .copied()
            .unwrap_or_default();
        progress.page = page;
        progress.draft = progress.draft.filter(|&id| {
            d.find(id)
                .and_then(|i| d.info(i))
                .is_some_and(|l| l.kind == Kind::Paint)
        });
        progress.scene = if d.current().kind == Kind::Scene {
            Some(d.current().id)
        } else {
            progress
                .scene
                .filter(|&id| d.scene(id).is_some())
                .or_else(|| d.reference_id())
        };
        progress
    }
    fn store(&mut self, p: Progress) {
        self.pages.retain(|item| item.page != p.page);
        if self.pages.len() >= 128 {
            self.pages.remove(0);
        }
        self.pages.push(p);
    }
    // Clicking a reference eye selects its layer. Derive the guide from the
    // last surviving artwork on this page, without changing the real selection.
    // Undo may have removed one or more of the remembered layers.
    fn artwork_row(d: &Snapshot, p: &Progress) -> usize {
        if d.workflow() != WorkflowKind::Illustration || d.current().kind != Kind::Scene {
            return d.active();
        }
        p.layers[..p.next.min(p.layers.len())]
            .iter()
            .rev()
            .copied()
            .chain([p.draft])
            .flatten()
            .filter_map(|id| d.find(id))
            .find(|&i| {
                d.info(i)
                    .is_some_and(|v| matches!(v.kind, Kind::Paint | Kind::Cleanup | Kind::Flats))
            })
            .unwrap_or(d.active())
    }
    fn suggested(&self, d: &Snapshot) -> Option<usize> {
        let p = self.resolve(d);
        let current = Self::artwork_row(d, &p);
        let next = if p.explicit {
            p.next
        } else if d.workflow() == WorkflowKind::Comic {
            if matches!(p.next, 1 | 2) {
                return (p.next..COMIC.len()).find(|&i| self.comic_steps[i]);
            }
            if d.cleanup_index(current).is_some() {
                p.next.max(4)
            } else if d.traces(current).is_some_and(|s| !s.is_empty()) {
                p.next.max(3)
            } else if let Some(layer) = d.lettering(current) {
                match layer.object() {
                    ComicObject::Frame(_) => p.next.max(2),
                    ComicObject::Text(_) | ComicObject::Balloon(_) => p.next.max(5),
                    _ => p.next,
                }
            } else {
                p.next
            }
        } else if let Some(index) = p
            .painting
            .iter()
            .position(|id| *id == d.info(current).map(|v| v.id))
        {
            (index + 5).min(6)
        } else if d.flat_data(current).is_some() {
            4
        } else if d.cleanup_index(current).is_some() {
            3
        } else if d.traces(current).is_some_and(|s| !s.is_empty())
            || p.layers[2].is_some_and(|id| d.info(current).is_some_and(|layer| layer.id == id)) {
            2
        } else if p.scene.is_some() || d.tile_count() > 0 || p.draft.is_some() {
            1
        } else {
            0
        };
        let enabled = self.enabled(d.workflow());
        (next..enabled.len()).find(|&i| enabled[i])
    }
    fn name(key: &str, l: Lang) -> &'static str {
        match key {
            "desk.guide.compose" => five(l, ["構圖", "构图", "構図", "Compose", "구도"]),
            "desk.guide.color" => five(l, ["上色", "上色", "彩色", "Colour", "채색"]),
            "desk.guide.lighting" => five(l, ["光影", "光影", "光と影", "Light", "빛과 그림자"]),
            "desk.guide.polish" => five(l, ["打磨", "打磨", "仕上げ", "Polish", "마무리"]),
            "desk.guide.draft" => five(l, ["草稿", "草稿", "ラフ", "Sketch", "스케치"]),
            "desk.guide.cleanup" => five(l, ["清稿", "清稿", "清書", "Clean lines", "선 정리"]),
            "desk.guide.flats" => five(l, ["底色", "底色", "下塗り", "Flats", "밑색"]),
            "desk.guide.pages" => five(l, ["分頁", "分页", "ページ", "Pages", "페이지"]),
            "desk.guide.frames" => five(l, ["分格", "分格", "コマ割り", "Panels", "칸 나누기"]),
            "desk.guide.dialogue" => five(l, ["對白", "对白", "セリフ", "Dialogue", "대사"]),
            "desk.guide.tone" => five(l, ["網點", "网点", "トーン", "Tone", "스크린톤"]),
            _ => unreachable!(),
        }
    }
}

impl App {
    pub(crate) fn guide_visible(&self) -> bool {
        let d = self.work.doc();
        d.workflow() != WorkflowKind::Blank
            && !self
                .flow
                .guide
                .hidden
                .iter()
                .any(|(id, slot)| *id == d.id() && slot == &self.session)
    }
    pub(super) fn add_workflow_choices(&self, m: &mut Menu) {
        for (id, kind) in WORKFLOWS {
            m.mark(
                id,
                kind.name(self.work.lang()),
                self.work.doc().workflow() == kind,
            );
        }
        self.add_pose_choices(m);
    }
    pub(crate) fn guide_tip(&self, click: Click) -> Option<(&'static str, &'static str)> {
        let l = self.work.lang();
        Some(match click {
            Click::Cmd("desk.guide.back") => (
                five(
                    l,
                    ["上一步", "上一步", "前の工程", "Previous step", "이전 단계"],
                ),
                five(
                    l,
                    [
                        "Ctrl+Shift+Enter　返回時保留畫稿",
                        "Ctrl+Shift+Enter　返回时保留画稿",
                        "Ctrl+Shift+Enter　絵を残して戻る",
                        "Ctrl+Shift+Enter　Go back without undoing edits",
                        "Ctrl+Shift+Enter　그림을 유지하고 돌아가기",
                    ],
                ),
            ),
            Click::Menu("guide") => (
                five(
                    l,
                    [
                        "工作引導",
                        "工作引导",
                        "制作ガイド",
                        "Workflow guide",
                        "작업 가이드",
                    ],
                ),
                l.text(
                    "選擇要顯示的步驟和修線強度。",
                    "表示する手順と清書の強さを選べます。",
                    "Choose visible steps and cleanup strength.",
                ),
            ),
            Click::Cmd("desk.guide.skip") => (
                l.text("略過", "スキップ", "Skip"),
                l.text(
                    "只移到下一個建議，不改動圖層。",
                    "レイヤーを変えずに次の手順へ進みます。",
                    "Advance the suggestion without changing layers.",
                ),
            ),
            Click::Cmd("desk.guide.toggle") => (
                l.text("關閉引導", "ガイドを閉じる", "Hide guide"),
                five(
                    l,
                    [
                        "僅限此文件。從「工作流程」重新顯示。",
                        "仅限此文件。从“工作流程”重新显示。",
                        "この文書のみ。「ワークフロー」で再表示。",
                        "This document only. Reopen under Workflows.",
                        "이 문서에만 적용됩니다. 작업 흐름에서 다시 표시하세요.",
                    ],
                ),
            ),
            Click::Cmd(id) if id.starts_with("desk.guide.") => {
                if let Some(tip) = self.ink_tip(id) {
                    return Some(tip);
                }
                if let Some(tip) = narrative::editor_label(id, l) {
                    return Some(tip);
                }
                if !steps(self.work.doc().workflow()).contains(&id) {
                    return None;
                }
                (Guide::name(id,l),match id {
                    "desk.guide.compose" => self.narrative_hint(),
                    "desk.guide.color" => five(l,["在底色上方另開一層上色。","在底色上方另开一层上色。","下塗りの上の別レイヤーに着彩します。","Paint on a separate layer over flats.","밑색 위의 별도 레이어에 채색합니다."]),
                    "desk.guide.lighting" => five(l,["另開圖層畫光影。","另开图层画光影。","別レイヤーで光と影を描きます。","Paint light and shadow on a separate layer.","별도 레이어에 빛과 그림자를 그립니다."]),
                    "desk.guide.polish" => five(l,["另開圖層修整細節。","另开图层修整细节。","別レイヤーで細部を仕上げます。","Refine details on a separate layer.","별도 레이어에서 세부를 다듬습니다."]),
                    _ if id=="desk.guide.pages"=>five(l,["開啟頁面管理，新增、預覽或調整頁序。","打开页面管理，新增、预览或调整页序。","ページ管理で追加・プレビュー・並べ替えを行います。","Open the page manager to add, preview or reorder pages.","페이지 관리에서 페이지를 추가하고 미리 보거나 순서를 바꿉니다."]),
                    _ if id=="desk.guide.frames"=>five(l,["拖曳建立畫格。選取框線再按一次可分割。","拖动建立画格。选中框线后再按一次可分割。","ドラッグで枠を作り、枠を選んでもう一度押して分割します。","Drag to draw a frame. With a frame selected, press again to split it.","드래그하여 칸을 만듭니다. 칸을 선택하고 다시 누르면 분할합니다."]),
                    _ if id=="desk.guide.dialogue"=>five(l,["選取文字工具後點畫布輸入對白。再按一次切換對話框。","选择文字工具后点击画布输入对白。再按一次切换气泡。","キャンバスをクリックしてセリフを入力。もう一度押すとフキダシに切り替わります。","Click the canvas to add text. Press again for a speech balloon.","캔버스를 클릭해 대사를 입력합니다. 다시 누르면 말풍선으로 전환합니다."]),
                    _ if id=="desk.guide.tone"=>five(l,["預覽網點圖層，調整濃度、間距和角度後套用。","预览网点图层，调整浓度、间距和角度后应用。","トーンの濃度・間隔・角度をプレビューして適用します。","Preview a screentone layer and adjust density, spacing and angle.","스크린톤 레이어의 농도, 간격, 각도를 미리 보고 적용합니다."]),
                    "desk.guide.draft"=>five(l,["用鉛筆起稿，已有圖稿時另開一層。","用铅笔起稿，已有画稿时另开一层。","鉛筆でラフを描きます。既存の絵には別レイヤーを使用。","Sketch in pencil on a separate layer over existing art.","연필로 스케치합니다. 기존 그림이 있으면 별도 레이어를 씁니다."]),
                    "desk.guide.cleanup" if !self.work.prefs.assists=>l.text("請先在設定開啟創作輔助。","設定で制作支援を有効にしてください。","Enable drawing aids in settings first."),
                    "desk.guide.cleanup"=>five(l,["在線稿上方加一層可隱藏的修線效果。","在线稿上方加一层可隐藏的修线效果。","線画の上に非表示にできる清書レイヤーを追加。","Add a cleanup layer above the original lines. Hide it anytime.","원본 선화 위에 숨길 수 있는 선 정리 레이어를 추가합니다."]),
                    _=>l.text("依線稿建立或選取底色層，切換至油漆桶。","線画を参照して下塗りレイヤーを作成または選択し、塗りつぶしに切り替えます。","Create or reuse flats from the lines and select the bucket."),
                })
            }
            _ => return None,
        })
    }
    pub(crate) fn guide_height(&self) -> i32 {
        if self.focus || !self.guide_visible() {
            return 0;
        }
        let width = if self.painter() {
            let regions = self.regions();
            regions.right - regions.left
        } else {
            self.w - PANEL - RAIL
        };
        if width < 180 {
            0
        } else if self.work.doc().workflow() == WorkflowKind::Illustration
            && (self.ink_lane().is_some() || self.flow.guide.resolve(self.work.doc()).scene.is_some())
        {
            65 + self.study_tray_height(width)
        } else if width < 555 && self.work.doc().workflow() == WorkflowKind::Comic {
            60
        } else {
            34
        }
    }
    fn guide_area(&self) -> RECT {
        let y = if self.painter() {
            DARK_HEADER - 19
        } else {
            HEADER
        };
        rect(
            self.left() + 3,
            y,
            (self.right() - self.left() - 6).max(0),
            self.guide_height(),
        )
    }
    pub(crate) fn guide_elements(&self) -> Vec<Element> {
        let area = self.guide_area();
        let h = area.bottom - area.top;
        if h == 0 {
            return vec![];
        }
        let mut result = Vec::with_capacity(9);
        let kind = self.work.doc().workflow();
        if kind == WorkflowKind::Illustration {
            return self.narrative_elements(area);
        }
        let enabled = self.flow.guide.enabled(kind);
        let steps: Vec<_> = steps(kind)
            .iter()
            .enumerate()
            .filter(|(i, _)| enabled[*i])
            .collect();
        let width = area.right - area.left;
        let small = h > 34;
        let buttons = if small { 80 } else { 108 };
        let first = if small {
            steps.len().min(if width < 265 { 4 } else { 3 })
        } else {
            steps.len()
        };
        for (i, (_, id)) in steps.iter().enumerate() {
            let (n, k, y, available) = if !small {
                (first, i, area.top + 4, width - buttons)
            } else if i < first {
                (first, i, area.top + 3, width)
            } else {
                (
                    steps.len() - first,
                    i - first,
                    area.top + 32,
                    width - buttons,
                )
            };
            let x = area.left + available * k as i32 / n as i32;
            let end = area.left + available * (k + 1) as i32 / n as i32;
            result.push((rect(x, y, end - x - 3, 25), Click::Cmd(id)));
        }
        let y = area.top + if small { 32 } else { 4 };
        let start = area.right - buttons;
        result.push((
            rect(start, y, buttons - 56, 25),
            Click::Cmd("desk.guide.skip"),
        ));
        result.push((rect(area.right - 53, y, 25, 25), Click::Menu("guide")));
        result.push((
            rect(area.right - 26, y, 25, 25),
            Click::Cmd("desk.guide.toggle"),
        ));
        result
    }
    pub(crate) unsafe fn paint_guide(&self, dc: HDC) {
        use paint::{boxy, fill, label};
        if self.guide_height() == 0 {
            return;
        }
        let l = self.work.lang();
        let dark = self.painter();
        let (bar, idle, hot, accent, text) = if dark {
            (0x313336, 0x44474c, 0x555b65, 0x426990, 0xe2e6eb)
        } else {
            (0xe7eaf0, 0xf8f9fc, 0xdce1f3, 0x5454b9, 0x29304a)
        };
        fill(dc, self.guide_area(), bar);
        if self.work.doc().workflow() == WorkflowKind::Illustration {
            self.paint_narrative(dc);
            return;
        }
        let suggested = self.flow.guide.suggested(self.work.doc());
        let cells = self.guide_elements();
        let keys = steps(self.work.doc().workflow());
        let numbered = cells.iter().all(|(r, click)| {
            !matches!(click, Click::Cmd(key) if keys.contains(key)) || r.right - r.left >= 95
        });
        for (r, click) in cells {
            let i = if let Click::Cmd(key) = click {
                keys.iter().position(|&id| id == key)
            } else {
                None
            };
            let active = i.is_some() && i == suggested;
            let over = self.hover.is_some_and(|(x, y)| hit(r, x, y));
            let width = r.right - r.left;
            let caption = match (click, i) {
                (_, Some(i)) => {
                    let title = Guide::name(keys[i], l);
                    if numbered {
                        format!("{}  {title}", i + 1)
                    } else if keys[i] == "desk.guide.cleanup" && width < 67 {
                        l.text("修線", "清書", "Clean").to_string()
                    } else {
                        title.to_string()
                    }
                }
                (Click::Cmd("desk.guide.skip"), _) => if width < 36 {
                    "›"
                } else {
                    l.text("略過", "スキップ", "Skip")
                }
                .into(),
                (Click::Menu(_), _) => "⋯".into(),
                _ => "×".into(),
            };
            boxy(
                dc,
                r,
                if active {
                    accent
                } else if over {
                    hot
                } else if i.is_some() {
                    idle
                } else {
                    bar
                },
                4,
            );
            label(
                dc,
                r,
                &caption,
                if active { 0xffffff } else { text },
                if width < 70 { 12 } else { 13 },
                active,
                true,
            );
        }
    }
    pub(super) fn guide_menu(&self) -> Menu {
        let l = self.work.lang();
        let g = &self.flow.guide;
        let kind = self.work.doc().workflow();
        let keys = steps(kind);
        let enabled = g.enabled(kind);
        let mut m = Menu::new(
            "guide",
            five(
                l,
                [
                    "工作引導",
                    "工作引导",
                    "制作ガイド",
                    "Workflow guide",
                    "작업 가이드",
                ],
            ),
        );
        m.mark(
            "desk.guide.toggle",
            five(
                l,
                [
                    "顯示此文件的引導",
                    "显示此文件的引导",
                    "この文書のガイドを表示",
                    "Show this document’s guide",
                    "이 문서의 가이드 표시",
                ],
            ),
            self.guide_visible(),
        );
        m.add(
            "desk.guide.back",
            five(
                l,
                [
                    "上一步　Ctrl+Shift+Enter",
                    "上一步　Ctrl+Shift+Enter",
                    "前の工程　Ctrl+Shift+Enter",
                    "Previous step　Ctrl+Shift+Enter",
                    "이전 단계　Ctrl+Shift+Enter",
                ],
            ),
        )
        .enabled = g.previous(self.work.doc()).is_some();
        m.add("desk.guide.brushes",stage_brushes::title(l)).enabled=kind!=WorkflowKind::Blank;
        m.add("desk.guide.studies",studies::title(l)).enabled=kind==WorkflowKind::Illustration;
        m.add("photo.pose",photo_pose::title(l)).enabled=self.work.prefs.assists;
        m.add("desk.guide.cameras",five(l,["更多鏡位…","更多机位…","別のカメラ…","More camera angles…","다른 카메라…"])).enabled=kind==WorkflowKind::Illustration && g.resolve(self.work.doc()).scene.is_some();
        m.add(
            "desk.guide.restart",
            l.text(
                "從第一步開始",
                "最初の手順に戻る",
                "Start from the first step",
            ),
        );
        for (i, id) in OPTIONS.iter().take(keys.len()).enumerate() {
            let item = m.mark(id, Guide::name(keys[i], l), enabled[i]);
            item.divider = i == 0;
            item.enabled = !enabled[i] || enabled.iter().filter(|&&v| v).count() > 1;
        }
        m.add(
            "desk.guide.strength",
            &format!(
                "{} · {}%…",
                l.text("修線強度", "清書の強さ", "Cleanup strength"),
                g.strength
            ),
        )
        .divider = true;
        m.add(
            "desk.guide.defaults",
            l.text("恢復引導預設", "ガイドを初期化", "Restore guide defaults"),
        );
        m
    }
    pub(super) unsafe fn guide_command(&mut self, h: HWND, id: &str) -> Result<(), String> {
        let l = self.work.lang();
        if self.work.busy() || self.work.e.quick_mask() {
            return Ok(());
        }
        let kind = self.work.doc().workflow();
        let doc_id = self.work.doc().id();
        if let Some(&(_, chosen)) = WORKFLOWS.iter().find(|(key, _)| *key == id) {
            if chosen == kind || self.work.e.set_workflow(chosen) {
                self.flow.guide.hide(doc_id, &self.session, false);
                self.status = chosen.name(l).to_owned();
            }
            return Ok(());
        }
        if matches!(id, "desk.guide.text_pose" | "desk.guide.pose_gallery") {
            return self.guide_pose_source(h, id == "desk.guide.text_pose");
        }
        if kind == WorkflowKind::Blank {
            return Ok(());
        }
        if id.starts_with("desk.guide.quick.") {
            return self.ink_command(h, id);
        }
        if id=="desk.guide.ruler" {
            if let Some(scene)=self.flow.guide.resolve(self.work.doc()).scene{
                let r=self.work.effective_ruler();
                if r.linked()&&r.visible{
                    self.work.view.perspective.visible=false;
                    self.work.view.perspective.enabled=false;
                }else {self.work.link_ruler(scene);}
                self.perspective_hint();
            }
            return Ok(());
        }
        if id=="desk.guide.brushes" {
            let index=self.ink_lane().map_or_else(||self.flow.guide.brush_stage(self.work.doc()),|lane|lane.brush_index());
            return self.stage_brush_popup(h,kind,index);
        }
        let mut progress = self.flow.guide.resolve(self.work.doc());
        if matches!(id,"desk.guide.compare"|"desk.guide.studies"){
            return self.open_studies(h,progress.scene);
        }
        if id.starts_with("desk.guide.shot."){
            self.choose_study_tray(id);
            return Ok(());
        }
        if id=="desk.guide.draw" || id=="desk.guide.draft" || id=="desk.guide.toggle" {
            self.flow.guide.study_tray=Default::default();
        }
        if id == "desk.guide.toggle" || id == "desk.guide.restart" {
            self.direct_exit();
        }
        if kind == WorkflowKind::Illustration
            && let Some(scene) = progress.scene
        {
            if matches!(
                id,
                "desk.guide.camera" | "desk.guide.people" | "desk.guide.light"
            ) {
                self.direct_select(scene, id);
                return Ok(());
            }
            if id == "desk.guide.clothing" {
                return self.quick_outfit(h, scene);
            }
            if id == "desk.guide.import3d" {
                return self.import_reference_mesh(h, scene);
            }
            if id == "desk.guide.cameras" {
                let doc = self.work.doc();
                let Some(s) = doc.scene(scene) else {
                    return Ok(());
                };
                if !doc.find(scene).is_some_and(|i| doc.editable(i)) {
                    return Err(l
                        .text(
                            "請顯示參考並解除圖層鎖定。",
                            "参照を表示してレイヤーを解除してください。",
                            "Show and unlock the reference layer.",
                        )
                        .into());
                }
                if s.locks.camera {
                    return Err(l
                        .text("鏡頭已鎖定", "視点が固定されています", "Camera locked")
                        .into());
                }
                let Some(cam) =
                    contact::choose(h, l, s, doc.width() as f32 / doc.height() as f32)?
                else {
                    return Ok(());
                };
                if cam != s.camera {
                    self.work.e.edit_scene(scene, SceneEdit::Camera(cam));
                }
                return Ok(());
            }
            if id == "desk.guide.details" {
                return self.direct_details(h, scene);
            }
            if id == "desk.guide.draw" {
                // Enter sketch mode in one action, including a writable pixel
                // target. Re-selecting a brush would clear its imported preset.
                if !self.prepare_sketch(&mut progress, true) {
                    self.status = l
                        .text(
                            "無法建立草稿圖層。",
                            "ラフ用のレイヤーを作成できません。",
                            "Cannot prepare a sketch layer.",
                        )
                        .into();
                    return Ok(());
                }
                self.direct_exit();
                self.transparent = false;
                progress.layers[1] = progress.draft;
                progress.next = 2;
                progress.explicit = false;
                self.flow.guide.store(progress);
                self.status.clear();
                return Ok(());
            }
        }
        if id == "desk.guide.back" {
            if let Some(prev) = self.flow.guide.previous(self.work.doc()) {
                if prev == 0
                    && kind == WorkflowKind::Illustration
                    && let Some(scene) = progress.scene
                {
                    self.direct_select(scene, "desk.guide.camera");
                }
                progress.next = prev;
                progress.explicit = true;
                self.flow.guide.store(progress);
                self.status = Guide::name(steps(kind)[prev], l).to_owned();
            }
            return Ok(());
        }
        if let Some(i) = steps(kind).iter().position(|&key| key == id) {
            if kind == WorkflowKind::Illustration {
                if i >= 2 && self.work.doc().current().kind == Kind::Scene {
                    let d = self.work.doc();
                    let row = Guide::artwork_row(d, &progress);
                    if row != d.active() && d.editable(row) {
                        self.work.choose_layer(row);
                    }
                }
                if progress.explicit
                    && i == progress.next
                    && i > 0
                    && let Some(row) =
                        progress.layers[i].and_then(|layer| self.work.doc().find(layer))
                    && self.work.doc().editable(row)
                {
                    self.work.choose_layer(row);
                }
                if i == 2
                    && self.work.doc().current().kind == Kind::Paint
                    && self
                        .work
                        .doc()
                        .flat_data(self.work.doc().active())
                        .is_none()
                {
                    progress.draft = Some(self.work.doc().current().id);
                    progress.layers[1] = progress.draft;
                }
            }
            if id == "desk.guide.cleanup"
                && !self.work.prefs.assists
                && let Some((_, hint)) = self.guide_tip(Click::Cmd(ILLUSTRATION[2]))
            {
                self.status = hint.into();
                return Ok(());
            }
            if id == "desk.guide.flats" && !self.ink_ready_for_flats(&progress) {
                return Ok(());
            }
            let changed = match id {
                "desk.guide.compose" => {
                    self.begin_narrative(h, false);
                    return Ok(());
                }
                "desk.guide.color" | "desk.guide.lighting" | "desk.guide.polish" => {
                    self.guide_painting(i - 4, &mut progress)
                }
                "desk.guide.pages" => {
                    self.manage_pages(h)?;
                    progress = self.flow.guide.resolve(self.work.doc());
                    true
                }
                "desk.guide.frames" => {
                    let d = self.work.doc();
                    let frame = d
                        .lettering(d.active())
                        .is_some_and(|item| matches!(item.object(), ComicObject::Frame(_)));
                    self.work.choose(if frame && self.work.tool != Tool::Split {
                        Tool::Split
                    } else {
                        Tool::Frame
                    });
                    self.sub_scroll = 0;
                    true
                }
                "desk.guide.dialogue" => {
                    self.work.choose(if self.work.tool == Tool::Text {
                        Tool::Balloon
                    } else {
                        Tool::Text
                    });
                    self.sub_scroll = 0;
                    true
                }
                "desk.guide.tone" => {
                    let version = self.work.doc().version();
                    let command = if matches!(
                        self.work.doc().current().adjustment,
                        Some(ToneAdjustment::Screen(_))
                    ) {
                        "tone.edit"
                    } else {
                        "tone.screen"
                    };
                    self.layer_dialog(h, command)?;
                    if self.work.doc().version() == version {
                        return Ok(());
                    }
                    true
                }
                "desk.guide.draft" => self.prepare_sketch(&mut progress, false),
                "desk.guide.cleanup" => self.guide_cleanup()?,
                _ => self.guide_flats()?,
            };
            if changed {
                if kind == WorkflowKind::Illustration {
                    progress.layers[i] = Some(self.work.doc().current().id);
                }
                progress.next = i + 1;
                progress.explicit = false;
                self.flow.guide.store(progress);
                self.status=match id {
                    "desk.guide.draft" | "desk.guide.cleanup" | "desk.guide.color" | "desk.guide.lighting" | "desk.guide.polish" => Guide::name(id,l),
                    _ if id=="desk.guide.pages"=>five(l,["可選「分格」畫出頁面框線。","可选择“分格”绘制页面框线。","「コマ割り」で枠を描けます。","Choose Panels to draw the frame.","칸 나누기에서 테두리를 그리세요."]),
                    _ if id=="desk.guide.frames" || id=="desk.guide.dialogue" => self.work.tool.comic_hint(l),
                    _ if id=="desk.guide.tone"=>five(l,["網點圖層已套用。","网点图层已应用。","トーンを適用しました。","Screentone applied.","스크린톤을 적용했습니다."]),
                    _=>five(l,["選色後點選封閉區域。","选色后点击封闭区域。","色を選び、閉じた領域をクリック。","Choose a colour and click an enclosed area.","색을 고른 뒤 닫힌 영역을 클릭하세요."]),
                }.into();
                self.transparent = false;
            } else {
                self.status = l
                    .text(
                        "請確認目前圖層可用於這個步驟。",
                        "この手順に対応するレイヤーを選択してください。",
                        "Select a compatible layer for this step.",
                    )
                    .into();
            }
            return Ok(());
        }
        if id == "desk.guide.skip" {
            progress.next = self
                .flow
                .guide
                .suggested(self.work.doc())
                .map_or(0, |i| i + 1);
            progress.explicit = true;
            self.flow.guide.store(progress);
            return Ok(());
        }
        let visible = self.guide_visible();
        let g = &mut self.flow.guide;
        match id {
            "desk.guide.toggle" => {
                g.hide(doc_id, &self.session, visible);
                return Ok(());
            }
            "desk.guide.restart" => {
                progress.next = 0;
                progress.explicit = true;
                g.store(progress);
                g.hide(doc_id, &self.session, false);
                return Ok(());
            }
            "desk.guide.defaults" => {
                if kind == WorkflowKind::Comic {
                    g.comic_steps = [true; 6]
                } else {
                    g.steps = [true; 5];
                    g.values = true;
                    g.painting = [true; 3];
                }
                g.strength = Guide::default().strength;
                g.hide(doc_id, &self.session, false);
            }
            "desk.guide.strength" => {
                let Some(input) = dialogs::prompt(
                    h,
                    l,
                    l.text(
                        "修線強度（1–100%）",
                        "清書の強さ（1–100%）",
                        "Cleanup strength (1–100%)",
                    ),
                    &g.strength.to_string(),
                ) else {
                    return Ok(());
                };
                g.strength = input
                    .trim()
                    .parse::<u8>()
                    .ok()
                    .filter(|v| (1..=100).contains(v))
                    .ok_or_else(|| {
                        l.text(
                            "請輸入 1 到 100 的整數。",
                            "1～100 の整数を入力してください。",
                            "Enter an integer from 1 to 100.",
                        )
                        .to_string()
                    })?;
            }
            _ => {
                let mut mask = g.enabled(kind);
                if let Some(i) = OPTIONS.iter().take(mask.len()).position(|&key| id == key) {
                    if !mask[i] || mask.iter().filter(|&&v| v).count() > 1 {
                        mask[i] = !mask[i];
                        if kind == WorkflowKind::Comic {
                            g.comic_steps.copy_from_slice(&mask);
                        } else {
                            g.values = mask[0];
                            g.steps[..2].fill(mask[0]);
                            g.steps[2..].copy_from_slice(&mask[1..4]);
                            g.painting.copy_from_slice(&mask[4..]);
                        }
                    }
                }
            }
        }
        self.save_due = true;
        Ok(())
    }
    fn guide_scene(
        &mut self,
        scene: Scene,
        existing: bool,
        p: &mut Progress,
    ) -> Result<bool, String> {
        if existing {
            let Some(id) = p.scene else {
                return Ok(false);
            };
            let Some(f) = scene.figures.first() else {
                return Ok(false);
            };
            if self.work.doc().scene(id).is_some_and(|s| s.locks.pose) {
                return Ok(false);
            }
            Ok(self.work.doc().scene(id) == Some(&scene)
                || self.work.e.edit_scene(id, SceneEdit::Pose(0, f.pose)))
        } else {
            let d = self.work.doc();
            let blank = (d.layer_count() == 1
                && d.tile_count() == 0
                && d.current().kind == Kind::Paint
                && d.editable(d.active()))
            .then_some(d.current().id);
            let name = format!("3D · {}", scene.brief(self.work.lang()));
            let Some(id) = self.work.e.add_scene(&name, scene, 128) else {
                return Ok(false);
            };
            p.scene = Some(id);
            if blank.is_some() {
                p.draft = blank;
            }
            self.work.helpers = true;
            Ok(true)
        }
    }
    pub(crate) fn activate_photo_scene(&mut self,id:u32,blank:bool) {
        let mut progress=self.flow.guide.resolve(self.work.doc());
        progress.scene=Some(id);
        if self.work.doc().workflow()==WorkflowKind::Illustration{
            progress.next=1;progress.explicit=false;
            if self.work.doc().current().kind==Kind::Paint && blank {
                progress.draft=Some(self.work.doc().current().id);
            }
            self.flow.guide.store(progress);
            if self.guide_visible(){
                self.direct_select(id,"desk.guide.people");
                self.start_study_tray(id);
            }
        }
    }
    fn prepare_sketch(&mut self, p: &mut Progress, keep_brush: bool) -> bool {
        let d = self.work.doc();
        let known = p
            .draft
            .and_then(|id| d.find(id))
            .filter(|&i| d.editable(i) && d.flat_data(i).is_none());
        if let Some(i) = known {
            if !self.work.choose_layer(i) {
                return false;
            }
        } else if !(d.layer_count() == 1
            && d.tile_count() == 0
            && d.current().kind == Kind::Paint
            && d.editable(d.active()))
        {
            let name = self.work.lang().text("草稿", "ラフ", "Sketch");
            if !self.work.e.add_layer(name) {
                return false;
            }
        }
        p.draft = Some(self.work.doc().current().id);
        self.work.e.set_target(Target::Pixels);
        if !keep_brush
            || !self.work.tool.paints()
            || matches!(
                self.work.tool,
                Tool::Erase | Tool::Blur | Tool::Smudge | Tool::Glaze
            )
        {
            self.work.choose(Tool::Pencil);
        }
        true
    }
    fn guide_cleanup(&mut self) -> Result<bool, String> {
        let d = self.work.doc();
        if let Some(i) = d.cleanup_index(d.active()) {
            if !d.editable(i) || !self.work.choose_layer(i) {
                return Ok(false);
            }
            self.work.choose(Tool::Ink);
            return Ok(true);
        }
        if !self.work.prefs.assists || d.flat_data(d.active()).is_some() {
            return Ok(false);
        }
        self.work
            .action("cleanup.full", &self.flow.guide.strength.to_string())
    }
    fn guide_flats(&mut self) -> Result<bool, String> {
        let d = self.work.doc();
        let row = d.active();
        let source = d.cleanup_index(row).unwrap_or(row);
        let existing = if d.flat_data(row).is_some() {
            Some(row)
        } else {
            (0..d.layer_count())
                .find(|&i| d.flat_data(i).is_some() && d.flat_source(i) == Some(source))
        };
        if let Some(i) = existing {
            if !d.editable(i) || !self.work.choose_layer(i) {
                return Ok(false);
            }
            return self.work.action("flat.fill", "");
        }
        if source != row && !self.work.choose_layer(source) {
            return Ok(false);
        }
        self.work.action("flat.add", "")
    }
}
