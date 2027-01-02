use super::*;
pub(super) unsafe fn select_item(
    h: HWND,
    titles: impl IntoIterator<Item = impl AsRef<str>>,
    current: usize,
) -> Option<usize> {
    let mut menu = Menu::new("reference", "");
    for (i, title) in titles.into_iter().enumerate() {
        menu.mark(&i.to_string(), title.as_ref(), i == current);
    }
    dialogs::popup(h, &menu, None)?.key.parse().ok()
}
unsafe fn numbers<const N: usize>(
    h: HWND,
    l: Lang,
    name: &str,
    initial: [f32; N],
) -> Result<Option<[f32; N]>, String> {
    let old = initial
        .iter()
        .map(|v| format!("{v:.3}"))
        .collect::<Vec<_>>()
        .join("   ");
    let Some(s) = dialogs::prompt(h, l, name, &old) else {
        return Ok(None);
    };
    let list = s
        .split([',', '，', ' ', '、', '\t'])
        .filter(|v| !v.is_empty())
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>();
    if let Ok(values) = list
        && values.len() == N
        && values.iter().all(|v| v.is_finite())
    {
        Ok(Some(std::array::from_fn(|i| values[i])))
    } else {
        Err(format!(
            "{}  {N}",
            l.text(
                "請以空白分隔數值，數量為",
                "数値をスペースで区切ってください。個数",
                "Enter space-separated values. Count"
            )
        ))
    }
}
impl App {
    pub(super) unsafe fn observer_action(&mut self, h: HWND, action: &str) -> Result<(), String> {
        let l = self.work.lang();
        macro_rules! t {
            ($zh:expr,$ja:expr,$en:expr) => {
                l.text($zh, $ja, $en)
            };
        }
        macro_rules! pick {
            ($expr:expr) => {
                match $expr {
                    Some(v) => v,
                    None => return Ok(()),
                }
            };
        }
        macro_rules! values {
            ($name:expr,$values:expr) => {
                pick!(numbers(h, l, $name, $values)?)
            };
        }
        let v = self.work.doc().version();
        if matches!(action, "view"|"pose"|"objects"|"face"|"clothes"|"light"|"compact") {
            self.observer.limb=None;
        }
        let mut edit = None;
        let id = self.observer.linked(self.work.doc());
        let error = t!(
            "無法套用。請確認數值範圍與鎖定狀態。",
            "適用できません。数値とロックを確認してください。",
            "Cannot apply. Check the ranges and locks."
        );
        if self.observer.tab == Tab::Face
            && matches!(action, "view" | "pose" | "clothes" | "objects" | "light")
            && let Some(old) = self.observer.face.previous.take()
        {
            self.observer.camera = old;
        }
        match action {
            "explore_menu" | "next_views" | "prev_views" | "seed_views" => {
                use view_history::Change;
                let change = match action {
                    "prev_views" => Change::Previous,
                    "next_views" => Change::Random,
                    "explore_menu" => {
                        let history = pick!(self.observer.view_history());
                        let choice = pick!(select_item(
                            h,
                            [
                                t!("隨機探索", "ランダムに探索", "Random exploration"),
                                t!("輸入構思種子…", "構想シードを入力…", "Enter idea seed…"),
                                t!("標準構圖", "標準構図", "Standard composition"),
                                t!(
                                    "自動探索構思",
                                    "構想を自動探索",
                                    "Explore ideas automatically"
                                ),
                            ],
                            if self.work.prefs.automatic_ideas {
                                3
                            } else {
                                2
                            }
                        ));
                        if choice == 2 || choice == 3 {
                            let automatic = choice == 3;
                            if self.work.prefs.automatic_ideas != automatic {
                                self.work.prefs.automatic_ideas = automatic;
                                self.save_due = true;
                            }
                            if automatic {
                                Change::Automatic
                            } else {
                                Change::Standard
                            }
                        } else if choice == 0 {
                            Change::Explore(None)
                        } else {
                            let initial = history.recent_seed(true).unwrap_or(1).to_string();
                            let input = pick!(dialogs::prompt(
                                h,
                                l,
                                t!(
                                    "構思種子（0–4294967295）",
                                    "構想シード（0–4294967295）",
                                    "Idea seed (0–4294967295)"
                                ),
                                &initial
                            ));
                            Change::Explore(Some(view_history::parse_seed(&input, l)?))
                        }
                    }
                    _ => {
                        let history =
                            pick!(self.observer.view_history().filter(|v| v.can_change()));
                        let initial = history.recent_seed(false).unwrap_or(1).to_string();
                        let input = pick!(dialogs::prompt(
                            h,
                            l,
                            t!(
                                "鏡頭種子（0–4294967295）",
                                "視点のシード（0–4294967295）",
                                "Camera seed (0–4294967295)"
                            ),
                            &initial
                        ));
                        Change::Seed(view_history::parse_seed(&input, l)?)
                    }
                };
                self.observer.change_views(self.work.doc(), change, l)
            }
            "undo" | "redo" => {
                self.invoke(self.hwnd, action);
                if let Some(scene) = id.and_then(|id| self.work.doc().scene(id)) {
                    self.observer.figure = self
                        .observer
                        .figure
                        .min(scene.figures.len().saturating_sub(1));
                }
                return Ok(());
            }
            "face_shape" => self.observer.face.group = face_ui::Group::Shape,
            "face_eyes" => self.observer.face.group = face_ui::Group::Eyes,
            "face_features" => self.observer.face.group = face_ui::Group::NoseMouth,
            "fabric" => self.observer.pattern = pattern_ui::Group::Fabric,
            "cut_top" => self.observer.pattern = pattern_ui::Group::Top,
            "cut_sleeves" => self.observer.pattern = pattern_ui::Group::Sleeve,
            "cut_lower" => self.observer.pattern = pattern_ui::Group::Lower,
            "fit" => self.start_light_fit(h)?,
            "new" | "open" | "compose" | "modify" | "import" | "replace" => {
                self.scene_text(h, &format!("scene.{action}"), "")?
            }
            "cancel" => {
                self.observer.views = None;
                if let Some(fit) = self.observer.study.take().and_then(|b| b.fit) {
                    self.observer.camera = fit.observer_camera;
                } else if let Some(scene) = self.observer.scene(self.work.doc()) {
                    self.observer.camera = scene.camera
                } else {
                    ShowWindow(h, SW_HIDE);
                    KillTimer(h, 3);
                }
            }
            "refine" => {
                let b = pick!(self.observer.study.as_ref());
                let text = pick!(dialogs::prompt(
                    h,
                    l,
                    t!(
                        "修改條件後重新比較",
                        "条件を修正して再比較",
                        "Revise conditions and compare"
                    ),
                    &b.text
                ));
                self.scene_text(
                    h,
                    if b.update.is_some() {
                        "scene.modify"
                    } else {
                        "scene.compose"
                    },
                    &text,
                )?;
            }
            "details" => {
                let b = pick!(self.observer.study.as_ref());
                let mut info = b.info(l);
                if let Some(summary) = self.observer.view_history().and_then(|v| v.seed_summary(l))
                {
                    info.push_str("\n\n");
                    info.push_str(&summary);
                }
                msg(h, &info, MB_OK | MB_ICONINFORMATION);
            }
            "consult" => {
                let b = pick!(self.observer.study.as_ref());
                let prompt = text_handoff(&b.text, l);
                let caption = t!(
                    "僅複製以下純文字，不傳送圖稿、不連線。請確認不含個資。",
                    "次の文章だけをコピーします。画像送信・通信は行いません。個人情報にご注意ください。",
                    "Copy only the text below. No artwork or network access. Check for personal details."
                );
                if msg(
                    h,
                    &format!("{caption}\n\n{prompt}"),
                    MB_OKCANCEL | MB_ICONINFORMATION,
                ) == IDOK
                    && !clipboard::publish_plain_text(h, &prompt)
                {
                    return Err(t!(
                        "無法寫入剪貼簿。",
                        "クリップボードに書き込めません。",
                        "Clipboard is unavailable."
                    )
                    .into());
                }
            }
            "accept" => {
                let b = pick!(self.observer.study.as_ref());
                if b.fit.is_some() {
                    self.accept_light_fit()?;
                } else if let Some(update) = b.update.as_ref() {
                    if id.and_then(|id| self.work.doc().scene(id)) != Some(&update.original) {
                        return Err(t!(
                            "場景已變更，請重新確認條件。",
                            "シーンが変わりました。条件を再確認してください。",
                            "The scene has changed. Review the request again."
                        )
                        .into());
                    }
                    let edits = [update.edit];
                    let frame=self.work.doc().prepare_scene_edits(id.unwrap(),&edits,Quality::Fine);
                    if !frame.is_some_and(|frame|self.work.e.commit_scene(frame)) {
                        return Err(error.into());
                    }
                    self.observer.study = None;
                } else {
                    let scene = b.slides[b.index].clone();
                    self.insert_reference(scene)?;
                }
            }
            "slide0" | "slide1" | "slide2" => {
                let index = action.as_bytes()[5] as usize - '0' as usize;
                let b = pick!(self.observer.study.as_mut());
                self.observer.camera = pick!(b.slides.get(index)).camera;
                b.index = index;
                if let Some(fit) = &b.fit {
                    b.description = fit.description(index, l);
                } else if b.update.is_none()
                    && let Some(history) = self.observer.views.as_ref()
                {
                    b.description = history.describe(&b.slides[index], l);
                }
            }
            "compact" => {
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                let d = GetDpiForWindow(h).max(96) as i32;
                if Panel::needs_compact(r.right * 96 / d, r.bottom * 96 / d) {
                    self.observer.compact = false;
                    SetWindowPos(
                        h,
                        null_mut(),
                        0,
                        0,
                        578 * d / 96,
                        688 * d / 96,
                        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    rescue(h)
                } else {
                    self.observer.compact = !self.observer.compact
                }
            }
            "view" => self.observer.tab = Tab::Camera,
            "library" => {
                let id = pick!(id);
                let actor = self.observer.active_actor(self.work.doc(),id);
                let choice = pick!(crate::flow::scene_picker::choose(h,l,true,None));
                let chosen = pick!(choice.figures.first());
                let doc = self.work.doc();
                if doc.version()!=v || self.observer.linked(doc)!=Some(id) {return Err(error.into())}
                let steps = super::inline::motion_steps(pick!(doc.scene(id)), actor, chosen.pose, chosen.gesture)
                    .ok_or(error)?;
                if !steps.is_empty() {
                    let frame = doc.prepare_scene_edits(id,&steps,Quality::Fine).ok_or(error)?;
                    if !self.work.e.commit_scene(frame) {return Err(error.into())}
                }
            }
            "pose" => self.observer.tab = Tab::Pose,
            "clothes" => self.observer.tab = Tab::Clothes,
            "objects" => self.observer.tab = Tab::Props,
            "light" => self.observer.tab = Tab::Light,
            "layers" => {
                let doc = self.work.doc();
                let layers: Vec<_> = (0..doc.layer_count())
                    .rev()
                    .filter_map(|i| doc.info(i))
                    .filter(|layer| layer.kind == Kind::Scene)
                    .collect();
                let selected = pick!(select_item(
                    h,
                    layers.iter().map(|l| l.name.as_str()),
                    layers
                        .iter()
                        .position(|l| Some(l.id) == id)
                        .unwrap_or(usize::MAX)
                ));
                self.observer.choose(doc, layers[selected].id);
            }
            _ => {
                let id = pick!(id);
                let doc = self.work.doc();
                let s = pick!(doc.scene(id));
                let o = &mut self.observer;
                let f = s.figures.get(o.figure);
                let obj = s.props.get(o.prop);
                let mut c = o.camera;
                let mut lamp = s.light;
                let pose = o.figure;
                let prop = o.prop;
                let xyz = t!(
                    "位置 XYZ（公尺）",
                    "位置 XYZ（メートル）",
                    "Position XYZ in metres"
                );
                match action {
                    k if limb_ui::command(k) => {
                        edit=limb_ui::execute(o,s,k,doc.find(id).is_some_and(|i|doc.editable(i)));
                    }
                    "face" | "face_front" | "face_side" => {
                        if o.tab != Tab::Face {
                            o.face.previous = Some(c);
                            o.tab = Tab::Face;
                        }
                        if let Some(f) = f {
                            c = face_ui::close_up(f, action == "face_side");
                        }
                    }
                    "face_reset" | "face_load" | "face_save" => {
                        let old = pick!(f).face;
                        let next = if action == "face_reset" {
                            FaceShape::default()
                        } else {
                            pick!(face_ui::file(h, l, action == "face_load", old)?)
                        };
                        if next != old {
                            edit = Some(SceneEdit::Face(pose, next));
                        }
                    }
                    key if face_ui::index(key).is_some() => {
                        let i = face_ui::index(key).unwrap();
                        let mut face = pick!(f).face;
                        let label = format!("{}  (−100 … +100)", face_ui::title(i, l));
                        let [value] = values!(&label, [face[i] * 100.]);
                        if !(-100.0..=100.).contains(&value) {
                            return Err(error.into());
                        }
                        if face[i] != value / 100. {
                            face[i] = value / 100.;
                            edit = Some(SceneEdit::Face(pose, face));
                        }
                    }
                    "reset" => c = s.camera,
                    "default" => c = Camera::default(),
                    "preset" => {
                        let i = pick!(select_item(
                            h,
                            [
                                t!("正面", "正面", "Front"),
                                t!("背面", "背面", "Rear"),
                                t!("左側", "左側", "Left"),
                                t!("右側", "右側", "Right"),
                                t!("俯視", "俯瞰", "Overhead"),
                                t!("仰視", "あおり", "Low angle"),
                                t!("斜前方", "斜め前", "Three-quarter")
                            ],
                            usize::MAX
                        ));
                        (c.yaw, c.pitch) = [
                            (0., 0.),
                            (180., 0.),
                            (-90., 0.),
                            (90., 0.),
                            (0., 87.),
                            (23., -14.),
                            (43., 12.),
                        ][i];
                        c.roll = 0.;
                    }
                    "coordinates" => {
                        let [x, y, z, yaw, pitch, distance] = values!(
                            t!(
                                "目標 XYZ、水平角、俯仰角、距離（公尺）",
                                "注視点 XYZ、水平角、仰角、距離（m）",
                                "Target XYZ, yaw, pitch and distance (m)"
                            ),
                            [c.focus.x, c.focus.y, c.focus.z, c.yaw, c.pitch, c.distance]
                        );
                        c.focus = vec3(x, y, z);
                        c.yaw = yaw;
                        c.pitch = pitch;
                        c.distance = distance;
                    }
                    "lens" => {
                        c.fov = values!(
                            t!("視野角度 12–105°", "画角 12–105°", "Field of view 12–105°"),
                            [c.fov]
                        )[0]
                    }
                    "roll" => {
                        c.roll = values!(
                            t!("鏡頭傾斜 ±360°", "カメラの傾き ±360°", "Camera roll ±360°"),
                            [c.roll]
                        )[0]
                    }
                    "frame" => edit = Some(SceneEdit::Camera(c)),
                    "solo" => edit=Some(SceneEdit::FiguresOnly(!s.figures_only)),
                    "grid" => edit = Some(SceneEdit::Grid(!s.grid)),
                    "seat_guides" => edit = Some(SceneEdit::SeatGuides(!s.seat_guides)),
                    "marks" => edit = Some(SceneEdit::Construction(!s.construction)),
                    "actor" => {
                        o.figure = pick!(select_item(
                            h,
                            s.figures
                                .iter()
                                .enumerate()
                                .map(|(i, f)| model::actor_label(f, i, l)),
                            pose
                        ));
                        o.limb=None;
                        if o.tab == Tab::Face
                            && let Some(f) = s.figures.get(o.figure)
                        {
                            c = face_ui::close_up(f, false);
                        }
                    }
                    key if pattern_ui::index(key).is_some()
                        || pattern_ui::reset_index(key).is_some() =>
                    {
                        let mut g = pick!(f).garment;
                        let reset = pattern_ui::reset_index(key);
                        let i = pick!(reset.or_else(|| pattern_ui::index(key)));
                        if !pattern_ui::available(g, i) {
                            return Ok(());
                        }
                        let value = if reset.is_some() {
                            0.
                        } else {
                            let name = format!("{}  (−100 … +100)", pattern_ui::title(i, l));
                            let [value] = values!(&name, [g.cut[i] * 100.]);
                            if !(-100.0..=100.).contains(&value) {
                                return Err(error.into());
                            }
                            value / 100.
                        };
                        if value != g.cut[i] {
                            g.cut[i] = value;
                            edit = Some(SceneEdit::Garment(pose, g));
                        }
                    }
                    "outfit" | "bottom" | "outfit_load" | "outfit_save" | "cut_reset"
                    | "fabric_reset" | "looseness" | "hem" | "stiffness" | "thickness" | "wind" => {
                        let old = pick!(f).garment;
                        let mut g = old;
                        match action {
                            "outfit" | "bottom" => {
                                g = pick!(pattern_ui::select(h, l, g, action == "outfit"))
                            }
                            "outfit_load" | "outfit_save" => {
                                g = pick!(pattern_ui::file(h, l, action == "outfit_load", g)?)
                            }
                            "cut_reset" => g.cut = GarmentCut::default(),
                            "fabric_reset" => g = pattern_ui::fabric_default(g),
                            "looseness" => {
                                g.looseness = values!(
                                    t!(
                                        "寬鬆度（0–100%）",
                                        "ゆとり（0–100%）",
                                        "Looseness (0–100%)"
                                    ),
                                    [g.looseness * 100.]
                                )[0] / 100.
                            }
                            "hem" => {
                                g.length = values!(
                                    t!("長度（0–100%）", "丈（0–100%）", "Length (0–100%)"),
                                    [g.length * 100.]
                                )[0] / 100.
                            }
                            "stiffness" => {
                                g.stiffness = values!(
                                    t!("硬度（0–100%）", "硬さ（0–100%）", "Stiffness (0–100%)"),
                                    [g.stiffness * 100.]
                                )[0] / 100.
                            }
                            "thickness" => {
                                g.thickness = values!(
                                    t!("厚度（0–100%）", "厚さ（0–100%）", "Thickness (0–100%)"),
                                    [g.thickness * 100.]
                                )[0] / 100.
                            }
                            _ => {
                                g.wind = values!(
                                    t!(
                                        "側風（左 −100% 至右 100%）",
                                        "横風（左 −100% ～ 右 100%）",
                                        "Crosswind (left −100% to right 100%)"
                                    ),
                                    [g.wind * 100.]
                                )[0] / 100.
                            }
                        }
                        if g != old {
                            edit = Some(SceneEdit::Garment(pose, g));
                        }
                    }
                    "addfig" => edit = Some(SceneEdit::AddFigure),
                    "rmfig" => edit = Some(SceneEdit::RemoveFigure(pose)),
                    "posemenu" => {
                        let available=super::pose_choices();
                        let current=pick!(f).pose;
                        let i = pick!(select_item(
                            h,
                            available.iter().map(|p| p.name(l)),
                            available.iter().position(|p| *p==current).unwrap_or(usize::MAX)
                        ));
                        edit = Some(SceneEdit::Pose(pose, available[i]));
                    }
                    "arms" => {
                        let available=super::arm_choices();
                        let current=pick!(f).gesture;
                        let i = pick!(select_item(
                            h,
                            available.iter().map(|p| p.name(l)),
                            available.iter().position(|p| *p==current).unwrap_or(usize::MAX)
                        ));
                        edit = Some(SceneEdit::Arms(pose, available[i]));
                    }
                    "natural_style" | "anime_style" | "simple_face" => {
                        edit = model::edit(action, pose, pick!(f));
                    }
                    "male_shape" | "female_shape" => {
                        let base = if action == "male_shape" {
                            BodyBase::Male
                        } else {
                            BodyBase::Female
                        };
                        if pick!(f).base != base {
                            edit = Some(SceneEdit::Body(pose, base.shape()));
                        }
                    }
                    "bust" => {
                        let f = pick!(f);
                        if f.base == BodyBase::Female {
                            let [amount] = values!(
                                t!("胸部（0–100%）", "胸部（0–100%）", "Bust (0–100%)"),
                                [f.bust * 100.]
                            );
                            if amount / 100. != f.bust {
                                edit = Some(SceneEdit::Bust(pose, amount / 100.));
                            }
                        }
                    }
                    "body" => {
                        let f = pick!(f);
                        let i = pick!(select_item(
                            h,
                            [
                                t!("身高（公分）", "身長（cm）", "Height (cm)"),
                                t!("體格寬度", "体格の幅", "Build width"),
                                t!("頭身比例", "頭身", "Head count"),
                                t!("肩寬", "肩幅", "Shoulder width"),
                                t!("髖寬", "腰幅", "Hip width"),
                                t!("腿長", "脚の長さ", "Leg length"),
                                t!("重設比例", "比率をリセット", "Reset proportions")
                            ],
                            usize::MAX
                        ));
                        edit = Some(if i == 0 {
                            SceneEdit::Figure(
                                pose,
                                f.position,
                                f.yaw,
                                values!(
                                    t!(
                                        "身高 44.25–708 公分",
                                        "身長 44.25–708 cm",
                                        "Height 44.25–708 cm"
                                    ),
                                    [f.scale * 177.]
                                )[0] / 177.,
                            )
                        } else if i == 1 {
                            SceneEdit::Build(
                                pose,
                                values!(
                                    t!("體格寬度 0.7–1.5", "体格の幅 0.7–1.5", "Width 0.7–1.5"),
                                    [f.build]
                                )[0],
                            )
                        } else {
                            let mut s = f.shape();
                            match i {
                                2 => {
                                    s.heads = values!(
                                        t!("頭身比例 5.5–9", "頭身 5.5–9", "Heads tall 5.5–9"),
                                        [s.heads]
                                    )[0]
                                }
                                3 => {
                                    s.shoulders = values!(
                                        t!(
                                            "肩寬倍率 0.75–1.3",
                                            "肩幅の倍率 0.75–1.3",
                                            "Shoulder width 0.75–1.3"
                                        ),
                                        [s.shoulders]
                                    )[0]
                                }
                                4 => {
                                    s.hips = values!(
                                        t!(
                                            "髖寬倍率 0.75–1.3",
                                            "腰幅の倍率 0.75–1.3",
                                            "Hip width 0.75–1.3"
                                        ),
                                        [s.hips]
                                    )[0]
                                }
                                5 => {
                                    s.legs = values!(
                                        t!(
                                            "腿長倍率 0.8–1.2",
                                            "脚の長さの倍率 0.8–1.2",
                                            "Leg length 0.8–1.2"
                                        ),
                                        [s.legs]
                                    )[0]
                                }
                                _ => s = f.base.shape(),
                            }
                            SceneEdit::Body(pose, s)
                        });
                    }
                    "yaw" => {
                        let f = pick!(f);
                        let angle = values!(
                            t!("人偶水平旋轉 °", "人形の水平回転 °", "Figure yaw °"),
                            [f.yaw]
                        )[0];
                        edit = Some(SceneEdit::Figure(pose, f.position, angle, f.scale))
                    }
                    "gaze" => {
                        let f = pick!(f);
                        let angle = values!(
                            t!("頭部轉向 ±95°", "顔の向き ±95°", "Head turn ±95°"),
                            [f.gaze]
                        )[0];
                        edit = Some(SceneEdit::Gaze(pose, angle))
                    }
                    "position" => {
                        let f = pick!(f);
                        let pos = values!(xyz, f.position.to_array());
                        edit = Some(SceneEdit::Figure(pose, pos.into(), f.yaw, f.scale))
                    }
                    "joint" => {
                        let f = pick!(f);
                        let joints: Vec<_> = Joint::ALL.into_iter().filter(|&j|!f.joint_locked(j)).collect();
                        if s.locks.pose || joints.is_empty() {return Ok(());}
                        let j = joints[pick!(select_item(h, joints.iter().map(|j| j.name(l)), usize::MAX))];
                        let pos = values!(
                            &format!("{} · {}", j.name(l), xyz),
                            f.world(f.joint(j)).to_array()
                        );
                        edit = Some(SceneEdit::Joint(pose, j, f.local(pos.into())));
                    }
                    "prop" => {
                        o.prop = pick!(select_item(
                            h,
                            s.props.iter().enumerate().map(|(i, p)| format!(
                                "{} · {}",
                                i + 1,
                                p.name(l)
                            )),
                            prop
                        ))
                    }
                    "addprop" => {
                        let i = pick!(select_item(h, PropKind::ALL.map(|p| p.name(l)), usize::MAX));
                        edit = Some(SceneEdit::AddProp(PropKind::ALL[i]));
                    }
                    "rmprop" => edit = Some(SceneEdit::RemoveProp(prop)),
                    "unmesh" => edit = Some(SceneEdit::RemoveAsset(prop)),
                    "tint" => {
                        let color = pick!(dialogs::prompt(
                            h,
                            l,
                            t!("物件顏色 HEX", "物体色 HEX", "Object colour HEX"),
                            &hex_color(pick!(obj).tint)
                        ));
                        edit = Some(SceneEdit::Tint(prop, rgb_hex(&color).ok_or(error)?));
                    }
                    "translate" | "scale" | "rotate" => {
                        let p = pick!(obj);
                        let (mut pos, mut size, mut angle) = (p.position, p.scale, p.yaw);
                        match action {
                            "translate" => pos = values!(xyz, pos.to_array()).into(),
                            "scale" => {
                                size = values!(
                                    t!(
                                        "尺寸倍率 XYZ　0.02–16",
                                        "寸法倍率 XYZ　0.02–16",
                                        "Scale XYZ  0.02–16"
                                    ),
                                    size.to_array()
                                )
                                .into()
                            }
                            _ => {
                                angle = values!(
                                    t!("物件旋轉 °", "物体の回転 °", "Object yaw °"),
                                    [angle]
                                )[0]
                            }
                        }
                        edit = Some(SceneEdit::Prop(prop, pos, size, angle));
                    }
                    "tilt" => {
                        let p = pick!(obj);
                        let [pitch, roll] = values!(
                            t!("俯仰角、傾斜角 °", "仰角、ロール角 °", "Pitch and roll °"),
                            [p.pitch, p.roll]
                        );
                        edit = Some(SceneEdit::PropAngles(prop, pitch, roll));
                    }

                    "lamp" => {
                        let i = pick!(select_item(
                            h,
                            [
                                t!("左前上方", "左斜め上", "Front left"),
                                t!("右前上方", "右斜め上", "Front right"),
                                t!("頂光", "トップライト", "Overhead"),
                                t!("側後輪廓光", "リムライト", "Rim"),
                                t!("人物背光", "逆光", "Backlight"),
                                t!("正面光", "順光", "Front"),
                                t!("平行光", "平行光", "Directional light"),
                                t!("聚光燈", "スポットライト", "Spotlight"),
                                t!("還原預設光源", "初期照明", "Reset light"),
                            ],
                            if s.directional { 6 } else { 7 }
                        ));
                        match i {
                            6 | 7 => edit = Some(SceneEdit::Directional(i == 6)),
                            8 => lamp = Light::default(),
                            _ => {
                                let (dx, dy, dz) = [
                                    (-1.46, 1.96, 1.64),
                                    (1.46, 1.96, 1.64),
                                    (0., 1.29, 0.18),
                                    (-1.86, 0.89, -1.32),
                                    (0.49, 0.85, -1.7),
                                    (0., 0.45, 2.),
                                ][i];
                                let (sin, cos) = s.camera.yaw.to_radians().sin_cos();
                                lamp.position =
                                    lamp.aim + vec3(dx * cos + dz * sin, dy, dz * cos - dx * sin);
                            }
                        }
                    }
                    "environment" => {
                        let i = pick!(select_item(
                            h,
                            Environment::ALL.map(|e| e.name(l)),
                            s.environment as usize
                        ));
                        edit = Some(SceneEdit::Environment(Environment::ALL[i]));
                    }
                    "rain" => edit = Some(SceneEdit::Rain(!s.rain)),
                    "mono" => {
                        let mut labels = ValueMode::ALL.map(|v| v.name(l)).to_vec();
                        if !s.locks.light {
                            labels.push(if s.monochrome {
                                t!("畫布恢復彩色", "キャンバスをカラーに", "Colour on canvas")
                            } else {
                                t!(
                                    "畫布切換灰階",
                                    "キャンバスをグレーに",
                                    "Grayscale on canvas"
                                )
                            });
                        }
                        let i = pick!(select_item(h, labels, o.values as usize));
                        if let Some(&mode) = ValueMode::ALL.get(i) {
                            o.values = mode
                        } else {
                            edit = Some(SceneEdit::Monochrome(!s.monochrome))
                        }
                    }
                    "intensity" => {
                        lamp.power = values!(
                            t!("主光強度 0–8", "主光の強度 0–8", "Light intensity 0–8"),
                            [lamp.power]
                        )[0]
                    }
                    "warmth" => {
                        lamp.warmth = values!(
                            t!(
                                "光源顏色 −1 冷光，1 暖光",
                                "色温度 −1 寒色、1 暖色",
                                "Warmth −1 cool to 1 warm"
                            ),
                            [lamp.warmth]
                        )[0]
                    }
                    "ambient" => {
                        lamp.ambient = values!(
                            t!("環境光 0–2", "環境光 0–2", "Ambient fill 0–2"),
                            [lamp.ambient]
                        )[0]
                    }
                    "cone" => {
                        lamp.cone = values!(
                            t!("光束角度 8–120°", "照射角 8–120°", "Beam angle 8–120°"),
                            [lamp.cone]
                        )[0]
                    }
                    "aim" => {
                        lamp.aim = values!(
                            t!(
                                "照射目標 XYZ（公尺）",
                                "照射先 XYZ（m）",
                                "Aim XYZ in metres"
                            ),
                            lamp.aim.to_array()
                        )
                        .into()
                    }
                    "lightpos" => lamp.position = values!(xyz, lamp.position.to_array()).into(),
                    "opacity" => {
                        let old = pick!(doc.info(pick!(doc.find(id)))).opacity;
                        let value = values!(
                            t!(
                                "參考圖層不透明度 0–100%",
                                "参照レイヤーの不透明度 0–100%",
                                "Reference layer opacity 0–100%"
                            ),
                            [old as f32 * 100. / 255.]
                        )[0];
                        if !(0.0..=100.).contains(&value) {
                            return Err(error.into());
                        }
                        let value = (value * 2.55).round() as u8;
                        if old != value && !self.work.e.scene_opacity(id, value) {
                            return Err(error.into());
                        }
                        self.modified();
                        InvalidateRect(self.hwnd, null_mut(), 0);
                        self.paint_palettes();
                        return Ok(());
                    }
                    key if key.starts_with("lock") => {
                        let mut next = s.locks;
                        match key {
                            "lockpose" => next.pose = !next.pose,
                            "lockprop" => next.objects = !next.objects,
                            "lockcam" => next.camera = !next.camera,
                            "locklight" => next.light = !next.light,
                            "lockall" => next = Locks::all(!next.locked()),
                            _ => return Ok(()),
                        }
                        edit = Some(SceneEdit::Locks(next))
                    }
                    _ => return Ok(()),
                }
                if lamp != s.light {
                    edit = Some(SceneEdit::Light(lamp))
                }
                if !c.valid() {
                    return Err(error.into());
                }
                o.camera = c;
            }
        }
        if let Some(edit) = edit {
            let id = pick!(id);
            if !self.work.e.edit_scene(id, edit) {
                return Err(error.into());
            }
            if let Some(s) = self.work.doc().scene(id) {
                let o = &mut self.observer;
                let last = s.figures.len().saturating_sub(1);
                if matches!(edit,SceneEdit::AddFigure|SceneEdit::RemoveFigure(_)) {
                    o.limb=None;
                }
                o.figure = if matches!(edit, SceneEdit::AddFigure) {
                    last
                } else {
                    o.figure.min(last)
                };
                let last = s.props.len().saturating_sub(1);
                o.prop = if matches!(edit, SceneEdit::AddProp(_)) {
                    last
                } else {
                    o.prop.min(last)
                };
            }
        }
        if self.work.doc().version() != v {
            self.modified();
            InvalidateRect(self.hwnd, null_mut(), 0);
            self.paint_palettes();
        }
        Ok(())
    }
}
