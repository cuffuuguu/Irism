//! Illustration starts with a single, optional inline description. No work is
//! dispatched by layout, typing, a focus change, or painting a stroke.
use super::*;

use crate::pose_bridge::v5;
use irism_core::reference::{
    PreparedScene, Quality, SceneFrame,
};
use windows_sys::Win32::UI::{
    Controls::{EM_SETCUEBANNER, EM_SETLIMITTEXT},
    Shell::{DefSubclassProc, SetWindowSubclass},
};
const FIELD: i32 = 29780;
const EDITORS: [&str; 9] = [
    "desk.guide.compare",
    "desk.guide.ruler",
    "desk.guide.camera",
    "desk.guide.people",
    "desk.guide.clothing",
    "desk.guide.light",
    "desk.guide.import3d",
    "desk.guide.brushes",
    "desk.guide.details",
];
pub(super) fn editor_label(key: &str, l: Lang) -> Option<(&'static str, &'static str)> {
    Some(match key {
        "desk.guide.ruler" => (five(l,["透視尺","透视尺","定規","Ruler","투시자"]),five(l,["連動畫布鏡頭的透視線","联动画布镜头的透视线","キャンバスのカメラに定規を連動","Follow the canvas camera","캔버스 카메라에 투시자 연결"])),
        "desk.guide.brushes" => (five(l,["常用筆","常用笔","愛用","Brushes","단골 펜"]),stage_brushes::title(l)),
        "desk.guide.compare" => (
            five(
                l,
                ["構圖與明暗", "构图与明暗", "構図と明暗", "4 studies", "구도와 명암"],
            ),
            five(
                l,
                [
                    "比較四種構圖，保留手調姿勢。",
                    "比较四种构图，保留手动调整的姿势。",
                    "調整したポーズのまま構図を4案比較。",
                    "Compare composition and lighting with your pose edits.",
                    "수정한 포즈로 네 가지 구도를 비교합니다.",
                ],
            ),
        ),
        "desk.guide.clothing" => (
            five(l, ["衣著 ▾", "衣着 ▾", "衣装 ▾", "Clothes ▾", "의상 ▾"]),
            five(
                l,
                [
                    "換裝、匯入服裝或調整紙樣與布料。",
                    "换装、导入服装或调整纸样和布料。",
                    "着替え、衣装の読み込み、型紙や生地の調整。",
                    "Dress figures, load outfits and adjust fabric.",
                    "의상을 바꾸거나 불러오고 옷감을 조정합니다.",
                ],
            ),
        ),
        "desk.guide.import3d" => (
            five(l, ["匯入 3D", "导入 3D", "3D 読込", "Import 3D", "3D 가져오기"]),
            five(
                l,
                [
                    "將 OBJ 或 GLB 加入目前的參考層。",
                    "将 OBJ 或 GLB 添加到当前参考图层。",
                    "現在の参照レイヤーに OBJ または GLB を追加。",
                    "Add an OBJ or GLB to this reference layer.",
                    "현재 참조 레이어에 OBJ 또는 GLB를 추가합니다.",
                ],
            ),
        ),

        "desk.guide.camera" => (
            five(l, ["鏡頭", "镜头", "カメラ", "Camera", "카메라"]),
            five(
                l,
                [
                    "拖曳旋轉，空白鍵平移，Shift 縮放",
                    "拖动旋转，空格平移，Shift 调远近",
                    "ドラッグで回転、Space で移動、Shift でズーム",
                    "Drag to orbit · Space to pan · Shift to zoom",
                    "드래그 회전 · Space 이동 · Shift 확대",
                ],
            ),
        ),
        "desk.guide.people" => (
            five(l, ["人物", "人物", "人物", "Figures", "인물"]),
            five(
                l,
                [
                    "拖金點移動人物，藍點調關節，按住 Shift 改深度",
                    "拖金点移动人物，蓝点调关节，Shift 调深度",
                    "金色で人物を移動、水色で関節を調整。Shift で奥行き",
                    "Drag gold to move, blue to pose · Shift for depth",
                    "금색은 이동, 파란색은 관절 · Shift 깊이",
                ],
            ),
        ),
        "desk.guide.light" => (
            five(l, ["光源", "光源", "光源", "Light", "조명"]),
            five(
                l,
                [
                    "在畫布拖動光源，Shift 改深度",
                    "拖动光源，Shift 调深度",
                    "ドラッグで光源を移動、Shift で奥行き",
                    "Drag to move light · Shift for depth",
                    "드래그로 조명 이동 · Shift 깊이",
                ],
            ),
        ),
        "desk.guide.details" => (
            five(l, ["詳細", "详细", "詳細", "Details", "상세"]),
            five(
                l,
                [
                    "開啟 3D 參考視窗。",
                    "打开独立 3D 参考窗口。",
                    "3D 参照ウィンドウを開く。",
                    "Open the 3D reference window.",
                    "3D 참조 창을 엽니다.",
                ],
            ),
        ),
        "desk.guide.draw" => (
            five(
                l,
                [
                    "開始草稿",
                    "开始草稿",
                    "ラフを開始",
                    "Start sketch",
                    "스케치 시작",
                ],
            ),
            five(
                l,
                [
                    "保留 3D 參考，切回畫筆。",
                    "保留 3D 参考，切回画笔。",
                    "3D 参照を残してペンに戻る。",
                    "Keep the 3D reference and resume drawing.",
                    "3D 참조를 유지하고 그리기로 돌아갑니다.",
                ],
            ),
        ),
        _ => return None,
    })
}
pub(crate) const SEND: u32 = WM_APP + 174;
enum Output {
    New(String, PreparedScene, String, Vec<Vec<SceneEdit>>),
    Adjust(SceneFrame),
}
type Page = (u128, usize, PathBuf);
struct Request {
    page: Page,
    handle: thread::JoinHandle<Result<Output, String>>,
    text: String,
    new_scene: bool,
}
#[derive(Default)]
pub(super) struct Input {
    pending: Option<Request>,
    field: Option<(Page, bool)>,
    retry: Option<(Page, bool, String)>,
}
fn render(doc: Snapshot, text: &str, target: Option<u32>, l: Lang) -> Result<Output, String> {
    let failure = l.text(
        "無法套用參考，請檢查圖層與鎖定。",
        "参照レイヤーのロックを確認してください。",
        "Check the reference layer and locks.",
    );
    if let Some(id) = target {
        let original = doc.scene(id).ok_or(failure)?;
        let edits=v5::revise(original,text,l)?;
        return doc
            .prepare_scene_edits(id, &edits, Quality::Fine)
            .map(Output::Adjust)
            .ok_or_else(|| failure.into());
    }
    let mut plan=v5::parse(text).map_err(|issue|issue.message(l))?;
    let (result, alternatives)=v5::propose(text,&mut plan,l);
    let notes=if plan.default_pose && !result.is_empty(){result}else{format!("{result}  {}",plan.notes(l))};
    let mut scene=plan.scenes.into_iter().next().ok_or(failure)?;
    scene.begin_character_study();
    scene.fit_new_study([doc.width(),doc.height()]);
    let title = format!("3D · {}", scene.brief(l));
    Ok(Output::New(
        title,
        doc.prepare_new_scene(scene).ok_or(failure)?,
        notes,
        alternatives,
    ))
}
unsafe extern "system" fn field_proc(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match m {
        WM_IME_STARTCOMPOSITION => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 1);
        }
        WM_IME_ENDCOMPOSITION => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
        }
        WM_KEYDOWN
            if GetWindowLongPtrW(h, GWLP_USERDATA) == 0
                && matches!(w as u16, VK_RETURN | VK_ESCAPE) =>
        {
            if l & (1 << 30) == 0 {
                let code = if w == VK_RETURN as usize && pressed(VK_CONTROL) && pressed(VK_SHIFT) {
                    VK_BACK as usize
                } else {
                    w
                };
                PostMessageW(GetParent(h), SEND, code, h as isize);
            }
            return 0;
        }
        WM_CHAR if matches!(w, 13 | 27) && GetWindowLongPtrW(h, GWLP_USERDATA) == 0 => return 0,
        WM_NCDESTROY => {
            let font = SendMessageW(h, WM_GETFONT, 0, 0);
            let result = DefSubclassProc(h, m, w, l);
            if font != 0 {
                DeleteObject(font as _);
            }
            return result;
        }
        _ => {}
    }
    DefSubclassProc(h, m, w, l)
}
pub(crate) unsafe fn color(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if m != WM_CTLCOLOREDIT || GetDlgItem(h, FIELD) != l as HWND {
        return None;
    }
    let dc = w as HDC;
    SetTextColor(dc, 0xf4efe9);
    SetBkColor(dc, 0x383331);
    SetDCBrushColor(dc, 0x383331);
    Some(GetStockObject(DC_BRUSH) as LRESULT)
}
impl App {
    fn narrative_page(&self) -> Page {
        let d = self.work.doc();
        (d.id(), d.page_index(), self.session.clone())
    }
    fn narrative_active(&self) -> bool {
        self.work.doc().workflow() == WorkflowKind::Illustration
            && self.guide_visible()
            && self.guide_height() > 0
            && self.coach.is_none()
            && self.liquify.is_none()
            && self.transform_ui.is_none()
    }
    pub(super) fn narrative_hint(&self) -> &'static str {
        self.narrative_cue(self.flow.guide.resolve(self.work.doc()).scene.is_some())
    }
    fn narrative_cue(&self, edit: bool) -> &'static str {
        let l = self.work.lang();
        if edit {
            five(
                l,
                [
                    "描述調整內容",
                    "描述调整内容",
                    "変更内容を入力",
                    "Describe a change",
                    "변경 내용 입력",
                ],
            )
        } else {
            five(
                l,
                [
                    "描述場景、人物與光線",
                    "描述场景、人物与光线",
                    "場面・人物・光を入力",
                    "Describe the scene, figures and light",
                    "장면, 인물, 조명 입력",
                ],
            )
        }
    }
    fn next_action(&self) -> usize {
        let guide = &self.flow.guide;
        let i = guide.suggested(self.work.doc()).unwrap_or(0);
        if i == 0 && !self.work.prefs.assists {
            1
        } else {
            i
        }
    }
    pub(super) fn narrative_elements(&self, area: RECT) -> Vec<Element> {
        let y = area.top + 4;
        let action = self.next_action();
        let width = (area.right - area.left - 60).clamp(100, 244);
        let boundary = area.right - 56 - (width.min((area.right - area.left) / 3));
        let mut items = vec![
            (
                rect(area.left, y, boundary - area.left - 31, 25),
                Click::Cmd(ILLUSTRATION[0]),
            ),
            (
                rect(boundary, y, area.right - 57 - boundary, 25),
                Click::Cmd(if self.direct_mode().is_some() {
                    "desk.guide.draw"
                } else {
                    ILLUSTRATION[action]
                }),
            ),
            (
                rect(boundary - 28, y, 25, 25),
                Click::Cmd("desk.guide.back"),
            ),
            (rect(area.right - 53, y, 25, 25), Click::Menu("guide")),
            (
                rect(area.right - 26, y, 25, 25),
                Click::Cmd("desk.guide.toggle"),
            ),
        ];
        if let Some(lane) = self.ink_lane() && area.bottom - area.top > 40 {
            self.ink_elements(lane, area, &mut items);
        } else if area.bottom - area.top > 40 {
            let total = (area.right - area.left).min(680);
            for (i, k) in EDITORS.iter().enumerate() {
                let weights = [0, 17, 27, 38, 49, 62, 73, 87, 99, 110];
                let left = total * weights[i] / 110;
                let right = total * weights[i + 1] / 110;
                items.push((
                    rect(area.left + left, y + 31, right - left - 3, 25),
                    Click::Cmd(k),
                ));
            }
        }
        self.study_tray_controls(area,&mut items);
        items
    }
    pub(super) unsafe fn paint_narrative(&self, dc: HDC) {
        let dark = self.painter();
        let l = self.work.lang();
        let n = self.next_action();
        let text = if dark { 0xe3e6ee } else { 0x253243 };
        let job = self.flow.guide.narrative.pending.is_some();
        let mode = self.direct_mode();
        let area = self.guide_area();
        if area.right - area.left > 830
            && let Some(k) = mode
            && let Some((_, tip)) = editor_label(k, l)
        {
            paint::label(
                dc,
                rect(
                    area.left + 699,
                    area.top + 34,
                    area.right - area.left - 704,
                    25,
                ),
                tip,
                text,
                12,
                false,
                false,
            );
        }
        for (i, (r, action)) in self.guide_elements().into_iter().enumerate() {
            let over = self.hover.is_some_and(|(x, y)| hit(r, x, y));
            let width = r.right - r.left;
            if i >= 5
                && let Click::Cmd(key) = action
            {
                if key.starts_with("desk.guide.shot."){
                    self.paint_shot(dc,r,key,over);
                    continue;
                }
                if key.starts_with("desk.guide.quick.") {
                    self.paint_ink_action(dc, r, key, over);
                    continue;
                }
                let active = mode == Some(key);
                let name = if key == "desk.guide.import3d" && width < 46 {
                    "+3D"
                } else if key == "desk.guide.import3d" && width < 63 {
                    five(l, ["匯入3D", "导入3D", "3D読込", "+3D", "3D 추가"])
                } else {
                    editor_label(key, l).unwrap().0
                };
                let bg = match (active, over, dark) {
                    (true, _, _) => 0x356483,
                    (_, true, true) => 0x555b65,
                    (_, true, false) => 0xc9e0f4,
                    (_, _, true) => 0x40444a,
                    _ => 0xe4ecf4,
                };
                paint::boxy(dc, r, bg, 4);
                paint::label(
                    dc,
                    r,
                    name,
                    if active { 0xffffff } else { text },
                    if width < 58 { 11 } else { 13 },
                    active,
                    true,
                );
                continue;
            }
            let title = match i {
                0 if job => five(
                    l,
                    ["準備參考中…", "正在准备参考…", "参照を準備中…", "Preparing reference…", "참조 준비 중…"],
                ).into(),
                0 if !self.work.prefs.assists => l
                    .text("直接起稿", "そのまま描き始める", "Start drawing")
                    .to_string(),
                0 if width < 220 => l.text("描述畫面  ↵", "場面を入力  ↵", "Describe  ↵").into(),
                0 => format!("  {}    ↵", self.narrative_hint()),
                1 if mode.is_some() => editor_label("desk.guide.draw", l).unwrap().0.into(),
                1 => {
                    let name = Guide::name(ILLUSTRATION[n], l);
                    if width >= 130 && n > 0 {
                        format!("{name}    Ctrl+Enter")
                    } else if width >= 94 && n == 0 {
                        format!("{name}    Enter")
                    } else {
                        name.into()
                    }
                }
                2 => "‹".into(),
                3 => "⋯".into(),
                _ => "×".into(),
            };
            let bg = match (over, dark, i) {
                (true, true, _) => 0x4a5d70,
                (true, false, _) => 0xd3e8f7,
                (_, true, 0) => 0x27292d,
                (_, false, 0) => 0xffffff,
                (_, true, 1) => 0x36444f,
                (_, false, 1) => 0xdbeaf2,
                (_, true, _) => 0x313336,
                _ => 0xe7eaf0,
            };
            paint::boxy(dc, r, bg, 4);
            paint::label(
                dc,
                r,
                &title,
                if i == 2 && self.flow.guide.previous(self.work.doc()).is_none() {
                    0x747980
                } else if i == 1 && dark {
                    0x96e0e8
                } else {
                    text
                },
                if i == 2 { 21 } else { 13 },
                i == 1,
                i != 0,
            );
        }
    }
    pub(super) fn guide_painting(&mut self, stage: usize, p: &mut Progress) -> bool {
        let d = self.work.doc();
        if let Some(row) = p.painting[stage]
            .and_then(|id| d.find(id))
            .filter(|&row| d.info(row).is_some_and(|v| v.kind == Kind::Paint))
        {
            if !d.editable(row) || !self.work.choose_layer(row) {
                return false;
            }
        } else {
            let name = Guide::name(ILLUSTRATION[stage + 4], self.work.lang());
            if !self.work.e.add_layer(name) {
                return false;
            }
            p.painting[stage] = Some(self.work.doc().current().id);
        }
        self.work.e.set_target(Target::Pixels);
        if !Tool::BRUSHES.contains(&self.work.tool) || self.work.tool == Tool::Erase {
            self.work.choose(Tool::Ink);
        }
        true
    }
    pub(crate) unsafe fn narrative_key(&mut self, h: HWND) -> bool {
        if pressed(VK_CONTROL) && pressed(VK_SHIFT) && self.guide_visible() && !self.focus {
            self.invoke(h, "desk.guide.back");
            return true;
        }
        if !self.narrative_active() || self.work.busy() || self.work.e.quick_mask() {
            return false;
        }
        if pressed(VK_CONTROL) && self.direct_mode().is_some() {
            self.invoke(h, "desk.guide.draw");
        } else if pressed(VK_CONTROL) {
            self.invoke(h, ILLUSTRATION[self.next_action()]);
        } else {
            self.begin_narrative(h, pressed(VK_SHIFT));
        }
        true
    }
    pub(crate) unsafe fn begin_narrative(&mut self, h: HWND, new_scene: bool) {
        if h.is_null()
            || !self.narrative_active()
            || !self.work.prefs.assists
            || self.flow.guide.narrative.pending.is_some()
        {
            return;
        }
        if let Some((r, _)) = self.guide_elements().first() {
            let existing = GetDlgItem(h, FIELD);
            if !existing.is_null() {
                SetFocus(existing);
                return;
            }
            let page = self.narrative_page();
            let edit = !new_scene && self.flow.guide.resolve(self.work.doc()).scene.is_some();
            let retry = self
                .flow
                .guide
                .narrative
                .retry
                .as_ref()
                .filter(|(p, new, _)| *p == page && *new == new_scene)
                .map_or("", |(_, _, text)| text.as_str());
            let px = |x: i32| x * self.dpi / 96;
            let field = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                wide(retry).as_ptr(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                px(r.left + 4),
                px(r.top + 3),
                px(r.right - r.left - 8),
                px(20),
                h,
                FIELD as _,
                GetModuleHandleW(null_mut()),
                null_mut(),
            );
            if field.is_null() {
                return;
            }
            if SetWindowSubclass(field, Some(field_proc), 1, 0) == 0 {
                DestroyWindow(field);
                return;
            }
            let font = CreateFontW(
                -px(14),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET as _,
                0,
                0,
                CLEARTYPE_QUALITY as _,
                0,
                wide("Segoe UI").as_ptr(),
            );
            SendMessageW(field, WM_SETFONT, font as _, 1);
            SendMessageW(field, EM_SETLIMITTEXT, 2048, 0);
            SendMessageW(
                field,
                EM_SETCUEBANNER,
                1,
                wide(self.narrative_cue(edit)).as_ptr() as _,
            );
            self.flow.guide.narrative.field = Some((page, new_scene));
            SetFocus(field);
        }
    }

    pub(crate) unsafe fn end_narrative(&mut self, h: HWND, submit: bool) {
        let Some((page, new_scene)) = self.flow.guide.narrative.field.take() else {
            return;
        };
        let field = GetDlgItem(h, FIELD);
        if field.is_null() {
            return;
        }
        let mut buf = [0u16; 2049];
        let n = GetWindowTextW(field, buf.as_mut_ptr(), 2049) as usize;
        let text = String::from_utf16_lossy(&buf[..n]).trim().to_owned();
        if GetFocus() == field {
            SetFocus(h);
        }
        DestroyWindow(field);
        self.flow.guide.narrative.retry = None;
        if text.is_empty() || page != self.narrative_page() {
            return;
        }
        if !submit {
            self.flow.guide.narrative.retry = Some((page, new_scene, text));
            return;
        }
        if !new_scene
            && matches!(
                text.trim_matches(|c: char| c.is_whitespace() || "。！？!?".contains(c)),
                "比較構圖"
                    | "多看幾個構圖"
                    | "換一組鏡頭"
                    | "再來一組"
                    | "比较构图"
                    | "構図比較"
                    | "別の視点"
                    | "compare views"
                    | "구도 비교"
            )
            && self.flow.guide.resolve(self.work.doc()).scene.is_some()
        {
            self.invoke(h, "desk.guide.compare");
            return;
        }
        self.start_narrative(text, new_scene);
    }
    fn start_narrative(&mut self, text: String, new_scene: bool) {
        if !self.narrative_active()
            || !self.work.prefs.assists
            || self.work.busy()
            || self.flow.guide.narrative.pending.is_some()
        {
            return;
        }
        let page = self.narrative_page();
        let doc = self.work.doc().clone();
        let target = if new_scene {
            None
        } else {
            self.flow.guide.resolve(&doc).scene
        };
        let l = self.work.lang();
        let prompt = text.clone();
        match thread::Builder::new()
            .name("irism-composition".into())
            .spawn(move || render(doc, &prompt, target, l))
        {
            Ok(handle) => {
                self.flow.guide.narrative.pending = Some(Request {
                    page,
                    handle,
                    text,
                    new_scene,
                })
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    pub(crate) fn poll_narrative(&mut self) -> bool {
        let refreshed=self.poll_study_tray();
        let n = &mut self.flow.guide.narrative;
        let Some(job) = n.pending.as_ref() else {
            return refreshed;
        };
        if !job.handle.is_finished()
            || self.drag != Drag::Idle
            || self.work.busy()
            || self.work.e.quick_mask()
            || self.transform_ui.is_some()
            || self.liquify.is_some()
            || self.coach.is_some()
        {
            return false;
        }
        let Request {
            page,
            handle,
            text,
            new_scene,
        } = n.pending.take().unwrap();
        let result = handle.join();
        if page != self.narrative_page()
            || !self.guide_visible()
            || !self.work.prefs.assists
            || self.work.doc().workflow() != WorkflowKind::Illustration
        {
            return true;
        }
        let l = self.work.lang();
        let mut info = String::new();
        let mut progress = self.flow.guide.resolve(self.work.doc());
        let blank =
            self.work.doc().tile_count() == 0 && self.work.doc().current().kind == Kind::Paint;
        let mut added = false;
        let mut poses=vec![];
        let ok = match result {
            Ok(Ok(Output::New(title, scene, notes,alternatives))) => {
                poses=alternatives;
                info = notes;
                if let Some(id) = self.work.e.commit_new_scene(&title, scene, if blank{205}else{128}) {
                    added = true;
                    progress.scene = Some(id);
                    true
                } else {
                    false
                }
            }
            Ok(Ok(Output::Adjust(change))) => self.work.e.commit_scene(change),
            Ok(Err(e)) => {
                info = e;
                false
            }
            Err(_) => false,
        };
        if ok {
            if progress.draft.is_none() && blank {
                progress.draft = Some(self.work.doc().current().id);
            }
            if added
                && (blank || self.direct_mode().is_some())
                && let Some(id) = progress.scene
            {
                self.direct_select(id, "desk.guide.camera");
            }
            progress.explicit = false;
            progress.next = progress.next.max(1);
            let scene_id=progress.scene;
            self.flow.guide.store(progress);
            if let Some(id)=scene_id {
                self.start_study_tray_with(id,poses);
            }
            self.work.helpers = true;
            self.modified();
            self.status = l
                .text(
                    "3D 參考已就緒，Enter 微調",
                    "3D 参照を追加しました。Enter で微調整",
                    "3D reference ready. Enter to refine.",
                )
                .into();
            if !info.trim().is_empty() {
                self.status = format!("{}  ·  {}", info, self.status);
            }
        } else {
            self.flow.guide.narrative.retry = Some((page, new_scene, text));
            self.status = if !info.is_empty() {
                info
            } else {
                l.text(
                    "稿件已變更，請重新送出描述。",
                    "原稿が変更されました。再入力してください。",
                    "Document changed. Resubmit your description.",
                )
                .into()
            };
        }
        true
    }
    pub(crate) fn cancel_narrative(&mut self) -> bool {
        if let Some(job) = self.flow.guide.narrative.pending.as_ref() {
            if job.page == self.narrative_page() {
                self.flow.guide.narrative.pending = None;
                self.status.clear();
                return true;
            }
        }
        false
    }
}
