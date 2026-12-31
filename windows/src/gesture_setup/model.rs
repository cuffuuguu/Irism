//! Each row proposes at most one new shortcut. A profile can never overwrite
//! a manual choice (including Skip), or confirm replacing another command.
use super::*;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Pan,
    Zoom,
    Rotate,
    Undo,
    Redo,
    Pick,
    Erase,
}
use Action::*;

pub(super) const ACTIONS: [Action; 7] = [Pan, Zoom, Rotate, Undo, Redo, Pick, Erase];

impl Action {
    pub(super) fn name(self, l: Lang) -> &'static str {
        tr(
            l,
            match self {
                Pan => ["平移", "平移", "手のひら", "Pan", "이동"],
                Zoom => ["縮放", "缩放", "ズーム", "Zoom", "확대/축소"],
                Rotate => ["旋轉", "旋转", "回転", "Rotate", "회전"],
                Undo => ["復原", "撤销", "取り消し", "Undo", "실행 취소"],
                Redo => ["重做", "重做", "やり直し", "Redo", "다시 실행"],
                Pick => ["吸色", "吸色", "スポイト", "Pick colour", "스포이트"],
                Erase => ["橡皮擦", "橡皮擦", "消しゴム", "Eraser", "지우개"],
            },
        )
    }
    fn command(self) -> &'static str {
        match self {
            Pan => "tool.pan",
            Zoom => "view.in",
            Rotate => "tool.rotate",
            Undo => "undo",
            Redo => "redo",
            Pick => "tool.pick",
            Erase => "tool.erase",
        }
    }
    pub(super) fn button(self) -> Binding {
        match self {
            Pan => Binding::Pan,
            Zoom => Binding::Zoom,
            Rotate => Binding::Rotate,
            Undo => Binding::Undo,
            Redo => Binding::Redo,
            Pick => Binding::Pick,
            Erase => Binding::Erase,
        }
    }
    // Preferences::shortcut suppresses a command's built-in aliases as soon
    // as it has an explicit binding. Keep all aliases that still work today.
    fn defaults(self) -> &'static [&'static str] {
        match self {
            Pan => &["H"],
            Zoom => &["+", "CTRL++", "CTRL+NUM+"],
            Rotate => &["R"],
            Undo => &["CTRL+Z"],
            Redo => &["CTRL+Y", "CTRL+SHIFT+Z"],
            Pick => &["I"],
            Erase => &["E"],
        }
    }
    pub(super) fn options(self) -> Vec<Trigger> {
        use Key::*;
        use Mods::*;
        let mut list = match self {
            Pan => vec![plain(Space), plain(Middle), key("H"), button(Right, Ctrl)],
            Zoom => vec![
                plain(Wheel),
                button(Space, Ctrl),
                button(Middle, Ctrl),
                button(Wheel, Ctrl),
                key("CTRL++"),
            ],
            Rotate => vec![
                key("R"),
                button(Space, Shift),
                button(Middle, Shift),
                button(Wheel, Shift),
            ],
            Undo => vec![key("CTRL+Z"), plain(X1), button(Right, Shift)],
            Redo => vec![
                key("CTRL+Y"),
                key("CTRL+SHIFT+Z"),
                plain(X2),
                button(Right, CtrlShift),
            ],
            Pick => vec![Trigger::AltPick, key("I"), plain(Right)],
            Erase => vec![key("E"), button(Right, Alt), button(Middle, Alt)],
        };
        for k in [Ink, Win(2), Win(3)] {
            for m in [Plain, Shift, Ctrl] {
                list.push(button(k, m));
            }
        }
        list
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Trigger {
    Keyboard(String),
    Pointer(Chord),
    AltPick,
}
use Trigger::*;
fn key(k: &str) -> Trigger {
    Keyboard(k.to_owned())
}
fn plain(k: Key) -> Trigger {
    button(k, Mods::Plain)
}
fn button(key: Key, mods: Mods) -> Trigger {
    Pointer(Chord { key, mods })
}

impl Trigger {
    pub(super) fn name(&self, l: Lang) -> String {
        match self {
            Self::Keyboard(s) => s
                .replace("CTRL+", "Ctrl+")
                .replace("SHIFT+", "Shift+")
                .replace("NUM", "Num"),
            Self::Pointer(c) => {
                let name = match c.key {
                    Key::Right => tr(l, ["右鍵", "右键", "右クリック", "Right", "오른쪽 버튼"]),
                    Key::Middle => tr(l, ["中鍵", "中键", "中ボタン", "Middle", "가운데 버튼"]),
                    Key::Wheel => tr(l, ["滾輪", "滚轮", "ホイール", "Wheel", "휠"]),
                    Key::Horizontal => tr(
                        l,
                        [
                            "水平滾輪",
                            "水平滚轮",
                            "横ホイール",
                            "Tilt wheel",
                            "가로 휠",
                        ],
                    ),
                    Key::Ink => tr(
                        l,
                        [
                            "Ink 筆側鍵",
                            "Ink 笔侧键",
                            "Ink サイドボタン",
                            "Ink barrel",
                            "Ink 펜 버튼",
                        ],
                    ),
                    Key::Win(n) if l == Lang::Ja => &format!("WinTab ボタン{}", n - 1),
                    Key::Win(n) => &format!("WinTab {}", n - 1),
                    _ => return c.name(l),
                };
                if c.mods == Mods::Plain {
                    name.into()
                } else {
                    format!("{} + {name}", c.mods.name(l))
                }
            }
            Self::AltPick => tr(
                l,
                [
                    "Alt 點選",
                    "Alt 点击",
                    "Alt＋クリック",
                    "Alt click",
                    "Alt 클릭",
                ],
            )
            .into(),
        }
    }
}

// These are Windows-side suggestions, not imported configurations or
// representations of third-party defaults. Touch is not emulated.
pub(super) const PROFILES: [&str; 7] =
    ["", "CSP", "Photoshop", "SAI", "Krita", "Procreate", "Irism"];

fn suggestion(profile: usize, action: Action) -> Option<Trigger> {
    use Key::*;
    use Mods::*;
    if profile == 0 || profile >= PROFILES.len() {
        return None;
    }
    Some(match (profile, action) {
        (1 | 4, Rotate) => button(Space, Shift),
        (2, Zoom) => key("CTRL++"),
        (2 | 4, Redo) => key("CTRL+SHIFT+Z"),
        (2, Pick) => key("I"),
        (3, Rotate | Erase) => return None,
        (4, Pan) => plain(Middle),
        (4, Zoom) => button(Space, Ctrl),
        (5, Pan) => plain(Win(3)),
        (5, Pick) => plain(Win(2)),
        (5, Undo) => plain(X1),
        (5, Redo) => plain(X2),
        (5, Rotate | Erase) => return None,
        (_, Pan) => plain(Space),
        (_, Zoom) => plain(Wheel),
        (_, Pick) => AltPick,
        _ => key(action.defaults()[0]),
    })
}

#[derive(Default, Clone)]
struct Row {
    choice: Option<Trigger>,
    explicit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Issue {
    InUse(Action),
    Reserved,
    Driver,
    Wrong,
    Replace(Binding),
    Full,
}

pub(super) struct Draft {
    pub(super) prefs: Preferences,
    pub(super) pen: Bindings,
    rows: [Row; 7],
}

impl Draft {
    pub(super) fn new(prefs: &Preferences, pen: &Bindings) -> Self {
        Self {
            prefs: prefs.clone(),
            pen: pen.clone(),
            rows: Default::default(),
        }
    }
    pub(super) fn get(&self, a: Action) -> Option<&Trigger> {
        self.rows[a as usize].choice.as_ref()
    }
    // Show one usable current shortcut even before any option is chosen.
    pub(super) fn current(&self, a: Action) -> Option<Trigger> {
        let available = |t: &Trigger| !ACTIONS.iter().any(|&b| b != a && self.get(b) == Some(t));
        if let Some((s, _)) = self
            .prefs
            .keys
            .iter()
            .filter(|(s, cmd)| *cmd == a.command() && available(&key(s)))
            .min_by_key(|(s, _)| a.defaults().contains(&s.as_str()))
        {
            return Some(key(s));
        }
        if let Some(c) = self.pen.customized().find(|&c| {
            (c.key.wheel() || self.pen.button(c) == a.button())
                && self.check(a, &Pointer(c), false).is_ok()
                && available(&Pointer(c))
        }) {
            return Some(Pointer(c));
        }
        a.options().into_iter().find(|t| {
            available(t)
                && self.check(a, t, false).is_ok()
                && match t {
                    Keyboard(s) => self.prefs.shortcut(s).as_deref() == Some(a.command()),
                    Pointer(c) => {
                        c.key.wheel()
                            || self.pen.side_action(*c) == a.button()
                            || (a == Pan && matches!(c.key, Key::Space | Key::Middle))
                    }
                    AltPick => true,
                }
        })
    }
    pub(super) fn count(&self) -> usize {
        self.rows.iter().filter(|r| r.choice.is_some()).count()
    }
    pub(super) fn clear(&mut self) {
        self.rows = Default::default();
    }
    pub(super) fn skip(&mut self, a: Action) {
        self.rows[a as usize] = Row {
            choice: None,
            explicit: true,
        };
    }
    pub(super) fn profile(&mut self, p: usize) {
        for row in &mut self.rows {
            if !row.explicit {
                row.choice = None;
            }
        }
        for a in ACTIONS {
            if self.rows[a as usize].explicit || self.prefs.keys.values().any(|v| v == a.command())
            {
                continue;
            }
            if let Some(t) = suggestion(p, a) {
                // Old installations can deliberately have Native in a pen
                // slot which today defaults to Pick/Pan. Do not "repair" it.
                if let Pointer(c) = t
                    && !c.key.wheel()
                    && self.pen.button(c) != Bindings::default().button(c)
                {
                    continue;
                }
                let _ = self.set(a, t, false, false);
            }
        }
    }
    fn check(&self, a: Action, t: &Trigger, confirm: bool) -> Result<(), Issue> {
        use Issue::*;
        match t {
            Keyboard(s) => {
                if (s == "C" && !self.prefs.keys.contains_key(s))
                    || self.prefs.keys.get(s).is_some_and(String::is_empty)
                {
                    return Err(Reserved);
                }
                if let Some(cmd) = self.prefs.shortcut(s)
                    && cmd != a.command()
                {
                    return Err(ACTIONS
                        .into_iter()
                        .find(|b| b.command() == cmd)
                        .map_or(Reserved, InUse));
                }
            }
            AltPick if a != Pick => return Err(Wrong),
            AltPick => (),
            Pointer(c) if c.key.wheel() => {
                if !matches!(a, Zoom | Pan | Rotate) {
                    return Err(Wrong);
                }
                if self.pen.pan_wheels
                    && c.key == Key::Wheel
                    && matches!(c.mods, Mods::Plain | Mods::Ctrl)
                {
                    return Err(Driver);
                }
                let old = self.pen.scroll(*c);
                let previous = match old {
                    1 | 2 => Binding::Pan,
                    0 if c.key == Key::Horizontal => Binding::Pan,
                    pen_keys::ROTATE_WHEEL => Binding::Rotate,
                    3 => Binding::Ignore,
                    _ => Binding::Zoom,
                };
                if previous != a.button() && !confirm {
                    return Err(Replace(previous));
                }
            }
            Pointer(c) => {
                let pen = matches!(c.key, Key::Ink | Key::Win(_));
                if pen && self.pen.uses_driver_buttons() {
                    return Err(Driver);
                }
                if c.key == Key::Space && (!matches!(a, Pan | Zoom | Rotate) || c.mods == Mods::Alt)
                {
                    return Err(Wrong);
                }
                let old = self.pen.side_action(*c);
                if old != a.button() && !confirm {
                    if old != Binding::Native {
                        return Err(Replace(old));
                    }
                    if c.key == Key::Right {
                        return Err(Replace(Binding::Native));
                    }
                    if c.mods == Mods::Plain
                        && matches!(c.key, Key::Middle | Key::Space)
                        && a != Pan
                    {
                        return Err(Replace(Binding::Pan));
                    }
                }
            }
        }
        Ok(())
    }
    pub(super) fn set(
        &mut self,
        a: Action,
        t: Trigger,
        explicit: bool,
        confirm: bool,
    ) -> Result<(), Issue> {
        // Explicit choices win over suggestions. Never displace another
        // explicit assignment just because its row happens to be earlier.
        let duplicate = ACTIONS
            .into_iter()
            .find(|&b| a != b && self.get(b) == Some(&t));
        if let Some(b) = duplicate
            && (!explicit || self.rows[b as usize].explicit)
        {
            return Err(Issue::InUse(b));
        }
        self.check(a, &t, explicit && confirm)?;
        let mut next = self.rows.clone();
        if let Some(b) = duplicate {
            next[b as usize].choice = None;
        }
        next[a as usize] = Row {
            choice: Some(t),
            explicit,
        };
        if self.build(&next).0.keys.len() > 256 {
            return Err(Issue::Full);
        }
        self.rows = next;
        Ok(())
    }
    pub(super) fn result(&self) -> (Preferences, Bindings) {
        self.build(&self.rows)
    }
    fn build(&self, rows: &[Row; 7]) -> (Preferences, Bindings) {
        let mut prefs = self.prefs.clone();
        let mut pen = self.pen.clone();
        for a in ACTIONS {
            match &rows[a as usize].choice {
                Some(Keyboard(s)) if prefs.shortcut(s).is_none() => {
                    for &name in a.defaults() {
                        if self.prefs.shortcut(name).as_deref() == Some(a.command()) {
                            prefs.keys.insert(name.to_string(), a.command().to_string());
                        }
                    }
                    prefs.keys.insert(s.clone(), a.command().into());
                }
                Some(Pointer(c)) if c.key.wheel() => {
                    let old = pen.scroll(*c);
                    let value = match (a, c.key, old) {
                        (Rotate, _, _) => pen_keys::ROTATE_WHEEL,
                        (Zoom, Key::Horizontal, _) => 4,
                        (Zoom, _, _) => 0,
                        (Pan, Key::Horizontal, 0) | (Pan, _, 1 | 2) => old,
                        _ => 1,
                    };
                    pen.set_scroll(*c, value);
                }
                Some(Pointer(c)) => {
                    let default_pan = a == Pan
                        && matches!(c.key, Key::Middle | Key::Space)
                        && pen.button(*c) == Binding::Native;
                    // A Ctrl+barrel binding may currently match only through
                    // the second side button's fallback. Pin an explicit
                    // selection before another row can change that button.
                    if !default_pan && pen.button(*c) != a.button() {
                        pen.set_button(*c, a.button());
                    }
                }
                _ => (),
            }
        }
        (prefs, pen)
    }
}
