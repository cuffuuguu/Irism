//! Illustration starts with a single, optional inline description. No work is
//! dispatched by layout, typing, a focus change, or painting a stroke.
use super::*;
use crate::pose_bridge::v5;

use irism_core::reference::{PreparedScene, Quality, SceneFrame};
use windows_sys::Win32::UI::{
    Controls::{EM_SETCUEBANNER, EM_SETLIMITTEXT},
    Shell::{DefSubclassProc, SetWindowSubclass},
};
const FIELD: i32 = 29780;
const FIELD_ACTION: &str = "desk.guide.compose";
const ADJUST: &str = "desk.guide.adjust";
const REGENERATE: &str = "desk.guide.regenerate";
const TOGGLE: &str = "desk.guide.toggle";
const PICKS: [&str; 4] = [
    "desk.guide.pick.0",
    "desk.guide.pick.1",
    "desk.guide.pick.2",
    "desk.guide.pick.3",
];
const DISMISS: &str = "desk.guide.pick.hide";
pub(super) fn editor_label(key: &str, l: Lang) -> Option<(&'static str, &'static str)> {
    Some(match key {
        FIELD_ACTION => (
            five(
                l,
                [
                    "構圖描述",
                    "构图描述",
                    "構図の入力",
                    "Describe",
                    "구도 설명",
                ],
            ),
            five(
                l,
                [
                    "輸入後選擇調整目前人偶或重新生成。",
                    "输入后选择调整当前人偶或重新生成。",
                    "入力後、今の人形を調整するか、新しい案を作るか選びます。",
                    "Describe a change or a new scene, then choose an action.",
                    "입력한 후 현재 인형을 수정하거나 새 구도를 만드세요.",
                ],
            ),
        ),
        ADJUST => (
            five(
                l,
                [
                    "調整目前",
                    "调整当前",
                    "現在の人形を調整",
                    "Adjust current",
                    "현재 인형 조정",
                ],
            ),
            five(
                l,
                [
                    "只調整目前人偶。請先選擇 3D 人偶。",
                    "仅调整当前人偶。请先选择 3D 人偶。",
                    "選択中の3D人形をもとに変更します。",
                    "Adjust the active figure. Select a 3D figure first.",
                    "먼저 3D 인형을 선택하세요. 현재 인형만 조정합니다.",
                ],
            ),
        ),
        REGENERATE => (
            five(
                l,
                [
                    "重新生成",
                    "重新生成",
                    "新しく生成",
                    "Regenerate",
                    "새로 생성",
                ],
            ),
            five(
                l,
                [
                    "從描述重新設計構圖，點選候選才加入畫布。",
                    "按描述重新设计构图，点击候选才加入画布。",
                    "入力文から新しい案を作ります。選んだ案だけを追加します。",
                    "Start fresh from the description. Choose a proposal to insert it.",
                    "설명으로 새 구도를 만들고 선택한 안만 추가합니다.",
                ],
            ),
        ),
        TOGGLE => (
            five(
                l,
                [
                    "構圖工具",
                    "构图工具",
                    "構図ツール",
                    "Composition tools",
                    "구도 도구",
                ],
            ),
            five(
                l,
                [
                    "展開或收合構圖工具",
                    "展开或收起构图工具",
                    "構図ツールを展開・折りたたみ",
                    "Show or hide composition tools",
                    "구도 도구 펼치기 또는 접기",
                ],
            ),
        ),
        "desk.guide.rig" => (
            five(
                l,
                [
                    "＋ 3D 人偶",
                    "＋ 3D 人偶",
                    "＋ 3D人形",
                    "＋ 3D figure",
                    "＋ 3D 인형",
                ],
            ),
            five(
                l,
                [
                    "直接在畫布上擺姿勢",
                    "直接在画布上摆姿势",
                    "キャンバス上でポーズをつけます",
                    "Pose a figure on the canvas",
                    "캔버스에서 포즈 조정",
                ],
            ),
        ),
        "desk.guide.rig_edit" => (
            five(
                l,
                [
                    "編輯人偶",
                    "编辑人偶",
                    "人形を編集",
                    "Edit figure",
                    "인형 편집",
                ],
            ),
            five(
                l,
                [
                    "調整目前 3D 人偶的關節",
                    "调整当前 3D 人偶的关节",
                    "現在の3D人形の関節を調整",
                    "Move the joints of the active figure",
                    "현재 인형의 관절 조정",
                ],
            ),
        ),
        "photo.pose" => (
            five(
                l,
                [
                    "照片姿勢",
                    "照片姿势",
                    "写真からポーズ",
                    "Photo pose",
                    "사진 포즈",
                ],
            ),
            five(
                l,
                [
                    "從照片讀取骨架",
                    "从照片读取骨架",
                    "写真からポーズを読み取ります",
                    "Match the pose in a photo",
                    "사진에서 포즈를 읽습니다",
                ],
            ),
        ),
        "values.study" => (
            five(
                l,
                [
                    "明暗小稿",
                    "明暗小稿",
                    "明暗ラフ",
                    "Value studies",
                    "명암 스케치",
                ],
            ),
            five(
                l,
                [
                    "從空白或畫稿比較明暗",
                    "从空白或画稿比较明暗",
                    "白紙や作画中の絵から明暗を比較",
                    "Compare values on a blank page or your artwork",
                    "빈 화면이나 원고에서 명암 비교",
                ],
            ),
        ),
        "desk.guide.images" => (
            five(
                l,
                [
                    "參考圖片",
                    "参考图片",
                    "資料画像",
                    "Reference",
                    "참고 이미지",
                ],
            ),
            five(
                l,
                [
                    "開啟參考圖片",
                    "打开参考图片",
                    "資料画像を開く",
                    "Open a reference image",
                    "참고 이미지 열기",
                ],
            ),
        ),
        DISMISS => (
            five(
                l,
                [
                    "放棄候選",
                    "放弃候选",
                    "候補を閉じる",
                    "Dismiss proposals",
                    "후보 닫기",
                ],
            ),
            five(
                l,
                [
                    "不變更畫稿",
                    "不更改画稿",
                    "原稿を変更しません",
                    "Keep the drawing untouched",
                    "원고 유지",
                ],
            ),
        ),
        k if PICKS.contains(&k) => (
            five(
                l,
                [
                    "套用此案",
                    "应用此方案",
                    "この案を使う",
                    "Use proposal",
                    "이 구도 사용",
                ],
            ),
            five(
                l,
                [
                    "加入新的 3D 參考層，保留原稿",
                    "添加新的 3D 参考层并保留原稿",
                    "新しい3D参照レイヤーを追加します",
                    "Add a new reference layer and preserve the original",
                    "기존 원고를 유지하고 새 3D 참조 레이어 추가",
                ],
            ),
        ),
        "desk.guide.ruler" => (
            five(l, ["透視尺", "透视尺", "定規", "Ruler", "투시자"]),
            five(
                l,
                [
                    "連動畫布鏡頭的透視線",
                    "联动画布镜头的透视线",
                    "キャンバスのカメラに定規を連動",
                    "Follow the canvas camera",
                    "캔버스 카메라에 투시자 연결",
                ],
            ),
        ),
        "desk.guide.compare" => (
            five(
                l,
                [
                    "構圖與明暗",
                    "构图与明暗",
                    "構図と明暗",
                    "4 studies",
                    "구도와 명암",
                ],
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
            five(
                l,
                ["匯入 3D", "导入 3D", "3D 読込", "Import 3D", "3D 가져오기"],
            ),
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
struct Proposal {
    scene: Scene,
    // The native DIB is kept with its source scene, never with the artist's pixels.
    preview: Vec<u8>,
}
struct Preview {
    gate: [usize; 2],
    size: [usize; 2],
    choices: Vec<Proposal>,
    notes: String,
    poses: Vec<Vec<SceneEdit>>,
}
enum Output {
    Preview(Preview),
    New(String, PreparedScene, String, Vec<Vec<SceneEdit>>),
    Adjust(SceneFrame),
}
type Page = (u128, usize, PathBuf);
struct Request {
    page: Page,
    handle: thread::JoinHandle<Result<Output, String>>,
    text: String,
    new_scene: bool,
    generation: u64,
    target: Option<u32>,
}
#[derive(Default)]
pub(super) struct Input {
    pending: Option<Request>,
    preview: Option<(Page, u64, Preview)>,
    field: Option<(Page, bool)>,
    retry: Option<(Page, bool, String)>,
    round: u32,
}
fn render(
    doc: Snapshot,
    text: &str,
    target: Option<u32>,
    l: Lang,
    round: u32,
) -> Result<Output, String> {
    let failure = five(
        l,
        [
            "無法套用參考，請檢查圖層與鎖定。",
            "无法应用参考，请检查图层与锁定。",
            "参照レイヤーのロックを確認してください。",
            "Check the reference layer and locks.",
            "참조 레이어와 잠금을 확인하세요.",
        ],
    );
    if let Some(id) = target {
        let original = doc.scene(id).ok_or(failure)?;
        let edits = v5::revise(original, text, l)?;
        return doc
            .prepare_scene_edits(id, &edits, Quality::Fine)
            .map(Output::Adjust)
            .ok_or_else(|| failure.into());
    }
    // Build a separate, capped-size model document. The user's layers are
    // neither inputs to the sampler nor destinations for the candidate tray.
    let gate = [doc.width(), doc.height()];
    drop(doc);
    let mut plan = v5::parse(text).map_err(|issue| issue.message(l))?;
    let (result, poses) = v5::propose_round(text, &mut plan, l, round);
    let notes = if plan.default_pose && !result.is_empty() {
        result
    } else {
        format!("{result}  {}", plan.notes(l))
    };
    let mut scene = plan.scenes.into_iter().next().ok_or(failure)?;
    scene.begin_character_study();
    scene.fit_new_study(gate);
    let side = gate[0].max(gate[1]);
    let [w, h] = gate.map(|n| ((n * 480 + side / 2) / side).clamp(1, 480));
    let mut scratch = Engine::new(w, h, 1).ok_or(failure)?;
    let id = scratch.add_scene("3D", scene.clone(), 255).ok_or(failure)?;
    let mut sheet = studies::narrative_preview(scratch.doc(), id, &poses).ok_or(failure)?;
    let size = sheet.size();
    let mut choices = Vec::with_capacity(4);
    for i in 0..sheet.count().min(4) {
        let mut preview = sheet.card(i).original().to_vec();
        for px in preview.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        let selected = if i == 0 {
            scene.clone()
        } else {
            if !sheet.switch_view(&mut scratch, i) {
                continue;
            }
            scratch.doc().scene(id).ok_or(failure)?.clone()
        };
        choices.push(Proposal {
            scene: selected,
            preview,
        });
    }
    if choices.is_empty() {
        return Err(failure.into());
    }
    Ok(Output::Preview(Preview {
        gate,
        size,
        choices,
        notes,
        poses,
    }))
}

fn no_figure(l: Lang) -> &'static str {
    five(
        l,
        [
            "請先選取可編輯的 3D 人偶。",
            "请先选中可编辑的 3D 人偶。",
            "編集可能な3D人形を選んでください。",
            "Select an editable 3D figure first.",
            "편집할 3D 인형을 먼저 선택하세요.",
        ],
    )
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
        self.guide_visible()
            && self.guide_height() > 0
            && self.coach.is_none()
            && self.liquify.is_none()
            && self.transform_ui.is_none()
    }
    pub(super) fn narrative_hint(&self) -> &'static str {
        self.narrative_cue(self.can_adjust_narrative())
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
    fn narrative_text(&self) -> Option<&str> {
        self.flow
            .guide
            .narrative
            .retry
            .as_ref()
            .filter(|(page, _, _)| *page == self.narrative_page())
            .map(|(_, _, text)| text.as_str())
    }
    pub(crate) fn narrative_previews(&self) -> bool {
        self.flow
            .guide
            .narrative
            .preview
            .as_ref()
            .is_some_and(|(page, epoch, preview)| {
                *page == self.narrative_page()
                    && *epoch == self.inline_generation()
                    && preview.gate == [self.work.doc().width(), self.work.doc().height()]
            })
    }
    fn editing_ref(&self) -> Option<u32> {
        let d = self.work.doc();
        let id = self.flow.guide.resolve(d).scene?;
        let selected = d.current().id == id || self.direct_mode().is_some();
        if !selected
            && (0..d.layer_count())
                .filter(|&i| {
                    d.info(i).is_some_and(|layer| layer.kind == Kind::Scene) && d.visible(i)
                })
                .take(2)
                .count()
                != 1
        {
            return None;
        }
        let i = d.find(id)?;
        (d.visible(i) && d.editable(i)).then_some(id)
    }
    pub(crate) fn can_adjust_narrative(&self) -> bool {
        self.inline_active() || self.editing_ref().is_some()
    }
    pub(super) fn narrative_elements(&self, area: RECT) -> Vec<Element> {
        let y = area.top + 4;
        let w = area.right - area.left;
        if w < 174 {
            return vec![];
        }
        let mut items = Vec::new();
        let guide = &self.flow.guide;
        let mut right = area.right;
        let mut take = |width: i32| {
            right -= width;
            rect(right, y, width - 2, 25)
        };
        let icon = if w < 345 { 24 } else { 28 };
        let close = take(icon);
        let menu = take(icon);
        let editing = self.inline_active() || self.direct_mode().is_some();
        let draw = editing.then(|| take((w / 7).clamp(24, 110)));
        if self.work.prefs.assists {
            let action_width = (w / 5).clamp(24, 111);
            let regen = take(action_width);
            let adjust = take(action_width);
            items.push((
                rect(area.left, y, adjust.left - area.left - 2, 25),
                Click::Cmd(FIELD_ACTION),
            ));
            items.push((adjust, Click::Cmd(ADJUST)));
            items.push((regen, Click::Cmd(REGENERATE)));
        }
        if let Some(draw) = draw {
            items.push((draw, Click::Cmd("desk.guide.draw")));
        }
        items.push((menu, Click::Menu("guide")));
        items.push((close, Click::Cmd(TOGGLE)));
        let has_scene = guide.resolve(self.work.doc()).scene.is_some();
        let mut tools = vec!["desk.guide.rig"];
        if has_scene {
            tools.push("desk.guide.rig_edit");
        }
        if self.work.prefs.assists {
            tools.extend(["photo.pose", "values.study"]);
        }
        tools.push("desk.guide.images");
        if has_scene {
            tools.push("desk.guide.import3d");
        }
        if has_scene && w >= 600 {
            tools.push("desk.guide.compare");
        }
        if has_scene && w >= 760 {
            tools.extend([
                "desk.guide.ruler",
                "desk.guide.clothing",
                "desk.guide.details",
            ]);
        }
        if has_scene && w >= 1100 {
            tools.extend(["desk.guide.people", "desk.guide.camera", "desk.guide.light"]);
        }
        let n = tools.len() as i32;
        let width = w.min(n * 124);
        for (i, k) in tools.into_iter().enumerate() {
            let a = i as i32 * width / n;
            let b = (i as i32 + 1) * width / n;
            items.push((rect(area.left + a, y + 31, b - a - 2, 25), Click::Cmd(k)));
        }
        if self.narrative_previews() {
            if area.bottom - area.top > 95 {
                let height = area.bottom - area.top - 70;
                let all = (w - 27).min(1128);
                let offset = area.left + (w - 27 - all) / 2;
                for (i, &key) in PICKS
                    .iter()
                    .take(
                        self.flow
                            .guide
                            .narrative
                            .preview
                            .as_ref()
                            .unwrap()
                            .2
                            .choices
                            .len(),
                    )
                    .enumerate()
                {
                    items.push((
                        rect(
                            offset + i as i32 * all / 4,
                            area.top + 65,
                            all / 4 - 3,
                            height,
                        ),
                        Click::Cmd(key),
                    ));
                }
                items.push((
                    rect(offset + all, area.top + 65, 25, 25),
                    Click::Cmd(DISMISS),
                ));
            }
        } else {
            self.study_tray_controls(area, &mut items);
        }
        items
    }
    fn tool_caption(&self, key: &str, width: i32) -> &'static str {
        let l = self.work.lang();
        if matches!(key, ADJUST | REGENERATE) && width < 43 {
            return if key == ADJUST { "✎" } else { "↻" };
        }
        let name = editor_label(key, l).map_or("", |p| p.0);
        let used: i32 = name
            .chars()
            .map(|c| if c.is_ascii() { 7 } else { 13 })
            .sum();
        if used + 4 <= width {
            return name;
        }
        if width < 42 {
            return match key {
                "desk.guide.rig" => "+3D",
                "desk.guide.rig_edit" => "3D",
                "photo.pose" => "◎",
                "values.study" => "◩",
                "desk.guide.images" => "▧",
                "desk.guide.import3d" => "↥",
                _ => "⋯",
            };
        }
        match key {
            REGENERATE => five(l, ["重生", "重生", "再生成", "New", "새로"]),
            ADJUST => five(l, ["調整", "调整", "調整", "Edit", "조정"]),
            "desk.guide.rig" => "+ 3D",
            "desk.guide.rig_edit" => five(l, ["人偶", "人偶", "人形", "Edit", "편집"]),
            "photo.pose" => five(l, ["照片", "照片", "写真", "Photo", "사진"]),
            "values.study" => five(l, ["明暗", "明暗", "明暗", "Value", "명암"]),
            "desk.guide.images" => five(l, ["圖片", "图片", "資料", "Refs", "자료"]),
            "desk.guide.import3d" => five(l, ["匯入", "导入", "読込", "Load", "추가"]),
            "desk.guide.compare" => five(l, ["比較", "比较", "比較", "Views", "비교"]),
            _ => name,
        }
    }
    pub(super) unsafe fn paint_narrative(&self, dc: HDC) {
        let l = self.work.lang();
        let dark = self.painter();
        let job = self.flow.guide.narrative.pending.is_some();
        let mode = self.direct_mode();
        for (r, action) in self.guide_elements() {
            let over = self.hover.is_some_and(|(x, y)| hit(r, x, y));
            let width = r.right - r.left;
            let key = match action {
                Click::Cmd(k) => k,
                _ => "",
            };
            if key.starts_with("desk.guide.pick.") {
                self.paint_candidate(dc, r, key, over);
                continue;
            }
            if key.starts_with("desk.guide.shot.") {
                self.paint_shot(dc, r, key, over);
                continue;
            }
            let active =
                mode == Some(key) || (self.inline_active() && key == "desk.guide.rig_edit");
            let disabled = matches!(key, ADJUST | REGENERATE) && job
                || key == ADJUST && !self.can_adjust_narrative();
            let title: String = match key {
                FIELD_ACTION if job => five(
                    l,
                    ["準備中…", "准备中…", "準備中…", "Preparing…", "준비 중…"],
                )
                .into(),
                FIELD_ACTION => self.narrative_text().map(str::to_owned).unwrap_or_else(|| {
                    if width < 125 {
                        five(l, ["描述…", "描述…", "入力…", "Type…", "입력…"]).into()
                    } else {
                        format!("  {}   ↵", self.narrative_hint())
                    }
                }),
                "desk.guide.draw" if width < 57 => "✎".into(),
                "desk.guide.draw" => {
                    five(l, ["回到畫筆", "返回画笔", "ペンへ", "Draw", "그리기"]).into()
                }
                "" => "⋯".into(),
                TOGGLE => "×".into(),
                _ => self.tool_caption(key, width).into(),
            };
            let bg = match (dark, active, over && !disabled, key) {
                (_, true, _, _) => 0x346377,
                (true, _, true, _) => 0x505c62,
                (false, _, true, _) => 0xc9e0f4,
                (true, _, _, FIELD_ACTION) => 0x26292c,
                (false, _, _, FIELD_ACTION) => 0xffffff,
                (true, _, _, REGENERATE) => 0x30484f,
                (false, _, _, REGENERATE) => 0xd7ecef,
                (true, _, _, _) => 0x373b3f,
                _ => 0xe6e9ee,
            };
            let fg = if disabled {
                0x82878e
            } else if active {
                0xffffff
            } else if key == REGENERATE && dark {
                0x96e0e8
            } else if dark {
                0xe3e6ee
            } else {
                0x253243
            };
            paint::boxy(dc, r, bg, 4);
            paint::label(
                dc,
                r,
                &title,
                fg,
                if key == TOGGLE {
                    21
                } else if width < 76 {
                    11
                } else {
                    13
                },
                active || key == REGENERATE,
                key != FIELD_ACTION,
            );
        }
    }
    pub(crate) unsafe fn narrative_key(&mut self, h: HWND) -> bool {
        if !self.narrative_active() || self.work.busy() || self.work.e.quick_mask() {
            return false;
        }
        if pressed(VK_CONTROL) && (self.direct_mode().is_some() || self.inline_active()) {
            self.invoke(h, "desk.guide.draw");
        } else if pressed(VK_CONTROL) {
            return false;
        } else {
            self.begin_narrative(h, pressed(VK_SHIFT) || !self.can_adjust_narrative());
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
        if let Some((r, _)) = self
            .guide_elements()
            .iter()
            .find(|(_, c)| matches!(c, Click::Cmd(FIELD_ACTION)))
        {
            let existing = GetDlgItem(h, FIELD);
            if !existing.is_null() {
                SetFocus(existing);
                return;
            }
            let page = self.narrative_page();
            let edit = !new_scene && self.can_adjust_narrative();
            let retry = self
                .flow
                .guide
                .narrative
                .retry
                .as_ref()
                .filter(|(p, _, _)| *p == page)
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
            SendMessageW(field, 0x00B1, 0, -1);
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
    pub(crate) unsafe fn prompt_narrative(&mut self, h: HWND, new_scene: bool) {
        if !self.narrative_active()
            || self.work.busy()
            || self.flow.guide.narrative.pending.is_some()
        {
            return;
        }
        self.end_narrative(h, false);
        if !new_scene && !self.can_adjust_narrative() {
            self.status = no_figure(self.work.lang()).into();
            return;
        }
        if let Some(text) = self.narrative_text().map(str::to_owned) {
            self.start_narrative(text, new_scene);
        } else {
            self.begin_narrative(h, new_scene);
        }
    }
    fn start_narrative(&mut self, text: String, new_scene: bool) {
        if !self.narrative_active()
            || !self.work.prefs.assists
            || self.work.busy()
            || self.work.e.quick_mask()
            || self.flow.guide.narrative.pending.is_some()
        {
            return;
        }
        let page = self.narrative_page();
        let l = self.work.lang();
        if !new_scene && self.inline_active() {
            match self.inline_change(&text) {
                Ok(()) => {
                    self.flow.guide.narrative.retry = None;
                    self.flow.guide.narrative.preview = None;
                    self.status = five(
                        l,
                        [
                            "人偶已調整",
                            "人偶已调整",
                            "人形を調整しました",
                            "Figure adjusted",
                            "인형 조정 완료",
                        ],
                    )
                    .into();
                }
                Err(err) => {
                    self.status = err;
                    self.flow.guide.narrative.retry = Some((page, false, text));
                }
            }
            return;
        }
        let target = if new_scene {
            None
        } else if let Some(id) = self.editing_ref() {
            Some(id)
        } else {
            self.status = no_figure(l).into();
            self.flow.guide.narrative.retry = Some((page, false, text));
            return;
        };
        let doc = self.work.doc().clone();
        let round = self.flow.guide.narrative.round;
        let prompt = text.clone();
        let generation = self.inline_generation();
        match thread::Builder::new()
            .name("irism-composition".into())
            .spawn(move || render(doc, &prompt, target, l, round))
        {
            Ok(handle) => {
                let n = &mut self.flow.guide.narrative;
                if new_scene {
                    n.round = n.round.wrapping_add(1);
                }
                n.retry = None;
                n.preview = None;
                n.pending = Some(Request {
                    page,
                    handle,
                    text,
                    new_scene,
                    generation,
                    target,
                });
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    pub(super) fn apply_narrative_pick(&mut self, key: &str) {
        if !self.narrative_active()
            || !self.narrative_previews()
            || !self.work.prefs.assists
            || self.work.busy()
            || self.work.e.quick_mask()
            || self.flow.guide.narrative.pending.is_some()
        {
            return;
        }
        if key == DISMISS {
            self.cancel_narrative();
            return;
        }
        let Some(index) = PICKS.iter().position(|k| *k == key) else {
            return;
        };
        let Some((page, generation, preview)) = self.flow.guide.narrative.preview.as_ref() else {
            return;
        };
        let Some(choice) = preview.choices.get(index) else {
            return;
        };
        let scene = choice.scene.clone();
        let notes = preview.notes.clone();
        let poses = if index == 0 {
            preview.poses.clone()
        } else {
            Vec::new()
        };
        let doc = self.work.doc().clone();
        let l = self.work.lang();
        let title = format!("3D · {}", scene.brief(l));
        let text = self.narrative_text().unwrap_or("").to_owned();
        let generation = *generation;
        let page = page.clone();
        match thread::Builder::new()
            .name("irism-apply-candidate".into())
            .spawn(move || {
                let prepared = doc.prepare_new_scene(scene).ok_or_else(|| {
                    five(
                        l,
                        [
                            "無法加入人偶，請檢查圖層與鎖定。",
                            "无法添加人偶，请检查图层与锁定。",
                            "レイヤーとロックを確認してください。",
                            "Check the layer and its locks.",
                            "레이어와 잠금을 확인하세요.",
                        ],
                    )
                    .to_string()
                })?;
                Ok(Output::New(title, prepared, notes, poses))
            }) {
            Ok(handle) => {
                self.flow.guide.narrative.preview = None;
                self.flow.guide.narrative.pending = Some(Request {
                    page,
                    handle,
                    text,
                    new_scene: true,
                    generation,
                    target: None,
                });
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    unsafe fn paint_candidate(&self, dc: HDC, r: RECT, key: &str, over: bool) {
        if key == DISMISS {
            paint::label(dc, r, "×", 0x92ccd5, 19, false, true);
            return;
        }
        let Some((_, _, preview)) = self.flow.guide.narrative.preview.as_ref() else {
            return;
        };
        let Some(i) = PICKS.iter().position(|k| *k == key) else {
            return;
        };
        let Some(item) = preview.choices.get(i) else {
            return;
        };
        let width = r.right - r.left;
        let height = r.bottom - r.top;
        paint::boxy(dc, r, if over { 0x46727a } else { 0x2b2e32 }, 4);
        let [w, h] = preview.size;
        let left = if width >= 97 { 25 } else { 3 };
        let top = if left < 10 { 21 } else { 3 };
        let mw = width - left - 3;
        let mh = height - top - 3;
        if mw < 1 || mh < 1 {
            return;
        }
        let fit = (mw as f64 / w as f64).min(mh as f64 / h as f64);
        let a = (w as f64 * fit).round().max(1.) as i32;
        let b = (h as f64 * fit).round().max(1.) as i32;
        paint::dib(
            dc,
            rect(
                r.left + left + (mw - a) / 2,
                r.top + top + (mh - b) / 2,
                a,
                b,
            ),
            w as i32,
            h as i32,
            item.preview.as_ptr().cast(),
            true,
        );
        paint::label(
            dc,
            rect(
                r.left,
                r.top,
                if left < 10 { width } else { left },
                if left < 10 { 20 } else { height },
            ),
            ["A", "B", "C", "D"][i],
            0x92d4d7,
            14,
            true,
            true,
        );
    }
    pub(crate) fn poll_narrative(&mut self) -> bool {
        let mut refreshed = self.poll_study_tray();
        if self.flow.guide.narrative.preview.is_some() && !self.narrative_previews() {
            self.flow.guide.narrative.preview = None;
            refreshed = true;
        }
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
            generation,
            target,
        } = n.pending.take().unwrap();
        let result = handle.join();
        if page != self.narrative_page() || !self.guide_visible() || !self.work.prefs.assists {
            return true;
        }
        let l = self.work.lang();
        if generation != self.inline_generation()
            || target.is_some() && target != self.editing_ref()
        {
            self.status = five(
                l,
                [
                    "目標已變更，請重新送出描述。",
                    "目标已更改，请重新提交描述。",
                    "対象が変わりました。再入力してください。",
                    "Target changed. Submit again.",
                    "대상이 변경되었습니다. 다시 입력하세요.",
                ],
            )
            .into();
            self.flow.guide.narrative.retry = Some((page, new_scene, text));
            return true;
        }
        let mut info = String::new();
        let mut progress = self.flow.guide.resolve(self.work.doc());
        let blank =
            self.work.doc().tile_count() == 0 && self.work.doc().current().kind == Kind::Paint;
        let mut added = false;
        let mut poses = vec![];
        let ok = match result {
            Ok(Ok(Output::Preview(preview))) => {
                if preview.gate == [self.work.doc().width(), self.work.doc().height()] {
                    self.flow.guide.narrative.preview = Some((page.clone(), generation, preview));
                    self.status = five(
                        l,
                        [
                            "點選構圖加入畫布，Esc 取消。",
                            "点选构图加入画布，Esc 取消。",
                            "候補を選択して追加。Esc でキャンセル。",
                            "Click a proposal to insert it. Esc cancels.",
                            "구도를 눌러 추가하거나 Esc로 취소하세요.",
                        ],
                    )
                    .into();
                }
                self.flow.guide.narrative.retry = Some((page, true, text));
                return true;
            }
            Ok(Ok(Output::New(title, scene, notes, alternatives))) => {
                poses = alternatives;
                info = notes;
                if let Some(id) =
                    self.work
                        .e
                        .commit_new_scene(&title, scene, if blank { 205 } else { 128 })
                {
                    if generation != 0 {
                        self.inline_finish(false);
                    }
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
            self.flow.guide.narrative.retry = None;
            if progress.draft.is_none() && blank {
                progress.draft = Some(self.work.doc().current().id);
            }
            // A fresh request may finish while the artist is drawing. Preserve
            // their active pencil in that case. Otherwise take the selected
            // proposal straight to the canvas, including the editable handles.
            if added
                && (blank || generation != 0 || self.direct_mode().is_some())
                && let Some(id) = progress.scene
            {
                self.open_inline(Some(id));
            }
            let scene_id = progress.scene;
            self.flow.guide.store(progress);
            if let Some(id) = scene_id {
                if self.inline_active() {
                    self.flow.guide.study_tray = Default::default();
                } else {
                    self.start_study_tray_with(id, poses);
                }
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
        if self.narrative_previews() {
            self.flow.guide.narrative.preview = None;
            self.status.clear();
            return true;
        }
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
