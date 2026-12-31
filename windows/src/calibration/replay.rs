//! Only the independent scratch rectangle can produce contact events.
//! Never persist recordings as preferences, or forward playback to the app.
use super::*;
use irism_core::pen_input::{MAX_BYTES, MAX_MS, PenRecording};
use migration::tr;
use std::{
    fs::File,
    io::{Read, Write},
    path::{Component, Prefix},
};

pub(super) const RECORD: i32 = 211;
pub(super) const STOP: i32 = 212;
pub(super) const PLAY: i32 = 213;
pub(super) const SAVE: i32 = 214;
pub(super) const LOAD: i32 = 215;
pub(super) const TIMER: usize = 0x4952;
const EXT: &str = "irispen";

pub(super) fn controls(f: &mut Form, lang: Lang) {
    for (id, x, w, text) in [
        (
            RECORD,
            10,
            96,
            [
                "記錄試筆",
                "记录试笔",
                "試し描きを記録",
                "Record strokes",
                "시험 필기 기록",
            ],
        ),
        (STOP, 110, 60, ["停止", "停止", "停止", "Stop", "중지"]),
        (PLAY, 174, 70, ["重播", "重播", "再生", "Replay", "재생"]),
        (
            SAVE,
            253,
            83,
            [
                "另存紀錄…",
                "另存记录…",
                "記録を保存…",
                "Save copy…",
                "기록 저장…",
            ],
        ),
        (
            LOAD,
            340,
            83,
            [
                "載入紀錄…",
                "载入记录…",
                "記録を開く…",
                "Load…",
                "기록 열기…",
            ],
        ),
    ] {
        f.button(id, [x, 232, w, 20], tr(lang, text));
    }
}

// A filename is used only during a user-initiated file operation.
// Reject network shares, device namespaces and NTFS alternate streams.
fn local_file(path: &Path) -> bool {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(EXT))
    {
        return false;
    }
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return false;
    };
    let Prefix::Disk(drive) = prefix.kind() else {
        return false;
    };
    let root = [drive as u16, b':' as u16, b'\\' as u16, 0];
    let kind = unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) };
    // DRIVE_REMOVABLE, DRIVE_FIXED, DRIVE_RAMDISK
    matches!(kind, 2 | 3 | 6)
        && !components.any(|part| part.as_os_str().as_encoded_bytes().contains(&b':'))
}
fn write_file(path: &Path, recording: &PenRecording) -> std::io::Result<()> {
    if !local_file(path) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let data = recording.to_json().ok_or(std::io::ErrorKind::InvalidData)?;
    let mut file = File::create_new(path)?;
    file.write_all(&data)?;
    file.sync_all()
}
fn read_file(path: &Path) -> Option<PenRecording> {
    if !local_file(path) {
        return None;
    }
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || info.len() > MAX_BYTES as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(info.len() as usize);
    File::open(path)
        .ok()?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_BYTES {
        return None;
    }
    PenRecording::from_json(&bytes)
        .filter(|clip| clip.events().iter().any(|e| e.phase == PenPhase::Down))
}

