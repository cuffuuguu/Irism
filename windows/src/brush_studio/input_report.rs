//! Aggregate trial input only. No points, identifiers, timestamps, document
//! names or tablet serials are kept. Clear and Sample start a fresh session.
use super::{Control, Device, Lang, Panel, five};
use std::hash::{BuildHasher, RandomState};
use windows_sys::Win32::UI::WindowsAndMessaging::{PEN_MASK_TILT_X, PEN_MASK_TILT_Y};

// Keep just one relative tick in the active contact, outside the report
// and the replay. A private origin avoids retaining absolute OS timestamps.
pub(super) struct ContactClock {
    origin: u32,
    previous: u32,
}

#[derive(Default)]
struct Intervals {
    positive: u32,
    total_ms: u64,
    max_ms: u32,
    long: u32,
    same: u32,
    reversed: u32,
}

impl Intervals {
    fn observe(&mut self, clock: &mut Option<ContactClock>, tick: u32) {
        let Some(base) = clock else {
            let origin = RandomState::new().hash_one(()) as u32 | 1;
            *clock = Some(ContactClock {
                origin,
                previous: tick.wrapping_sub(origin),
            });
            return;
        };
        let now = tick.wrapping_sub(base.origin);
        let delta = now.wrapping_sub(base.previous);
        if delta > i32::MAX as u32 {
            // Reset after a backward clock step. Do not make a second
            // artificial gap on the next sample.
            self.reversed = self.reversed.saturating_add(1);
            *clock = None;
            return;
        }
        base.previous = now;
        if delta == 0 {
            self.same = self.same.saturating_add(1);
        } else {
            self.positive = self.positive.saturating_add(1);
            self.total_ms = self.total_ms.saturating_add(u64::from(delta));
            self.max_ms = self.max_ms.max(delta);
            if delta >= 50 {
                self.long = self.long.saturating_add(1);
            }
        }
    }

    fn detail(&self, is_win: bool) -> String {
        let source = if is_win {
            "WinTab message queue (GetMessageTime, not driver packet time)"
        } else {
            "Ink pointer (dwTime, including history)"
        };
        let timing = if self.positive == 0 {
            "no positive intervals".to_owned()
        } else {
            format!(
                "mean positive={:.2} ms, max={} ms",
                self.total_ms as f64 / f64::from(self.positive),
                self.max_ms
            )
        };
        format!(
            "{source}: positive={}, {timing}, >=50 ms={}, same tick={}, backward={}",
            self.positive, self.long, self.same, self.reversed
        )
    }
}

#[derive(Default)]
struct Observed {
    contacts: u32,
    eraser: u32,
    valid: u32,
    low: f32,
    high: f32,
    missing: u32,
    zero: u32,
    invalid: u32,
    twist_samples: u32,
    tilt_x: u32,
    tilt_y: u32,
    tilt_pair: u32,
    tilted: u32,
    intervals: Intervals,
    interrupted: u32,
    read_errors: u32,
    history_failed: u32,
    history_truncated: u32,
    overflows: u32,
}

