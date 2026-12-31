//! Shared history footer and mixing strip. These are colour picks only.
//! They never write to the artwork, nor do they start a canvas undo step.
use super::*;
use migration::tr;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MixSource {
    #[default]
    Recent,
    Set,
    Blend,
}

impl MixSource {
    fn name(self, l: Lang) -> &'static str {
        match self {
            Self::Recent => Pane::ColorHistory.title(l),
            Self::Set => tr(
                l,
                [
                    "目前色組",
                    "当前色组",
                    "選択中のカラーセット",
                    "Current colour set",
                    "현재 색상 세트",
                ],
            ),
            Self::Blend => tr(
                l,
                [
                    "前景與背景混色",
                    "前景与背景混色",
                    "描画色と背景色の混色",
                    "Blend foreground and background",
                    "전경색과 배경색 혼합",
                ],
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    Readout,
    Register,
    View,
    Redo,
    Source,
    Pot(u8, u8),
}

impl PaletteAction {
    pub(crate) fn tip(self, a: &App) -> (String, &'static str) {
        let l = a.work.lang();
        match self {
            Self::Readout => (
                a.history_label(),
                tr(
                    l,
                    [
                        "滑過色格查看數值，點此切換 HEX、RGB、HSV、HSL 或 OKLCH。",
                        "滑过色格查看数值，点击切换 HEX、RGB、HSV、HSL 或 OKLCH。",
                        "色の上で数値を確認。クリックで HEX・RGB・HSV・HSL・OKLCH を切り替えます。",
                        "Hover over a tile to inspect it. Click here to cycle HEX, RGB, HSV, HSL and OKLCH.",
                        "색 위에 포인터를 놓아 값을 확인합니다. 여기를 눌러 HEX, RGB, HSV, HSL, OKLCH를 전환합니다.",
                    ],
                ),
            ),
            Self::Register => (
                register_label(l).into(),
                tr(
                    l,
                    [
                        "由新到舊保留目前用色，清除記錄後仍可從色板選用。",
                        "按从新到旧的顺序保存用色，清除记录后仍可从色板选用。",
                        "新しい順に登録します。履歴を消去してもカラーセットから使えます。",
                        "Save recent colours newest first. Clearing the history leaves the set intact.",
                        "최신 색부터 저장합니다. 기록을 지워도 색상 세트는 유지됩니다.",
                    ],
                ),
            ),
            Self::View => (
                Pane::ColorHistory.title(l).into(),
                tr(
                    l,
                    [
                        "設定每列色格數目或清除歷史記錄。",
                        "设置每行色格数量或清除历史记录。",
                        "列数を変更、または履歴を消去します。",
                        "Choose the number of tiles per row or clear history.",
                        "한 줄의 색상 수를 바꾸거나 기록을 지웁니다.",
                    ],
                ),
            ),
            Self::Redo => (
                tr(
                    l,
                    [
                        "重做混色",
                        "重做混色",
                        "混色をやり直す",
                        "Redo mixing",
                        "혼색 다시 실행",
                    ],
                )
                .into(),
                tr(
                    l,
                    [
                        "重做上次復原的混色操作，不影響畫稿。",
                        "重做上次撤销的混色操作，不影响画稿。",
                        "キャンバスに影響せず、混色パレットの操作をやり直します。",
                        "Redo a change on the mixing pad without changing the canvas.",
                        "캔버스에 영향을 주지 않고 혼색을 다시 실행합니다.",
                    ],
                ),
            ),
            Self::Source => (
                a.spaces.colors.mix_source.name(l).into(),
                tr(
                    l,
                    [
                        "切換最近用色、目前色組或前景和背景之間的混色。",
                        "切换最近用色、当前色组或前景和背景之间的混色。",
                        "履歴、カラーセット、描画色と背景色の混色から選べます。",
                        "Show recent colours, the current colour set or a foreground to background blend.",
                        "최근 색, 현재 색상 세트, 전경색과 배경색의 혼합 중에서 선택합니다.",
                    ],
                ),
            ),
            Self::Pot(i, n) => (
                a.mix_pot(i, n)
                    .map(hex_color)
                    .unwrap_or_else(|| a.spaces.colors.mix_source.name(l).to_owned()),
                tr(
                    l,
                    [
                        "點選顏色，直接在混色板試色。",
                        "点击颜色，直接在混色板试色。",
                        "色をクリックして混色パレットで試し塗りします。",
                        "Pick a colour and paint with it on the mixing pad.",
                        "색을 선택해 혼색 팔레트에서 시험해 보세요.",
                    ],
                ),
            ),
        }
    }
}

pub(super) fn register_label(l: Lang) -> &'static str {
    tr(
        l,
        [
            "將顏色記錄存成色組…",
            "将颜色记录存为色组…",
            "履歴をカラーセットに登録…",
            "Save history as a colour set…",
            "기록을 색상 세트로 저장…",
        ],
    )
}

impl App {
    pub(super) fn history_at(&self, r: RECT, x: i32, y: i32) -> Option<Rgb> {
        if !hit(r, x, y) {
            return None;
        }
        let (cols, rows, first, _) = self.history_layout(r);
        let (col, row) = index(r, x, y, cols, rows);
        let i = (row as usize + first) * cols as usize + col as usize;
        self.spaces.colors.history.get(i).copied()
    }

