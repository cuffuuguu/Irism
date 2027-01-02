//! Eight manually selected brush groups. Switching groups never changes the pen.
use super::*;
use crate::migration::tr;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
};


const FILE: &str = "stage-brushes-v1.json";
const SELECTED: &str = "favorite-group.txt";
const LIMIT: usize = 24;
// Keep the v1 file and backup keys intact. Each row of this table is one
// manual group, in the same order as the portable hosts' eight slots.
pub(crate) const GROUPS: [&[&str]; 8] = [
    &["comic.pages", "blank"],
    &["art.draft", "comic.draft"],
    &["art.cleanup", "comic.cleanup"],
    &["art.color"],
    &["art.polish"],
    &["art.compose", "comic.frames"],
    &["art.flats", "comic.dialogue"],
    &["art.lighting", "comic.tone"],
];
const BYTES: u64 = 2 * 1024 * 1024;
pub(crate) type Book = BTreeMap<String, Vec<StoredBrush>>;

#[derive(Default)]
pub(super) struct Shelf {
    file: Option<PathBuf>,
    entries: Book,
    active: usize,
}

pub(crate) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "常用筆刷收藏組",
            "常用画笔收藏组",
            "お気に入りブラシのグループ",
            "Favorite brush groups",
            "즐겨찾는 브러시 그룹",
        ],
    )
}

fn group_name(l: Lang, i: usize) -> String {
    let group = tr(l, ["收藏組", "收藏组", "グループ", "Group", "그룹"]);
    format!("{group} {}", i + 1)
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

fn validated(book: Book) -> io::Result<Book> {
    if book.iter().any(|(key, rows)| {
        !GROUPS.iter().any(|keys| keys.contains(&key.as_str()))
            // An earlier preview combined two full 24-item lists under this key.
            || rows.len() > if key == "art.draft" { 2 * LIMIT } else { LIMIT }
            || rows.iter().any(|b| {
                !b.valid() || b.name.trim().is_empty() || b.name.chars().any(char::is_control)
                    || (b.library_id.is_none() && b.tip_controls.is_some())
            })
    }) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(book)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = path.with_extension(format!("{}.part", std::process::id()));
    let mut file = fs::File::create_new(&temp)?;
    let committed = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if let Err(err) = committed {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    Ok(())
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
                validated(data)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Book::new(),
            Err(e) => return Err(e),
        };
        self.active = fs::File::open(path.with_file_name(SELECTED))
            .ok()
            .and_then(|mut f| {
                let mut b = [0; 2];
                (f.read(&mut b).ok()? == 1 && (b'1'..=b'8').contains(&b[0]))
                    .then(|| (b[0] - b'1') as usize)
            })
            .unwrap_or_default();
        self.file = Some(path.to_owned());
        self.entries = data;
        Ok(())
    }
    pub(crate) fn snapshot(&mut self, dir: &Path) -> io::Result<Book> {
        self.load(&dir.join(FILE))?;
        Ok(self.entries.clone())
    }
    pub(crate) fn replace(&mut self, dir: &Path, next: Book) -> io::Result<()> {
        self.load(&dir.join(FILE))?;
        self.save(&dir.join(FILE), validated(next)?)
    }
    fn choose(&mut self, i: usize) -> io::Result<()> {
        if i >= GROUPS.len() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let path = self.file.as_ref().ok_or(io::ErrorKind::NotFound)?;
        write_atomic(&path.with_file_name(SELECTED), &[b'1' + i as u8])?;
        self.active = i;
        Ok(())
    }
    fn count(&self, index: usize) -> usize {
        GROUPS[index]
            .iter()
            .filter_map(|key| self.entries.get(*key))
            .map(Vec::len)
            .sum()
    }
    fn list(&self, index: usize) -> Vec<StoredBrush> {
        GROUPS[index]
            .iter()
            .filter_map(|key| self.entries.get(*key))
            .flatten()
            .cloned()
            .collect()
    }
    fn update(&mut self, index: usize, change: Change) -> io::Result<()> {
        let path = self.file.as_ref().ok_or(io::ErrorKind::NotFound)?;
        let keys = GROUPS.get(index).ok_or(io::ErrorKind::InvalidInput)?;
        let mut next = self.entries.clone();
        let mut list = self.list(index);
        match change {
            Change::Add(b)
                if b.valid() && list.len() < LIMIT && !list.iter().any(|e| same(e, &b)) =>
            {
                let key = keys
                    .iter()
                    .rev()
                    .copied()
                    .find(|k| next.contains_key(*k))
                    .unwrap_or(keys[0]);
                next.entry(key.to_owned()).or_default().push(b);
            }
            Change::Pin(i) if i < list.len() => {
                list[..=i].rotate_right(1);
                let mut reordered = list.into_iter();
                for key in *keys {
                    if let Some(rows) = next.get_mut(*key) {
                        *rows = reordered.by_ref().take(rows.len()).collect();
                    }
                }
            }
            Change::Remove(mut i) if i < list.len() => {
                for key in *keys {
                    let Some(rows) = next.get_mut(*key) else {
                        continue;
                    };
                    if i < rows.len() {
                        rows.remove(i);
                        if rows.is_empty() {
                            next.remove(*key);
                        }
                        break;
                    }
                    i -= rows.len();
                }
            }
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        }
        self.save(&path.clone(), validated(next)?)
    }
    fn save(&mut self, path: &Path, next: Book) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&next).map_err(io::Error::other)?;
        if bytes.len() as u64 > BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        write_atomic(path, &bytes)?;
        self.entries = next;
        Ok(())
    }
}

