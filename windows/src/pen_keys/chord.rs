use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Right,
    Middle,
    X1,
    X2,
    Ink,
    Win(u8),
    Wheel,
    Horizontal,
    Space,
}

impl Key {
    pub(super) const ALL: [Self; 15] = [
        Self::Right,
        Self::Middle,
        Self::X1,
        Self::X2,
        Self::Ink,
        Self::Win(2),
        Self::Win(3),
        Self::Win(4),
        Self::Win(5),
        Self::Win(6),
        Self::Win(7),
        Self::Win(8),
        Self::Wheel,
        Self::Horizontal,
        Self::Space,
    ];
    pub(crate) fn name(self, l: Lang) -> String {
        match self {
            Self::Right => l.text("右鍵", "右クリック", "Right click"),
            Self::Middle => l.text("中鍵", "中ボタン", "Middle click"),
            Self::X1 => "X1",
            Self::X2 => "X2",
            Self::Ink => l.text("Ink 筆側鍵", "Ink サイドボタン", "Ink barrel"),
            Self::Win(n) => {
                return format!("WinTab {} {}", l.text("側鍵", "サイドボタン", "side"), n - 1);
            }
            Self::Wheel => l.text("滾輪", "ホイール", "Wheel"),
            Self::Horizontal => l.text("水平滾輪", "横スクロール", "Horizontal wheel"),
            Self::Space => migration::tr(l, ["Space 拖曳", "Space 拖动", "Space + ドラッグ", "Space drag", "Space 드래그"]),
        }
        .into()
    }
    pub(crate) fn wheel(self) -> bool {
        matches!(self, Self::Wheel | Self::Horizontal)
    }
    pub(crate) fn wintab(buttons: u32) -> Option<Self> {
        // The tip contact bit changes as pressure rises. Multiple side
        // buttons at once are ambiguous and must not trigger undo/redo.
        routes::single_side_button(buttons).map(Self::Win)
    }
    pub(crate) fn mouse(m: u32, w: usize) -> Option<Self> {
        match m {
            WM_RBUTTONDOWN => Some(Self::Right),
            WM_MBUTTONDOWN => Some(Self::Middle),
            WM_XBUTTONDOWN if w >> 16 == 1 => Some(Self::X1),
            WM_XBUTTONDOWN if w >> 16 == 2 => Some(Self::X2),
            WM_MOUSEWHEEL if w >> 16 != 0 => Some(Self::Wheel),
            WM_MOUSEHWHEEL if w >> 16 != 0 => Some(Self::Horizontal),
            _ => None,
        }
    }
    pub(super) fn pen(source: Source, buttons: u32, barrel: bool) -> Option<Self> {
        match source {
            Source::WinTab => Self::wintab(buttons),
            Source::Ink | Source::InkUnreported if barrel => Some(Self::Ink),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mods {
    Plain,
    Ctrl,
    Shift,
    CtrlShift,
    Alt,
}
impl Mods {
    pub(super) const ALL: [Self; 5] = [
        Self::Plain,
        Self::Ctrl,
        Self::Shift,
        Self::CtrlShift,
        Self::Alt,
    ];
    pub(crate) fn name(self, l: Lang) -> &'static str {
        match self {
            Self::Plain => l.text("無修飾鍵", "なし", "No modifier"),
            Self::Ctrl => "Ctrl",
            Self::Shift => "Shift",
            Self::CtrlShift => "Ctrl + Shift",
            Self::Alt => "Alt",
        }
    }
    fn safe(ctrl: bool, shift: bool, alt: bool, windows: bool) -> Option<Self> {
        routes::Modifier::safe(ctrl, shift, alt, windows).map(|mods| Self::ALL[mods as usize])
    }
    pub(super) fn normalized(self) -> routes::Modifier {
        match self {
            Self::Plain => routes::Modifier::Plain,
            Self::Ctrl => routes::Modifier::Ctrl,
            Self::Shift => routes::Modifier::Shift,
            Self::CtrlShift => routes::Modifier::CtrlShift,
            Self::Alt => routes::Modifier::Alt,
        }
    }
    pub(crate) fn current(mouse_flags: usize) -> Option<Self> {
        Self::safe(
            mouse_flags & 8 != 0 || pressed(VK_CONTROL),
            mouse_flags & 4 != 0 || pressed(VK_SHIFT),
            pressed(VK_MENU),
            pressed(VK_LWIN) || pressed(VK_RWIN),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Chord {
    pub key: Key,
    pub mods: Mods,
}
impl Chord {
    pub(crate) fn name(self, l: Lang) -> String {
        if self.mods == Mods::Plain {
            self.key.name(l)
        } else {
            format!("{} + {}", self.mods.name(l), self.key.name(l))
        }
    }
    // Follow the old eight-slot layout, including its special Ctrl+right
    // slot. Further chords use a stable code unrelated to combo order.
    fn code(self) -> u16 {
        let k = match self.key {
            Key::Right => 0,
            Key::Middle => 2,
            Key::X1 => 3,
            Key::X2 => 4,
            Key::Ink => 5,
            Key::Win(n) => 4 + u16::from(n),
            Key::Wheel => 13,
            Key::Horizontal => 14,
            Key::Space => 15,
        };
        self.mods.normalized().chord_code(k)
    }
}

impl Bindings {
    pub(crate) fn space_drag(&self, mods: Option<Mods>) -> Binding {
        mods.map(|mods| self.button(Chord { key: Key::Space, mods }))
            .unwrap_or_default()
    }

    pub(crate) fn customized(&self) -> impl Iterator<Item = Chord> + '_ {
        let defaults = Bindings::default();
        Key::ALL.into_iter()
            .flat_map(|key| Mods::ALL.map(|mods| Chord { key, mods }))
            .filter(move |&c| {
                if c.key.wheel() {
                    self.scroll(c) != defaults.scroll(c)
                } else {
                    self.button(c) != defaults.button(c)
                }
            })
    }

    pub(crate) fn uses_driver_buttons(&self) -> bool {
        self.driver_buttons
    }
    // Some drivers synthesize Ctrl while their pan/zoom switch is held.
    // Preserve explicitly learned combinations, including Ignore.
    pub(crate) fn side_action(&self, c: Chord) -> Binding {
        routes::side_button(
            self.button(c),
            c.mods == Mods::Ctrl && matches!(c.key, Key::Win(3) | Key::Ink),
            self.side_fallback(Source::WinTab, true),
        )
    }
    pub(super) fn side_fallback(&self, source: Source, second: bool) -> Binding {
        let key = match (source, second) {
            (_, true) => Key::Win(3),
            (Source::WinTab, false) => Key::Win(2),
            _ => Key::Ink,
        };
        self.button(Chord {
            key,
            mods: Mods::Plain,
        })
    }
    pub(crate) fn button(&self, c: Chord) -> Binding {
        let i = c.code();
        self.keys
            .get(i as usize)
            .or_else(|| self.modified.get(&i))
            .copied()
            .unwrap_or_default()
    }
    pub(crate) fn set_button(&mut self, c: Chord, value: Binding) {
        let i = c.code();
        if let Some(b) = self.keys.get_mut(i as usize) {
            *b = value;
        } else if value == Native {
            self.modified.remove(&i);
        } else {
            self.modified.insert(i, value);
        }
    }
    pub(crate) fn scroll(&self, c: Chord) -> u8 {
        match (c.key, c.mods) {
            (Key::Wheel, Mods::Plain) => self.wheel,
            (Key::Wheel, Mods::Ctrl) => self.ctrl_wheel,
            _ => self.wheels.get(&c.code()).copied().unwrap_or_default(),
        }
    }
    pub(crate) fn set_scroll(&mut self, c: Chord, value: u8) {
        match (c.key, c.mods) {
            (Key::Wheel, Mods::Plain) => self.wheel = value,
            (Key::Wheel, Mods::Ctrl) => self.ctrl_wheel = value,
            _ if value == 0 => {
                self.wheels.remove(&c.code());
            }
            _ => {
                self.wheels.insert(c.code(), value);
            }
        }
    }
}
