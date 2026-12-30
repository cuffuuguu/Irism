//! Explicit, per-stage artist presets. Only the menu reads these files.
//! Changing stage or accepting a workflow suggestion never selects a preset.
use super::*;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
};
#[cfg(test)]
mod tests;

const FILE: &str = "stage-brushes-v1.json";
const LIMIT: usize = 24;
const BYTES: u64 = 2 * 1024 * 1024;
type Book = BTreeMap<String, Vec<StoredBrush>>;

#[derive(Default)]
pub(super) struct Shelf {
    file: Option<PathBuf>,
    entries: Book,
}

type Names = [&'static str; 5];
fn tr(l: Lang, s: Names) -> &'static str {
    s[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}
pub(crate) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "階段常用筆刷",
            "阶段常用笔刷",
            "工程別の愛用ブラシ",
            "My stage brushes",
            "단계별 즐겨 쓰는 브러시",
        ],
    )
}

// Stable semantic keys keep comics and illustrations independent even for
// common stages. Indices are only used to cross the current workflow UI.
const ART: [(&str, Names); 7] = [
    ("art.compose", ["構圖", "构图", "構図", "Compose", "구도"]),
    ("art.draft", ["草稿", "草稿", "ラフ", "Sketch", "스케치"]),
    (
        "art.cleanup",
        ["清稿", "清稿", "清書", "Clean lines", "선 정리"],
    ),
    ("art.flats", ["底色", "底色", "下塗り", "Flats", "밑색"]),
    ("art.color", ["上色", "上色", "彩色", "Colour", "채색"]),
    (
        "art.lighting",
        ["光影", "光影", "光と影", "Light", "빛과 그림자"],
    ),
    ("art.polish", ["打磨", "打磨", "仕上げ", "Polish", "마무리"]),
];
const COMIC: [(&str, Names); 6] = [
    ("comic.pages", ["分頁", "分页", "ページ", "Pages", "페이지"]),
    (
        "comic.frames",
        ["分格", "分格", "コマ割り", "Panels", "칸 나누기"],
    ),
    ("comic.draft", ART[1].1),
    ("comic.cleanup", ART[2].1),
    (
        "comic.dialogue",
        ["對白", "对白", "セリフ", "Dialogue", "대사"],
    ),
    ("comic.tone", ["網點", "网点", "トーン", "Tone", "스크린톤"]),
];
fn stages(kind: WorkflowKind) -> &'static [(&'static str, Names)] {
    match kind {
        WorkflowKind::Blank => &[],
        WorkflowKind::Illustration => &ART,
        WorkflowKind::Comic => &COMIC,
    }
}
// The tutor accepts free text; use an editable, localised painting task
// rather than handing it a UI heading such as "Pages" or "Colour".
fn practice(l: Lang, key: &str) -> &'static str {
    tr(
        l,
        match key {
            "art.compose" | "comic.pages" => [
                "草稿的大明暗",
                "草稿的大明暗",
                "ラフの明暗",
                "Sketch light and dark masses",
                "스케치 명암",
            ],
            "art.draft" | "comic.draft" => ["草稿", "草稿", "ラフ", "Sketch", "스케치"],
            "art.cleanup" | "comic.cleanup" | "comic.frames" | "comic.dialogue" => [
                "清理線稿",
                "清理线稿",
                "線画を清書",
                "Clean up line art",
                "선화 정리",
            ],
            "art.flats" => [
                "大面積鋪底色",
                "大面积铺底色",
                "広い面の下塗り",
                "Block in flat colour",
                "넓은 면 밑색",
            ],
            "art.color" => [
                "用冷暖色塑造體積",
                "用冷暖色塑造体积",
                "色味で立体感を描く",
                "Model with warm and cool tints",
                "색온도로 입체감 표현",
            ],
            "art.lighting" => [
                "塑造明暗分組",
                "塑造明暗分组",
                "陰影付け",
                "Shading",
                "명암",
            ],
            "comic.tone" => [
                "細化顆粒肌理",
                "细化颗粒肌理",
                "粒の質感を仕上げる",
                "Detail the grain",
                "입자 디테일",
            ],
            _ => [
                "細化高光",
                "细化高光",
                "ハイライトの仕上げ",
                "Finishing highlights",
                "하이라이트 마무리",
            ],
        },
    )
}
fn same(a: &StoredBrush, b: &StoredBrush) -> bool {
    a.tool == b.tool
        && a.library_id == b.library_id
        && a.tip_controls == b.tip_controls
        && a.size == b.size
        && a.dynamics == b.dynamics
        && a.opacity == b.opacity
}
fn caption(b: &StoredBrush, l: Lang) -> String {
    let name = if b.library_id.is_some() {
        &b.name
    } else {
        b.tool.title(l)
    };
    let pressure = tr(l, ["筆壓", "笔压", "筆圧", "Pressure", "필압"]);
    format!(
        "{name}   ·   {} px   ·   {:.0}%   ·   {pressure} γ {:.2}",
        b.size,
        f32::from(b.opacity) / 2.55,
        b.dynamics.gamma
    )
}

