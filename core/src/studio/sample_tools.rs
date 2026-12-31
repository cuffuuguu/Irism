//! Shared read source for the regular bucket, colour-based selections and
//! all eyedropper gestures. The smart flats tool keeps its own live ink link.
use super::*;

const SOURCES: [SampleSource; 5] = [
    SampleSource::Current,
    SampleSource::Reference,
    SampleSource::Visible,
    SampleSource::Selected,
    SampleSource::Folder,
];

pub(super) fn tr(l: Lang, text: [&'static str; 5]) -> &'static str {
    text[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

impl SampleSource {
    pub fn command(self) -> &'static str {
        match self {
            Self::Current => "sampling.current",
            Self::Reference => "sampling.reference",
            Self::Visible => "sampling.visible",
            Self::Selected => "sampling.selected",
            Self::Folder => "sampling.folder",
        }
    }
    pub fn title(self, l: Lang) -> &'static str {
        tr(
            l,
            match self {
                Self::Current => [
                    "目前圖層",
                    "当前图层",
                    "編集レイヤーのみ",
                    "Current layer",
                    "현재 레이어",
                ],
                Self::Reference => [
                    "參考圖層",
                    "参考图层",
                    "参照レイヤー",
                    "Reference layers",
                    "참조 레이어",
                ],
                Self::Visible => [
                    "所有可見圖層",
                    "所有可见图层",
                    "表示中の全レイヤー",
                    "All visible layers",
                    "표시 중인 모든 레이어",
                ],
                Self::Selected => [
                    "選取的圖層",
                    "选中的图层",
                    "選択中のレイヤー",
                    "Selected layers",
                    "선택한 레이어",
                ],
                Self::Folder => [
                    "同一資料夾",
                    "同一文件夹",
                    "フォルダー内のレイヤー",
                    "Same folder",
                    "같은 폴더 내",
                ],
            },
        )
    }
}

impl Studio {
    /// Keep the old public merged switch working for existing callers.
    pub fn sample_source(&self) -> SampleSource {
        match (self.merged, self.prefs.sampling.source) {
            (false, _) => SampleSource::Current,
            (true, SampleSource::Current) => SampleSource::Visible,
            (true, source) => source,
        }
    }
    pub(super) fn sampling_label(&self) -> &'static str {
        tr(
            self.lang(),
            ["取樣來源", "取样来源", "参照先", "Sample from", "참조 대상"],
        )
    }
    pub(super) fn mark_sampling_label(&self) -> &'static str {
        tr(
            self.lang(),
            [
                "設為參考圖層（取樣用）",
                "设为参考图层（用于取样）",
                "参照レイヤーに設定",
                "Set as sampling reference",
                "참조 레이어로 설정",
            ],
        )
    }
    pub(super) fn references_marked(&self) -> bool {
        self.e
            .selected_layers()
            .iter()
            .all(|&i| self.e.is_sample_reference(i))
    }
    pub(super) fn sampling_menu(&self) -> Menu {
        let l = self.lang();
        let mut menu = Menu::new("sampling", self.sampling_label());
        for source in SOURCES {
            menu.mark(
                source.command(),
                source.title(l),
                source == self.sample_source(),
            );
        }
        menu.add("menu.bucket_tools", &self.bucket_menu().title)
            .divider = true;
        menu.field(
            "sampling.gap",
            tr(
                l,
                [
                    "閉合間隙 0–32 px",
                    "闭合间隙 0–32 px",
                    "隙間閉じ 0–32 px",
                    "Close gap 0–32 px",
                    "틈 닫기 0–32 px",
                ],
            ),
            self.prefs.sample_gap,
        )
        .divider = true;
        menu.field(
            "sampling.expand",
            tr(
                l,
                [
                    "區域擴縮 −32 至 32 px",
                    "区域缩放 −32 至 32 px",
                    "領域拡縮 −32 ～ 32 px",
                    "Expand or shrink −32 to 32 px",
                    "영역 확대·축소 −32 ~ 32 px",
                ],
            ),
            self.prefs.sample_expand,
        );
        menu.mark(
            "sampling.contiguous",
            tr(
                l,
                [
                    "魔術棒只選相鄰區域",
                    "魔棒只选相邻区域",
                    "自動選択で隣接ピクセルをたどる",
                    "Wand selects contiguous pixels only",
                    "자동 선택 시 인접 픽셀만 선택",
                ],
            ),
            self.prefs.wand_contiguous,
        );
        menu.mark(
            "sampling.fill_contiguous",
            tr(
                l,
                [
                    "填充時追尋鄰接圖元",
                    "填充时追踪相邻像素",
                    "塗りつぶしで隣接ピクセルをたどる",
                    "Fill contiguous pixels only",
                    "인접 픽셀만 채우기",
                ],
            ),
            !self.prefs.sampling.fill_disconnected,
        );
        menu.mark(
            "sampling.antialias",
            tr(
                l,
                [
                    "消除鋸齒",
                    "抗锯齿",
                    "アンチエイリアス",
                    "Anti-aliasing",
                    "안티에일리어싱",
                ],
            ),
            self.prefs.sampling.anti_alias,
        );
        menu.mark(
            "menu.sampling_advanced",
            self.advanced_title(),
            self.sampling_customized(),
        )
        .divider = true;
        menu
    }
    pub fn sampling_warning(&self) -> &'static str {
        let o = self.sample_options();
        if o.source != SampleSource::Current
            && (o.exclude_current || o.exclude_text || o.exclude_draft || o.exclude_locked)
        {
            return tr(
                self.lang(),
                [
                    "沒有可取樣的圖層，請檢查來源及進階排除設定。",
                    "没有可取样的图层，请检查来源及高级排除设置。",
                    "参照先と詳細設定の除外項目を確認してください。",
                    "No matching layers. Check the source and advanced exclusions.",
                    "참조할 레이어가 없습니다. 참조 대상 및 고급 제외 설정을 확인하세요.",
                ],
            );
        }
        if self.sample_source() == SampleSource::Reference {
            tr(
                self.lang(),
                [
                    "請在圖層面板將可見線稿標為參考圖層。",
                    "请在图层面板将可见线稿标为参考图层。",
                    "表示中の線画を参照レイヤーに設定してください。",
                    "Mark a visible ink layer as a reference in Layers.",
                    "표시된 선화 레이어를 참조 레이어로 설정하세요.",
                ],
            )
        } else {
            tr(
                self.lang(),
                [
                    "沒有可取樣的圖層，請檢查來源和可見性。",
                    "没有可取样的图层，请检查来源和可见性。",
                    "参照先とレイヤーの表示を確認してください。",
                    "Check the source and layer visibility.",
                    "참조 대상과 레이어 표시 상태를 확인하세요.",
                ],
            )
        }
    }
    pub(super) fn use_sampling(&mut self, source: SampleSource) {
        self.prefs.sampling.source = source;
        if source != SampleSource::Current {
            self.prefs.bucket_multi = source;
        }
        self.merged = source != SampleSource::Current;
        if self.tool == Tool::Bucket && self.smart_flats() {
            self.flats.mode = FlatMode::Regular;
        }
        self.status = if self.e.sample_source_available(self.sample_options()) {
            format!("{} · {}", self.sampling_label(), source.title(self.lang()))
        } else {
            self.sampling_warning().to_owned()
        };
    }
    pub(super) fn sampling_action(&mut self, key: &str) -> bool {
        if let Some(source) = SOURCES.into_iter().find(|s| s.command() == key) {
            self.use_sampling(source);
            true
        } else {
            self.change_advanced_sampling(key)
        }
    }

    pub fn sample_options(&self) -> SampleOptions {
        SampleOptions {
            source: self.sample_source(),
            ..self.prefs.sampling
        }
    }
    pub fn active_sampling(&self) -> SampleOptions {
        self.gesture
            .as_ref()
            .map_or_else(|| self.sample_options(), |g| g.sampling)
    }
    pub fn sampling_customized(&self) -> bool {
        let o = self.active_sampling();
        let exclusions = o.source != SampleSource::Current
            && (o.exclude_current
                || o.exclude_text
                || o.exclude_draft
                || o.exclude_locked
                || o.exclude_helpers);
        exclusions
            || (o.source == SampleSource::Reference && o.include_selected)
            || (matches!(self.tool, Tool::Wand | Tool::Bucket) && self.edge_customized())
            || (matches!(self.tool, Tool::Wand | Tool::Bucket)
                && (o.vector_path || o.skip_color.is_some()))
            || (self.tool == Tool::Bucket && o.fill_disconnected)
    }
    fn advanced_title(&self) -> &'static str {
        tr(
            self.lang(),
            [
                "進階取樣設定",
                "高级取样设置",
                "参照先の詳細設定",
                "Advanced sampling",
                "고급 참조 설정",
            ],
        )
    }
    fn edge_customized(&self) -> bool {
        let o = self.sample_options();
        (self.prefs.sample_gap > 0 && o.fill_narrow)
            || (self.prefs.sample_expand != 0 && o.expansion != SampleExpansion::Round)
    }
    fn edge_title(&self) -> &'static str {
        tr(
            self.lang(),
            [
                "區域擴縮與狹窄處",
                "区域缩放和狭窄处",
                "拡縮方法と隙間閉じ",
                "Scaling and narrow areas",
                "영역 확대·축소 및 좁은 영역",
            ],
        )
    }
    pub(super) fn edge_sampling_menu(&self) -> Menu {
        let o = self.sample_options();
        let l = self.lang();
        let mut menu = Menu::new("sampling_edge", self.edge_title());
        for (id, mode, labels) in [
            (
                "sampling.round",
                SampleExpansion::Round,
                ["圓角擴縮", "圆角缩放", "丸く拡張", "Round", "둥글게"],
            ),
            (
                "sampling.square",
                SampleExpansion::Square,
                ["方角擴縮", "直角缩放", "四角く拡張", "Rectangle", "사각형"],
            ),
            (
                "sampling.dense",
                SampleExpansion::Dense,
                [
                    "擴張至最濃像素",
                    "扩展至最浓像素",
                    "最も濃いピクセルまで拡張",
                    "Expand to densest pixel",
                    "가장 진한 픽셀까지 확대",
                ],
            ),
        ] {
            menu.mark(id, tr(l, labels), o.expansion == mode);
        }
        let item = menu.mark(
            "sampling.narrow",
            tr(
                l,
                [
                    "閉合間隙時填入狹窄處",
                    "闭合间隙时填入狭窄处",
                    "細い領域にしみこむ",
                    "Reach narrow areas when closing gaps",
                    "틈 닫기 시 좁은 영역 채우기",
                ],
            ),
            o.fill_narrow,
        );
        item.divider = true;
        item.enabled = self.prefs.sample_gap > 0;
        menu
    }
    pub(super) fn advanced_sampling_menu(&self) -> Menu {
        let l = self.lang();
        let o = self.sample_options();
        let mut menu = Menu::new("sampling_advanced", self.advanced_title());
        for (id, checked, words) in [
            (
                "sampling.exclude_draft",
                o.exclude_draft,
                [
                    "排除草稿圖層",
                    "排除草稿图层",
                    "下描きを参照しない",
                    "Exclude drafts",
                    "밑그림 제외",
                ],
            ),
            (
                "sampling.exclude_helpers",
                o.exclude_helpers,
                [
                    "排除參考圖、練習與場景",
                    "排除参考图、练习和场景",
                    "資料・練習・シーンを除外",
                    "Exclude reference images, practice and scenes",
                    "자료·연습·장면 제외",
                ],
            ),
            (
                "sampling.exclude_text",
                o.exclude_text,
                [
                    "排除文字與對話框",
                    "排除文字和对话框",
                    "文字・フキダシを参照しない",
                    "Exclude text and balloons",
                    "텍스트 및 말풍선 제외",
                ],
            ),
            (
                "sampling.exclude_current",
                o.exclude_current,
                [
                    "排除目前圖層",
                    "排除当前图层",
                    "編集レイヤーを参照しない",
                    "Exclude current layer",
                    "현재 레이어 제외",
                ],
            ),
            (
                "sampling.exclude_locked",
                o.exclude_locked,
                [
                    "排除鎖定圖層",
                    "排除锁定图层",
                    "ロックされたレイヤーを参照しない",
                    "Exclude locked layers",
                    "잠긴 레이어 제외",
                ],
            ),
        ] {
            menu.mark(id, tr(l, words), checked).enabled = o.source != SampleSource::Current;
        }
        menu.mark(
            "sampling.include_selected",
            tr(
                l,
                [
                    "參考圖層也包含所選圖層",
                    "参考图层也包含选中图层",
                    "選択中のレイヤーも参照する",
                    "Also include selected layers with references",
                    "참조 시 선택 레이어도 포함",
                ],
            ),
            o.include_selected,
        )
        .enabled = o.source == SampleSource::Reference;
        menu.mark(
            "menu.sampling_edge",
            self.edge_title(),
            self.edge_customized(),
        )
        .divider = true;
        menu.mark(
            "sampling.vector_path",
            tr(
                l,
                [
                    "填色與自動選取停在向量中心線",
                    "填色和自动选择止于矢量中心线",
                    "ベクターの中心線で塗り止まる",
                    "Stop fill and wand at vector paths",
                    "채우기 및 자동 선택을 벡터 중심선에서 멈춤",
                ],
            ),
            o.vector_path,
        )
        .divider = true;
        menu.mark(
            "sampling.include_path",
            tr(
                l,
                [
                    "包含中心線",
                    "包含中心线",
                    "中心線も含める",
                    "Include the centre line",
                    "중심선 포함",
                ],
            ),
            o.include_path,
        )
        .enabled = o.vector_path;
        menu.mark(
            "sampling.disconnected",
            tr(
                l,
                [
                    "油漆桶同時填滿不相連的相近色",
                    "油漆桶同时填满不相连的相似色",
                    "離れた場所の同じ色も塗りつぶす",
                    "Fill disconnected matching colours too",
                    "떨어진 비슷한 색도 채우기",
                ],
            ),
            o.fill_disconnected,
        )
        .divider = true;
        self.target_menu(&mut menu);
        let skip_label = tr(
            l,
            [
                "避開此起點色",
                "跳过此起点颜色",
                "塗りを開始しない色",
                "Skip starting colour",
                "채우기를 시작하지 않을 색",
            ],
        );
        let skip = o.skip_color.unwrap_or(self.brush.rgb);
        menu.mark(
            "sampling.skip_color",
            &format!("{}  {}", skip_label, hex_color(skip)),
            o.skip_color.is_some(),
        );
        menu.field(
            "sampling.skip_rgb",
            tr(
                l,
                [
                    "指定起點排除色 #RRGGBB",
                    "指定起点排除色 #RRGGBB",
                    "塗りを開始しない色を指定 #RRGGBB",
                    "Set excluded start colour #RRGGBB",
                    "시작 제외 색 지정 #RRGGBB",
                ],
            ),
            hex_color(skip),
        );
        menu.add(
            "sampling.reset",
            tr(
                l,
                [
                    "重設進階取樣設定",
                    "重置高级取样设置",
                    "参照先の詳細設定をリセット",
                    "Reset advanced sampling",
                    "고급 참조 설정 초기화",
                ],
            ),
        )
        .divider = true;
        menu
    }
    fn change_advanced_sampling(&mut self, key: &str) -> bool {
        let src = self.sample_source();
        let o = &mut self.prefs.sampling;
        let multiple = src != SampleSource::Current;
        match key {
            "sampling.exclude_draft" if multiple => o.exclude_draft = !o.exclude_draft,
            "sampling.exclude_helpers" if multiple => o.exclude_helpers = !o.exclude_helpers,
            "sampling.exclude_text" if multiple => o.exclude_text = !o.exclude_text,
            "sampling.exclude_locked" if multiple => o.exclude_locked = !o.exclude_locked,
            "sampling.exclude_current" if multiple => o.exclude_current = !o.exclude_current,
            "sampling.include_selected" if src == SampleSource::Reference => {
                o.include_selected = !o.include_selected
            }
            "sampling.vector_path" => o.vector_path = !o.vector_path,
            "sampling.include_path" if o.vector_path => o.include_path = !o.include_path,
            "sampling.round" => o.expansion = SampleExpansion::Round,
            "sampling.square" => o.expansion = SampleExpansion::Square,
            "sampling.dense" => o.expansion = SampleExpansion::Dense,
            "sampling.narrow" if self.prefs.sample_gap > 0 => o.fill_narrow = !o.fill_narrow,
            "sampling.disconnected" => o.fill_disconnected = !o.fill_disconnected,
            "sampling.skip_color" => {
                o.skip_color = o.skip_color.is_none().then_some(self.brush.rgb)
            }
            "sampling.reset" => {
                *o = SampleOptions {
                    source: src,
                    ..Default::default()
                }
            }
            _ => return false,
        }
        self.status = if self.e.sample_source_available(self.sample_options()) {
            format!("{} · {}", self.advanced_title(), src.title(self.lang()))
        } else {
            self.sampling_warning().to_owned()
        };
        true
    }
    pub(super) fn finish_bucket(
        &mut self,
        path: &[[f32; 2]],
        source: SampleOptions,
        mut fg: Rgba,
    ) -> bool {
        let Some(&[x, y]) = path.first() else {
            return false;
        };
        let (gap, expand) = (self.prefs.sample_gap, self.prefs.sample_expand);
        // Fill opacity belongs to this tool, independent of the last pen.
        fg[3] = ((self.prefs.bucket_opacity as u16 * 255 + 50) / 100) as u8;
        match self.bucket_mode() {
            BucketMode::Enclose => {
                return self
                    .e
                    .bucket_enclose_from(path, self.tolerance, source, gap, expand, fg);
            }
            BucketMode::Leftovers => {
                return self.e.bucket_unfilled_from(
                    path,
                    self.prefs.bucket_diameter,
                    self.tolerance,
                    source,
                    gap,
                    expand,
                    fg,
                );
            }
            _ => {}
        }
        if path.len() == 1 {
            self.e.bucket_from(
                x as usize,
                y as usize,
                self.tolerance,
                source,
                gap,
                expand,
                fg,
            )
        } else {
            self.e
                .bucket_drag_from(path, self.tolerance, source, gap, expand, fg)
        }
    }
}