    pub(crate) fn history_label(&self) -> String {
        let c = self
            .hover
            .and_then(|(x, y)| {
                self.history_at(history_area(self.dock().area(Pane::ColorHistory)), x, y)
            })
            .unwrap_or(self.work.brush.rgb);
        let [r, g, b] = c;
        match self.spaces.colors.history_readout {
            1 => format!("R{r} G{g} B{b}"),
            2 | 3 => {
                let [h, s, v] = rgb_hsv(c);
                let h = h.round() as u32 % 360;
                if self.spaces.colors.history_readout == 2 {
                    format!("H{h} S{:.0} V{:.0}", s * 100., v * 100.)
                } else {
                    let light = v * (1. - s / 2.);
                    let sat = if light <= 0. || light >= 1. {
                        0.
                    } else {
                        (v - light) / light.min(1. - light)
                    };
                    format!("H{h} S{:.0} L{:.0}", sat * 100., light * 100.)
                }
            }
            4 => {
                let Some(display) = ColourSpace::new(self.work.doc()).try_to_display(c) else {
                    return "OKLCH —".to_owned();
                };
                let [l, chroma, hue] = to_lch(display);
                let hue = if chroma < 0.0001 {
                    "–".to_owned()
                } else {
                    (hue.round() as u32 % 360).to_string()
                };
                format!("L{:.0} C{:.0} H{hue}", l * 100., chroma * 1000.)
            }
            _ => hex_color(c),
        }
    }

    fn ramp_ends(&self) -> (Rgb, Rgb) {
        let fg = self.work.brush.rgb;
        let bg = self.work.bg;
        if let Some((base, last, other)) = self.colors.mix_ramp
            && fg == last
            && bg == other
        {
            return (base, other);
        }
        (fg, bg)
    }

    pub(crate) fn mix_pot(&self, i: u8, n: u8) -> Option<Rgb> {
        if n < 2 || i >= n {
            return None;
        }
        match self.spaces.colors.mix_source {
            MixSource::Recent => self.spaces.colors.history.get(i as usize).copied(),
            MixSource::Set if self.own_palette => {
                let index = self.visible_swatches().nth(i as usize)?;
                self.work.prefs.swatches.get(index).copied()
            }
            MixSource::Set => Some(Dock::palette_color(i as usize)),
            MixSource::Blend => {
                let (a, b) = self.ramp_ends();
                Some(mixing::pigment(a, b, i as f32 / (n - 1) as f32))
            }
        }
    }

    fn history_menu(&self) -> Menu {
        let l = self.work.lang();
        let mut menu = Menu::new("history_view", "");
        let cols = self.spaces.colors.history_columns;
        menu.mark(
            "0",
            tr(
                l,
                ["自動調整", "自动调整", "自動調整", "Automatic", "자동 맞춤"],
            ),
            cols == 0,
        );
        for n in [8, 16, 24] {
            menu.mark(
                &n.to_string(),
                &format!(
                    "{}   {n}",
                    tr(
                        l,
                        [
                            "每列色數",
                            "每行色数",
                            "横の色数",
                            "Tiles per row",
                            "한 줄의 색상 수"
                        ]
                    )
                ),
                cols == n,
            );
        }
        let register = menu.add("register", register_label(l));
        register.enabled = !self.spaces.colors.history.is_empty();
        register.divider = true;
        let clear = menu.add(
            "clear",
            tr(
                l,
                [
                    "清除顏色記錄…",
                    "清除颜色记录…",
                    "履歴を消去…",
                    "Clear colour history…",
                    "색상 기록 지우기…",
                ],
            ),
        );
        clear.enabled = !self.spaces.colors.history.is_empty();
        menu
    }

    pub(super) unsafe fn palette_action(&mut self, h: HWND, action: PaletteAction) {
        let l = self.work.lang();
        match action {
            PaletteAction::Readout => {
                self.spaces.colors.history_readout = (self.spaces.colors.history_readout + 1) % 5;
            }
            PaletteAction::Register => self.save_history_set(h),
            PaletteAction::View => {
                let Some(choice) = dialogs::popup(h, &self.history_menu(), None) else {
                    return;
                };
                if choice.key == "register" {
                    return self.save_history_set(h);
                } else if choice.key == "clear" {
                    if msg(
                        h,
                        tr(
                            l,
                            [
                                "清除所有顏色記錄？已儲存的色組會保留。",
                                "清除所有颜色记录？已保存的色组将保留。",
                                "履歴をすべて消去しますか？登録済みのカラーセットは残ります。",
                                "Clear all recent colours? Saved colour sets will remain.",
                                "색상 기록을 모두 지울까요? 저장한 색상 세트는 유지됩니다.",
                            ],
                        ),
                        MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                    ) != IDYES
                    {
                        return;
                    }
                    self.spaces.colors.history.clear();
                } else if let Ok(cols @ (0 | 8 | 16 | 24)) = choice.key.parse::<u8>() {
                    self.spaces.colors.history_columns = cols;
                }
                self.colors.offset = 0;
            }
            PaletteAction::Redo => self.colors.pad.redo(),
            PaletteAction::Source => {
                let mut menu = Menu::new("mix_colours", "");
                let modes = [MixSource::Recent, MixSource::Set, MixSource::Blend];
                for (i, m) in modes.into_iter().enumerate() {
                    menu.mark(
                        &i.to_string(),
                        m.name(l),
                        m == self.spaces.colors.mix_source,
                    );
                }
                if let Some(c) = dialogs::popup(h, &menu, None)
                    && let Ok(i) = c.key.parse::<usize>()
                    && let Some(&mode) = modes.get(i)
                {
                    self.spaces.colors.mix_source = mode;
                    self.colors.mix_ramp = None;
                }
            }
            PaletteAction::Pot(i, n) => {
                if let Some(c) = self.mix_pot(i, n) {
                    let (base, bg) = self.ramp_ends();
                    self.pick_panel(c);
                    self.colors.pad.mode = MixMode::Paint;
                    self.colors.mix_ramp = (self.spaces.colors.mix_source == MixSource::Blend)
                        .then_some((base, self.work.brush.rgb, bg));
                }
            }
        }
    }
}
