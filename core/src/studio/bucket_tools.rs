//! Regular fill subtools are independent of live ink-linked flat layers.
use super::*;
mod target;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BucketMode {
    Current,
    #[default]
    Other,
    Enclose,
    Leftovers,
}
impl BucketMode {
    pub const ALL: [Self; 4] = [Self::Current, Self::Other, Self::Enclose, Self::Leftovers];
    pub fn command(self) -> &'static str {
        match self {
            Self::Current => "bucket.current",
            Self::Other => "bucket.other",
            Self::Enclose => "bucket.enclose",
            Self::Leftovers => "bucket.leftovers",
        }
    }
    pub fn title(self, l: Lang) -> &'static str {
        sample_tools::tr(
            l,
            match self {
                Self::Current => [
                    "僅參照編輯圖層",
                    "仅参照编辑图层",
                    "編集レイヤーのみ参照",
                    "Refer only to editing layer",
                    "편집 레이어만 참조",
                ],
                Self::Other => [
                    "參照其他圖層",
                    "参照其他图层",
                    "他レイヤーを参照",
                    "Refer other layers",
                    "다른 레이어 참조",
                ],
                Self::Enclose => [
                    "圍住塗抹",
                    "围住涂抹",
                    "囲って塗る",
                    "Enclose and fill",
                    "둘러싸고 칠하기",
                ],
                Self::Leftovers => [
                    "塗抹剩餘部分",
                    "涂抹剩余部分",
                    "すきま塗りペン",
                    "Paint unfilled area",
                    "틈새 없이 그리기",
                ],
            },
        )
    }
}

impl Studio {
    pub fn bucket_mode(&self) -> BucketMode {
        match self.prefs.bucket_mode {
            BucketMode::Enclose | BucketMode::Leftovers => self.prefs.bucket_mode,
            _ if self.sample_source() == SampleSource::Current => BucketMode::Current,
            _ => BucketMode::Other,
        }
    }
    pub fn painting_leftovers(&self) -> bool {
        self.tool == Tool::Bucket
            && !self.smart_flats()
            && self.bucket_mode() == BucketMode::Leftovers
    }
    pub(super) fn bucket_tool(&mut self, id: &str) -> bool {
        if self.target_command(id) {
            return true;
        }
        let Some(mode) = BucketMode::ALL.into_iter().find(|m| m.command() == id) else {
            return false;
        };
        self.choose(Tool::Bucket);
        self.flats.mode = FlatMode::Regular;
        self.prefs.bucket_mode = mode;
        let source = match mode {
            BucketMode::Current => SampleSource::Current,
            BucketMode::Other if self.sample_source() == SampleSource::Current => {
                match self.prefs.bucket_multi {
                    SampleSource::Current => SampleSource::Visible,
                    other => other,
                }
            }
            _ => self.sample_source(),
        };
        self.use_sampling(source);
        if matches!(mode, BucketMode::Enclose | BucketMode::Leftovers)
            && self.e.sample_source_available(self.sample_options())
        {
            self.status = self.closed_target_hint();
        }
        true
    }
    pub(super) fn bucket_menu(&self) -> Menu {
        let l = self.lang();
        let mut menu = Menu::new(
            "bucket_tools",
            sample_tools::tr(
                l,
                [
                    "填充工具",
                    "填充工具",
                    "塗りつぶし",
                    "Fill tools",
                    "채우기 도구",
                ],
            ),
        );
        for mode in BucketMode::ALL {
            menu.mark(
                mode.command(),
                mode.title(l),
                self.tool == Tool::Bucket && !self.smart_flats() && self.bucket_mode() == mode,
            );
        }
        menu.field(
            "sampling.diameter",
            sample_tools::tr(
                l,
                [
                    "補色筆刷尺寸 1–2048 px",
                    "补色画笔大小 1–2048 px",
                    "すきま塗りペンのサイズ 1～2048 px",
                    "Leftover brush size 1–2048 px",
                    "틈새 브러시 크기 1–2048 px",
                ],
            ),
            self.prefs.bucket_diameter,
        )
        .divider = true;
        menu.field(
            "sampling.opacity",
            sample_tools::tr(
                l,
                [
                    "填充不透明度 0–100%",
                    "填充不透明度 0–100%",
                    "塗りつぶしの不透明度 0–100%",
                    "Fill opacity 0–100%",
                    "채우기 불투명도 0–100%",
                ],
            ),
            self.prefs.bucket_opacity,
        );
        menu
    }
}
