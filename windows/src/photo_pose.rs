//! Opt-in photo pose transfer. The local child receives only a bounded RGB
//! buffer over stdin, never a user path, project, clipboard or credentials.
use super::*;
use crate::photo_review::Choice;
use irism_core::reference::{PhotoPose, Scene, SceneEdit, pose_photo};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

fn tr(l: Lang, t: [&'static str; 5]) -> &'static str {
    t[match l {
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
            "從照片讀取姿勢…",
            "从照片读取姿势…",
            "写真からポーズを読み込む…",
            "Read pose from photo…",
            "사진에서 포즈 읽기…",
        ],
    )
}
struct Readout {
    rgb: Vec<u8>,
    size: [usize; 2],
    people: Vec<PhotoPose>,
}
type Identity = (u128, usize, u64);
fn identity(a: &App) -> Identity {
    let d = a.work.doc();
    (d.id(), d.page_index(), d.version())
}
pub(super) struct Job {
    handle: Option<thread::JoinHandle<Result<Readout, String>>>,
    cancel: Arc<AtomicBool>,
    source: Identity,
    actor: Option<(u32, usize)>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
fn infer(dir: &Path, path: &Path, cancel: &AtomicBool, l: Lang) -> Result<Readout, String> {
    let fail = || {
        tr(
            l,
            [
                "無法讀取姿勢，請確認離線模型及執行環境。",
                "无法读取姿势，请检查离线模型和运行环境。",
                "ポーズを読み込めません。オフラインモデルと実行環境を確認してください。",
                "Check the offline pose model and runtime.",
                "오프라인 모델과 실행 환경을 확인하세요.",
            ],
        )
        .to_string()
    };
    let (rgb, size) = pose_photo(path).map_err(|_| {
        tr(
            l,
            [
                "無法開啟照片，請使用一般尺寸的 PNG、JPEG、WebP 或 TIFF。",
                "无法打开照片，请使用 PNG、JPEG、WebP 或 TIFF。",
                "PNG、JPEG、WebP または TIFF の写真を選んでください。",
                "Choose a valid PNG, JPEG, WebP or TIFF photo.",
                "PNG, JPEG, WebP 또는 TIFF 사진을 선택하세요.",
            ],
        )
        .to_owned()
    })?;
    if cancel.load(Ordering::Relaxed) {
        return Err(fail());
    }
    let mut child = Command::new(dir.join("runtime/python.exe"))
        .args(["-I", "-B", "-X", "utf8"])
        .arg(dir.join("photo.py"))
        .current_dir(dir)
        .env("OMP_NUM_THREADS", "3")
        .env("MKL_NUM_THREADS", "3")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|_| fail())?;
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let result = thread::scope(|scope| {
        let writing = scope.spawn(|| -> std::io::Result<()> {
            input.write_all(&(size[0] as u32).to_le_bytes())?;
            input.write_all(&(size[1] as u32).to_le_bytes())?;
            input.write_all(&rgb)?;
            drop(input);
            Ok(())
        });
        let reading = scope.spawn(move || -> std::io::Result<Vec<u8>> {
            let mut data = Vec::new();
            output.take(131073).read_to_end(&mut data)?;
            Ok(data)
        });
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(code)) => {
                    if !code.success() {
                        return Err(fail());
                    }
                    break;
                }
                Ok(None)
                    if !cancel.load(Ordering::Relaxed)
                        && start.elapsed() < Duration::from_secs(75) =>
                {
                    thread::sleep(Duration::from_millis(30))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(fail());
                }
            }
        }
        writing.join().map_err(|_| fail())?.map_err(|_| fail())?;
        let bytes = reading.join().map_err(|_| fail())?.map_err(|_| fail())?;
        if bytes.len() > 131072 {
            return Err(fail());
        }
        let list = serde_json::from_slice::<Vec<PhotoPose>>(&bytes).map_err(|_| fail())?;
        Ok(list
            .into_iter()
            .filter(PhotoPose::valid)
            .take(6)
            .collect::<Vec<_>>())
    })?;
    if result.is_empty() {
        return Err(tr(
            l,
            [
                "沒有辨識到清楚的肩膀與骨盆。請試另一張光線充足的全身照。",
                "没有识别到清楚的肩膀和骨盆，请换一张清晰的全身照。",
                "肩と腰が写った明るい全身写真を選んでください。",
                "No clear shoulders and hips. Try a well-lit full-body photo.",
                "어깨와 골반이 보이는 밝은 전신 사진을 사용하세요.",
            ],
        )
        .into());
    }
    Ok(Readout {
        rgb,
        size,
        people: result,
    })
}
impl App {
    pub(crate) unsafe fn start_photo_pose(&mut self, h: HWND) -> Result<(), String> {
        if self.work.busy() || self.work.e.quick_mask() || !self.work.prefs.assists {
            return Ok(());
        }
        let l = self.work.lang();
        let Some(dir) = pose_bridge::bundled().filter(|p| p.join("photo.py").is_file()) else {
            return Err(tr(
                l,
                [
                    "找不到本機照片姿勢模型，請解壓縮完整的 Irism 套件。",
                    "找不到照片姿势模型，请解压完整的 Irism 包。",
                    "写真ポーズ用のモデルがありません。Irism をすべて展開してください。",
                    "Extract the entire Irism package to use photo poses.",
                    "사진 포즈를 사용하려면 전체 압축을 푸세요.",
                ],
            )
            .into());
        };
        let Some(path) = dialogs::choose_file(
            h,
            true,
            "PNG / JPEG / TIFF / WebP\0*.png;*.jpg;*.jpeg;*.webp;*.tif;*.tiff\0",
            "jpg",
            "",
        ) else {
            return Ok(());
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let actor = self
            .work
            .doc()
            .reference_id()
            .map(|id| (id, self.observer.active_actor(self.work.doc(), id)));
        let worker = thread::Builder::new()
            .name("irism-photo-pose".into())
            .spawn(move || infer(&dir, &path, &flag, l))
            .map_err(|e| e.to_string())?;
        self.photo_job = Some(Job {
            handle: Some(worker),
            cancel,
            source: identity(self),
            actor,
        });
        self.status = tr(
            l,
            [
                "正在本機辨識姿勢，照片不會上傳。Esc 取消",
                "正在本地识别姿势，不上传照片。Esc 取消",
                "端末内でポーズを解析中。写真は送信されません。Esc でキャンセル",
                "Reading pose offline. No upload. Esc to cancel.",
                "기기에서 포즈 분석 중. 업로드하지 않습니다. Esc 취소",
            ],
        )
        .into();
        Ok(())
    }
    pub(crate) fn cancel_photo(&mut self) -> bool {
        if self.photo_job.take().is_some() {
            self.status.clear();
            true
        } else {
            false
        }
    }
    fn apply_photo(
        &mut self,
        data: &Readout,
        choice: Choice,
        actor: Option<(u32, usize)>,
    ) -> Option<u32> {
        let l = self.work.lang();
        if choice.replace {
            let (id, index) = actor?;
            let [picked] = choice.selected.as_slice() else {
                return None;
            };
            let scene = self.work.doc().scene(id)?;
            let f = scene.figures.get(index)?;
            if scene.locks.pose || f.limb_locks.contains(&true) {
                return None;
            }
            let (joints, pose) = data.people.get(*picked)?.retarget(f)?;
            self.work
                .e
                .edit_scene(id, SceneEdit::Estimate(index, joints, pose))
                .then_some(id)
        } else {
            let d = self.work.doc();
            let scene = Scene::from_photo(
                &data.people,
                &choice.selected,
                data.size,
                d.width() as f32 / d.height() as f32,
            )?;
            self.work.e.add_scene(
                tr(
                    l,
                    [
                        "3D · 照片姿勢",
                        "3D · 照片姿势",
                        "3D・写真ポーズ",
                        "3D · Photo pose",
                        "3D · 사진 포즈",
                    ],
                ),
                scene,
                200,
            )
        }
    }
    pub(crate) unsafe fn poll_photo_pose(&mut self, h: HWND) -> bool {
        let Some(job) = &self.photo_job else {
            return false;
        };
        if !self.work.prefs.assists || identity(self) != job.source {
            self.cancel_photo();
            self.status = tr(
                self.work.lang(),
                [
                    "畫稿已變更，未套用照片姿勢。",
                    "画稿已变更，未应用照片姿势。",
                    "作品が変更されたためポーズを適用しませんでした。",
                    "Document changed. No pose applied.",
                    "문서가 변경되어 포즈를 적용하지 않았습니다.",
                ],
            )
            .into();
            return true;
        }
        if self.work.busy()
            || self.drag != Drag::Idle
            || !job.handle.as_ref().is_some_and(|j| j.is_finished())
            || self.transform_ui.is_some()
            || self.coach.is_some()
            || self.work.e.quick_mask()
            || IsWindowEnabled(h) == 0
        {
            return false;
        }
        let mut job = self.photo_job.take().unwrap();
        let l = self.work.lang();
        let issue = tr(
            l,
            [
                "姿勢未套用，請檢查圖層與姿勢鎖定。",
                "姿势未应用，请检查图层及姿势锁定。",
                "ポーズとレイヤーのロックを確認してください。",
                "Check pose and layer locks. No pose applied.",
                "포즈와 레이어 잠금을 확인하세요.",
            ],
        );
        let result = (|| {
            let data = job
                .handle
                .take()
                .unwrap()
                .join()
                .map_err(|_| issue.to_string())??;
            let actor = job.actor.filter(|(id, i)| {
                self.work.doc().scene(*id).is_some_and(|s| {
                    !s.locks.pose
                        && s.figures
                            .get(*i)
                            .is_some_and(|f| !f.limb_locks.contains(&true))
                })
            });
            let Some(choice) =
                photo_review::choose(h, l, &data.rgb, data.size, &data.people, actor.is_some())?
            else {
                self.status.clear();
                return Ok(());
            };
            if identity(self) != job.source {
                return Err(issue.to_string());
            }
            let blank = self.work.doc().tile_count() == 0;
            let id = self
                .apply_photo(&data, choice, actor)
                .ok_or_else(|| issue.to_string())?;
            self.work.helpers = true;
            self.modified();
            self.activate_photo_scene(id, blank);
            self.status = tr(
                l,
                [
                    "照片姿勢已套用。深度是估計值，可拖曳關節修正。",
                    "已应用照片姿势，可拖动关节修正估计深度。",
                    "ポーズを適用しました。関節をドラッグして奥行きを補正できます。",
                    "Photo pose applied. Drag joints to refine depth.",
                    "사진 포즈 적용 완료. 관절을 끌어 깊이를 조정하세요.",
                ],
            )
            .into();
            Ok::<(), String>(())
        })();
        if let Err(e) = result {
            self.status = e;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_transfer_is_editable_and_does_not_store_pixels() {
        let Some(path) = std::env::var_os("IRISM_PHOTO_TEST") else {
            return;
        };
        let dir = PathBuf::from(std::env::var_os("IRISM_TEST_POSE").unwrap());
        let src = PathBuf::from(path);
        let data = infer(&dir, &src, &AtomicBool::new(false), Lang::Zh).unwrap();
        assert_eq!(data.people.len(), 1);
        let mut a =
            App::init(std::env::temp_dir().join(format!("photo-test-{}", blank().doc().id())));
        a.work = Studio::new(Engine::new(900, 600, 1).unwrap());
        let id = a
            .apply_photo(
                &data,
                Choice {
                    selected: vec![0],
                    replace: false,
                },
                None,
            )
            .unwrap();
        let s = a.work.doc().scene(id).unwrap().clone();
        assert_eq!(s.figures.len(), 1);
        let out = src.parent().unwrap();
        let pixels = s.render(s.camera, 900, 600, irism_core::reference::Quality::Fine);
        Engine::from_rgba(900, 600, &pixels)
            .unwrap()
            .doc()
            .export(&out.join("rig.png"), true)
            .unwrap();
        let bytes = a.work.doc().try_encode().unwrap();
        assert!(!bytes.windows(8).any(|q| q == b"pose.jpg"));
        let loaded = Engine::decode(&bytes).unwrap();
        assert_eq!(loaded.doc().scene(id), Some(&s));
        assert!(a.work.e.undo());
        assert!(a.work.doc().scene(id).is_none());
        assert!(a.work.e.redo());
        assert!(a.work.e.edit_scene(id, SceneEdit::LimbLocks(0, [true; 4])));
        assert!(
            a.apply_photo(
                &data,
                Choice {
                    selected: vec![0],
                    replace: true
                },
                Some((id, 0))
            )
            .is_none()
        );
    }
}
