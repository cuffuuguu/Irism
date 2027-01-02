//! Three hand-painted studies or four alternate 3D framings.
//! Changes stay in the study board until the artist applies them.
use super::*;
use crate::publishing::{Form, Panel};
use irism_core::reference::{ValueBlocks, interpret_scene};
use paint::{boxy, dib, fill, label, line};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};


const W: i32 = 1200;
const H: i32 = 738;
const DESK: u32 = 0x202225;
const FG: u32 = 0xe7e8eb;
const SOFT: u32 = 0xb0b5bd;
const HOT: u32 = 0x8edaca;
const NAMES: [&str; 4] = ["A", "B", "C", "D"];

pub(super) fn title(l: Lang) -> &'static str {
    five(
        l,
        [
            "構圖與明暗小稿…",
            "构图与明暗小稿…",
            "構図と明暗ラフ…",
            "Composition and value studies…",
            "구도와 명암 스케치…",
        ],
    )
}
fn layer_title(l: Lang) -> &'static str {
    five(
        l,
        [
            "明暗小稿",
            "明暗小稿",
            "明暗ラフ",
            "Value study",
            "명암 스케치",
        ],
    )
}
fn bgra(mut pixels: Vec<u8>) -> Vec<u8> {
    for c in pixels.chunks_exact_mut(4) {
        c.swap(0, 2);
    }
    pixels
}
fn fit(r: RECT, [w, h]: [usize; 2]) -> RECT {
    let s = ((r.right - r.left) as f64 / w as f64).min((r.bottom - r.top) as f64 / h as f64);
    let (a, b) = (
        ((s * w as f64).round() as i32).max(1),
        ((s * h as f64).round() as i32).max(1),
    );
    rect((r.left + r.right - a) / 2, (r.top + r.bottom - b) / 2, a, b)
}
fn studies(
    doc: &Snapshot,
    src: StudySource,
    page: u32,
    poses: &[Vec<SceneEdit>],
) -> Option<ValueSheet> {
    match src {
        StudySource::Scene(id) => {
            let base = doc.scene(id)?;
            let aspect = doc.width() as f32 / doc.height() as f32;
            let allow = contact::freedom(base);
            let mut cameras = contact::candidates(base, allow, page, || false);
            // Preserve a hand reaching towards the lens. An unrestricted
            // reverse shot would only show the back of a signed hand.
            if base
                .figures
                .iter()
                .any(|f| f.peace.iter().any(Option::is_some))
            {
                cameras = vec![base.camera];
                if !base.locks.camera {
                    let fresh = poses.iter().any(|v| !v.is_empty()) && !base.locks.pose;
                    let near = base.figures.len() == 1
                        && base.camera.distance < 1.65 * base.figures[0].scale;
                    let parity = if page % 2 == 0 { 1. } else { -1. };
                    for d in [-1., 1., 0.] {
                        let mut cam = base.camera;
                        if allow.direction {
                            cam.yaw += d
                                * parity
                                * if fresh {
                                    if near { 22. } else { 28. }
                                } else {
                                    7.
                                };
                        }
                        if allow.elevation {
                            cam.pitch =
                                (cam.pitch + d * if fresh { 24. } else { 6. }).clamp(-78., 78.);
                        }
                        if allow.roll {
                            cam.roll = (if fresh && near {
                                d * 12.
                            } else {
                                cam.roll + d * 5.
                            })
                            .clamp(-45., 45.);
                        }
                        if allow.distance {
                            cam.distance = (cam.distance
                                * if fresh {
                                    if near {
                                        if d < 0. { 1.16 } else { 1.26 }
                                    } else {
                                        if d < 0. { 0.86 } else { 1.18 }
                                    }
                                } else {
                                    1. + d * 0.085
                                })
                            .clamp(0.42, 40.);
                        }
                        if d == 0. {
                            if allow.direction {
                                cam.yaw = base.camera.yaw - 11. * parity;
                            }
                            if allow.elevation {
                                cam.pitch = (base.camera.pitch + 8.).clamp(-78., 78.);
                            }
                            if allow.roll {
                                cam.roll = if near { 15. } else { -8. };
                            }
                            if allow.distance {
                                cam.distance = (base.camera.distance
                                    * if near { 1.13 } else { 0.96 })
                                .clamp(0.42, 40.);
                            }
                        }
                        let safe = base.figures.iter().all(|f| {
                            use irism_core::reference::Joint::*;
                            [Head, HandR, HandL]
                                .into_iter()
                                .enumerate()
                                .all(|(j, joint)| {
                                    if j > 0 && f.peace[j - 1].is_none() {
                                        return true;
                                    }
                                    let w = (640. * aspect).max(1.) as usize;
                                    cam.project(f.world(f.joint(joint)), w, 640).is_some_and(
                                        |[x, y, _]| {
                                            (0.10..0.9).contains(&(x / w as f32))
                                                && (60.0..580.0).contains(&y)
                                        },
                                    )
                                })
                        });
                        if fresh && cam.eye().y < 0.05 {
                            cam.pitch = ((0.05 - cam.focus.y) / cam.distance)
                                .clamp(-0.96, 0.96)
                                .asin()
                                .to_degrees();
                        }
                        if safe || fresh {
                            cameras.push(cam);
                        }
                    }
                }
            }
            let light = base.description.is_empty()
                || interpret_scene(&base.description).is_ok_and(|p| p.free_light);
            ValueSheet::compositions_with_poses(doc, id, &cameras, light, poses)
        }
        StudySource::Blank | StudySource::Artwork => {
            ValueSheet::draft(doc, src == StudySource::Blank, 800)
        }
        StudySource::Layer(_) => ValueSheet::capture(doc, src),
    }
}
pub(super) fn narrative_preview(
    doc: &Snapshot,
    id: u32,
    poses: &[Vec<SceneEdit>],
) -> Option<ValueSheet> {
    studies(doc, StudySource::Scene(id), 0, poses)
}