impl Observed {
    fn tilt(&mut self, axes: [Option<f32>; 2]) {
        let [x, y] = axes.map(|v| v.filter(|a| (-90.0..=90.0).contains(a)));
        self.tilt_x = self.tilt_x.saturating_add(u32::from(x.is_some()));
        self.tilt_y = self.tilt_y.saturating_add(u32::from(y.is_some()));
        if x.is_some() && y.is_some() {
            self.tilt_pair = self.tilt_pair.saturating_add(1);
        }
        if x.into_iter().chain(y).any(|v| v.abs() >= 1.) {
            self.tilted = self.tilted.saturating_add(1);
        }
    }
    fn sample(&mut self, pressure: Option<f32>) {
        match pressure {
            None => self.missing = self.missing.saturating_add(1),
            Some(v) if !(0.0..=1.0).contains(&v) => self.invalid = self.invalid.saturating_add(1),
            Some(0.) => self.zero = self.zero.saturating_add(1),
            Some(v) => {
                self.low = if self.valid == 0 { v } else { self.low.min(v) };
                self.high = self.high.max(v);
                self.valid = self.valid.saturating_add(1);
            }
        }
    }
    fn range(&self) -> String {
        if self.valid == 0 {
            return "—".into();
        }
        if self.low == self.high {
            return format!("{:.2}%", self.low * 100.);
        }
        format!("{:.2}–{:.2}%", self.low * 100., self.high * 100.)
    }
    fn detail(&self, source: &str, is_win: bool) -> String {
        if self.contacts == 0 {
            return format!("{source}: not observed");
        }
        let issues = if is_win {
            format!("WinTab queue overflow flags={}", self.overflows)
        } else {
            format!(
                "Ink history read failures={}, truncated batches={}",
                self.history_failed, self.history_truncated
            )
        };
        let axes = if is_win {
            "negotiated orientation"
        } else {
            "valid masked axes"
        };
        format!(
            "{source}: contacts={}, eraser={}, valid positive pressure samples={}, range={}, zero={}, absent={}, invalid={}, reported barrel rotation samples={}, interrupted={}, read failures={}, {issues}\r\n  Tilt ({axes}): X={}, Y={}, both={}, either axis >=1 deg absolute={}\r\n  {}",
            self.contacts,
            self.eraser,
            self.valid,
            self.range(),
            self.zero,
            self.missing,
            self.invalid,
            self.twist_samples,
            self.interrupted,
            self.read_errors,
            self.tilt_x,
            self.tilt_y,
            self.tilt_pair,
            self.tilted,
            self.intervals.detail(is_win)
        )
    }
}

impl Panel {
    // Only native, accepted pad contacts reach this path. Never measure
    // held-spray ticks, mouse simulation, UI controls or replayed points.
    pub(super) fn observe_ink(&mut self, id: u32, tick: u32, mask: u32, x: i32, y: i32) {
        if self.drag == Some((Control::Pad, Device::Ink(id))) {
            self.report.ink.tilt([
                (mask & PEN_MASK_TILT_X != 0).then_some(x as f32),
                (mask & PEN_MASK_TILT_Y != 0).then_some(y as f32),
            ]);
            self.report
                .ink
                .intervals
                .observe(&mut self.contact_clock, tick);
        }
    }
    pub(super) fn observe_wintab(&mut self, message_tick: u32, tilt: Option<(f32, f32)>) {
        if self.drag == Some((Control::Pad, Device::WinTab)) {
            if let Some((x, y)) = tilt {
                self.report.win.tilt([Some(x), Some(y)]);
            }
            self.report
                .win
                .intervals
                .observe(&mut self.contact_clock, message_tick);
        }
    }
}

#[derive(Default)]
pub(crate) struct Report {
    ink: Observed,
    win: Observed,
    mouse: u32,
    last: Option<Device>,
    last_value: Option<f32>,
    pressure_seen: bool,
    pub(super) copied: Option<bool>,
}
impl Report {
    pub(super) fn has_input(&self) -> bool {
        self.last.is_some()
    }
    fn device_mut(&mut self, device: Device) -> Option<&mut Observed> {
        match device {
            Device::Ink(_) => Some(&mut self.ink),
            Device::WinTab => Some(&mut self.win),
            Device::Mouse => None,
        }
    }
    pub(super) fn start(&mut self, device: Device, pressure: Option<f32>, eraser: bool) {
        self.pressure_seen = false;
        // Ink pointer IDs are per contact. One aggregate suffices for all of them.
        self.last = Some(match device {
            Device::Ink(_) => Device::Ink(0),
            other => other,
        });
        if let Some(s) = self.device_mut(device) {
            s.contacts = s.contacts.saturating_add(1);
            if eraser {
                s.eraser = s.eraser.saturating_add(1);
            }
        } else {
            self.mouse = self.mouse.saturating_add(1);
        }
        self.sample(device, pressure);
    }
    pub(super) fn sample(&mut self, device: Device, pressure: Option<f32>) {
        self.copied = None;
        self.last_value = pressure.filter(|v| (0.0..=1.0).contains(v));
        self.pressure_seen |= self.last_value.is_some();
        if let Some(s) = self.device_mut(device) {
            s.sample(pressure);
        }
    }
    pub(super) fn record_twist(&mut self, device: Device, twist: Option<f32>) {
        if twist.is_some_and(|v| (0.0..360.0).contains(&v))
            && let Some(s) = self.device_mut(device)
        {
            s.twist_samples = s.twist_samples.saturating_add(1);
        }
    }
    pub(super) fn last_pressure(&self) -> Option<f32> {
        self.last_value
    }

