//! Optional local sidecar. No file, layer or user profile enters the request.
use super::*;
pub(crate) mod v5;
use crate::publishing::{Form, Panel, caption, enable, value};
use irism_core::reference::{Joint, Quality, Scene, Vec3};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::mpsc,
};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED};

type Joints = [[f32; 3]; 20];
const FIRST: i32 = 38500;
const MSG: i32 = 38504;
const TEXT: i32 = 38505;
const BODY: i32 = 38506;
const ARMS: i32 = 38507;
const W: usize = 236;
const H: usize = 296;
fn tr(l: Lang, words: [&'static str; 5]) -> &'static str {
    words[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}
pub(crate) fn bundled() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(path)=std::env::var_os("IRISM_INTEGRATION_POSE"){
        let path=PathBuf::from(path);return complete(&path).then_some(path);
    }
    let dir = std::env::current_exe().ok()?.parent()?.join("pose");
    complete(&dir).then_some(dir)
}
fn complete(dir: &Path) -> bool {
    [
        "runtime/python.exe",
        "predict.py",
        "encoder.py",
        "kinematic.py",
        "model.safetensors",
        "tokenizer.json",
        "motion.safetensors",
        "language.safetensors",
    ]
    .iter()
    .all(|p| dir.join(p).is_file())
}
pub(super) fn available() -> bool {
    bundled().is_some()
}
fn form(l: Lang) -> Form {
    let mut f = Form::new(
        tr(
            l,
            [
                "文字擺姿勢",
                "文字摆姿势",
                "文章でポーズ",
                "Pose from text",
                "텍스트로 포즈 설정",
            ],
        ),
        506,
        310,
    );
    for (i, label) in [
        tr(l, ["動作描述", "动作描述", "動作", "Action", "동작 설명"]),
        tr(
            l,
            [
                "身體與腿",
                "身体与腿",
                "胴体と脚",
                "Torso and legs",
                "몸과 다리",
            ],
        ),
        tr(
            l,
            [
                "雙臂動作",
                "双臂动作",
                "腕の動き",
                "Arm movement",
                "팔 동작",
            ],
        ),
    ]
    .iter()
    .enumerate()
    {
        let y = 12 + 21 * i as u16;
        f.label(0, [10, y + 2, 80, 15], label);
        f.edit(TEXT + i as i32, [93, y, 402, 16], "");
    }
    f.label(0,[10,78,487,18],tr(l,["用一句話描述動作。後兩欄可留空，或單獨重述身體或手臂的姿勢。","用一句话描述动作。后两栏可留空，或单独重述身体或手臂的姿势。","動作を入力します。下の二欄では胴体や腕を個別に指定できます。","Describe an action. Optionally refine the body or arms separately in the next two fields.","동작을 입력하세요. 아래 두 칸에서 몸과 팔 동작을 따로 지정할 수 있습니다."]));
    for i in 0..4 {
        f.control(
            0x80,
            FIRST + i,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            [10 + 122 * i as u16, 97, 119, 144],
            &format!("{}", i + 1),
        );
    }
    f.label(
        MSG,
        [10, 247, 485, 22],
        tr(
            l,
            [
                "在本機運算。只擺人偶，不會加上道具。",
                "在本机运算。只摆人偶，不会添加道具。",
                "ローカル処理。ポーズのみで小物は追加しません。",
                "Runs locally. Only the figure is posed. Props are unchanged.",
                "로컬 처리. 인물의 자세만 바꾸고 소품은 추가하지 않습니다.",
            ],
        ),
    );
    f.button(
        IDOK,
        [316, 278, 90, 20],
        tr(
            l,
            [
                "產生候選",
                "生成候选",
                "候補を作成",
                "Generate",
                "후보 만들기",
            ],
        ),
    );
    f.button(
        IDCANCEL,
        [413, 278, 82, 20],
        tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
    );
    f
}
struct Job {
    child: Child,
    rx: mpsc::Receiver<Option<Vec<(Joints, Vec<u8>)>>>,
    start: Instant,
}
impl Drop for Job {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}
fn decode(bytes: &[u8]) -> Option<Vec<(Joints, Vec<u8>)>> {
    let frames: [Joints; 4] = serde_json::from_slice(bytes).ok()?;
    frames
        .into_iter()
        .map(|j| {
            if !j.iter().flatten().all(|x| x.is_finite() && x.abs() < 4.) {
                return None;
            }
            let mut scene = Scene {
                props: vec![],
                grid: false,
                ..Scene::default()
            };
            if !scene.apply_model_pose(j)
                && Joint::ALL.map(|id| scene.figures[0][id].to_array()) != j
            {
                return None;
            }
            let mut lo = Vec3::splat(10.);
            let mut hi = -lo;
            for point in j {
                lo = lo.min(Vec3::from_array(point));
                hi = hi.max(Vec3::from_array(point));
            }
            scene.camera.focus = (lo + hi) * 0.5;
            scene.camera.distance = 3.45;
            scene.camera.yaw = 35.;
            let mut image = scene.render(scene.camera, W, H, Quality::Preview);
            if image.len() != W * H * 4 {
                return None;
            }
            for p in image.chunks_exact_mut(4) {
                p.swap(0, 2);
            }
            Some((j, image))
        })
        .collect()
}
fn run(dir: &Path, fields: [String; 3], seed: u32) -> std::io::Result<Job> {
    let [text, body, arms] = fields;
    let bytes = serde_json::to_vec(&(text, body, arms, seed))?;
    let mut child = Command::new(dir.join("runtime/python.exe"))
        .args(["-I", "-B", "-X", "utf8"])
        .arg(dir.join("predict.py"))
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x08000000)
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(1);
    let job = Job {
        child,
        rx,
        start: Instant::now(),
    };
    thread::Builder::new()
        .name("pose-read".into())
        .spawn(move || {
            let wrote = input.write_all(&bytes).is_ok();
            drop(input);
            let mut buf = Vec::new();
            if wrote && output.take(32769).read_to_end(&mut buf).is_ok() && buf.len() <= 32768 {
                let result = decode(&buf);
                let _ = tx.send(result);
            }
        })?;
    Ok(job)
}
struct Picker {
    dir: PathBuf,
    l: Lang,
    seed: u32,
    job: Option<Job>,
    items: Vec<(Joints, Vec<u8>)>,
}
impl Picker {
    unsafe fn controls(&self, h: HWND) {
        for i in 0..4 {
            enable(h, FIRST + i, i < self.items.len() as i32);
            InvalidateRect(GetDlgItem(h, FIRST + i), null_mut(), 0);
        }
        for id in [IDOK, TEXT, BODY, ARMS] {
            enable(h, id, self.job.is_none());
        }
    }
    unsafe fn fail(&mut self, h: HWND) {
        self.job = None;
        KillTimer(h, 1);
        self.controls(h);
        caption(
            h,
            MSG,
            tr(
                self.l,
                [
                    "無法完成本機推論。請重試或改用姿勢圖庫。",
                    "无法完成本机推理。请重试或改用姿势图库。",
                    "ローカル推論に失敗しました。再試行するかポーズ一覧を使ってください。",
                    "Local inference failed. Retry or use the pose gallery.",
                    "로컬 추론 실패. 다시 시도하거나 포즈 모음을 이용하세요.",
                ],
            ),
        );
    }
}
impl Panel for Picker {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                self.controls(h);
                SetFocus(GetDlgItem(h, TEXT));
                return 0;
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_DRAWITEM if p != 0 && (FIRST..FIRST + 4).contains(&(w as i32)) => {
                let item = &*(p as *const DRAWITEMSTRUCT);
                let mut r = item.rcItem;
                let active = item.itemState & (ODS_FOCUS | ODS_SELECTED) != 0;
                paint::fill(item.hDC, r, if active { 0x6faee0 } else { 0x282b2e });
                if let Some((_, image)) = self.items.get(w - FIRST as usize) {
                    InflateRect(&mut r, -3, -3);
                    paint::dib(item.hDC, r, W as i32, H as i32, image.as_ptr().cast(), true);
                }
            }
            WM_TIMER if w == 1 => {
                if let Some(job) = &self.job {
                    match job.rx.try_recv() {
                        Ok(Some(result)) => {
                            self.job = None;
                            KillTimer(h, 1);
                            self.items = result;
                            self.controls(h);
                            SetFocus(GetDlgItem(h, FIRST));
                            caption(
                                h,
                                MSG,
                                tr(
                                    self.l,
                                    [
                                        "點選人偶套用，或修改描述再試一次。",
                                        "点选人偶应用，或修改描述再试一次。",
                                        "候補を選ぶか、説明を変更して再試行できます。",
                                        "Select a pose to apply it, or edit and try again.",
                                        "포즈를 선택하거나 설명을 바꾸고 다시 시도하세요.",
                                    ],
                                ),
                            );
                        }
                        Err(mpsc::TryRecvError::Empty) if job.start.elapsed().as_secs() < 120 => {}
                        _ => self.fail(h),
                    }
                }
            }
            WM_COMMAND => {
                let id = w as u16 as i32;
                if w >> 16 == EN_CHANGE as usize
                    && (TEXT..=ARMS).contains(&id)
                    && !self.items.is_empty()
                {
                    self.items.clear();
                    self.controls(h);
                } else if w >> 16 == 0 {
                    let focus = GetDlgCtrlID(GetFocus());
                    let id = if id == IDOK && (FIRST..FIRST + 4).contains(&focus) {
                        focus
                    } else {
                        id
                    };
                    if id == IDCANCEL {
                        EndDialog(h, 0);
                    } else if id == IDOK && self.job.is_none() {
                        let fields = [TEXT, BODY, ARMS].map(|key| value(h, key));
                        if fields[0].is_empty() {
                            SetFocus(GetDlgItem(h, TEXT));
                            return 1;
                        }
                        self.items.clear();
                        self.job = run(&self.dir, fields, self.seed).ok();
                        if self.job.is_none() || SetTimer(h, 1, 80, None) == 0 {
                            self.fail(h);
                        } else {
                            self.seed = self.seed.wrapping_add(1);
                            self.controls(h);
                            caption(
                                h,
                                MSG,
                                tr(
                                    self.l,
                                    [
                                        "正在計算人偶姿勢…",
                                        "正在计算人偶姿势…",
                                        "ポーズ計算中…",
                                        "Posing the figure…",
                                        "포즈 계산 중…",
                                    ],
                                ),
                            );
                        }
                    } else if (FIRST..FIRST + self.items.len() as i32).contains(&id) {
                        EndDialog(h, (id - FIRST + 1) as isize);
                    }
                } else {
                    return 0;
                }
            }
            _ => return 0,
        }
        1
    }
}
pub(super) unsafe fn choose(owner: HWND, l: Lang) -> Result<Option<Joints>, String> {
    let Some(dir) = bundled() else {
        return Ok(None);
    };
    let mut picker = Picker {
        dir,
        l,
        seed: 450,
        items: vec![],
        job: None,
    };
    let result = form(l).show(owner, true, &mut picker)?;
    Ok(picker
        .items
        .get(result.wrapping_sub(1) as usize)
        .map(|t| t.0))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_or_incomplete_pose_is_not_installed() {
        assert!(decode(b"[]").is_none());
        assert!(decode(&serde_json::to_vec(&[[[0.; 3]; 20]; 4]).unwrap()).is_none());
        assert!(!complete(Path::new("does-not-exist")));
    }
    #[test]
    fn bundled_cpu_to_native_previews() {
        let Some(dir) = std::env::var_os("IRISM_TEST_POSE").map(PathBuf::from) else {
            return;
        };
        assert!(complete(&dir));
        let job = run(
            &dir,
            [
                "坐在窗前看一本書".into(),
                "單膝跪地".into(),
                "雙手向前伸".into(),
            ],
            450,
        )
        .unwrap();
        let data = job
            .rx
            .recv_timeout(std::time::Duration::from_secs(90))
            .unwrap()
            .unwrap();
        assert_eq!(data.len(), 4);
        for (j, pixels) in data {
            assert_eq!(pixels.len(), W * H * 4);
            assert!(j[0][1] < 0.8);
        }
    }
}
