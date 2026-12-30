//! Source attribution and pressure measurements are scoped to a single stroke.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    #[default]
    Auto,
    WinTab,
    Ink,
}
impl Mode {
    pub fn selected(has_tablet: bool, automatic: bool) -> Self {
        if automatic {
            Self::Auto
        } else if has_tablet {
            Self::Ink
        } else {
            Self::WinTab
        }
    }
    pub fn from_config(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("ink") => Self::Ink,
            Some("wintab") => Self::WinTab,
            _ => Self::Auto,
        }
    }
    pub fn value(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Ink => "ink",
            Self::WinTab => "wintab",
        }
    }
    pub fn label(self, has_tablet: bool) -> &'static str {
        match self {
            Self::Auto if has_tablet => "自動 WinTab",
            Self::Auto => "自動 Ink",
            Self::WinTab if has_tablet => "WinTab",
            Self::WinTab => "Ink (備援)",
            Self::Ink => "Windows Ink",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Source {
    #[default]
    None,
    Mouse,
    Ink,
    InkUnreported,
    WinTab,
}
impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "待下筆",
            Self::Mouse => "滑鼠",
            Self::Ink => "Ink",
            Self::InkUnreported => "Ink 無壓感",
            Self::WinTab => "WinTab",
        }
    }
    pub fn pressure_capable(self) -> bool {
        matches!(self, Self::Ink | Self::WinTab)
    }
}
#[derive(Default)]
pub struct Meter {
    pub source: Source,
    pub count: u32,
    pub low: f32,
    pub high: f32,
    pub now: f32,
}
impl Meter {
    pub fn begin(&mut self, source: Source, p: f32) {
        *self = Self {
            source,
            low: 1.,
            ..Self::default()
        };
        self.sample(p)
    }
    pub fn sample(&mut self, p: f32) {
        if !self.source.pressure_capable() {
            return;
        }
        self.now = p.clamp(0., 1.);
        if self.now == 0. {
            return;
        }
        self.low = self.low.min(self.now);
        self.high = self.high.max(self.now);
        self.count = self.count.saturating_add(1);
    }
    pub fn label(&self, drawing: bool) -> String {
        let name = self.source.name();
        if self.source == Source::None {
            return "待下筆".into();
        }
        if !self.source.pressure_capable() {
            return format!("{name} · 固定粗細");
        }
        if self.count == 0 {
            return format!("{name} · 無有效壓力");
        }
        if drawing {
            format!("{name}   筆壓 {:.0}%", self.now * 100.)
        } else {
            format!(
                "{name}   上筆 {:.0}–{:.0}%",
                self.low * 100.,
                self.high * 100.
            )
        }
    }
}
pub fn ink_sample(reported: bool, raw: u32) -> (Source, f32) {
    if reported {
        (Source::Ink, (raw.min(1024) as f32) / 1024.)
    } else {
        (Source::InkUnreported, 1.)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ink_zero_differs_from_missing_pressure_and_meter_resets_between_devices() {
        let mut meter = Meter::default();
        let (source, force) = ink_sample(true, 0);
        assert_eq!((source, force), (Source::Ink, 0.));
        meter.begin(source, force);
        assert_eq!(meter.count, 0);
        for raw in [128, 1024, u32::MAX, 0] {
            meter.sample(ink_sample(true, raw).1);
        }
        assert_eq!((meter.low, meter.high, meter.now, meter.count), (0.125, 1., 0., 3));
        let (source, force) = ink_sample(false, 0);
        assert_eq!((source, force), (Source::InkUnreported, 1.));
        meter.begin(source, force);
        assert_eq!((meter.count, meter.high, meter.now), (0, 0., 0.));
        assert!(!meter.label(false).contains('%'));
        meter.begin(Source::WinTab, 0.625);
        assert_eq!((meter.low, meter.high, meter.count), (0.625, 0.625, 1));
    }

    #[test]
    fn show_the_actual_source_and_keep_last_range() {
        let mut m = Meter::default();
        m.begin(Source::Mouse, 1.);
        assert_eq!(m.count, 0);
        assert!(!m.label(false).contains("100%"));
        m.begin(Source::WinTab, 0.25);
        m.sample(0.75);
        m.sample(0.);
        assert_eq!(m.label(false), "WinTab   上筆 25–75%");
        m.begin(Source::Ink, 0.5);
        assert_eq!(m.count, 1);
        assert_eq!(m.low, 0.5);
        assert_eq!(ink_sample(false, 512), (Source::InkUnreported, 1.));
        assert_eq!(ink_sample(true, 512), (Source::Ink, 0.5));
    }
    #[test]
    fn can_always_return_to_automatic_mode() {
        assert_eq!(Mode::selected(true, false), Mode::Ink);
        assert_eq!(Mode::selected(false, false), Mode::WinTab);
        assert_eq!(Mode::selected(true, true), Mode::Auto);
        for m in [Mode::Auto, Mode::WinTab, Mode::Ink] {
            assert_eq!(Mode::from_config(Some(m.value())), m);
        }
        assert_eq!(Mode::from_config(None), Mode::Auto);
        assert_eq!(Mode::from_config(Some("invalid")), Mode::Auto);
    }
}