fn menu(
    l: Lang,
    index: usize,
    brushes: &[StoredBrush],
    current: Option<&StoredBrush>,
    assists: bool,
) -> Menu {
    let mut m = Menu::new("brush_groups", title(l));
    m.add(
        "other",
        &format!("{}   ({})    ▸", group_name(l, index), brushes.len()),
    );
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
                "已額滿，請先移除一支",
                "已满，请先移除一支",
                "上限です。先に1本外してください",
                "Shelf full. Remove one first.",
                "한도에 도달했습니다. 하나를 먼저 빼세요.",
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
                    "從此組移除…",
                    "从此组移除…",
                    "このグループから外す…",
                    "Remove from group…",
                    "이 그룹에서 제외…",
                ],
            ),
        );
    }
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
                "無法讀寫筆刷收藏組，已保留原清單。",
                "无法读写画笔收藏组，已保留原列表。",
                "ブラシグループを読み書きできません。元の一覧を保持しました。",
                "Could not access favorite brush groups. The original list was kept.",
                "브러시 그룹을 읽거나 쓸 수 없어 원래 목록을 유지했어요."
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

    #[allow(dead_code)]
    pub(crate) unsafe fn stage_brush_popup(
        &mut self,
        h: HWND,
        _kind: irism_core::WorkflowKind,
        _index: usize,
    ) -> Result<(), String> {
        self.brush_groups_popup(h)
    }

    pub(crate) unsafe fn brush_groups_popup(&mut self, h: HWND) -> Result<(), String> {
        if self.work.busy() || self.drag != Drag::Idle {
            return Ok(());
        }
        let l = self.work.lang();
        self.stage_brushes
            .load(&self.session.with_file_name(FILE))
            .map_err(|e| storage_error(l, e))?;
        loop {
            let index = self.stage_brushes.active;
            let name = group_name(l, index);
            let current = self.work.brush_snapshot();
            let presets = self.stage_brushes.list(index);
            let m = menu(
                l,
                index,
                &presets,
                current.as_ref(),
                self.work.prefs.assists,
            );
            let Some(choice) = dialogs::popup(h, &m, None) else {
                return Ok(());
            };
            let change = match choice.key.as_str() {
                "add" => current.map(Change::Add),
                "pin" | "remove" => {
                    let mut select = Menu::new("group_presets", &choice.title);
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
                    let mut select = Menu::new("brush_group_list", title(l));
                    for i in 0..GROUPS.len() {
                        select.mark(
                            &i.to_string(),
                            &format!("{}   ({})", group_name(l, i), self.stage_brushes.count(i)),
                            i == index,
                        );
                    }
                    let Some(i) =
                        dialogs::popup(h, &select, None).and_then(|v| v.key.parse::<usize>().ok())
                    else {
                        return Ok(());
                    };
                    self.stage_brushes
                        .choose(i)
                        .map_err(|e| storage_error(l, e))?;
                    continue;
                }
                "teach" => {
                    self.open_coach(false);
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
                    .update(index, change)
                    .map_err(|e| storage_error(l, e))?;
                self.status = format!(
                    "{}  ·  {name}  ({})",
                    title(l),
                    self.stage_brushes.count(index)
                );
            }
            return Ok(());
        }
    }
}
