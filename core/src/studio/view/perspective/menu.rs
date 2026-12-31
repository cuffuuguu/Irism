use super::*;
impl Studio {
    pub(in crate::studio) fn perspective_menu(&self) -> Menu {
        use PerspectiveMode::*;
        let l = self.lang();
        let tr = |a, b, c| l.text(a, b, c);
        let names = |[zh, hans, ja, en, ko]: [&'static str; 5]| match l {
            Lang::Zh => zh,
            Lang::ZhHans => hans,
            Lang::Ja => ja,
            Lang::En => en,
            Lang::Ko => ko,
        };
        let r = self.effective_ruler();
        let enabled = r.enabled && self.view.snap_enabled;
        let size = [self.doc().w as f32, self.doc().h as f32];
        let mut m = Menu::new(
            "view.perspective",
            tr("透視尺", "パース定規", "Perspective rulers"),
        );
        m.mark(
            "view.perspective.show",
            tr(
                "顯示透視線與控制點",
                "透視線とハンドルを表示",
                "Show guides and handles",
            ),
            r.visible,
        );
        m.mark(
            "view.perspective.enable",
            if r.mode == One {
                names([
                    "吸附至透視尺",
                    "吸附到透视尺",
                    "パース定規にスナップ",
                    "Snap to perspective ruler",
                    "투시자에 스냅",
                ])
            } else {
                tr(
                    "吸附至消失點",
                    "消失点にスナップ",
                    "Snap to vanishing point",
                )
            },
            enabled,
        );
        m.mark(
            "view.perspective.auto",
            tr(
                "依起筆方向自動吸附",
                "描き始めの方向にスナップ",
                "Auto by stroke direction",
            ),
            r.auto && (enabled || r.mode == One),
        );
        m.mark(
            "view.perspective.scene",
            tr(
                "連動 3D 構圖鏡頭",
                "3D 構図カメラと連動",
                "Follow 3D canvas camera",
            ),
            r.linked(),
        )
        .enabled = self.doc().reference_id().is_some() || r.linked();
        for (i, (mode, id, name)) in [
            (
                One,
                "view.perspective.one",
                names([
                    "一點透視尺",
                    "一点透视尺",
                    "一点透視定規",
                    "One-point perspective ruler",
                    "1점 투시자",
                ]),
            ),
            (
                Two,
                "view.perspective.two",
                tr("兩點透視尺", "二点透視定規", "Two-point perspective ruler"),
            ),
            (
                Three,
                "view.perspective.three",
                tr(
                    "三點透視尺",
                    "三点透視定規",
                    "Three-point perspective ruler",
                ),
            ),
            (
                Fisheye,
                "view.perspective.fish",
                tr("魚眼透視尺", "魚眼パース定規", "Fisheye ruler"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            m.mark(id, name, mode == r.mode).divider = i == 0;
        }
        for (k, name) in [
            tr(
                "選擇消失點 A",
                "消失点 A を選択",
                "Select vanishing point A",
            ),
            tr(
                "選擇消失點 B",
                "消失点 B を選択",
                "Select vanishing point B",
            ),
            tr(
                "選擇消失點 C",
                "消失点 C を選択",
                "Select vanishing point C",
            ),
        ]
        .into_iter()
        .enumerate()
        .take(r.count())
        {
            m.mark(
                [
                    "view.perspective.a",
                    "view.perspective.b",
                    "view.perspective.c",
                ][k],
                name,
                (enabled || r.mode == One) && !r.auto && r.axis() == k,
            )
            .divider = k == 0;
        }
        if r.mode == One {
            m.mark(
                "view.perspective.horizontal",
                names([
                    "鎖定水平",
                    "锁定水平",
                    "水平方向に固定",
                    "Lock horizontal",
                    "수평 고정",
                ]),
                !r.auto && r.axis() == 1,
            );
            m.mark(
                "view.perspective.vertical",
                names([
                    "鎖定垂直",
                    "锁定垂直",
                    "垂直方向に固定",
                    "Lock vertical",
                    "수직 고정",
                ]),
                !r.auto && r.axis() == 2,
            );
        }
        for (k, name) in [
            tr(
                "消失點 A　X、Y (px)",
                "消失点 A　X・Y (px)",
                "Vanishing point A · X, Y (px)",
            ),
            tr(
                "消失點 B　X、Y (px)",
                "消失点 B　X・Y (px)",
                "Vanishing point B · X, Y (px)",
            ),
            tr(
                "消失點 C　X、Y (px)",
                "消失点 C　X・Y (px)",
                "Vanishing point C · X, Y (px)",
            ),
        ]
        .into_iter()
        .enumerate()
        .take(r.count())
        {
            let [x, y] = r.handle(size, k);
            m.field(
                [
                    "view.perspective.set_a",
                    "view.perspective.set_b",
                    "view.perspective.set_c",
                ][k],
                name,
                format!("{x:.3} {y:.3}"),
            )
            .divider = k == 0;
        }
        if r.mode == Fisheye {
            let lens = r.lens(size);
            m.field(
                "view.perspective.lens",
                tr(
                    "魚眼中心 X、Y、半徑、視角 (30–180°)",
                    "魚眼中心 X・Y・半径・画角 (30–180°)",
                    "Fisheye X, Y, radius, field of view (30–180°)",
                ),
                format!(
                    "{} {} {} {}",
                    lens.center[0], lens.center[1], lens.radius, lens.degrees
                ),
            );
        }
        m.add(
            "view.perspective.reset",
            tr("重設透視尺", "パース定規をリセット", "Reset ruler"),
        )
        .divider = true;
        m
    }
    pub(in crate::studio) fn perspective_command(&mut self, id: &str, arg: &str) -> Option<()> {
        use PerspectiveMode::*;
        let mut r = self.effective_ruler();
        let size = [self.doc().w as f32, self.doc().h as f32];
        match id {
            "view.perspective.enable" => {
                r.enabled = !(r.enabled && self.view.snap_enabled);
            }
            "view.perspective.show" => {
                r.visible = !r.visible;
                self.view.perspective = r;
                return Some(());
            }
            "view.perspective.auto" if r.mode == One => {
                r.auto = !r.auto;
                self.view.perspective = r;
                return Some(());
            }
            "view.perspective.auto" => {
                r.auto = !(r.auto && r.enabled && self.view.snap_enabled);
                r.enabled = true;
                r.visible = true;
            }
            "view.perspective.scene" => {
                if r.linked() {
                    r.link = None;
                    self.view.perspective = r;
                    return Some(());
                }
                return self.link_ruler(self.doc().reference_id()?).then_some(());
            }
            "view.perspective.one"
            | "view.perspective.two"
            | "view.perspective.three"
            | "view.perspective.fish" => {
                let mode = match id {
                    "view.perspective.one" => One,
                    "view.perspective.two" => Two,
                    "view.perspective.three" => Three,
                    _ => Fisheye,
                };
                if r.linked() {
                    r.link = None;
                    r.points = [None; 3];
                }
                r.mode = mode;
                r.auto = true;
                r.enabled = true;
                r.visible = true;
                if mode == One {
                    r.second = false;
                }
                if matches!(mode, One | Two) {
                    r.third = false;
                }
            }
            "view.perspective.horizontal" | "view.perspective.vertical" if r.mode == One => {
                r.select_axis(if id.ends_with("horizontal") { 1 } else { 2 });
                self.view.perspective = r;
                return Some(());
            }
            "view.perspective.a"
            | "view.perspective.b"
            | "view.perspective.c"
            | "view.perspective.set_a"
            | "view.perspective.set_b"
            | "view.perspective.set_c" => {
                let k = (id.as_bytes().last()? - b'a') as usize;
                if k >= r.count() {
                    return None;
                }
                if id.contains("set_") {
                    let p = numbers::<2>(arg)?;
                    r.place_axis(size, k, p).then_some(())?;
                } else {
                    r.select_axis(k);
                }
                if r.mode == One {
                    self.view.perspective = r;
                    return Some(());
                }
                if !r.enabled {
                    r.visible = true;
                }
                r.enabled = true;
            }
            "view.perspective.lens" if r.mode == Fisheye => {
                let [x, y, radius, degrees] = numbers::<4>(arg)?;
                r.set_lens(Lens {
                    center: [x, y],
                    radius,
                    degrees,
                })
                .then_some(())?;
                r.visible = true;
            }
            "view.perspective.reset" if r.mode == One => {
                r.one = None;
                self.view.perspective = r;
                return Some(());
            }
            "view.perspective.reset" => {
                r.points = [None; 3];
                r.fish = [None; 3];
                r.lens = None;
                r.link = None;
                r.visible = true;
            }
            _ => return None,
        }
        if r.enabled {
            self.view.snap_enabled = true;
        }
        self.view.perspective = r;
        Some(())
    }
}