    pub(super) fn interrupted(&mut self, device: Device) {
        if let Some(s) = self.device_mut(device) {
            s.interrupted = s.interrupted.saturating_add(1);
        }
    }
    pub(super) fn read_error(&mut self, device: Device) {
        if let Some(s) = self.device_mut(device) {
            s.read_errors = s.read_errors.saturating_add(1);
        }
    }
    pub(super) fn history_issue(&mut self, truncated: bool) {
        let n = if truncated {
            &mut self.ink.history_truncated
        } else {
            &mut self.ink.history_failed
        };
        *n = n.saturating_add(1);
    }
    pub(super) fn overflow(&mut self) {
        self.win.overflows = self.win.overflows.saturating_add(1);
    }
    pub(super) fn summary(&self, l: Lang) -> String {
        let (name, s) = match self.last {
            Some(Device::Ink(_)) => ("Ink", &self.ink),
            Some(Device::WinTab) => ("WinTab", &self.win),
            _ => {
                return five(
                    l,
                    [
                        "滑鼠模擬 · 未測實際筆壓",
                        "鼠标模拟 · 未测实际笔压",
                        "マウス入力 · 実際の筆圧は未測定",
                        "Mouse simulation · no pen data",
                        "마우스 모의 입력 · 필압 미측정",
                    ],
                )
                .into();
            }
        };
        if s.valid == 0 {
            return format!(
                "{name} · {}",
                five(
                    l,
                    [
                        "未收到有效筆壓",
                        "未收到有效笔压",
                        "有効な筆圧なし",
                        "No valid pressure",
                        "유효한 필압 없음"
                    ]
                )
            );
        }
        let unit = five(l, ["有效點", "有效点", "有効点", "valid", "유효"]);
        format!("{name} · {} · {} {unit}", s.range(), s.valid)
    }
    pub(super) fn status(&self, l: Lang) -> String {
        if let Some(ok) = self.copied {
            return if ok {
                five(
                    l,
                    [
                        "已複製輸入統計，不含筆跡",
                        "已复制输入统计，不含笔迹",
                        "筆跡を含まない入力集計をコピーしました",
                        "Input totals copied, without strokes",
                        "획을 제외한 입력 통계를 복사했습니다",
                    ],
                )
                .into()
            } else {
                five(
                    l,
                    [
                        "無法複製，請重試",
                        "无法复制，请重试",
                        "コピーできません。再試行してください",
                        "Clipboard unavailable. Retry.",
                        "복사 실패. 다시 시도하세요",
                    ],
                )
                .into()
            };
        }
        if self.ink.contacts == 0 && self.win.contacts == 0 {
            return five(
                l,
                [
                    "用繪圖筆試畫，輕壓後逐漸加重。",
                    "用绘图笔试画，轻压后逐渐加重。",
                    "ペンで弱い筆圧から強く描いてみましょう。",
                    "Try a light-to-firm stroke with your pen.",
                    "펜으로 약하게 시작해 점점 힘을 주세요.",
                ],
            )
            .into();
        }
        let label = five(l, ["中斷", "中断", "中断", "Interrupted", "중단"]);
        let interruptions = self.ink.interrupted.saturating_add(self.win.interrupted);
        let n = |r: &Observed, v: u32| {
            if r.contacts == 0 {
                "—".into()
            } else {
                v.to_string()
            }
        };
        let overflows = n(&self.win, self.win.overflows);
        let history = self
            .ink
            .history_failed
            .saturating_add(self.ink.history_truncated)
            .saturating_add(self.ink.read_errors)
            .saturating_add(self.win.read_errors);
        let issue = five(
            l,
            [
                "讀取異常",
                "读取异常",
                "読取異常",
                "read issues",
                "읽기 오류",
            ],
        );
        let overflow = five(l, ["溢位", "溢出", "溢れ", "overflow", "넘침"]);
        format!("{label} {interruptions} · {issue} {history} · WinTab {overflow} {overflows}")
    }

}