enum Change {
    Add(StoredBrush),
    Remove(usize),
    Pin(usize),
}

impl Shelf {
    fn load(&mut self, path: &Path) -> io::Result<()> {
        if self.file.as_deref() == Some(path) {
            return Ok(());
        }
        let data = match fs::File::open(path) {
            Ok(file) => {
                let mut bytes = vec![];
                file.take(BYTES + 1).read_to_end(&mut bytes)?;
                if bytes.len() as u64 > BYTES {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let data: Book = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
                for (stage, brushes) in &data {
                    if !ART.iter().chain(&COMIC).any(|(key, _)| stage == key)
                        || brushes.len() > LIMIT
                        || brushes.iter().any(|b| {
                            !b.valid()
                                || b.name.trim().is_empty()
                                || b.name.chars().any(char::is_control)
                                || (b.library_id.is_none() && b.tip_controls.is_some())
                        })
                    {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                }
                data
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Book::new(),
            Err(e) => return Err(e),
        };
        self.file = Some(path.to_owned());
        self.entries = data;
        Ok(())
    }
    fn list(&self, key: &str) -> &[StoredBrush] {
        self.entries.get(key).map_or(&[], Vec::as_slice)
    }
    fn update(&mut self, key: &str, change: Change) -> io::Result<()> {
        let path = self.file.as_ref().ok_or(io::ErrorKind::NotFound)?;
        let mut next = self.entries.clone();
        let list = next.entry(key.to_owned()).or_default();
        match change {
            Change::Add(b)
                if b.valid() && list.len() < LIMIT && !list.iter().any(|e| same(e, &b)) =>
            {
                list.push(b)
            }
            Change::Pin(i) if i < list.len() => list[..=i].rotate_right(1),
            Change::Remove(i) if i < list.len() => {
                list.remove(i);
            }
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        }
        if list.is_empty() {
            next.remove(key);
        }
        let bytes = serde_json::to_vec_pretty(&next).map_err(io::Error::other)?;
        if bytes.len() as u64 > BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // A failed write must leave the live list and the previous file intact.
        let temp = path.with_extension(format!("{}.part", std::process::id()));
        let mut file = fs::File::create_new(&temp)?;
        let committed = (|| {
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, path)
        })();
        if let Err(err) = committed {
            let _ = fs::remove_file(&temp);
            return Err(err);
        }
        self.entries = next;
        Ok(())
    }
}

fn menu(
    l: Lang,
    name: &str,
    brushes: &[StoredBrush],
    current: Option<&StoredBrush>,
    assists: bool,
) -> Menu {
    let mut m = Menu::new("stage_brushes", title(l));
    m.add(
        "heading",
        &format!("{}  ·  {name}    {}", title(l), brushes.len()),
    )
    .enabled = false;
    for (i, b) in brushes.iter().enumerate() {
        m.mark(
            &format!("pick.{i}"),
            &format!("{}    {}", i + 1, caption(b, l)),
            current.is_some_and(|c| same(c, b)),
        );
    }
    let duplicate = current.is_some_and(|c| brushes.iter().any(|b| same(c, b)));
    let add = match current {
        None => tr(
            l,
            [
                "請先選取已安裝的筆刷",
                "请先选择已安装的笔刷",
                "先に登録済みのブラシを選択",
                "Select an installed brush first",
                "먼저 설치된 브러시를 선택하세요",
            ],
        )
        .to_owned(),
        Some(_) if duplicate => tr(
            l,
            [
                "目前筆刷已加入",
                "当前笔刷已添加",
                "この設定は登録済みです",
                "Current settings already saved",
                "현재 설정이 이미 저장됨",
            ],
        )
        .to_owned(),
        Some(_) if brushes.len() >= LIMIT => tr(
            l,
            [
                "已滿 24 支，請先移除一支",
                "已满 24 支，请先移除一支",
                "上限の24本です。先に1本外してください",
                "24 brushes saved. Remove one first.",
                "24개가 저장되어 있어요. 하나를 먼저 빼세요.",
            ],
        )
        .to_owned(),
        Some(b) => format!(
            "{}   ·   {}",
            tr(
                l,
                [
                    "加入目前筆刷",
                    "添加当前笔刷",
                    "現在のブラシを追加",
                    "Add current brush",
                    "현재 브러시 추가"
                ]
            ),
            caption(b, l)
        ),
    };
    let row = m.add("add", &add);
    row.divider = !brushes.is_empty();
    row.enabled = current.is_some() && !duplicate && brushes.len() < LIMIT;
    if brushes.len() > 1 {
        m.add(
            "pin",
            tr(
                l,
                [
                    "移到第一位…",
                    "移到第一位…",
                    "先頭に移動…",
                    "Move to first place…",
                    "맨 위로 이동…",
                ],
            ),
        );
    }
    if !brushes.is_empty() {
        m.add(
            "remove",
            tr(
                l,
                [
                    "從此階段移除…",
                    "从此阶段移除…",
                    "この工程から外す…",
                    "Remove from this stage…",
                    "이 단계에서 제외…",
                ],
            ),
        );
    }
    m.add(
        "other",
        tr(
            l,
            [
                "管理其他階段…",
                "管理其他阶段…",
                "ほかの工程を管理…",
                "Manage other stages…",
                "다른 단계 관리…",
            ],
        ),
    );
    let teach = m.add(
        "teach",
        tr(
            l,
            [
                "系統建議與試筆…",
                "系统建议与试笔…",
                "ブラシの提案と試し描き…",
                "Brush suggestions and practice…",
                "브러시 추천 및 시험 그리기…",
            ],
        ),
    );
    teach.divider = true;
    teach.enabled = assists;
    m
}

fn storage_error(l: Lang, e: io::Error) -> String {
    format!(
        "{}\n{e}",
        tr(
            l,
            [
                "無法讀寫階段筆刷設定。原清單已保留。",
                "无法读写阶段笔刷设置。原列表已保留。",
                "工程別の設定を読み書きできません。元の一覧を保持しました。",
                "Could not access stage brushes. The original list was kept.",
                "단계별 브러시 설정을 읽거나 쓸 수 없어 원래 목록을 유지했어요."
            ]
        )
    )
}

impl App {
    fn use_stage_brush(&mut self, b: &StoredBrush) -> Result<(), String> {
        let l = self.work.lang();
        self.work.use_brush_snapshot(b).map_err(|_| {
            tr(l,[
                "筆刷無法使用，請確認本機筆刷庫。原筆刷未變更。",
                "笔刷无法使用，请检查本地笔刷库。原笔刷未更改。",
                "ブラシが見つかりません。現在のブラシを維持しました。",
                "Brush unavailable. Check the local library. Current brush unchanged.",
                "브러시를 사용할 수 없어요. 로컬 라이브러리를 확인하세요. 기존 브러시를 유지했어요."
            ]).to_owned()
        })?;
        if b.library_id.is_none()
            && let Some(i) = Tool::BRUSHES.iter().position(|&t| t == b.tool)
        {
            self.flow.last_brush[i] = None;
        }
        self.transparent = false;
        self.reveal_subtool();
        self.save_due = true;
        self.status = caption(b, l);
        Ok(())
    }

    pub(crate) unsafe fn stage_brush_popup(
        &mut self,
        h: HWND,
        kind: WorkflowKind,
        mut index: usize,
    ) -> Result<(), String> {
        let choices = stages(kind);
        if choices.is_empty() || self.work.busy() || self.drag != Drag::Idle {
            return Ok(());
        }
        index = index.min(choices.len() - 1);
        let l = self.work.lang();
        self.stage_brushes
            .load(&self.session.with_file_name(FILE))
            .map_err(|e| storage_error(l, e))?;
        loop {
            let (key, names) = choices[index];
            let name = tr(l, names);
            let current = self.work.brush_snapshot();
            let presets = self.stage_brushes.list(key);
            let m = menu(l, name, presets, current.as_ref(), self.work.prefs.assists);
            let Some(choice) = dialogs::popup(h, &m, None) else {
                return Ok(());
            };
            let change = match choice.key.as_str() {
                "add" => current.map(Change::Add),
                "pin" | "remove" => {
                    let mut select = Menu::new("stage_presets", &choice.title);
                    select
                        .add("heading", &format!("{name}   ·   {}", choice.title))
                        .enabled = false;
                    for (i, b) in presets.iter().enumerate() {
                        select.add(&i.to_string(), &format!("{}    {}", i + 1, caption(b, l)));
                    }
                    let Some(i) =
                        dialogs::popup(h, &select, None).and_then(|v| v.key.parse::<usize>().ok())
                    else {
                        return Ok(());
                    };
                    Some(if choice.key == "pin" {
                        Change::Pin(i)
                    } else {
                        Change::Remove(i)
                    })
                }
                "other" => {
                    let mut select = Menu::new("stage_list", title(l));
                    for (i, (k, n)) in choices.iter().enumerate() {
                        select.mark(
                            &i.to_string(),
                            &format!(
                                "{}    {}   ({})",
                                i + 1,
                                tr(l, *n),
                                self.stage_brushes.list(k).len()
                            ),
                            i == index,
                        );
                    }
                    let Some(i) =
                        dialogs::popup(h, &select, None).and_then(|v| v.key.parse::<usize>().ok())
                    else {
                        return Ok(());
                    };
                    index = i;
                    continue;
                }
                "teach" => {
                    self.suggest_brushes(practice(l, key));
                    return Ok(());
                }
                key => {
                    if let Some(b) = key
                        .strip_prefix("pick.")
                        .and_then(|v| v.parse::<usize>().ok())
                        .and_then(|i| presets.get(i))
                        .cloned()
                    {
                        return self.use_stage_brush(&b);
                    }
                    return Ok(());
                }
            };
            if let Some(change) = change {
                self.stage_brushes
                    .update(key, change)
                    .map_err(|e| storage_error(l, e))?;
                self.status = format!(
                    "{}  ·  {name}  ({})",
                    title(l),
                    self.stage_brushes.list(key).len()
                );
            }
            return Ok(());
        }
    }
}
