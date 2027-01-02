use super::*;
use paint::{boxy, fill, label, ring};
pub(super) fn adjustable(id: &str) -> bool {
    limb_ui::slider(id)
        || face_ui::index(id).is_some()
        || pattern_ui::index(id).is_some()
        || matches!(
            id,
            "lens"
                | "roll"
                | "gaze"
                | "bust"
                | "yaw"
                | "rotate"
                | "scale"
                | "intensity"
                | "ambient"
                | "warmth"
                | "cone"
                | "looseness"
                | "hem"
                | "stiffness"
                | "thickness"
                | "wind"
        )
}
pub(super) struct Button {
    pub id: &'static str,
    pub r: RECT,
    pub(super) title: String,
    pub(super) active: bool,
    pub enabled: bool,
}
pub(super) struct Panel {
    pub w: i32,
    pub h: i32,
    pub view: RECT,
    pub buttons: Vec<Button>,
    pub compact: bool,
}
fn guide_text(l: Lang, labels: [&'static str; 5]) -> &'static str {
    labels[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

fn guide_help(l: Lang, id: &str, s: &Scene) -> &'static str {
    if id == "solo" {
        if s.locks.objects {
            return guide_text(
                l,
                [
                    "切換背景時，已鎖定的格線與座面保持不變。",
                    "切换背景时，已锁定的格线与座面保持不变。",
                    "背景を切り替えても、固定中のグリッドと座面は変わりません。",
                    "Locked guides stay unchanged when switching the set.",
                    "배경을 전환해도 잠긴 격자와 좌면은 그대로 유지돼요.",
                ],
            );
        }
        if s.figures_only {
            return guide_text(
                l,
                [
                    "透明背景也能單獨開啟格線和座面。",
                    "透明背景也能单独开启格线和座面。",
                    "透明のままグリッドと座面を個別に表示できます。",
                    "Grid and seat guides also work on transparency.",
                    "투명 배경에서도 격자와 좌면을 따로 켤 수 있어요.",
                ],
            );
        }
        return guide_text(
            l,
            [
                "只看人物會隱藏場景、格線和座面。",
                "只看人物会隐藏场景、格线和座面。",
                "人物のみにすると背景、グリッド、座面が隠れます。",
                "Figures only hides the set, grid and seat guides.",
                "인물만 보기로 배경, 격자와 좌면을 숨겨요.",
            ],
        );
    }
    if s.locks.objects {
        return guide_text(
            l,
            [
                "請先解除下方的物件鎖定。",
                "请先解除下方的物件锁定。",
                "下の「物体固定」を解除してください。",
                "Unlock props below to change the guides.",
                "아래에서 물체 잠금을 먼저 해제하세요.",
            ],
        );
    }
    if id == "grid" {
        return guide_text(
            l,
            [
                "切換地面格線，保留座面與背景設定。",
                "切换地面格线，保留座面与背景设置。",
                "床グリッドだけを切り替えます。",
                "Toggle the floor grid independently of seat guides.",
                "좌면과 별도로 바닥 격자를 켜거나 끕니다.",
            ],
        );
    }
    if !s.figures.iter().any(|f| f.pose == Pose::Sit) {
        return guide_text(
            l,
            [
                "開啟後，人偶坐下時才會顯示接觸面。",
                "开启后，人偶坐下时才会显示接触面。",
                "オンにすると座った人形に座面を表示します。",
                "When on, guides appear for seated figures.",
                "켜면 앉은 인물 아래에 좌면이 표시됩니다.",
            ],
        );
    }
    if s.seat_guides {
        guide_text(
            l,
            [
                "按一下隱藏坐姿接觸面，保留地面格線設定。",
                "单击隐藏坐姿接触面，保留地面格线设置。",
                "クリックで座面だけを隠します。",
                "Click to hide seat guides without changing the grid.",
                "클릭하면 격자는 그대로 두고 좌면만 숨겨요.",
            ],
        )
    } else {
        guide_text(
            l,
            [
                "按一下顯示坐姿接觸面，透明背景也適用。",
                "单击显示坐姿接触面，透明背景也适用。",
                "クリックで座面を表示。透明背景でも使えます。",
                "Click to show seat guides, even on transparency.",
                "클릭하면 투명 배경에서도 좌면을 표시해요.",
            ],
        )
    }
}
fn fit(bounds: RECT, w: usize, h: usize) -> RECT {
    let width = (bounds.right - bounds.left).max(1);
    let height = (bounds.bottom - bounds.top).max(1);
    let scale = (width as f32 / w as f32).min(height as f32 / h as f32);
    let ww = (w as f32 * scale).round().max(1.) as i32;
    let hh = (h as f32 * scale).round().max(1.) as i32;
    rect(
        bounds.left + (width - ww) / 2,
        bounds.top + (height - hh) / 2,
        ww,
        hh,
    )
}
impl Panel {
    // One shared row on both pages keeps the toggle states and lock rules
    // identical. The grip targets stay wide even at the 370 pt minimum.
    fn guides(&mut self, y: i32, l: Lang, s: &Scene, editable: bool) {
        let allowed = editable && !s.locks.objects;
        let short = self.w < 490;
        let grid = guide_text(
            l,
            [
                "地面格線",
                "地面格线",
                "床グリッド",
                "Floor grid",
                "바닥 격자",
            ],
        );
        let seat = if short {
            guide_text(
                l,
                [
                    "坐姿接觸面",
                    "坐姿接触面",
                    "座面ガイド",
                    "Seat guide",
                    "좌면 표시",
                ],
            )
        } else {
            guide_text(
                l,
                [
                    "坐姿接觸面",
                    "坐姿接触面",
                    "座面ガイド",
                    "Seat guides",
                    "좌면 가이드",
                ],
            )
        };
        let toggle = |label: &str, on: bool| {
            if on {
                format!("✓ {label}")
            } else {
                label.to_owned()
            }
        };
        let solo = if s.figures_only {
            guide_text(
                l,
                [
                    "顯示場景",
                    "显示场景",
                    "背景を表示",
                    "Show set",
                    "배경 표시",
                ],
            )
        } else {
            guide_text(
                l,
                [
                    "只看人物",
                    "只看人物",
                    "人物のみ",
                    "Figures only",
                    "인물만 보기",
                ],
            )
        };
        self.row(
            y,
            &[
                (
                    "solo",
                    solo,
                    s.figures_only,
                    editable && !s.figures.is_empty(),
                ),
                ("grid", &toggle(grid, s.grid), s.grid, allowed),
                (
                    "seat_guides",
                    &toggle(seat, s.seat_guides),
                    s.seat_guides,
                    allowed,
                ),
                (
                    "marks",
                    guide_text(l, ["結構線", "结构线", "アタリ", "Guides", "구조선"]),
                    s.construction,
                    editable && !s.locks.pose,
                ),
            ],
        );
    }
    pub(super) fn needs_compact(w: i32, h: i32) -> bool {
        // Minimum logical size for seven tabs and six rows of editing tools.
        w < 370 || h < 336
    }
    pub(super) fn reset_button(&mut self, slider: &str, id: &'static str, changed: bool) {
        let Some(b) = self.buttons.iter_mut().find(|b| b.id == slider) else {
            return;
        };
        let r = rect(b.r.right - 26, b.r.top, 26, b.r.bottom - b.r.top);
        let enabled = b.enabled && changed;
        b.r.right = r.left - 3;
        self.buttons.push(Button {
            id,
            r,
            title: "↺".to_string(),
            active: false,
            enabled,
        });
    }
    pub(super) fn row(&mut self, y: i32, buttons: &[(&'static str, &str, bool, bool)]) {
        let count = buttons.len() as i32;
        for (i, &(id, title, active, enabled)) in buttons.iter().enumerate() {
            let left = 7 + (self.w - 10) * i as i32 / count;
            let right = 7 + (self.w - 10) * (i as i32 + 1) / count;
            self.buttons.push(Button {
                id,
                r: rect(left, y, right - left - 4, 25),
                title: title.into(),
                active,
                enabled,
            });
        }
    }
    pub unsafe fn build(a: &App, h: HWND) -> Self {
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        Self::layout(a, r.right * 96 / dpi, r.bottom * 96 / dpi)
    }
    pub(super) fn layout(a: &App, w: i32, h: i32) -> Self {
        let o = &a.observer;
        let l = a.work.lang();
        macro_rules! tr {
            ($zh:expr,$ja:expr,$en:expr) => {
                l.text($zh, $ja, $en)
            };
        }
        let doc = a.work.doc();
        let small = w < 465 || h < 380;
        let compact = (o.compact || Self::needs_compact(w, h)) && o.study.is_none();
        let mut p = Self {
            w,
            h,
            view: rect(0, 34, w, (h - 58).max(1)),
            buttons: vec![],
            compact,
        };
        if let Some(b) = o.study.as_ref() {
            let history = o.view_history();
            let extra = if history.is_some() { 30 } else { 0 };
            let bottom = extra
                + if b.slides.len() > 1 && !small {
                    154
                } else if b.slides.len() > 1 {
                    87
                } else {
                    51
                };
            let top = if small || (history.is_some() && h < 460) {
                51
            } else {
                104
            };
            let [vw, vh] = b
                .fit
                .as_ref()
                .map_or([doc.width(), doc.height()], |f| f.size);
            p.view = fit(rect(8, top, w - 16, (h - top - bottom).max(1)), vw, vh);
            if b.slides.len() > 1 {
                let count = b.slides.len() as i32;
                for j in 0..count {
                    let x = 7 + (w - 10) * j / count;
                    let next = 7 + (w - 10) * (j + 1) / count;
                    p.buttons.push(Button {
                        id: ["slide0", "slide1", "slide2"][j as usize],
                        r: rect(x, h - bottom + 7, next - x - 4, bottom - 47 - extra),
                        title: b.fit.as_ref().map_or_else(
                            || b.slides[j as usize].framing(l),
                            |f| f.label(j as usize, l),
                        ),
                        active: j as usize == b.index,
                        enabled: true,
                    });
                }
            }
            if b.fit.is_some() {
                p.row(
                    h - 32,
                    &[
                        (
                            "details",
                            tr!("布光詳情", "照明の詳細", "Details"),
                            false,
                            true,
                        ),
                        ("cancel", tr!("取消", "キャンセル", "Cancel"), false, true),
                        (
                            "accept",
                            tr!("套用布光", "照明を適用", "Apply lighting"),
                            true,
                            true,
                        ),
                    ],
                );
                return p;
            }
            if let Some(views) = history {
                let seed = (
                    "seed_views",
                    if w < 400 {
                        tr!("鏡頭種子", "視点シード", "Cam seed")
                    } else {
                        tr!("鏡頭種子", "視点シード", "Camera seed")
                    },
                    false,
                    views.can_change(),
                );
                let ideas = (
                    "explore_menu",
                    if w < 400 {
                        tr!("構思 ▾", "構想 ▾", "Ideas ▾")
                    } else {
                        tr!("探索構思 ▾", "構想を探る ▾", "Explore ideas ▾")
                    },
                    false,
                    true,
                );
                let previous = (
                    "prev_views",
                    if w < 360 {
                        tr!("上一組", "前の組", "Previous")
                    } else {
                        tr!("上一組", "前の組", "Previous set")
                    },
                    false,
                    views.can_return(),
                );
                let next = (
                    "next_views",
                    if views.can_change() {
                        if w < 360 {
                            tr!("換鏡頭", "別の視点", "New")
                        } else {
                            tr!("換一組鏡頭", "別の視点", "New views")
                        }
                    } else {
                        tr!("鏡頭固定", "視点固定", "View fixed")
                    },
                    false,
                    views.can_change(),
                );
                if w < 500 {
                    p.row(h - 62, &[previous, next, seed, ideas]);
                    p.row(
                        h - 32,
                        &[
                            ("refine", tr!("改文字", "修正", "Edit"), false, true),
                            ("details", tr!("詳情", "詳細", "Details"), false, true),
                            ("consult", tr!("複製", "コピー", "Copy"), false, true),
                            ("cancel", tr!("取消", "取消", "Cancel"), false, true),
                            ("accept", tr!("加入", "追加", "Add"), true, true),
                        ],
                    );
                    return p;
                }
                p.row(h - 62, &[previous, next, seed, ideas]);
            }
            p.row(
                h - 32,
                &[
                    (
                        "refine",
                        tr!("修改文字", "文章を修正", "Edit text"),
                        false,
                        true,
                    ),
                    (
                        "details",
                        tr!("判讀詳情", "解釈の詳細", "Details"),
                        false,
                        true,
                    ),
                    (
                        "consult",
                        tr!("複製諮詢文字", "相談文をコピー", "Copy prompt"),
                        false,
                        true,
                    ),
                    ("cancel", tr!("取消", "キャンセル", "Cancel"), false, true),
                    (
                        "accept",
                        if b.update.is_some() {
                            tr!("套用調整", "変更を適用", "Apply change")
                        } else {
                            tr!("加入參考層", "参照を追加", "Add layer")
                        },
                        true,
                        true,
                    ),
                ],
            );
            return p;
        }
        let scene = o.scene(doc);
        let Some(s) = scene.as_ref() else {
            p.row(
                5,
                &[
                    (
                        "new",
                        tr!("新增人偶", "人形を追加", "New figure"),
                        false,
                        true,
                    ),
                    (
                        "compose",
                        tr!("文字構圖", "文章から構図", "Compose"),
                        false,
                        a.work.prefs.assists,
                    ),
                    (
                        "open",
                        tr!("開啟參考", "参照を開く", "Open layer"),
                        false,
                        doc.reference_id().is_some(),
                    ),
                ],
            );
            return p;
        };
        if compact {
            p.row(
                4,
                &[
                    (
                        "reset",
                        tr!("回到構圖", "構図へ戻る", "Reset view"),
                        false,
                        true,
                    ),
                    (
                        "compact",
                        tr!("展開工具", "ツールを表示", "Expand tools"),
                        true,
                        true,
                    ),
                ],
            );
            return p;
        }
        let i = o.linked(doc).and_then(|id| doc.find(id)).unwrap();
        let editable = doc.editable(i);
        let opacity = doc.info(i).unwrap().opacity;
        let adjust = editable && a.work.prefs.assists;
        p.row(
            5,
            &[
                (
                    "view",
                    if w < 500 {
                        tr!("鏡頭", "視点", "View")
                    } else {
                        tr!("觀察鏡頭", "視点", "Camera")
                    },
                    o.tab == Tab::Camera,
                    true,
                ),
                (
                    "pose",
                    tr!("姿勢", "ポーズ", "Pose"),
                    o.tab == Tab::Pose,
                    true,
                ),
                ("face", tr!("捏臉", "顔", "Face"), o.tab == Tab::Face, true),
                (
                    "clothes",
                    if w < 500 {
                        tr!("衣著", "衣装", "Outfit")
                    } else {
                        tr!("衣著", "衣装", "Clothes")
                    },
                    o.tab == Tab::Clothes,
                    true,
                ),
                (
                    "objects",
                    if w < 500 {
                        tr!("物件", "物体", "Props")
                    } else {
                        tr!("物件", "物体", "Objects")
                    },
                    o.tab == Tab::Props,
                    true,
                ),
                (
                    "light",
                    if w < 500 {
                        tr!("光源", "照明", "Light")
                    } else {
                        tr!("光源", "照明", "Lighting")
                    },
                    o.tab == Tab::Light,
                    true,
                ),
                (
                    "compact",
                    if w < 500 {
                        "−"
                    } else {
                        tr!("收合工具", "折りたたむ", "Collapse")
                    },
                    false,
                    true,
                ),
            ],
        );
        p.view = rect(5, 35, w - 10, h - 183);
        let fig = s.figures.get(o.figure);
        let prop = s.props.get(o.prop);
        let can_pose = editable && !s.locks.pose;
        let can_prop = editable && !s.locks.objects;
        let can_light = editable && !s.locks.light;
        let can_camera = editable && !s.locks.camera;
        match o.tab {
            Tab::Face => {
                face_ui::panel(&mut p, a, s, editable);
                return p;
            }
            Tab::Camera => {
                p.view.bottom -= 30;
                p.guides(h - 124, l, s, editable);
                p.row(
                    h - 154,
                    &[
                        ("preset", tr!("視角 ▾", "視点 ▾", "Views ▾"), false, true),
                        (
                            "lens",
                            &format!("{} {:.0}°", tr!("視野", "画角", "FOV"), o.camera.fov),
                            false,
                            true,
                        ),
                        (
                            "roll",
                            &format!("{} {:.0}°", tr!("傾斜", "傾き", "Roll"), o.camera.roll),
                            false,
                            true,
                        ),
                    ],
                );
                p.row(
                    h - 94,
                    &[
                        (
                            "reset",
                            tr!("返回畫布取景", "構図へ戻る", "Reset view"),
                            false,
                            true,
                        ),
                        (
                            "frame",
                            tr!("套用至構圖鏡頭", "構図に適用", "Use as framing"),
                            false,
                            can_camera && o.camera != s.camera,
                        ),
                        (
                            "coordinates",
                            tr!("取景數值", "視点の数値", "View values"),
                            false,
                            true,
                        ),
                        (
                            "default",
                            tr!("初始視角", "初期視点", "Default view"),
                            false,
                            true,
                        ),
                    ],
                );
            }
            Tab::Pose if o.limb.is_some() => {
                limb_ui::draw_controls(&mut p,a,s,editable);
                return p;
            }
            Tab::Pose => {
                let has = can_pose && fig.is_some();
                let pinned = fig.is_some_and(|f| f.limb_locks.contains(&true));
                let hands_pinned = fig.is_some_and(|f| f.limb_locks[..2].contains(&true));
                p.view.bottom -= 30;
                if s.figures.iter().any(|f| f.pose == Pose::Sit) {
                    p.view.bottom -= 30;
                    p.guides(h - 184, l, s, editable);
                }
                let options = model::choices(fig, l, has, w < 590);
                p.row(
                    h - 154,
                    &options.each_ref().map(|(id, title, active, enabled)| {
                        (*id, title.as_str(), *active, *enabled)
                    }),
                );
                p.row(
                    h - 124,
                    &[
                        (
                            "actor",
                            &format!(
                                "{} {} / {} ▾",
                                tr!("人偶", "人形", "Figure"),
                                if fig.is_some() { o.figure + 1 } else { 0 },
                                s.figures.len()
                            ),
                            false,
                            !s.figures.is_empty(),
                        ),
                        (
                            "addfig",
                            tr!("＋ 人偶", "＋ 人形", "＋ Figure"),
                            false,
                            can_pose && s.figures.len() < 6,
                        ),
                        ("rmfig", tr!("移除", "削除", "Remove"), false, has),
                        ("posemenu", fig.map_or("—", |f| f.pose.name(l)), false, has && !pinned),
                        ("arms", fig.map_or("—", |f| f.gesture.name(l)), false, has && !hands_pinned),
                    ],
                );
                p.row(
                    h - 94,
                    &[
                        (
                            "yaw",
                            &format!(
                                "{} {:.0}°",
                                tr!("轉身", "回転", "Turn"),
                                fig.map_or(0., |f| f.yaw)
                            ),
                            false,
                            has,
                        ),
                        (
                            "body",
                            if fig.is_some_and(model::custom) {
                                tr!("自訂體型", "カスタム", "Custom build")
                            } else {
                                tr!("身高／體格", "身長・体格", "Height / build")
                            },
                            fig.is_some_and(model::custom),
                            has && !pinned,
                        ),
                        (
                            "gaze",
                            &format!(
                                "{} {:.0}°",
                                tr!("轉頭", "顔の向き", "Head"),
                                fig.map_or(0., |f| f.gaze)
                            ),
                            false,
                            has,
                        ),
                        (
                            "position",
                            tr!("位置 XYZ", "位置 XYZ", "Position XYZ"),
                            false,
                            has,
                        ),
                        ("limbs", limb_ui::title(l,w<540), pinned, fig.is_some()),
                    ],
                );
            }
            Tab::Clothes => {
                pattern_ui::panel(&mut p, a, s, editable);
                return p;
            }
            Tab::Props => {
                let has = can_prop && prop.is_some();
                p.row(
                    h - 124,
                    &[
                        (
                            "prop",
                            &format!(
                                "{}  {} / {} ▾",
                                prop.map_or("—", |p| if p.asset.is_some() {
                                    tr!("模型", "モデル", "Mesh")
                                } else {
                                    p.kind.name(l)
                                }),
                                if prop.is_some() { o.prop + 1 } else { 0 },
                                s.props.len()
                            ),
                            false,
                            !s.props.is_empty(),
                        ),
                        (
                            "addprop",
                            tr!("＋ 物件", "＋ 物体", "＋ Object"),
                            false,
                            can_prop && s.props.len() < 48,
                        ),
                        ("rmprop", tr!("移除", "削除", "Remove"), false, has),
                        (
                            "import",
                            tr!("匯入 3D…", "3D 読込…", "Import 3D…"),
                            false,
                            can_prop && s.props.len() < 48,
                        ),
                        (
                            "replace",
                            tr!("替換模型…", "モデル置換…", "Replace…"),
                            false,
                            has,
                        ),
                        (
                            "tint",
                            tr!("物件顏色", "物体色", "Object colour"),
                            false,
                            has,
                        ),
                    ],
                );
                p.row(
                    h - 94,
                    &[
                        (
                            "translate",
                            tr!("位置 XYZ", "位置 XYZ", "Position XYZ"),
                            false,
                            has,
                        ),
                        (
                            "scale",
                            tr!("尺寸 XYZ", "倍率 XYZ", "Scale XYZ"),
                            false,
                            has,
                        ),
                        (
                            "rotate",
                            &format!(
                                "{} {:.0}°",
                                tr!("水平旋轉", "水平回転", "Yaw"),
                                prop.map_or(0., |p| p.yaw)
                            ),
                            false,
                            has,
                        ),
                        (
                            "tilt",
                            tr!("俯仰／傾斜", "傾斜・ロール", "Pitch / roll"),
                            false,
                            has,
                        ),
                        (
                            "unmesh",
                            tr!("恢復幾何體", "形状を戻す", "Restore proxy"),
                            false,
                            has && prop.is_some_and(|p| p.asset.is_some()),
                        ),
                    ],
                );
            }
            Tab::Light => {
                p.row(
                    h - 124,
                    &[
                        ("lamp", tr!("打光 ▾", "光源 ▾", "Light ▾"), false, can_light),
                        ("fit", o.fit.title(l), o.fit.running(), can_light && adjust),
                        ("environment", s.environment.name(l), false, can_light),
                        ("rain", tr!("雨景", "雨", "Rain"), s.rain, can_light),
                        ("mono", o.values.name(l), o.values != ValueMode::Color, true),
                        (
                            "aim",
                            tr!("照射目標", "光の向き", "Aim XYZ"),
                            false,
                            can_light,
                        ),
                    ],
                );
                p.row(
                    h - 94,
                    &[
                        (
                            "intensity",
                            &format!("{} {:.1}", tr!("強度", "強度", "Power"), s.light.power),
                            false,
                            can_light,
                        ),
                        (
                            "ambient",
                            &format!("{} {:.2}", tr!("環境光", "環境光", "Fill"), s.light.ambient),
                            false,
                            can_light,
                        ),
                        (
                            "warmth",
                            &format!("{} {:.1}", tr!("色溫", "色温度", "Warmth"), s.light.warmth),
                            false,
                            can_light,
                        ),
                        (
                            "cone",
                            &format!("{} {:.0}°", tr!("光束", "照射角", "Cone"), s.light.cone),
                            false,
                            can_light && !s.directional,
                        ),
                        (
                            "lightpos",
                            tr!("位置 XYZ", "位置 XYZ", "Position XYZ"),
                            false,
                            can_light,
                        ),
                    ],
                );
            }
        }
        p.row(
            h - 64,
            &[
                (
                    "library",
                    super::limb_ui::tr(l, ["動作庫", "动作库", "ポーズ集", "Poses", "포즈 모음"]),
                    false,
                    can_pose && fig.is_some_and(|f| !f.limb_locks.contains(&true)),
                ),
                (
                    "opacity",
                    &format!(
                        "{} {:.0}%",
                        tr!("不透明度", "不透明度", "Opacity"),
                        opacity as f32 * 100. / 255.
                    ),
                    false,
                    editable,
                ),
                (
                    "compose",
                    tr!("文字構圖…", "文章から構図…", "Compose…"),
                    false,
                    a.work.prefs.assists,
                ),
                (
                    "modify",
                    tr!("文字調整…", "文章で調整…", "Edit by text…"),
                    false,
                    adjust,
                ),
                (
                    "layers",
                    tr!("切換參考層 ▾", "参照レイヤー ▾", "Switch layer ▾"),
                    false,
                    true,
                ),
            ],
        );
        p.row(
            h - 33,
            &[
                (
                    "lockpose",
                    tr!("鎖姿勢", "姿勢固定", "Lock pose"),
                    s.locks.pose,
                    editable,
                ),
                (
                    "lockprop",
                    tr!("鎖物件", "物体固定", "Lock props"),
                    s.locks.objects,
                    editable,
                ),
                (
                    "lockcam",
                    tr!("鎖構圖", "構図固定", "Lock view"),
                    s.locks.camera,
                    editable,
                ),
                (
                    "locklight",
                    tr!("鎖光源", "光源固定", "Lock light"),
                    s.locks.light,
                    editable,
                ),
                (
                    "lockall",
                    if s.locks.locked() {
                        tr!("全部解鎖", "全解除", "Unlock all")
                    } else {
                        tr!("全部鎖定", "全固定", "Lock all")
                    },
                    s.locks.locked(),
                    editable,
                ),
            ],
        );
        p
    }
}
pub(super) fn handles(s: &Scene, tab: Tab) -> Vec<(Vec3, Handle)> {
    let mut items = vec![];
    match tab {
        Tab::Pose if !s.locks.pose => {
            for (i, f) in s.figures.iter().enumerate() {
                for j in Joint::ALL {
                    if limb_ui::blocked(f,j) {
                        continue;
                    }
                    let p = f.world(f.joint(j));
                    items.push((
                        p,
                        if j == Joint::Pelvis {
                            Handle::Body(i)
                        } else {
                            Handle::Joint(i, j)
                        },
                    ))
                }
            }
        }
        Tab::Props if !s.locks.objects => {
            for (i, p) in s.props.iter().enumerate() {
                items.push((p.handle(), Handle::Prop(i)))
            }
        }
        Tab::Light if !s.locks.light => items.push((s.light.position, Handle::Light)),
        _ => {}
    }
    items
}
pub(super) fn project(c: Camera, p: Vec3, r: RECT) -> Option<(i32, i32)> {
    let [x, y, _] = c.project(
        p,
        (r.right - r.left).max(1) as usize,
        (r.bottom - r.top).max(1) as usize,
    )?;
    let sx = r.left.saturating_add(x.round() as i32);
    let sy = r.top.saturating_add(y.round() as i32);
    hit(r, sx, sy).then_some((sx, sy))
}

pub(super) unsafe fn draw_panel(a: &mut App, h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let screen = BeginPaint(h, &mut ps);
    let p = Panel::build(a, h);
    if p.w > 0 && p.h > 0 {
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let w = p.w * dpi / 96 + 3;
        let hgt = p.h * dpi / 96 + 3;
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, hgt);
        let old = SelectObject(dc, bitmap);
        let saved = SaveDC(dc);
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExtEx(dc, 96, 96, null_mut());
        SetViewportExtEx(dc, dpi, dpi, null_mut());
        SetBkMode(dc, TRANSPARENT as i32);
        render(a, dc, p);
        RestoreDC(dc, saved);
        BitBlt(screen, 0, 0, w, hgt, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
    EndPaint(h, &ps);
}
pub(super) unsafe fn render(a: &mut App, dc: HDC, p: Panel) {
    let l = a.work.lang();
    let dark = a.painter();
    let (bg, fg, muted, button, hot, accent, bright, warning) = if dark {
        (
            0x39393c, 0xeeeeef, 0xbcbec5, 0x4b4b4e, 0x5e6066, 0x426c92, 0x88c6ff, 0xf3c385,
        )
    } else {
        (
            0xf3f4f8, 0x262937, 0x686d79, 0xe6e8ee, 0xd9daea, 0x5654bf, 0x4a50b6, 0xa05700,
        )
    };
    let (w, h) = (p.w, p.h);
    let doc = a.work.doc();
    let o = &mut a.observer;
    let mut active_face = None;
    let mut active_cut = None;
    fill(dc, rect(0, 0, w + 3, h + 3), bg);
    if let Some(scene) = o.scene(doc) {
        if o.tab == Tab::Face {
            active_face = scene.figures.get(o.figure).map(|f| f.face);
        } else if o.tab == Tab::Clothes {
            active_cut = scene.figures.get(o.figure).map(|f| f.garment.cut);
        }
        let r = p.view;
        let values = if o.study.is_some() {
            if scene.monochrome {
                ValueMode::Gray
            } else {
                ValueMode::Color
            }
        } else {
            o.values
        };
        // The panel and hit tests stay in logical points. Render the observer
        // at the actual monitor density, including a monitor change mid-drag.
        let device = paint::dark::device::bounds(dc, r).unwrap_or(r);
        let req = Request {
            scene: scene.clone(),
            camera: o.camera,
            values,
            w: (device.right - device.left).max(1) as usize,
            h: (device.bottom - device.top).max(1) as usize,
        };
        o.request(req);
        if let Some(img) = o.image.as_ref() {
            img.show(dc, r)
        }
        if let Some(b) = &o.study {
            let idea = o.view_history().is_some_and(|v| v.is_idea());
            let heading = idea.then(|| format!("{} · {}", b.freedom, b.description));
            label(
                dc,
                rect(11, 4, w - 22, 24),
                heading.as_deref().unwrap_or(&b.description),
                fg,
                14,
                true,
                false,
            );
            let seed_info = o
                .view_history()
                .and_then(|v| v.seed_summary(l))
                .map(|summary| {
                    if idea {
                        summary
                    } else {
                        format!("{summary} · {}", b.freedom)
                    }
                });
            label(
                dc,
                rect(11, 28, w - 22, 21),
                seed_info.as_deref().unwrap_or(&b.freedom),
                bright,
                if w < 370 { 11 } else { 13 },
                false,
                false,
            );
            if p.view.top >= 103 && w >= 465 && h >= 380 && !(o.view_history().is_some() && h < 460)
            {
                let note = if b.update.is_some() {
                    b.text.as_str()
                } else if b.notes.is_empty() {
                    &b.text
                } else {
                    &b.notes
                };
                label(dc, rect(11, 51, w - 22, 21), note, muted, 13, false, false);
                label(
                    dc,
                    rect(11, 75, w - 22, 21),
                    if b.warnings.is_empty() {
                        l.text(
                            "點選縮圖比較。確認後才會更動圖層。",
                            "サムネイルで比較。確定後にレイヤーを更新します。",
                            "Choose a preview. The layer changes only after confirmation.",
                        )
                    } else {
                        &b.warnings
                    },
                    if b.warnings.is_empty() {
                        muted
                    } else {
                        warning
                    },
                    13,
                    false,
                    false,
                )
            }
        } else {
            let saved = SaveDC(dc);
            IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
            if !p.compact
                && o.linked(doc)
                    .and_then(|id| doc.find(id))
                    .is_some_and(|i| doc.editable(i))
            {
                limb_ui::draw_focus(dc,r,&scene,o);
                for (pos, k) in limb_ui::observer_handles(&scene, o) {
                    if let Some((x, y)) = project(o.camera, pos, r) {
                        let (radius, col) = match k {
                            Handle::Body(_) => (8, 0xffcd70),
                            Handle::Joint(i, _) => {
                                (5, if i == o.figure { 0x70dbf7 } else { 0xe5e7e9 })
                            }
                            Handle::Prop(i) => (9, if i == o.prop { 0xffcd70 } else { 0x77dcfb }),
                            Handle::Light => (12, 0xffcb5e),
                            _ => continue,
                        };
                        ring(
                            dc,
                            rect(
                                x - radius - 1,
                                y - radius - 1,
                                radius * 2 + 2,
                                radius * 2 + 2,
                            ),
                            0x243140,
                            3,
                        );
                        ring(
                            dc,
                            rect(x - radius, y - radius, radius * 2, radius * 2),
                            col,
                            2,
                        );
                    }
                }
            }
            let badge = format!(
                "{}  ·  {:.0}° / {:.0}°  ·  {:.1} m",
                l.text("觀察", "観察", "Orbit"),
                o.camera.yaw,
                o.camera.pitch,
                o.camera.distance
            );
            boxy(dc, rect(r.left + 7, r.top + 7, 161, 22), 0x292e36, 5);
            label(
                dc,
                rect(r.left + 9, r.top + 7, 157, 22),
                &badge,
                0xe0e8f0,
                12,
                false,
                true,
            );
            if o.tab == Tab::Light
                && !p.compact
                && let Some(photo) = &o.image
            {
                let stats = photo.stats;
                let text = format!(
                    "{} {:.0}%   {} {:.0}%   {} {:.0}%",
                    l.text("暗", "暗", "Dark"),
                    stats.dark * 100.,
                    l.text("中", "中", "Mid"),
                    stats.mid * 100.,
                    l.text("亮", "明", "Light"),
                    stats.light * 100.
                );
                boxy(dc, rect(r.right - 232, r.top + 7, 224, 22), 0x292e36, 5);
                label(
                    dc,
                    rect(r.right - 230, r.top + 7, 220, 22),
                    &text,
                    0xe0e8f0,
                    12,
                    false,
                    true,
                );
            }
            RestoreDC(dc, saved);
            let help = if !p.compact && let Some(tip)=limb_ui::hint(l,o,&scene) {
                tip
            } else if o.hot.is_some_and(adjustable)
                || o.gesture
                    .as_ref()
                    .is_some_and(|g| matches!(g.kind, Handle::Slider(_)))
            {
                l.text(
                    "左右拖曳調整。Shift 微調，按一下輸入數值。",
                    "左右にドラッグ。Shift で微調整、クリックで数値入力。",
                    "Drag sideways to adjust. Shift for fine control, click to enter a value.",
                )
            } else if o
                .linked(doc)
                .and_then(|id| doc.find(id))
                .is_some_and(|i| !doc.editable(i))
            {
                l.text(
                    "參考層已隱藏或鎖定，仍可觀察。",
                    "非表示またはロック中。観察は可能です。",
                    "Layer is hidden or locked. Orbit remains available.",
                )
            } else if p.compact {
                l.text(
                    "左鍵旋轉 · 右鍵平移 · 滾輪縮放",
                    "左で回転 · 右で移動 · ホイールで拡大縮小",
                    "Orbit · Right drag to pan · Wheel to zoom",
                )
            } else if let Some(key @ ("seat_guides" | "grid" | "solo")) = o.hot {
                guide_help(l, key, &scene)
            } else {
                match o.tab {
                    Tab::Face if scene.figures.is_empty()=>l.text("請先在「姿勢」新增人偶。","「ポーズ」で人形を追加してください。","Add a figure in Pose first."),
                    Tab::Face if scene.locks.pose=>l.text("請先解除姿勢鎖定。","ポーズのロックを解除してください。","Unlock the pose to edit the face."),
                    Tab::Face if scene.figures.get(o.figure).is_some_and(|f|f.simple_face)=>l.text(
                        "簡化五官已開啟。關閉後可調整全部五官。",
                        "簡易顔をオフにすると、すべての項目を調整できます。",
                        "Simple face is on. Turn it off to edit all features."
                    ),
                    Tab::Face => l.text("左右拖曳數值，Shift 微調。切換分頁會回到原視角。","数値を左右にドラッグ。Shift で微調整。タブを切り替えると元の視点に戻ります。","Drag a value. Shift for fine control. Leave Face to restore the view."),
                    Tab::Pose if !scene.locks.pose => l.text(
                        "拖曳關節調姿勢，金圈移動人偶。Shift 拖曳改變深度。",
                        "関節をドラッグ。金色の輪で人形を移動。Shift で奥行き。",
                        "Drag joints to pose, gold ring to move. Shift drags in depth.",
                    ),
                    Tab::Clothes if scene.locks.pose => l.text(
                        "姿勢與衣著已鎖定。解鎖後即可換裝。",
                        "姿勢と衣装を解除すると着替えられます。",
                        "Pose and clothing are locked. Unlock both to change clothes.",
                    ),
                    Tab::Clothes if scene.figures.is_empty() => l.text(
                        "請先在「姿勢」新增人偶。",
                        "「ポーズ」で人形を追加してください。",
                        "Add a figure in Pose first.",
                    ),
                    Tab::Clothes if o.pattern!=pattern_ui::Group::Fabric=>l.text(
                        "紙樣以 0 為原樣。拖曳調整，按 ↺ 重設單項。",
                        "型紙は 0 が基準です。ドラッグで調整、↺ で項目をリセット。",
                        "0 keeps the original cut. Drag to adjust. ↺ resets one value."
                    ),
                    Tab::Clothes => l.text(
                        "選擇衣型後左右拖曳數值。衣著與姿勢一起鎖定。",
                        "衣装を選び、数値を左右にドラッグ。姿勢と衣装は同時に固定。",
                        "Choose an outfit and drag values. Pose and clothes lock together.",
                    ),
                    Tab::Props if !scene.locks.objects => l.text(
                        "拖曳圓圈移動物件。Shift 拖曳調整深度。",
                        "輪をドラッグして物体を移動。Shift で奥行き。",
                        "Drag a ring to move an object. Shift drags in depth.",
                    ),
                    Tab::Light if !scene.locks.light => l.text(
                        "在畫面拖曳移燈。Shift 拖曳調整深度，右鍵平移鏡頭。",
                        "画面をドラッグして照明を移動。Shift で奥行き、右で視点移動。",
                        "Drag anywhere to move the light. Shift for depth, right drag to pan.",
                    ),
                    _ => l.text(
                        "左鍵旋轉 · 右鍵平移 · 滾輪縮放。畫布取景不變。",
                        "左で回転、右で移動、ホイールで拡大縮小。構図は保持。",
                        "Drag to orbit · Right drag to pan · Wheel to zoom. Canvas stays fixed.",
                    ),
                }
            };
            label(
                dc,
                rect(6, r.bottom + 1, w - 12, 21),
                help,
                muted,
                12,
                false,
                true,
            );
        }
    } else {
        label(
            dc,
            p.view,
            l.text(
                "請新增或重新開啟參考圖層。",
                "参照レイヤーを追加するか開いてください。",
                "Add or reopen a reference layer.",
            ),
            fg,
            14,
            false,
            true,
        )
    }
    for b in p.buttons {
        let color = if !b.enabled {
            bg
        } else if o.hot == Some(b.id) {
            hot
        } else if b.active {
            accent
        } else {
            button
        };
        let text = if !b.enabled {
            muted
        } else if b.active && o.hot != Some(b.id) {
            0xffffff
        } else {
            fg
        };
        boxy(dc, b.r, color, 4);
        if b.enabled && adjustable(b.id) {
            fill(
                dc,
                rect(b.r.left + 6, b.r.bottom - 2, b.r.right - b.r.left - 12, 1),
                if o.hot == Some(b.id) { bright } else { muted },
            );
            if let Some(offset) = face_ui::index(b.id)
                .and_then(|i| active_face.map(|f| f[i]))
                .or_else(|| pattern_ui::index(b.id).and_then(|i| active_cut.map(|c| c[i])))
            {
                let center = (b.r.left + b.r.right) / 2;
                let value =
                    center + ((b.r.right - b.r.left - 16) as f32 * 0.5 * offset).round() as i32;
                fill(dc, rect(center, b.r.bottom - 5, 1, 4), muted);
                fill(
                    dc,
                    rect(
                        center.min(value),
                        b.r.bottom - 3,
                        (center - value).abs().max(1),
                        2,
                    ),
                    bright,
                );
                fill(dc, rect(value - 2, b.r.bottom - 5, 4, 5), bright);
            }
        }
        if let Some(index) =
            b.id.strip_prefix("slide")
                .and_then(|i| i.parse::<usize>().ok())
            && let Some(img) = o.study.as_ref().and_then(|s| s.thumbs.get(index))
            && b.r.bottom - b.r.top > 48
        {
            let area = rect(
                b.r.left + 2,
                b.r.top + 2,
                b.r.right - b.r.left - 4,
                b.r.bottom - b.r.top - 26,
            );
            img.show(dc, fit(area, img.w, img.h));
            label(
                dc,
                rect(b.r.left + 3, b.r.bottom - 23, b.r.right - b.r.left - 6, 23),
                &b.title,
                text,
                12,
                b.active,
                true,
            );
        } else {
            let width = b.r.right - b.r.left;
            let size = if width < 57 && b.title.chars().count() > 3 {
                11
            } else if width < 110 || w < 465 {
                12
            } else {
                13
            };
            label(dc, b.r, &b.title, text, size, b.active, true);
        }
    }
}
