use super::*;
impl App {
    pub(crate) fn activate_glaze_pen(&mut self) {
        if self.work.busy() {
            return;
        }
        self.cancel_polygon();
        self.work.choose(Tool::Glaze);
        self.transparent = false;
        self.reveal_subtool();
        self.status = self.work.brush_title().to_string();
        self.save_due = true;
    }

    pub(super) fn resolve_swatch(&self, rgb: Rgb) -> Rgb {
        if !self.work.wheel_locks.active()
            && self.work.lightness_lock.is_none()
            && self.work.value_lock.is_none()
        {
            return rgb;
        }
        let space = ColourSpace::new(self.work.doc());
        space
            .try_to_working(rgb)
            .and_then(|c| space.try_to_display(self.work.resolve_foreground(c)))
            .unwrap_or(rgb)
    }
    pub(super) fn choose_display(&mut self, rgb: Rgb) {
        let space = ColourSpace::new(self.work.doc());
        if let Some(c) = space.try_to_working(rgb) {
            self.transparent = false;
            if self.spectrum_ui.gesture.is_some() {
                // Keep eraser, active imported tool and its dynamics intact until release.
                self.work.brush.rgb = self.work.resolve_foreground(c);
            } else {
                self.work.color(c);
            }
            self.sync_color();
            self.spectrum_ui.audition = None;
        }
    }
    fn toggle_lightness(&mut self) {
        if self.work.lightness_lock.is_some() || self.work.value_lock.is_some() {
            self.work.lightness_lock = None;
            self.work.value_lock = None;
        } else {
            self.work.lightness_lock = Some(self.spectrum_display());
        }
    }
    fn toggle_axis(&mut self, k: Control) {
        let [_, c, hue] = self.spectrum_lch();
        self.work.value_lock = None;
        let locks = &mut self.work.wheel_locks;
        if k == ChromaLock {
            locks.chroma = locks.chroma.is_none().then_some(c);
        } else {
            locks.hue = locks.hue.is_none().then_some(hue);
        }
    }
    pub(crate) unsafe fn spectrum_down(&mut self, h: HWND, r: RECT, k: Control, x: i32, y: i32) {
        let l = self.work.lang();
        let supported = ColourSpace::new(self.work.doc()).is_supported();
        if !supported
            && !matches!(
                k,
                Readout | More | Channels | Reference(_) | Sliders | Settings
            )
        {
            msg(
                h,
                tr(
                    l,
                    [
                        "目前的色彩描述檔無法預覽，請使用 HSV。",
                        "无法预览当前色彩配置文件，请使用 HSV。",
                        "このプロファイルはプレビューできません。HSV をお使いください。",
                        "Preview unavailable for this profile. Use HSV.",
                        "현재 색상 프로필을 미리 볼 수 없습니다. HSV를 사용하세요.",
                    ],
                ),
                MB_ICONINFORMATION,
            );
            return;
        }
        match k {
            Mode => {
                self.spaces.colors.spectrum.lab ^= true;
                let [hue, sat, _] = rgb_hsv(self.work.brush.rgb);
                if sat > 0. {
                    self.hue = hue;
                }
                self.work.lightness_lock = None;
                self.work.wheel_locks = Default::default();
            }
            Channels => self.model_menu(h),
            Sliders => self.show_channels(),
            Settings => self.invoke(h, "spectrum.settings"),
            Readout => self.edit_channels(h),
            Reference(key) => self.pick_reference(h, key),
            ToneChip(i) => self.select_role(i),
            Lock => self.toggle_lightness(),
            ChromaLock | HueLock => self.toggle_axis(k),
            Compare => {
                if let Err(error) = self.compare_picker(h) {
                    self.status = error;
                }
            }
            LightSets => {
                if let Err(error) = self.light_sets_picker(h) {
                    self.status = error;
                }
            }
            Dots => self.spaces.colors.spectrum.dots ^= true,
            GlazePen => self.activate_glaze_pen(),
            Glaze => self.spaces.colors.spectrum.glaze ^= true,
            Chip(i) => {
                let chips = self.spectrum_chips();
                if let Some(&rgb) = chips.get(i) {
                    let base = self.chip_base();
                    if i == 2 {
                        self.work.color(base);
                        self.transparent = false;
                        self.sync_color();
                    } else {
                        self.choose_display(rgb);
                    }
                    self.spectrum_ui.audition =
                        Some((self.work.doc().id(), base, self.work.brush.rgb));
                }
            }
            More | Harmony => self.spectrum_menu(h, k),
            Wheel | Light => {
                let lch = self.spectrum_lch();
                let mut rim = false;
                if k == Wheel {
                    let hit = self
                        .spectrum_disc(r.right - r.left)
                        .hit((x - r.left) as f32 + 0.5, (y - r.top) as f32 + 0.5);
                    match hit {
                        None => return,
                        Some(Hit::Cluster(rgb)) => {
                            self.choose_display(rgb);
                            return;
                        }
                        Some(Hit::Harmony(angle)) => {
                            self.spectrum_ui.direction = self.work.wheel_locks.hue.unwrap_or(angle);
                            self.choose_display(from_lch(lch[0], lch[1], angle));
                            return;
                        }
                        Some(Hit::Hue(_)) => rim = true,
                        Some(Hit::Field { .. }) => {}
                    }
                } else if self.work.lightness_lock.is_some() || self.work.value_lock.is_some() {
                    return;
                }
                self.spectrum_ui.gesture = Some(Gesture {
                    lit: self.spectrum_ui.lit,
                    lch,
                    rim,
                    rgb: self.work.brush.rgb,
                    tool: self.work.tool,
                    transparent: self.transparent,
                    hue: self.hue,
                    direction: self.spectrum_ui.direction,
                    audition: self.spectrum_ui.audition,
                });
                self.drag = Drag::Color(
                    colors_panel::Control::Spectrum(k),
                    [r.left, r.top, r.right, r.bottom],
                );
                self.spectrum_drag(r, k, x, y);
            }
        }
    }
    pub(crate) fn spectrum_drag(&mut self, r: RECT, k: Control, x: i32, y: i32) {
        let Some(g) = self.spectrum_ui.gesture else {
            return;
        };
        let [l, c, h] = g.lch;
        let n = r.right - r.left;
        if k == Light {
            let t = ((x - r.left) as f32 / (n - 1).max(1) as f32).clamp(0., 1.);
            self.choose_display(from_lch(t, c, h));
        } else if k == Wheel {
            let disc = Disc {
                size: n,
                lch: g.lch,
                clusters: &[],
                harmony: 0,
            };
            let hit = disc.drag((x - r.left) as f32 + 0.5, (y - r.top) as f32 + 0.5, g.rim);
            let (angle, amount) = match hit {
                Hit::Hue(a) => (a, c),
                Hit::Field { hue, ratio } => (hue, max_chroma(l, hue) * ratio),
                _ => return,
            };
            self.spectrum_ui.direction = self.work.wheel_locks.hue.unwrap_or(angle);
            self.choose_display(from_lch(l, amount, angle));
        }
    }
    pub(crate) fn spectrum_finish(&mut self, cancel: bool) {
        let Some(g) = self.spectrum_ui.gesture.take() else {
            return;
        };
        if cancel {
            self.spectrum_ui.lit = g.lit;
            self.work.brush.rgb = g.rgb;
            self.work.tool = g.tool;
            self.transparent = g.transparent;
            self.hue = g.hue;
            self.spectrum_ui.direction = g.direction;
            self.spectrum_ui.audition = g.audition;
        } else {
            if self.work.tool == Tool::Erase {
                self.work.choose(Tool::Ink);
            }
            self.record_color();
        }
    }
    unsafe fn spectrum_menu(&mut self, h: HWND, k: Control) {
        let l = self.work.lang();
        let opt = self.spaces.colors.spectrum;
        let mut m = Menu::new("spectrum", "");
        if opt.lab && ColourSpace::new(self.work.doc()).is_supported() {
            for i in 0..=5 {
                m.mark(&i.to_string(), harmony(l, i), opt.harmony == i);
            }
            if k == More {
                m.mark("dots", &Dots.tip(self).0, opt.dots).divider = true;
                m.mark("glaze", &Glaze.tip(self).0, opt.glaze);
                m.mark(
                    "lock",
                    &Lock.tip(self).0,
                    self.work.lightness_lock.is_some(),
                );
                m.mark(
                    "hold.c",
                    &ChromaLock.tip(self).0,
                    self.work.wheel_locks.chroma.is_some(),
                );
                m.mark(
                    "hold.h",
                    &HueLock.tip(self).0,
                    self.work.wheel_locks.hue.is_some(),
                );
            }
        }
        if k == More {
            let supported = ColourSpace::new(self.work.doc()).is_supported();
            m.mark(
                "glaze.pen",
                &GlazePen.tip(self).0,
                self.work.tool == Tool::Glaze && self.work.imported_id().is_none(),
            )
            .enabled = supported;
            m.add("glaze.strip",settings::tuning_title(l)).enabled = supported;
            m.add("compare", compare::title(l)).enabled = supported;
            m.add("lights", light_sets::title(l)).enabled = supported;
            m.mark(
                "record",
                compare::history_label(l),
                self.spaces.colors.record_history,
            );
            m.add("proof.inspect", proof_title(l)).divider = true;
            m.mark(
                "view.proof",
                Preview::Proof.title(l),
                self.work.preview == Preview::Proof,
            );
            m.mark(
                "view.gamut",
                self.work.gamut_title(),
                self.work.gamut_warning_visible(),
            )
            .enabled = matches!(self.work.preview, Preview::Normal | Preview::Proof);
            m.add("spectrum.settings", settings_name(l)).divider = true;
            m.add(
                "color.save",
                tr(
                    l,
                    [
                        "登錄前景色",
                        "登记前景色",
                        "描画色を登録",
                        "Save foreground",
                        "전경색 등록",
                    ],
                ),
            )
            .divider = opt.lab;
            m.add(
                "glaze.add",
                tr(
                    l,
                    [
                        "新增藏色圖層",
                        "新建藏色图层",
                        "重ね塗りレイヤーを追加",
                        "Add glaze layer",
                        "글레이즈 레이어 추가",
                    ],
                ),
            );
            let d = self.work.doc();
            for id in ValueSheet::guide_ids(d) {
                if let Some(info) = (0..d.layer_count())
                    .filter_map(|i| d.info(i))
                    .find(|i| i.id == id)
                {
                    m.add(
                        &format!("study.{id}"),
                        &format!(
                            "{}  {}",
                            tr(
                                l,
                                [
                                    "比較明暗",
                                    "比较明暗",
                                    "明暗を比較",
                                    "Compare values",
                                    "명암 비교"
                                ]
                            ),
                            info.name
                        ),
                    );
                }
            }
        }
        let Some(item) = dialogs::popup(h, &m, None) else {
            return;
        };
        match item.key.as_str() {
            "lock" => self.toggle_lightness(),
            "hold.c" => self.toggle_axis(ChromaLock),
            "hold.h" => self.toggle_axis(HueLock),
            "record" => self.spaces.colors.record_history ^= true,
            "compare" => {
                if let Err(error) = self.compare_picker(h) {
                    self.status = error;
                }
            }
            "lights" => {
                if let Err(error) = self.light_sets_picker(h) {
                    self.status = error;
                }
            }
            "dots" => self.spaces.colors.spectrum.dots ^= true,
            "glaze" => self.spaces.colors.spectrum.glaze ^= true,
            "glaze.strip" => {
                if let Err(e)=self.tune_chips(h){self.status=e;}
            }
            "glaze.pen" => self.spectrum_down(h, RECT::default(), GlazePen, 0, 0),
            id @ ("color.save" | "glaze.add" | "spectrum.settings" | "proof.inspect"
            | "view.gamut" | "view.proof") => self.invoke(h, id),
            s if s.starts_with("study.") => {
                if let Ok(id) = s[6..].parse()
                    && let Some((a, b)) = ValueSheet::compare_guide(self.work.doc(), id)
                {
                    let row = |v: [f32; 3]| {
                        format!(
                            "{:.0}%     {:.0}%     {:.0}%",
                            100. * v[0],
                            100. * v[1],
                            100. * v[2]
                        )
                    };
                    msg(
                        h,
                        &format!(
                            "{}\n\n{}    {}\n{}    {}\n\n{}",
                            tr(
                                l,
                                [
                                    "暗　／　中間調　／　亮",
                                    "暗 ／ 中间调 ／ 亮",
                                    "暗部　／　中間調　／　明部",
                                    "Dark   /   Midtone   /   Light",
                                    "어두움 / 중간톤 / 밝음"
                                ]
                            ),
                            tr(l, ["小稿", "小稿", "ラフ", "Study", "스케치"]),
                            row(a),
                            tr(l, ["畫面", "画面", "作品", "Artwork", "작품"]),
                            row(b),
                            tr(
                                l,
                                [
                                    "以 86、171 分段，畫面不計輔助圖層。",
                                    "以 86、171 分段，画面不计辅助图层。",
                                    "86・171 で区分。作品はガイドを除外。",
                                    "Cuts at 86 and 171. Guides excluded from artwork.",
                                    "86, 171 기준. 보조 레이어는 제외합니다."
                                ]
                            )
                        ),
                        MB_ICONINFORMATION,
                    );
                }
            }
            s => {
                if let Ok(i @ 0..=5) = s.parse::<u8>() {
                    self.spaces.colors.spectrum.harmony = i;
                }
            }
        }
    }
}