fn initial_source(doc: &Snapshot, id: Option<u32>) -> StudySource {
    if let Some(id) = id {
        StudySource::Scene(id)
    } else if doc.tile_count() == 0 {
        StudySource::Blank
    } else if doc.current().role == Role::Guide && doc.current().kind == Kind::Paint {
        StudySource::Layer(doc.current().id)
    } else {
        StudySource::Artwork
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Btn {
    Source(StudySource),
    Card(usize),
    Tone(u8),
    Tool(BlockTool),
    Panel,
    Mode(usize),
    Layout(usize),
    Zoom,
    History(bool),
    Light,
    Dark,
    Auto,
    Reset,
    Copy,
    KeepAll,
    Relight,
    GuideOnly,
    Apply,
    View,
    Cancel,
    Again,
    Size,
    Palette,
}
#[derive(Clone)]
struct DisplayCard {
    image: Vec<u8>,
    values: Vec<u8>,
    areas: [f32; 3],
}
impl DisplayCard {
    fn from(s: &ValueSheet, i: usize) -> Self {
        Self {
            image: bgra(s.card(i).original().to_vec()),
            values: bgra(s.rgba(i)),
            areas: s.areas(i),
        }
    }
}
struct Dragging {
    key: Btn,
    area: RECT,
    path: Vec<[f32; 2]>,
}
struct Board {
    l: Lang,
    current: usize,
    sheet: ValueSheet,
    // Keep marks, undo history and the last active card when changing source.
    other_sources: Vec<(ValueSheet, usize, usize)>,
    cards: Vec<DisplayCard>,
    fixed: bool,
    tone: u8,
    tool: BlockTool,
    drag: Option<Dragging>,
    over: Option<Btn>,
    mode: usize,
    zoom: bool,
    columns: usize,
    radius: f32,
    keep: bool,
    outcome: Option<Btn>,
    confirm: Option<Btn>,
    surface: Option<pointer_preview::Frame>,
}
impl Board {
    fn new(l: Lang, sheet: ValueSheet) -> Self {
        let cards = (0..sheet.count())
            .map(|i| DisplayCard::from(&sheet, i))
            .collect();
        // The fourth study stays in memory when the artist compares three larger views.
        let mode = usize::from(!matches!(sheet.source(), StudySource::Scene(_)));
        Self {
            l,
            current: 0,
            fixed: false,
            cards,
            sheet,
            other_sources: Vec::new(),
            tone: 0,
            tool: BlockTool::Brush,
            drag: None,
            over: None,
            mode,
            zoom: false,
            columns: 3,
            radius: 22.,
            keep: false,
            outcome: None,
            confirm: None,
            surface: None,
        }
    }
    fn is_scene(&self) -> bool {
        matches!(self.sheet.source(), StudySource::Scene(_))
    }
    fn enable_hand_studies(&mut self, doc: &Snapshot) {
        if self.is_scene() || doc.tile_count() == 0 {
            return;
        }
        for source in [StudySource::Artwork, StudySource::Blank] {
            if self.sheet.source() != source
                && let Some(sheet) = studies(doc, source, 0, &[])
            {
                self.other_sources.push((sheet, 0, 1));
            }
        }
    }
    fn change_source(&mut self, source: StudySource) {
        let Some((sheet, current, mode)) = self.other_sources.iter_mut()
            .find(|(sheet, _, _)| sheet.source() == source) else {
            return;
        };
        std::mem::swap(&mut self.sheet, sheet);
        std::mem::swap(&mut self.current, current);
        std::mem::swap(&mut self.mode, mode);
        self.cards = (0..self.sheet.count()).map(|i| DisplayCard::from(&self.sheet, i)).collect();
    }
    fn other_edits(&self) -> bool {
        self.other_sources.iter().any(|(sheet, _, _)| sheet.edited())
    }
    fn refresh(&mut self) {
        let i = self.current;
        self.cards[i] = DisplayCard::from(&self.sheet, i);
    }
    fn visible(&self) -> usize {
        self.columns.max(self.current + 1).min(self.sheet.count())
    }
    fn bounds(&self, i: usize) -> RECT {
        if self.zoom {
            rect(22, 74, 1156, 423)
        } else {
            let n = self.visible() as i32;
            let left = 22 + i as i32 * 1168 / n;
            let next = 22 + (i as i32 + 1) * 1168 / n;
            rect(left, 74, next - left - 12, 423)
        }
    }
    fn images(&self, i: usize) -> (Option<RECT>, Option<RECT>) {
        let r = self.bounds(i);
        let size = self.sheet.size();
        let x = r.left + 7;
        let width = r.right - x - 7;
        let top = r.top + 33;
        let h = r.bottom - top - 36;
        let all = fit(rect(x, top, width, h), size);
        match self.mode {
            0 if size[0] >= size[1] && !self.zoom => (
                Some(fit(rect(x, top, width, h / 2 - 4), size)),
                Some(fit(rect(x, top + h / 2 + 4, width, h / 2 - 4), size)),
            ),
            0 => (
                Some(fit(rect(x, top, width / 2 - 3, h), size)),
                Some(fit(rect(x + width / 2 + 3, top, width / 2 - 3, h), size)),
            ),
            1 => (None, Some(all)),
            _ => (Some(all), None),
        }
    }
    fn controls(&self) -> Vec<(Btn, RECT, String, bool)> {
        use Btn::*;
        let l = self.l;
        let tr = |v| five(l, v).to_string();
        let mut b = vec![];
        let mut add = |key, x, y, w, text, on| b.push((key, rect(x, y, w, 33), text, on));
        if self.sheet.count() > 3 {
            for (n, x, texts) in [
                (3, 274, ["三案", "三案", "3案", "3 views", "3안"]),
                (4, 346, ["四案", "四案", "4案", "4 views", "4안"]),
            ] {
                add(Layout(n), x, 18, 66, tr(texts), !self.zoom && self.visible() == n);
            }
        } else if !self.other_sources.is_empty() {
            let mut sources = vec![self.sheet.source()];
            sources.extend(self.other_sources.iter().map(|(sheet, _, _)| sheet.source()));
            sources.sort_by_key(|source| match source {
                StudySource::Artwork => 0,
                StudySource::Layer(_) => 1,
                _ => 2,
            });
            let width = 270 / sources.len() as i32;
            for (i, source) in sources.into_iter().enumerate() {
                let label = match source {
                    StudySource::Artwork => ["畫稿", "画稿", "作品", "Artwork", "그림"],
                    StudySource::Layer(_) => ["目前層", "当前图层", "選択レイヤー", "Layer", "현재 레이어"],
                    _ => ["空白", "空白", "白紙", "Blank", "빈 화면"],
                };
                add(Source(source), 154 + i as i32 * width, 18, width - 6,
                    tr(label), self.sheet.source() == source);
            }
        }
        for (i, x, n, caption) in [
            (
                2,
                424,
                126,
                tr(["原圖", "原图", "原画", "Original", "원본"]),
            ),
            (
                1,
                556,
                128,
                tr(["明暗小稿", "明暗小稿", "明暗ラフ", "Values", "명암 스케치"]),
            ),
            (
                0,
                690,
                140,
                tr([
                    "原圖 ＋ 明暗",
                    "原图 ＋ 明暗",
                    "原画 ＋ 明暗",
                    "Side by side",
                    "원본 + 명암",
                ]),
            ),
        ] {
            if self.sheet.source() != StudySource::Blank {
                add(Mode(i), x, 18, n, caption, self.mode == i);
            }
        }
        add(
            Zoom,
            837,
            18,
            118,
            tr(if self.zoom {
                [
                    "並排比較",
                    "并排比较",
                    "一覧に戻る",
                    "Compare",
                    "나란히 비교",
                ]
            } else {
                ["放大此案", "放大此案", "選択を拡大", "Enlarge", "확대"]
            }),
            self.zoom,
        );
        add(
            History(false),
            964,
            18,
            100,
            tr(["復原", "撤销", "取り消し", "Undo", "실행 취소"]),
            false,
        );
        add(
            History(true),
            1071,
            18,
            106,
            tr(["重做", "重做", "やり直し", "Redo", "다시 실행"]),
            false,
        );
        for j in 0..3 {
            let text = tr([
                ["1   暗", "1   暗", "1   暗", "1  Dark", "1  암부"],
                ["2   中", "2   中", "2   中", "2  Mid", "2  중간"],
                ["3   亮", "3   亮", "3   明", "3  Light", "3  명부"],
            ][j]);
            add(
                Tone(j as u8),
                22 + j as i32 * 90,
                516,
                84,
                text,
                self.tone == j as u8,
            );
        }
        for (j, (tool, text)) in [
            (
                BlockTool::Brush,
                ["筆刷", "画笔", "ブラシ", "Brush", "브러시"],
            ),
            (
                BlockTool::Lasso,
                ["套索鋪塊", "套索铺色", "投げなわ", "Lasso fill", "올가미"],
            ),
            (
                BlockTool::Bucket,
                ["替換整塊", "替换整块", "塗りつぶし", "Fill", "채우기"],
            ),
            (
                BlockTool::Restore,
                ["還原區域", "还原区域", "元に戻す", "Restore", "복원"],
            ),
        ]
        .into_iter()
        .enumerate()
        {
            add(
                Tool(tool),
                310 + j as i32 * 108,
                516,
                102,
                tr(text),
                self.tool == tool,
            );
        }
        add(
            Size,
            755,
            516,
            148,
            format!(
                "{}   {:.0}",
                five(l, ["筆徑", "笔径", "サイズ", "Size", "크기"]),
                self.radius * 2.
            ),
            false,
        );
        add(
            Copy,
            917,
            516,
            125,
            format!(
                "{}   {} → {}",
                five(l, ["複製", "复制", "複製", "Copy", "복사"]),
                NAMES[self.current],
                NAMES[(self.current + 1) % self.visible()]
            ),
            false,
        );
        add(
            Reset,
            1051,
            516,
            126,
            tr([
                "清除加筆",
                "清除加笔",
                "加筆を消す",
                "Clear marks",
                "덧칠 지우기",
            ]),
            false,
        );
        let c = self.sheet.card(self.current).map;
        add(
            Dark,
            22,
            566,
            353,
            format!(
                "{}     {}",
                five(
                    l,
                    [
                        "暗部上限",
                        "暗部上限",
                        "暗部の上限",
                        "Dark limit",
                        "어두운 영역"
                    ]
                ),
                c.cuts[0] - 1
            ),
            false,
        );
        add(
            Light,
            391,
            566,
            352,
            format!(
                "{}     {}",
                five(
                    l,
                    [
                        "亮部起點",
                        "亮部起点",
                        "明部の開始",
                        "Light starts",
                        "밝은 영역"
                    ]
                ),
                c.cuts[1]
            ),
            false,
        );
        add(
            Auto,
            755,
            566,
            148,
            tr([
                "自適應分界",
                "自适应分界",
                "自動しきい値",
                "Auto levels",
                "자동 경계",
            ]),
            false,
        );
        add(
            Palette,
            917,
            566,
            125,
            tr([
                "灰階／取色",
                "灰阶／取色",
                "灰色／色",
                "Grey / tint",
                "회색 / 색",
            ]),
            c.colours[0][0] != c.colours[0][1],
        );
        if self.is_scene() && !self.fixed {
            add(
                Again,
                1051,
                566,
                126,
                tr(["換一組", "换一组", "別の4案", "New set", "다른 구도"]),
                false,
            );
        }
        add(
            KeepAll,
            22,
            682,
            199,
            tr([
                "保留全部小稿",
                "保留全部小稿",
                "全案をレイヤーに",
                "Keep all studies",
                "모든 안 저장",
            ]),
            self.keep,
        );
        if self.is_scene() {
            if self.sheet.can_relight() {
                add(
                    Relight,
                    230,
                    682,
                    223,
                    if self.fixed {
                        tr([
                            "回到構圖比較",
                            "返回构图比较",
                            "構図の比較に戻る",
                            "Back to compositions",
                            "구도 비교로 돌아가기",
                        ])
                    } else {
                        tr([
                            "固定此構圖試光",
                            "固定此构图试光",
                            "この構図で光を比較",
                            "Try lights on this shot",
                            "이 구도에서 조명 비교",
                        ])
                    },
                    self.fixed,
                );
            }
            add(
                GuideOnly,
                462,
                682,
                186,
                tr([
                    "只取明暗小稿",
                    "只取明暗小稿",
                    "明暗ラフのみ",
                    "Values only",
                    "명암만 가져오기",
                ]),
                false,
            );
        }
        add(
            Cancel,
            738,
            682,
            100,
            tr(["取消", "取消", "キャンセル", "Cancel", "취소"]),
            false,
        );
        if self.is_scene() {
            add(
                View,
                846,
                682,
                150,
                tr([
                    "只套用 3D 構圖",
                    "只应用 3D 构图",
                    "3D構図のみ",
                    "3D scene only",
                    "3D 구도만",
                ]),
                false,
            );
        }
        add(
            Apply,
            1005,
            682,
            172,
            tr([
                "帶回畫布",
                "带回画布",
                "キャンバスへ",
                "Apply to canvas",
                "캔버스에 적용",
            ]),
            true,
        );
        b
    }
    fn detect(&self, x: i32, y: i32) -> Option<(Btn, RECT)> {
        if let Some((k, r, _, _)) = self
            .controls()
            .into_iter()
            .find(|(_, r, _, _)| hit(*r, x, y))
        {
            return Some((k, r));
        }
        for i in 0..self.visible() {
            if (!self.zoom || self.current == i) && hit(self.bounds(i), x, y) {
                return Some((Btn::Card(i), self.bounds(i)));
            }
        }
        None
    }
    fn action(&mut self, b: Btn) {
        use Btn::*;
        if self.drag.is_some() {
            return;
        }
        let discard = ((matches!(b, Again | View | Cancel) || self.fixed && b == Relight)
            && self.sheet.edited())
            || (matches!(b, Apply | Cancel) && self.other_edits());
        if discard && self.confirm != Some(b) {
            self.confirm = Some(b);
            return;
        }
        self.confirm = None;
        match b {
            Source(src) => self.change_source(src),
            Layout(n) => {
                self.columns = n;
                if self.current >= n { self.current = 0; }
                self.zoom = false;
            }
            Card(j) => {
                self.current = j;
                self.columns = self.columns.max(j + 1);
            }
            History(next) => {
                if let Some(j) = self.sheet.history(next) {
                    self.current = j;
                    self.columns = self.columns.max(j + 1);
                    self.refresh();
                }
            }
            Tone(t) => {
                self.tone = t;
                if self.tool == BlockTool::Restore {
                    self.tool = BlockTool::Brush;
                }
                if self.mode == 2 {
                    self.mode = 1;
                }
            }
            Tool(t) => {
                self.tool = t;
                if self.mode == 2 {
                    self.mode = 1;
                }
            }
            Panel if self.sheet.source() != StudySource::Blank => self.mode = (self.mode + 1) % 3,
            Mode(i) => self.mode = i,
            Zoom => self.zoom = !self.zoom,
            Reset => {
                self.sheet.clear_marks(self.current);
                self.refresh();
            }
            Copy => {
                let to = (self.current + 1) % self.visible();
                self.sheet.copy(self.current, to);
                self.current = to;
                self.refresh();
            }
            Auto | Palette => {
                let i = self.current;
                let old = self.sheet.card(i).map;
                let alt = ValueBlocks::auto(3, self.sheet.card(i).original(), true);
                let mut config = old;
                if b == Auto {
                    config.cuts = alt.cuts;
                } else if old.colours == ValueBlocks::new(3).colours {
                    config.colours = alt.colours;
                } else {
                    config.colours = ValueBlocks::new(3).colours;
                }
                self.sheet.begin(i);
                self.sheet.update_map(config);
                self.sheet.end(true);
                self.refresh();
            }
            KeepAll => self.keep = !self.keep,
            Cancel | Apply | GuideOnly | Relight | View | Again => self.outcome = Some(b),
            _ => {}
        }
    }
    fn start(&mut self, x: i32, y: i32) {
        let Some((key, mut area)) = self.detect(x, y) else {
            return;
        };
        if self.confirm != Some(key) {
            self.confirm = None;
        }
        if let Btn::Card(i) = key {
            if i != self.current {
                self.current = i;
                if self.is_scene() {
                    return;
                }
            }
            let Some(r) = self.images(i).1 else {
                return;
            };
            if !hit(r, x, y) {
                return;
            }
            area = r;
        } else if !matches!(key, Btn::Light | Btn::Dark | Btn::Size) {
            self.action(key);
            return;
        }
        if !self.sheet.begin(self.current) {
            return;
        }
        self.drag = Some(Dragging {
            key,
            area,
            path: Vec::new(),
        });
        self.motion(x, y);
    }
    fn motion(&mut self, x: i32, y: i32) {
        let Some(d) = &mut self.drag else {
            return;
        };
        let r = d.area;
        let k = ((x - r.left) as f32 / (r.right - r.left).max(1) as f32).clamp(0., 1.);
        let j = ((y - r.top) as f32 / (r.bottom - r.top).max(1) as f32).clamp(0., 1.);
        let mut map = self.sheet.card(self.current).map;
        match d.key {
            Btn::Dark | Btn::Light => {
                let value = (k * 255.).round().max(1.) as u8;
                if d.key == Btn::Dark {
                    map.cuts[0] = value.min(map.cuts[1] - 1);
                } else {
                    map.cuts[1] = value.max(map.cuts[0] + 1);
                }
                self.sheet.update_map(map);
                self.refresh();
            }
            Btn::Size => self.radius = (k * k * 100.).max(0.9),
            Btn::Card(_) => {
                let [w, h] = self.sheet.size();
                let p = [k * w as f32, j * h as f32];
                let prev = d.path.last().copied().unwrap_or(p);
                if self.tool == BlockTool::Bucket && !d.path.is_empty() {
                    return;
                }
                if d.path.len() < 8192 {
                    d.path.push(p);
                }
                self.sheet.mark(self.tool, p, prev, self.radius, self.tone);
                if self.tool != BlockTool::Lasso {
                    self.refresh();
                }
            }
            _ => {}
        }
    }
    fn end(&mut self, commit: bool) {
        if let Some(d) = self.drag.take() {
            if commit && matches!(d.key, Btn::Card(_)) && self.tool == BlockTool::Lasso {
                self.sheet.close_lasso(&d.path, self.tone);
            }
            self.sheet.end(commit);
            self.refresh();
        }
    }
}

impl Board {
    unsafe fn paint(&self, dc: HDC) {
        use Btn::*;
        let l = self.l;
        SetBkMode(dc, TRANSPARENT as i32);
        fill(dc, rect(0, 0, W, H), DESK);
        label(
            dc,
            rect(23, 9, if self.is_scene() {244} else {128}, 48),
            if self.is_scene() {
                five(l, ["構圖與明暗小稿", "构图与明暗小稿", "構図と明暗ラフ", "Composition & values", "구도와 명암 스케치"])
            } else { layer_title(l) },
            FG,
            21,
            true,
            false,
        );
        for i in 0..self.visible() {
            if self.zoom && i != self.current {
                continue;
            }
            let r = self.bounds(i);
            let selected = i == self.current;
            let border = if selected {
                HOT
            } else if self.over == Some(Card(i)) {
                0x94a7ba
            } else {
                0x454b52
            };
            boxy(dc, r, border, 9);
            let mut inner = r;
            InflateRect(&mut inner, -2, -2);
            boxy(dc, inner, 0x2b2e33, 8);
            let areas = self.cards[i].areas;
            let tone = five(
                l,
                if areas[0].max(areas[2]) <= areas[1] {
                    ["中間調", "中间调", "中間調", "Mid key", "중간 톤"]
                } else if areas[0] > areas[2] {
                    ["暗調", "暗调", "ローキー", "Low key", "어두운 톤"]
                } else {
                    ["亮調", "亮调", "ハイキー", "High key", "밝은 톤"]
                },
            );
            let caption = if let Some((cam, _)) = self.sheet.card(i).setup {
                if self.over == Some(Card(i)) {
                    format!(
                        "{}     {:.0}°  /  {:.0}°   ·   FOV {:.0}°",
                        NAMES[i], cam.yaw, cam.pitch, cam.fov
                    )
                } else {
                    let angle = five(
                        l,
                        if cam.pitch > 8. {
                            ["俯視", "俯视", "俯瞰", "High angle", "하이 앵글"]
                        } else if cam.pitch < -8. {
                            ["仰視", "仰视", "あおり", "Low angle", "로우 앵글"]
                        } else {
                            ["平視", "平视", "目の高さ", "Eye level", "눈높이"]
                        },
                    );
                    format!("{}       {}   ·   {}", NAMES[i], angle, tone)
                }
            } else {
                format!("{}       {}", NAMES[i], tone)
            };
            label(
                dc,
                rect(r.left + 12, r.top + 2, r.right - r.left - 24, 30),
                &caption,
                if selected { HOT } else { FG },
                15,
                true,
                false,
            );
            let (colour, tone) = self.images(i);
            let data = &self.cards[i];
            let [w, h] = self.sheet.size();
            for (area, pixels) in [(colour, &data.image), (tone, &data.values)] {
                if let Some(image) = area {
                    dib(dc, image, w as i32, h as i32, pixels.as_ptr().cast(), true);
                }
            }
            let width = r.right - r.left - 26;
            let mut x = r.left + 13;
            for (j, a) in data.areas.iter().enumerate() {
                let n = if j == 2 {
                    r.right - 13 - x
                } else {
                    (a * width as f32).round() as i32
                };
                let color = paint::hex(self.sheet.card(i).map.colours[j]);
                if n > 0 {
                    fill(dc, rect(x, r.bottom - 29, n, 6), color);
                }
                x += n;
            }
            let mut parts = data.areas.map(|x| (x * 100.).floor() as i32);
            let mut frac = data.areas.map(|v| (100. * v).fract());
            for _ in parts.iter().sum::<i32>()..100 {
                let j = (0..3).max_by(|&x, &y| frac[x].total_cmp(&frac[y])).unwrap();
                parts[j] += 1;
                frac[j] = -1.;
            }
            let [a, b, c] = parts;
            let names = five(
                l,
                [
                    "暗    中    亮",
                    "暗    中    亮",
                    "暗    中    明",
                    "Dark   Mid   Light",
                    "암부   중간   명부",
                ],
            );
            label(
                dc,
                rect(r.left + 11, r.bottom - 23, width, 20),
                &format!("{names}      {a}%   /   {b}%   /   {c}%"),
                SOFT,
                12,
                false,
                true,
            );
        }
        if let Some(d) = &self.drag
            && self.tool == BlockTool::Lasso
            && matches!(d.key, Card(_))
        {
            let [w, h] = self.sheet.size();
            let project = |p: [f32; 2]| {
                (
                    d.area.left + ((d.area.right - d.area.left) as f32 * p[0] / w as f32) as i32,
                    d.area.top + ((d.area.bottom - d.area.top) as f32 * p[1] / h as f32) as i32,
                )
            };
            for pair in d.path.windows(2) {
                let (x, y) = project(pair[0]);
                let (u, v) = project(pair[1]);
                line(dc, x, y, u, v, HOT, 2);
            }
        }
        for (key, r, caption, on) in self.controls() {
            let active = on || self.over == Some(key);
            let ink = if on { 0x14232a } else { FG };
            boxy(
                dc,
                r,
                if on {
                    HOT
                } else if active {
                    0x506075
                } else {
                    0x393e45
                },
                5,
            );
            let mut text = r;
            if let Tone(t) = key {
                let sw = self.sheet.card(self.current).map.colours[t as usize];
                boxy(dc, rect(r.left + 7, r.top + 6, 21, 21), paint::hex(sw), 4);
                text.left += 26;
            }
            if matches!(key, Size | Light | Dark) {
                let cuts = self.sheet.card(self.current).map.cuts;
                let f = match key {
                    Size => (self.radius / 100.).sqrt(),
                    Dark => cuts[0] as f32 / 255.,
                    _ => cuts[1] as f32 / 255.,
                };
                let x = r.left + ((r.right - r.left - 8) as f32 * f).round() as i32;
                fill(dc, rect(r.left, r.bottom - 4, (x - r.left).max(2), 3), HOT);
                fill(dc, rect(x, r.bottom - 7, 6, 7), FG);
            }
            label(dc, text, &caption, ink, 14, on, true);
        }
        let hint = five(
            l,
            [
                "點選 A、B、C 比較。用 1、2、3 選明暗，拖曳加筆。下方滑桿調整分界，不會蓋掉加筆。",
                "点选 A、B、C 比较。用 1、2、3 选明暗，拖动加笔。下方滑块调整分界，保留手绘。",
                "A・B・C で案を選択。1・2・3 で明暗を選び、ドラッグで加筆。しきい値を動かしても加筆は残ります。",
                "A/B/C selects a study. Press 1/2/3 to paint dark, mid or light. Adjust thresholds without losing your marks.",
                "A/B/C로 구도 선택, 1/2/3으로 명암 선택 후 드래그하세요. 경계를 바꿔도 직접 그린 부분은 유지됩니다.",
            ],
        );
        let hint = if self.is_scene() {
            five(
                l,
                [
                    "按 A、B、C、D 切換方案，F 放大。用 1、2、3 選暗、中、亮，拖曳加筆。",
                    "按 A、B、C、D 切换方案，F 放大。用 1、2、3 选暗、中、亮，拖动加笔。",
                    "A・B・C・D で案を選択、F で拡大。1・2・3 で明暗を選んで加筆。",
                    "A/B/C/D selects a study. F enlarges it. Press 1/2/3 to paint dark, mid or light.",
                    "A/B/C/D로 선택, F로 확대하세요. 1/2/3으로 명암을 골라 드래그하세요.",
                ],
            )
        } else {
            hint
        };
        label(dc, rect(23, 608, 1150, 31), hint, SOFT, 15, false, false);
        let guide = if self.confirm == Some(Apply) && self.other_edits() {
            five(l, [
                "另一來源有未套用的加筆。再次按「帶回畫布」只保留目前這一組。",
                "另一来源有未应用的笔迹。再次点击“带回画布”只保留当前这一组。",
                "別の元画像にも加筆があります。もう一度「キャンバスへ」を押すと現在の組だけを適用します。",
                "Another source has edits. Apply again to keep only the current set.",
                "다른 원본에도 수정한 내용이 있습니다. 한 번 더 적용하면 현재 세트만 유지됩니다.",
            ])
        } else if self.confirm.is_some() {
            five(
                l,
                [
                    "這會捨棄小稿上的修改。再按一次確認，或按「帶回畫布」保留。",
                    "这会丢弃小稿上的修改。再按一次确认，或用「带回画布」保留。",
                    "ラフの編集内容は破棄されます。もう一度押すと続行、キャンバスへ戻すと保存します。",
                    "This discards your edits. Repeat to confirm, or apply to canvas to keep them.",
                    "수정한 명암 스케치를 버립니다. 한 번 더 눌러 확인하거나 캔버스에 적용해 보관하세요.",
                ],
            )
        } else if self.fixed {
            five(
                l,
                [
                    "各案共用同一組人物與鏡頭，只有光線與明暗分區不同。",
                    "各案共用人物和机位，只改变光线和明暗分区。",
                    "人物とカメラは共通です。光と明暗だけを比較します。",
                    "Same figures and camera. Compare lighting and values.",
                    "같은 인물과 카메라로 조명과 명암만 비교합니다.",
                ],
            )
        } else if self.is_scene() {
            five(
                l,
                [
                    "「只取明暗小稿」會保留畫布上原來的姿勢、鏡頭與光源。參考層可以加筆，預設不匯出。",
                    "「只取明暗小稿」会保留原来的姿势、镜头和光源。参考层可编辑，默认不导出。",
                    "「明暗ラフのみ」なら元のポーズ・カメラ・光は変わりません。参照レイヤーは通常の出力に含まれません。",
                    "Values only keeps your current pose, camera and lights. Normal exports omit editable guides.",
                    "명암만 가져오면 포즈, 카메라와 조명이 유지됩니다. 가이드는 일반 내보내기에서 제외됩니다.",
                ],
            )
        } else {
            five(
                l,
                [
                    "每張小稿獨立成層，原圖保持不變。一般匯出會略過參考層。",
                    "每张小稿单独成层，原图不变。正常导出时不含参考层。",
                    "元の絵は保持し、案ごとに別の参照レイヤーを作成。通常の出力には含まれません。",
                    "Each study is a separate guide. The original is unchanged. Normal exports omit guides.",
                    "원본을 보존하며 각 안을 별도 가이드로 저장합니다. 일반 내보내기에는 포함되지 않습니다.",
                ],
            )
        };
        label(
            dc,
            rect(23, 637, 1150, 30),
            guide,
            if self.confirm.is_some() {
                0xffca8a
            } else {
                SOFT
            },
            14,
            self.confirm.is_some(),
            false,
        );
    }
    fn shortcut(&mut self, k: u16, ctrl: bool) {
        use Btn::*;
        self.action(match k {
            VK_ESCAPE => Cancel,
            VK_RETURN => Apply,
            0x41..=0x44 if !ctrl && ((k - 0x41) as usize) < self.sheet.count() => {
                Card((k - 0x41) as usize)
            }
            0x31..=0x33 => Tone((k - 0x31) as u8),
            0x5a if ctrl => History(false),
            0x59 if ctrl => History(true),
            0x20 => Panel,
            0x46 => Zoom,
            _ => return,
        });
    }
}
impl Panel for Board {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        use Btn::*;
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let (width, height) = (r.right.max(1), r.bottom.max(1));
        let x = (p as i16 as i32) * W / width;
        let y = ((p >> 16) as i16 as i32) * H / height;
        match m {
            WM_INITDIALOG => {
                let scale = (GetDpiForWindow(h) as f32 / 96.)
                    .min(GetSystemMetrics(SM_CXSCREEN) as f32 * 0.94 / W as f32)
                    .min(GetSystemMetrics(SM_CYSCREEN) as f32 * 0.88 / H as f32);
                let (ww, hh) = ((W as f32 * scale) as i32, (H as f32 * scale) as i32);
                SetWindowPos(
                    h,
                    null_mut(),
                    (GetSystemMetrics(SM_CXSCREEN) - ww) / 2,
                    (GetSystemMetrics(SM_CYSCREEN) - hh) / 2,
                    ww,
                    hh,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                return 1;
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let screen = BeginPaint(h, &mut ps);
                if self
                    .surface
                    .as_ref()
                    .is_none_or(|s| s.w != width || s.h != height)
                {
                    self.surface = pointer_preview::Frame::allocate(screen, width, height);
                }
                let dc = self.surface.as_ref().map_or(screen, |p| p.dc);
                let saved = SaveDC(dc);
                SetMapMode(dc, MM_ANISOTROPIC);
                SetWindowExtEx(dc, W, H, null_mut());
                SetViewportExtEx(dc, width, height, null_mut());
                self.paint(dc);
                RestoreDC(dc, saved);
                if screen != dc {
                    BitBlt(screen, 0, 0, width, height, dc, 0, 0, SRCCOPY);
                }
                EndPaint(h, &ps);
                return 1;
            }
            WM_LBUTTONDOWN => {
                self.start(x, y);
                if self.drag.is_some() {
                    SetCapture(h);
                }
            }
            WM_MOUSEMOVE => {
                self.over = self.detect(x, y).map(|p| p.0);
                if self.drag.is_some() {
                    self.motion(x, y);
                }
            }
            WM_LBUTTONUP => {
                if self.drag.is_some() {
                    self.motion(x, y);
                    self.end(true);
                    ReleaseCapture();
                }
            }
            WM_CANCELMODE | WM_CAPTURECHANGED => self.end(false),
            WM_KEYDOWN => self.shortcut(w as u16, pressed(VK_CONTROL)),
            WM_COMMAND => match (w & 0xffff) as i32 {
                IDOK => self.action(Apply),
                IDCANCEL => {
                    if self.drag.is_some() {
                        self.end(false);
                        ReleaseCapture();
                    } else {
                        self.action(Cancel);
                    }
                }
                _ => return 0,
            },
            WM_CLOSE => {
                self.end(false);
                self.action(Cancel);
            }
            _ => return 0,
        }
        if let Some(chosen) = self.outcome {
            EndDialog(h, if chosen == Cancel { 0 } else { 1 });
        } else {
            InvalidateRect(h, null_mut(), 0);
        }
        1
    }
}
impl App {
    pub(crate) unsafe fn open_studies(&mut self, h: HWND, id: Option<u32>) -> Result<(), String> {
        if self.work.busy() || self.work.e.quick_mask() {
            return Ok(());
        }
        let l = self.work.lang();
        let error = || {
            five(
                l,
                [
                    "無法建立小稿，請確認圖層容量和鎖定。",
                    "无法建立小稿，请检查图层容量和锁定。",
                    "ラフを作成できません。レイヤーの容量とロックをご確認ください。",
                    "Check layer capacity and locks before creating a study.",
                    "레이어 용량과 잠금을 확인하세요.",
                ],
            )
            .to_owned()
        };
        let src = initial_source(self.work.doc(), id);
        let mut page = 0;
        let cached = self
            .flow
            .guide
            .study_tray
            .ready
            .as_ref()
            .filter(|r| r.sheet.source() == src && r.sheet.current_for(self.work.doc()));
        let sheet = cached
            .map(|r| r.sheet.clone())
            .or_else(|| studies(self.work.doc(), src, page, &[]))
            .ok_or_else(error)?;
        let mut board = Board::new(l, sheet);
        board.enable_hand_studies(self.work.doc());
        board.current = cached.map_or(0, |r| r.current);
        board.columns = board.visible();
        let mut back: Option<Board> = None;
        loop {
            board.outcome = None;
            board.over = None;
            board.confirm = None;
            let caption = if board.is_scene() { title(l) } else { layer_title(l) };
            if Form::new(caption, 640, 378).show(h, true, &mut board)? == 0 {
                return Ok(());
            }
            match board.outcome {
                Some(Btn::Again) => {
                    page += 1;
                    let columns = board.columns;
                    let mode = board.mode;
                    board = Board::new(
                        l,
                        studies(self.work.doc(), src, page, &[]).ok_or_else(error)?,
                    );
                    board.columns = columns;
                    board.mode = mode;
                    continue;
                }
                Some(Btn::Relight) => {
                    if let Some(saved) = back.take() {
                        board = saved;
                    } else {
                        let sheet = board
                            .sheet
                            .lighting_for(self.work.doc(), board.current)
                            .ok_or_else(error)?;
                        let mut lighting = Board::new(l, sheet);
                        lighting.fixed = true;
                        lighting.keep = board.keep;
                        lighting.columns = board.columns;
                        lighting.mode = board.mode;
                        back = Some(board);
                        board = lighting;
                    }
                    continue;
                }
                Some(Btn::View) => {
                    if !board.sheet.apply_view(&mut self.work.e, board.current) {
                        return Err(error());
                    }
                }
                Some(Btn::Apply | Btn::GuideOnly) => {
                    let success = if board.outcome == Some(Btn::GuideOnly) {
                        self.work.e.add_value_guide(
                            &board.sheet,
                            board.current,
                            board.keep,
                            layer_title(l),
                        )
                    } else {
                        self.work.e.add_value_study(
                            &board.sheet,
                            board.current,
                            board.keep,
                            layer_title(l),
                        )
                    };
                    if !success {
                        return Err(error());
                    }
                    self.work.helpers = true;
                    if id.is_some() && self.direct_mode().is_some() {
                        self.direct_exit();
                    }
                }
                _ => return Ok(()),
            }
            self.status = format!("{}  ·  {}", layer_title(l), NAMES[board.current]);
            self.show_active();
            return Ok(());
        }
    }
}

const SHOTS: [&str; 4] = [
    "desk.guide.shot.a",
    "desk.guide.shot.b",
    "desk.guide.shot.c",
    "desk.guide.shot.d",
];
const CLOSE: &str = "desk.guide.shot.hide";
struct StudyPreviews {
    sheet: ValueSheet,
    cards: [DisplayCard; 4],
    current: usize,
}
#[derive(Default)]
pub(super) struct Tray {
    worker: Option<std::thread::JoinHandle<Option<StudyPreviews>>>,
    ready: Option<StudyPreviews>,
}
impl App {
    pub(crate) fn start_study_tray(&mut self, id: u32) {
        self.start_study_tray_with(id, vec![]);
    }
    pub(crate) fn start_study_tray_with(&mut self, id: u32, poses: Vec<Vec<SceneEdit>>) {
        let Some(doc) = self.work.e.snapshot() else {
            return;
        };
        self.flow.guide.study_tray = Tray {
            ready: None,
            worker: thread::Builder::new()
                .name("irism-four-views".into())
                .spawn(move || {
                    let sheet = studies(&doc, StudySource::Scene(id), 0, &poses)?;
                    let cards = std::array::from_fn(|i| DisplayCard::from(&sheet, i));
                    Some(StudyPreviews {
                        sheet,
                        cards,
                        current: 0,
                    })
                })
                .ok(),
        };
    }
    pub(super) fn poll_study_tray(&mut self) -> bool {
        if self.work.busy()
            || self.drag != Drag::Idle
            || self.transform_ui.is_some()
            || self.coach.is_some()
        {
            return false;
        }
        let t = &mut self.flow.guide.study_tray;
        if t.ready
            .as_ref()
            .is_some_and(|r| !r.sheet.current_for(self.work.doc()))
        {
            t.ready = None;
            return true;
        }
        if t.worker.as_ref().is_some_and(|h| h.is_finished()) {
            t.ready = t
                .worker
                .take()
                .unwrap()
                .join()
                .ok()
                .flatten()
                .filter(|r| r.sheet.current_for(self.work.doc()));
            return t.ready.is_some();
        }
        false
    }
    pub(super) fn study_tray_height(&self, width: i32) -> i32 {
        if self.work.prefs.assists
            && self.h >= 465
            && width >= 305
            && self
                .flow
                .guide
                .study_tray
                .ready
                .as_ref()
                .is_some_and(|r| r.sheet.current_for(self.work.doc()))
        {
            ((self.h - 320) / 5).clamp(66, 131)
        } else {
            0
        }
    }
    pub(super) fn study_tray_controls(&self, r: RECT, out: &mut Vec<Element>) {
        let height = r.bottom - r.top - 65;
        if height <= 0 {
            return;
        }
        let width = (r.right - r.left - 34).min(1128);
        let x = (r.right + r.left - 34 - width) / 2;
        for (i, key) in SHOTS.into_iter().enumerate() {
            out.push((
                rect(
                    x + i as i32 * width / 4,
                    r.top + 65,
                    width / 4 - 5,
                    height - 5,
                ),
                Click::Cmd(key),
            ));
        }
        out.push((rect(x + width, r.top + 65, 25, 25), Click::Cmd(CLOSE)));
    }
    pub(super) fn choose_study_tray(&mut self, key: &str) {
        if key == CLOSE {
            self.flow.guide.study_tray = Tray::default();
            return;
        }
        let Some(i) = SHOTS.iter().position(|&v| v == key) else {
            return;
        };
        if let Some(r) = &mut self.flow.guide.study_tray.ready
            && r.sheet.switch_view(&mut self.work.e, i)
        {
            r.current = i;
            self.status = format!("{}　{}", layer_title(self.work.lang()), NAMES[i]);
        }
    }
    pub(super) unsafe fn paint_shot(&self, dc: HDC, r: RECT, cmd: &str, over: bool) {
        let Some(previews) = &self.flow.guide.study_tray.ready else {
            return;
        };
        if cmd == CLOSE {
            label(dc, r, "×", if over { HOT } else { FG }, 20, false, true);
            return;
        }
        let Some(i) = SHOTS.iter().position(|&v| v == cmd) else {
            return;
        };
        let card = &previews.cards[i];
        let active = previews.current == i;
        let border = if active {
            HOT
        } else if over {
            0x88b6d5
        } else {
            0x535961
        };
        boxy(dc, r, border, 6);
        let mut inner = r;
        InflateRect(&mut inner, -2, -2);
        boxy(dc, inner, 0x292c30, 5);
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        label(
            dc,
            rect(r.left + 2, r.top + 2, 23, h - 4),
            NAMES[i],
            if active { HOT } else { FG },
            15,
            true,
            true,
        );
        let size = previews.sheet.size();
        let mut total = (w - 30) / 2;
        let double = total >= 53;
        if !double {
            total = (w - 30).max(4);
        }
        for (j, img) in [&card.image, &card.values].into_iter().enumerate() {
            if !double && j == 0 {
                continue;
            }
            let dst = fit(
                rect(
                    r.left + 25 + if double { j as i32 * total } else { 0 },
                    r.top + 5,
                    total - 3,
                    h - 10,
                ),
                size,
            );
            dib(
                dc,
                dst,
                size[0] as i32,
                size[1] as i32,
                img.as_ptr().cast(),
                true,
            );
        }
    }
}
