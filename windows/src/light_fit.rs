//! Keep work off the window thread. The comparison uses the saved composition
//! camera, even if the observer has orbited to a different view.
use super::*;
use irism_core::reference::light_fit::{self, Candidate, Issue, Results, Target};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy)]
struct Source {
    binding: Binding,
    version: u64,
    paint: Option<u32>,
}
impl Source {
    fn valid(self, app: &App) -> bool {
        let doc = app.work.doc();
        self.binding.matches(doc)
            && app.observer.linked(doc) == Some(self.binding.id)
            && self.version == doc.version()
            && self.paint.is_none_or(|p| p == doc.current().id)
            && app.work.prefs.assists
            && doc.scene(self.binding.id).is_some_and(|s| !s.locks.light)
            && doc.find(self.binding.id).is_some_and(|i| doc.editable(i))
    }
}

struct Pending {
    source: Source,
    stop: Arc<AtomicBool>,
    worker: thread::JoinHandle<Result<Session, Issue>>,
}

#[derive(Default)]
pub(super) struct Search {
    pending: Option<Pending>,
    stale: bool,
}
impl Drop for Search {
    fn drop(&mut self) {
        if let Some(p) = &self.pending {
            p.stop.store(true, Ordering::Relaxed);
        }
    }
}
impl Search {
    pub(super) fn running(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn title(&self, l: Lang) -> &'static str {
        if self.running() {
            l.text("停止搜尋", "探索停止", "Stop fit")
        } else if self.stale {
            l.text("重新布光", "再探索", "Retry fit")
        } else {
            l.text("反推布光", "照明推定", "Fit light")
        }
    }
}

pub(super) struct Scores {
    source: Source,
    pub(super) size: [usize; 2],
    pub(super) observer_camera: Camera,
    title: String,
    original: f32,
    options: Vec<Candidate>,
}
impl Scores {
    pub(super) fn description(&self, i: usize, l: Lang) -> String {
        format!(
            "{}   ·   {} {:.1}%   →   {:.1}%",
            self.title,
            l.text("原匹配度", "元の一致度", "Original match"),
            self.original * 100.,
            self.options[i].score * 100.
        )
    }
    pub(super) fn label(&self, i: usize, l: Lang) -> String {
        format!(
            "{} {}   {:.1}%",
            l.text("方案", "候補", "Option"),
            i + 1,
            self.options[i].score * 100.
        )
    }
}

fn message(issue: Issue, l: Lang) -> &'static str {
    match issue {
        Issue::Locked => l.text("請先解鎖光源，並確認參考圖層可編輯。","照明の固定を解除し、参照レイヤーを編集可能にしてください。","Unlock lighting and make the reference layer editable."),
        Issue::EmptySketch => l.text("請在一般繪圖層上，對著參考圖塗黑、灰、白色塊，再選取該層。透明處會略過。","通常の描画レイヤーに参照に合わせて黒・灰・白を塗り、そのレイヤーを選択します。透明部分は無視されます。","Paint dark, gray and white shapes over the reference on a regular paint layer. Select that layer. Transparent pixels are ignored."),
        Issue::InvalidAreas => l.text("請輸入三個非負數，至少一項大於零。","0以上の数値を3つ入力し、少なくとも1つを正にしてください。","Enter three nonnegative weights with at least one above zero."),
        Issue::NoImprovement => l.text("試過的光位和強度都未能提高匹配度。已保留原布光。可改畫主體的明暗，或調整比例再試。","試した位置や強さでは一致度が上がらず、元の照明を維持しました。被写体の明暗や比率を変えて試してください。","None of the tested lights improved the match. The original lighting is unchanged. Try painting values on the subject or adjusting the ratios."),
        Issue::Cancelled => l.text("圖稿已變更，請重新反推布光。","原稿が変わりました。再度照明を推定してください。","The artwork changed. Run Fit light again."),
        Issue::Unavailable => l.text("無法產生預覽，請確認參考層可編輯。","プレビューを作成できません。参照レイヤーを確認してください。","Preview unavailable. Check the reference layer is editable."),
    }
}