// Only accepted *live* scratch-pad input is aggregated. The diagnostics
// object owns no coordinates, device identifiers, document or replay data.
#[derive(Default)]
pub(crate) struct Live {
    data: Report,
    clock: Option<ContactClock>,
    current: Option<Device>,
    keys: u16,
    barrel: bool,
    switches: u16,
}
impl Live {
    pub(crate) fn observe(&mut self, e: irism_core::pen_input::PenEvent, start: bool) {
        use irism_core::pen_input::PenSource;
        let d = match e.source {
            PenSource::Ink => Device::Ink(0),
            PenSource::WinTab => Device::WinTab,
            PenSource::Mouse => Device::Mouse,
            _ => return,
        };
        if start {
            self.clock = None;
            self.current = Some(d);
            self.data.start(d, e.pressure, e.eraser);
        } else if self.current == Some(d) {
            self.data.sample(d, e.pressure)
        } else {
            return;
        }
        if let Some(c) = self.data.device_mut(d) {
            c.tilt([e.tilt_x, e.tilt_y]);
            c.intervals.observe(&mut self.clock, e.ms);
        }
        self.data.record_twist(d, e.roll);
        match e.source {
            PenSource::Ink => self.barrel |= e.buttons != 0,
            PenSource::WinTab => self.switches |= e.buttons,
            _ => {}
        }
    }
    pub(crate) fn finish(&mut self, cancelled: bool) {
        if let Some(d) = self.current.take()
            && cancelled
        {
            self.data.interrupted(d);
        }
        self.clock = None;
    }
    pub(crate) fn button(&mut self, key: usize) {
        if key < 8 {
            self.keys |= 1 << key;
        }
    }
    pub(crate) fn pen_buttons(&mut self, ink: bool, bits: u16) {
        if ink {
            self.barrel |= bits != 0;
        } else {
            self.switches |= bits;
        }
    }
    pub(crate) fn overflow(&mut self) {
        self.data.overflow();
    }
    pub(crate) fn history_issue(&mut self, truncated: bool) {
        self.data.history_issue(truncated);
    }
    pub(crate) fn read_error(&mut self, ink: bool) {
        self.data
            .read_error(if ink { Device::Ink(0) } else { Device::WinTab });
    }
    pub(crate) fn summary(&self) -> String {
        let mut seen = Vec::new();
        for (i, k) in [
            "Right",
            "Ctrl+Right",
            "Middle",
            "X1",
            "X2",
            "Wheel",
            "Ctrl+Wheel",
            "HWheel",
        ]
        .into_iter()
        .enumerate()
        {
            if self.keys & (1 << i) != 0 {
                seen.push(k);
            }
        }
        if self.barrel {
            seen.push("Ink barrel");
        }
        let switches = if self.switches == 0 {
            "not observed".into()
        } else {
            format!("0x{:04X}", self.switches)
        };
        format!(
            "{}\r\nMouse/pen buttons and wheel: {}\r\nWinTab button mask union: {switches}\r\nFault counters: Ink reads={}, Ink history errors={}, truncated batches={}, WinTab reads={}, WinTab overflows={}",
            self.data.statistics(),
            if seen.is_empty() {
                "not observed".into()
            } else {
                seen.join(", ")
            },
            self.data.ink.read_errors,
            self.data.ink.history_failed,
            self.data.ink.history_truncated,
            self.data.win.read_errors,
            self.data.win.overflows
        )
    }
}
impl Report {
    pub(crate) fn statistics(&self) -> String {
        let mut flags = vec![];
        if self.ink.contacts == 0 && self.win.contacts == 0 {
            flags.push(if self.mouse > 0 {
                "mouse only"
            } else {
                "no live stroke observed"
            });
        }
        for (s, a) in [("Ink", &self.ink), ("WinTab", &self.win)] {
            if a.contacts > 0 && a.valid == 0 {
                flags.push(if s == "Ink" {
                    "Ink: no positive pressure"
                } else {
                    "WinTab: no positive pressure"
                });
            } else if a.valid >= 24 && (a.high - a.low).abs() < 0.001 {
                flags.push(if s == "Ink" {
                    "Ink: flat pressure in this trial"
                } else {
                    "WinTab: flat pressure in this trial"
                });
            }
        }
        format!(
            "{}\r\n{}\r\nMouse contacts: {}\r\nObserved: {}",
            self.ink.detail("Windows Ink", false),
            self.win.detail("WinTab", true),
            self.mouse,
            if flags.is_empty() {
                "see measurements".into()
            } else {
                flags.join(", ")
            }
        )
    }
}