struct Playback {
    events: Vec<PenEvent>,
    next: usize,
    since: Instant,
}
#[derive(Default)]
pub(super) struct Tape {
    capture: Option<(PenRecording, Instant)>,
    pub(super) clip: Option<PenRecording>,
    play: Option<Playback>,
}
impl Tape {
    pub(super) fn busy(&self) -> bool {
        self.capture.is_some() || self.play.is_some()
    }
    pub(super) fn playing(&self) -> bool {
        self.play.is_some()
    }
    pub(super) fn recording(&self) -> bool {
        self.capture.is_some()
    }
    pub(super) unsafe fn buttons(&self, h: HWND) {
        let idle = !self.busy();
        for id in [
            RECORD, LOAD, AUTO, LINEAR, ALIGN, BUTTONS, RESET, CLEAR, MODE, ISSUE, IDOK,
        ] {
            publishing::enable(h, id, idle);
        }
        publishing::enable(h, STOP, !idle);
        for id in [PLAY, SAVE] {
            publishing::enable(h, id, idle && self.clip.is_some());
        }
    }
    pub(super) unsafe fn status(&self, h: HWND, lang: Lang) {
        let (points, seconds) = if lang == Lang::Ja { ("点", "秒") } else { ("pts", "s") };
        let msg = if let Some((clip, started)) = &self.capture {
            format!(
                "● {}    {} / {} {seconds}    ·    {} {points}",
                tr(
                    lang,
                    [
                        "僅記錄試筆區，停止後可另存",
                        "仅记录试笔区，停止后可另存",
                        "試し描きを記録中です。停止後に保存できます。",
                        "Recording pad only. Stop to save.",
                        "시험 영역 기록 중. 중지 후 저장 가능"
                    ]
                ),
                started.elapsed().as_secs(),
                MAX_MS / 1000,
                clip.events().len()
            )
        } else if let Some(player) = &self.play {
            format!(
                "▶ {}    {} / {} {points}",
                tr(
                    lang,
                    [
                        "正在重播，使用目前的筆壓曲線",
                        "正在重播，使用当前的笔压曲线",
                        "現在の筆圧設定で再生中",
                        "Playing with current response curve",
                        "현재 필압 곡선으로 재생 중"
                    ]
                ),
                player.next,
                player.events.len()
            )
        } else if let Some(clip) = &self.clip {
            format!(
                "{}    ·    {} {points}    ·    {:.2} {seconds}",
                tr(
                    lang,
                    [
                        "可重播或另存。新紀錄會取代本次紀錄。",
                        "可重播或另存。新记录会取代本次记录。",
                        "再生または保存できます。新たに記録すると上書きされます。",
                        "Replay or save. A new recording replaces this one.",
                        "재생 또는 저장 가능. 새 기록이 이 기록을 대체합니다."
                    ]
                ),
                clip.events().len(),
                clip.events().last().map_or(0, |e| e.ms) as f32 / 1000.
            )
        } else {
            tr(lang,["點曲線區加點，拖曳調整，右鍵移除。只記錄白板筆跡，另存才寫入檔案。","点曲线区加点，拖动调整，右键移除。只记录白板笔迹，另存才写入文件。","カーブをクリックして制御点を追加し、ドラッグで調整、右クリックで削除します。記録は試し描きの範囲内に限られます。","Click to add a point, drag to adjust, right-click to remove. Only pad strokes are recorded. Save to keep them.","클릭으로 점 추가, 끌어서 조정, 우클릭으로 삭제합니다. 시험 영역의 획만 기록하며 저장해야 파일이 생성됩니다."]).to_owned()
        };
        caption(h, STATUS, &msg);
    }
}
impl Pad {
    unsafe fn files(&mut self, h: HWND, open: bool) {
        if let Some(t) = &self.tablet {
            t.active(false);
        }
        let path = dialogs::pick_file(
            h,
            open,
            "Irism (*.irispen)\0*.irispen\0",
            EXT,
            if open { "" } else { "Irism.irispen" },
            false,
        );
        if let Some(t) = &self.tablet {
            t.active(true);
        }
        let Some(path) = path else {
            return;
        };
        let text = if open {
            if let Some(clip) = read_file(&path) {
                self.tape.clip = Some(clip);
                self.clear(h);
                [
                    "已載入，按「重播」檢視。",
                    "已载入，按「重播」检视。",
                    "読み込みました。「再生」で確認できます。",
                    "Loaded. Press Replay to view.",
                    "로드 완료. 재생을 누르세요.",
                ]
            } else {
                [
                    "無法載入。請選擇有效的本機 .irispen 紀錄。",
                    "无法载入。请选择有效的本机 .irispen 记录。",
                    "このパソコンに保存した有効な .irispen ファイルを選んでください。",
                    "Choose a valid local .irispen recording.",
                    "올바른 로컬 .irispen 파일을 선택하세요.",
                ]
            }
        } else if let Some(clip) = &self.tape.clip {
            match write_file(&path, clip) {
                Ok(()) => [
                    "已另存試筆紀錄。",
                    "已另存试笔记录。",
                    "記録を保存しました。",
                    "Recording saved.",
                    "기록이 저장되었습니다.",
                ],
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => [
                    "未覆寫原檔，請使用新檔名。",
                    "未覆盖原文件，请使用新文件名。",
                    "同名のファイルがあります。別の名前で保存してください。",
                    "File exists. Choose a new name.",
                    "다른 파일 이름을 선택하세요.",
                ],
                Err(_) => [
                    "另存失敗，請選擇可寫入的本機資料夾。",
                    "另存失败，请选择可写入的本机文件夹。",
                    "保存できません。書き込み可能なローカルフォルダを選んでください。",
                    "Could not save. Choose a writable local folder.",
                    "저장 가능한 로컬 폴더를 선택하세요.",
                ],
            }
        } else {
            return;
        };
        caption(h, STATUS, tr(self.lang, text));
    }
    pub(super) unsafe fn transport(&mut self, h: HWND, id: i32) {
        if id == STOP {
            self.stop_tape(h);
            return;
        }
        if self.tape.busy() {
            return;
        }
        if matches!(id, SAVE | LOAD) {
            self.files(h, id == LOAD);
            return;
        }
        let area = region(h, false);
        let (w, b) = (
            (area.right - area.left) as u32,
            (area.bottom - area.top) as u32,
        );
        let ready = match id {
            RECORD => {
                PenRecording::new(w, b).map(|clip| self.tape.capture = Some((clip, Instant::now())))
            }
            PLAY => self
                .tape
                .clip
                .as_ref()
                .and_then(|clip| clip.replay(w, b))
                .map(|events| {
                    self.tape.play = Some(Playback {
                        events,
                        next: 0,
                        since: Instant::now(),
                    })
                }),
            _ => return,
        };
        if ready.is_none() || SetTimer(h, TIMER, if id == PLAY { 16 } else { 200 }, None) == 0 {
            self.tape.capture = None;
            self.tape.play = None;
            caption(
                h,
                STATUS,
                tr(
                    self.lang,
                    [
                        "無法開始，請重新開啟試筆視窗。",
                        "无法开始，请重新打开试笔窗口。",
                        "［試し描きと筆圧調整］を開き直してください。",
                        "Reopen the scratch pad and try again.",
                        "시험 창을 다시 열어 주세요.",
                    ],
                ),
            );
            return;
        }
        self.clear(h);
        SetFocus(GetDlgItem(h, STOP));
        self.tick(h);
    }
    pub(super) unsafe fn stop_tape(&mut self, h: HWND) {
        if !self.tape.busy() {
            return;
        }
        KillTimer(h, TIMER);
        self.tape.play = None;
        let mut empty = false;
        if let Some((mut clip, _)) = self.tape.capture.take() {
            clip.stop();
            empty = clip.events().is_empty();
            if !empty {
                self.tape.clip = Some(clip);
            }
        }
        self.active = None;
        self.pointer = None;
        if GetCapture() == h {
            ReleaseCapture();
        }
        self.tape.buttons(h);
        if empty {
            caption(
                h,
                STATUS,
                tr(
                    self.lang,
                    [
                        "沒有記錄到試筆，原紀錄保持不變。",
                        "没有记录到试笔，原记录保持不变。",
                        "試し描きがないため、前の記録を残しました。",
                        "No strokes recorded. Previous recording kept.",
                        "새 필기가 없어 이전 기록을 유지합니다.",
                    ],
                ),
            );
        } else {
            self.tape.status(h, self.lang);
        }
    }
    pub(super) unsafe fn push_contact(&mut self, h: HWND, e: PenEvent) {
        if let Some((clip, start)) = &mut self.tape.capture {
            if start.elapsed().as_millis() < MAX_MS as u128 {
                clip.record(e);
                if !clip.is_full() {
                    return;
                }
            }
            self.stop_tape(h);
        }
    }
    // End at the last accepted local point, even if capture was lost
    // somewhere on a different screen or over a dialog button.
    pub(super) unsafe fn lift(&mut self, h: HWND, phase: PenPhase, ms: u32) {
        self.finished_tip = phase == PenPhase::Up
            && self.active.is_some()
            && self.peak > 0.
            && self.dots.last().is_some_and(|d| !d.eraser);
        self.live.finish(matches!(phase,PenPhase::Cancel|PenPhase::Leave));
        self.active = None;
        if let Some((clip, _)) = &self.tape.capture
            && let Some(&last) = clip.events().last()
            && matches!(last.phase, PenPhase::Down | PenPhase::Move)
        {
            self.push_contact(
                h,
                PenEvent {
                    phase,
                    ms,
                    slot: 0,
                    pressure: None,
                    buttons: 0,
                    tilt_x: None,
                    tilt_y: None,
                    roll: None,
                    ..last
                },
            );
        }
    }
    pub(super) unsafe fn tick(&mut self, h: HWND) {
        if let Some(play) = &self.tape.play {
            self.advance(
                h,
                play.since.elapsed().as_millis().min(MAX_MS as u128) as u32,
            );
        } else if let Some((_, then)) = &self.tape.capture {
            if then.elapsed().as_millis() >= MAX_MS as u128 {
                self.stop_tape(h);
            } else {
                self.tape.status(h, self.lang);
            }
        }
    }
    pub(super) unsafe fn advance(&mut self, h: HWND, elapsed: u32) {
        let Some(player) = &self.tape.play else {
            return;
        };
        let r = region(h, false);
        let start = player.next;
        let mut next = start;
        let mut last = None;
        while let Some(&e) = player.events.get(next) {
            if e.ms > elapsed {
                break;
            }
            next += 1;
            if matches!(e.phase, PenPhase::Down | PenPhase::Move) {
                self.dots.push(Dot {
                    p: POINT {
                        x: (r.left + e.x.round() as i32).clamp(r.left, r.right - 1),
                        y: (r.top + e.y.round() as i32).clamp(r.top, r.bottom - 1),
                    },
                    force: self.preview_force(e),
                    start: e.phase == PenPhase::Down,
                    eraser: e.eraser,
                });
                last = Some(e);
            }
        }
        let done = next == player.events.len();
        if let Some(player) = &mut self.tape.play {
            player.next = next;
        }
        if let Some(e) = last {
            let axis = |v: Option<f32>| v.map_or_else(|| "–".to_owned(), |v| format!("{v:.0}°"));
            let pressure = e
                .pressure
                .map_or_else(|| "–".to_owned(), |p| format!("{:.0}%", p * 100.));
            caption(
                h,
                METER,
                &format!(
                    "{:?}  ·  {}  ·  X {}  Y {}  ↻ {}  ·  0x{:X}",
                    e.source,
                    pressure,
                    axis(e.tilt_x),
                    axis(e.tilt_y),
                    axis(e.roll),
                    e.buttons
                ),
            );
            InvalidateRect(h, &r, 0);
        }
        if done {
            self.stop_tape(h);
        } else if next != start {
            self.tape.status(h, self.lang);
        }
    }
}