fn compare(
    doc: Snapshot,
    source: Source,
    target: Target,
    l: Lang,
    stop: &AtomicBool,
) -> Result<Session, Issue> {
    let Results {
        original,
        options,
        size,
    } = light_fit::search(&doc, source.binding.id, target, stop)?;
    let scene = doc.scene(source.binding.id).ok_or(Issue::Unavailable)?;
    let mut slides = Vec::new();
    let mut thumbs = Vec::new();
    let title = match target {
        Target::Sketch => l
            .text("明暗草圖", "明暗スケッチ", "Value sketch")
            .to_string(),
        Target::Areas([a, b, c]) => format!(
            "{}  {a} / {b} / {c}",
            l.text("黑灰白比例", "黒・灰・白の比率", "Dark / mid / light")
        ),
    };
    let scores = Scores {
        source,
        size,
        observer_camera: scene.camera,
        title,
        original,
        options,
    };
    let mut details = Vec::new();
    for (i, option) in scores.options.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err(Issue::Cancelled);
        }
        let mut slide = scene.clone();
        if !slide.apply(SceneEdit::Light(option.light)) {
            return Err(Issue::Locked);
        }
        thumbs.push(Picture::make(
            Request {
                scene: slide.clone(),
                camera: slide.camera,
                values: ValueMode::Three,
                w: size[0],
                h: size[1],
            },
            Quality::Preview,
            180,
        ));
        slides.push(slide);
        let [x, y, z] = option.light.position.to_array();
        let s = option.stats;
        details.push(format!(
            "{}\nXYZ  {x:.1} / {y:.1} / {z:.1}   {} {:.2}   {} {:.2}\n{}  {:.0}% / {:.0}% / {:.0}%",
            scores.label(i, l),
            l.text("強度", "強さ", "Power"),
            option.light.power,
            l.text("環境光", "環境光", "Fill"),
            option.light.ambient,
            l.text("黑灰白面積", "黒・灰・白の面積", "Dark / mid / light area"),
            s.dark * 100.,
            s.mid * 100.,
            s.light * 100.
        ));
    }
    let description = scores.description(0, l);
    let freedom = l
        .text(
            "只調整主光位置、強度與環境光。鏡頭、姿勢和物件保持原樣。",
            "主光の位置・強さと環境光のみ変更。カメラ、ポーズ、物体は維持。",
            "Only key position, power and fill change. Camera, pose and props stay fixed.",
        )
        .into();
    let notes = match target {
        Target::Sketch => l.text(
            "依筆跡透明度加權，比較各區亮度。透明處略過。",
            "各領域の明るさを不透明度で重み付けして比較。透明部分は除外。",
            "Match compares local brightness weighted by stroke opacity. Clear areas are ignored.",
        ),
        Target::Areas(_) => l.text(
            "依相機全幅的黑、灰、白面積重疊率評分。",
            "カメラ全体の黒・灰・白の面積比の一致度です。",
            "Match measures overlap of dark, mid and light proportions across the camera frame.",
        ),
    }
    .into();
    Ok(Session {
        fit: Some(scores),
        text: details.join("\n\n"),
        slides,
        thumbs,
        update: None,inferred:vec![],
        index: 0,
        description,
        freedom,
        notes,
        warnings: String::new(),
    })
}

impl App {
    pub(super) unsafe fn start_light_fit(&mut self, h: HWND) -> Result<(), String> {
        if self.observer.fit.running() {
            self.observer.fit = Search::default();
            return Ok(());
        }
        let l = self.work.lang();
        let doc = self.work.doc();
        let id = self
            .observer
            .linked(doc)
            .ok_or(message(Issue::Unavailable, l))?;
        let target = match actions::select_item(
            h,
            [
                l.text(
                    "目前繪圖層的明暗草圖",
                    "現在の描画レイヤーの明暗",
                    "Value sketch on active paint layer",
                ),
                l.text(
                    "自訂黑、灰、白面積比例…",
                    "黒・灰・白の面積比を指定…",
                    "Set dark, mid and light proportions…",
                ),
                l.text(
                    "如何畫明暗草圖？",
                    "明暗スケッチの描き方",
                    "How to paint a value sketch",
                ),
            ],
            usize::MAX,
        ) {
            Some(0) => Target::Sketch,
            Some(1) => {
                let Some(s) = dialogs::prompt(
                    h,
                    l,
                    l.text(
                        "黑 灰 白　面積比例，以空格分隔",
                        "黒 灰 白　面積比をスペースで区切る",
                        "Dark / mid / light weights, separated by spaces",
                    ),
                    "30 50 20",
                ) else {
                    return Ok(());
                };
                let areas: [f32; 3] = s
                    .split_whitespace()
                    .map(str::parse::<f32>)
                    .collect::<Result<Vec<_>, _>>()
                    .ok()
                    .and_then(|v| v.try_into().ok())
                    .ok_or(message(Issue::InvalidAreas, l))?;
                Target::Areas(areas)
            }
            Some(2) => {
                msg(h,l.text(
                    "在參考層上方新增一般繪圖層，對著畫布上的人物，用大筆刷畫出暗部、灰面和亮部。留空處不參與評分。\n\n保持選取草圖層，按「反推布光」並選第一項。搜尋時可繼續畫，圖稿變更後請重新搜尋。比較三階縮圖後再套用，也可以取消。",
                    "参照の上に通常の描画レイヤーを追加し、キャンバスの人物に合わせて暗部・中間・明部を太いブラシで描きます。透明部分は無視されます。\n\nそのレイヤーを選択して「照明推定」の最初の項目を選びます。探索中も描画できます。編集した場合は再探索してください。3階調のサムネイルを比較し、適用またはキャンセルします。",
                    "Add a paint layer above the reference. Use a broad brush to mark shadows, midtones and highlights over the subject on the canvas. Leave other areas transparent.\n\nKeep the sketch layer selected and choose the first Fit light option. You can keep painting during the search. Run it again after edits. Compare the three-value thumbnails, then apply or cancel."
                ),MB_OK|MB_ICONINFORMATION);
                return Ok(());
            }
            _ => return Ok(()),
        };
        let source = Source {
            binding: Binding::new(doc, id),
            version: doc.version(),
            paint: matches!(target, Target::Sketch).then_some(doc.current().id),
        };
        if !source.valid(self) {
            return Err(message(Issue::Locked, l).into());
        }
        let snapshot = doc.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let token = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name("light-fit".into())
            .spawn(move || compare(snapshot, source, target, l, &token))
            .map_err(|_| message(Issue::Unavailable, l))?;
        self.observer.fit = Search {
            pending: Some(Pending {
                source,
                stop,
                worker,
            }),
            stale: false,
        };
        Ok(())
    }

    pub(super) unsafe fn poll_light_fit(&mut self, h: HWND) {
        let preview = self
            .observer
            .study
            .as_ref()
            .and_then(|s| s.fit.as_ref())
            .map(|f| (f.source, f.observer_camera));
        if let Some((source, camera)) = preview {
            if !source.valid(self) {
                self.observer.camera = camera;
                self.observer.study = None;
                self.observer.fit.stale = true;
                InvalidateRect(h, null_mut(), 0);
            }
            return;
        }
        let Some(p) = self.observer.fit.pending.as_ref() else {
            return;
        };
        if !p.source.valid(self) || self.observer.study.is_some() {
            self.observer.fit = Search {
                pending: None,
                stale: true,
            };
            InvalidateRect(h, null_mut(), 0);
            return;
        }
        if !p.worker.is_finished()
            || self.work.busy()
            || self.observer.gesture.is_some()
            || self.transform_ui.is_some()
        {
            return;
        }
        let job = self.observer.fit.pending.take().unwrap();
        match job.worker.join().unwrap_or(Err(Issue::Unavailable)) {
            Ok(mut study) => {
                if let Some(scores) = &mut study.fit {
                    scores.observer_camera = self.observer.camera;
                }
                self.observer.camera = study.slides[0].camera;
                self.observer.study = Some(study);
                self.observer.compact = false;
            }
            Err(e) => {
                msg(h, message(e, self.work.lang()), MB_OK | MB_ICONINFORMATION);
            }
        }
        InvalidateRect(h, null_mut(), 0);
    }

    pub(super) fn accept_light_fit(&mut self) -> Result<(), String> {
        let l = self.work.lang();
        let Some(b) = &self.observer.study else {
            return Ok(());
        };
        let Some(scores) = &b.fit else {
            return Ok(());
        };
        if !scores.source.valid(self) || self.work.busy() || self.transform_ui.is_some() {
            return Err(message(Issue::Cancelled, l).into());
        }
        if !self.work.e.edit_scene(
            scores.source.binding.id,
            SceneEdit::Light(scores.options[b.index].light),
        ) {
            return Err(message(Issue::Unavailable, l).into());
        }
        self.observer.camera = scores.observer_camera;
        self.observer.study = None;
        Ok(())
    }
}

#[test]
fn observer_stale_fit_cannot_overwrite_edits() {
    let mut engine = Engine::new(48, 32, 1).unwrap();
    let mut scene = Scene::default();
    scene.light.ambient = 1.9;
    let id = engine.add_scene("Reference", scene.clone(), 160).unwrap();
    let mut app = App::init(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target/reference-tests")
            .join(engine.doc().id().to_string()),
    );
    app.work.install(engine);
    app.work.prefs.assists = true;
    let doc = app.work.doc();
    app.observer.choose(doc, id);
    let source = Source {
        binding: Binding::new(doc, id),
        version: doc.version(),
        paint: None,
    };
    let session = compare(
        doc.clone(),
        source,
        Target::Areas([1., 0., 0.]),
        Lang::En,
        &AtomicBool::new(false),
    )
    .unwrap();
    let expected = session.slides[0].clone();
    app.observer.study = Some(session);
    assert!(source.valid(&app));
    app.work.prefs.assists = false;
    assert!(app.accept_light_fit().is_err());
    assert_eq!(app.work.doc().scene(id), Some(&scene));
    app.work.prefs.assists = true;
    app.accept_light_fit().unwrap();
    assert!(!source.valid(&app));
    assert_eq!(app.work.doc().scene(id), Some(&expected));
    assert!(app.observer.study.is_none());
    assert!(app.work.e.undo());
    assert_eq!(app.work.doc().scene(id), Some(&scene));
    assert!(!source.valid(&app));
}
