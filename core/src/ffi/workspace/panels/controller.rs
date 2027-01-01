//! UI-independent lifetime and command policy for the localized inspector.
//! The host owns views and confirmation dialogs, never editor identifiers.
use super::*;

const VISIBLE: u32 = 1;
const CONTINUOUS: u32 = 2;
const PREVIEW: u32 = 4;
const SWATCH: u32 = 8;
const LAUNCH: u32 = 16;
const DRAFT: u32 = 32;
const PROTECTED: u32 = 64;
const READY: u32 = 128;
const CLOSE: u32 = 256;
const APPLY: u32 = 512;
const DISABLED: u32 = 1024;

const SUCCESS: u32 = 1;
const PICKED: u32 = 2;
const BUCKET: u32 = 4;

enum Input {
    Fixed(i32),
    Range(i32, i32, i32),
    Text(i32),
}

struct Rule {
    op: u32,
    input: Input,
    preview: u32,
    when: u32,
    eq: i32,
    close: bool,
}
impl Rule {
    fn parse(row: &Value) -> Option<Self> {
        let int = |key: &str| i32::try_from(row.get(key)?.as_i64()?).ok();
        let arg = int("arg").unwrap_or(0);
        let min = int("min").unwrap_or(0);
        let input = match row["kind"].as_str()? {
            "command" => Input::Fixed(arg),
            "text" => Input::Text(arg),
            "toggle" => Input::Range(0, 1, 1),
            "choice" => {
                let count = i32::try_from(row["options"].as_array()?.len()).ok()?;
                Input::Range(min, min.checked_add(count - 1)?, 1)
            }
            "range" => Input::Range(min, int("max")?, int("step").unwrap_or(1).max(1)),
            _ => return None,
        };
        Some(Self {
            op: u32::try_from(int("op")?).ok()?,
            input,
            preview: int("preview").unwrap_or(0) as u32,
            when: int("when").unwrap_or(0) as u32,
            eq: int("eq").unwrap_or(1),
            close: row["close"].as_bool().unwrap_or(false),
        })
    }
    fn accepts(&self, value: i32, text: &str) -> bool {
        match self.input {
            Input::Text(arg) => value == arg && text.len() <= 65536 && !text.contains('\0'),
            Input::Fixed(arg) => value == arg && text.is_empty(),
            Input::Range(lo, hi, step) => {
                text.is_empty()
                    && (lo..=hi).contains(&value)
                    && (value == hi || (i64::from(value) - i64::from(lo)) % i64::from(step) == 0)
            }
        }
    }
    fn state(&self, s: &Session) -> u32 {
        if self.when != 0 && (unsafe { iw_info(s, self.when) }) as i32 != self.eq {
            return 0;
        }
        let mut flags = VISIBLE;
        if self.close {
            flags |= CLOSE;
        }
        if self.preview != 0 && preview_available(s, self.preview) {
            flags |= PREVIEW;
            if matches!(self.input, Input::Range(..)) {
                flags |= CONTINUOUS;
            }
            if self.preview == 1400 && colour::info(s, 1420) == 0 {
                flags |= SWATCH;
            }
        }
        match self.op {
            1100 | 1420 => flags |= LAUNCH,
            1111 | 1421 => flags |= APPLY,
            _ => {}
        }
        if self.op == 1111 && geometry::info(s, 1113) == 0 {
            flags |= DISABLED;
        }
        #[cfg(target_os = "android")]
        if (self.op == 1250 || self.op == 1420 && matches!(self.input, Input::Fixed(0)))
            && s.engine.doc().layer_count() >= limits::mobile().layers
        {
            flags |= DISABLED;
        }
        flags
    }
}

/// Rules are parsed from exactly the catalog supplied to the hosts. One
/// locale suffices because all translated rows preserve slots and semantics.
fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let Ok(rows) = serde_json::from_slice::<Vec<Value>>(&catalog(0)) else {
            return Vec::new();
        };
        rows.iter()
            .map(Rule::parse)
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default()
    })
}

fn rule(slot: u32) -> Option<&'static Rule> {
    rules().get(slot.checked_sub(1)? as usize)
}
fn ready(s: &Session) -> bool {
    !s.workspace.busy()
        && !s.engine.is_drawing()
        && s.contact.active().is_none()
        && figure::info(s, 700) == 0
}
fn global(s: &Session) -> u32 {
    let mut flags = if ready(s) { READY } else { 0 };
    if geometry::info(s, 1100) != 0 {
        flags |= DRAFT;
        if geometry::info(s, 1113) != 0 {
            flags |= PROTECTED;
        }
    }
    if colour::info(s, 1420) != 0 {
        // The curve editor has no clean indicator. Protect the whole session.
        flags |= DRAFT | PROTECTED;
    }
    flags
}
pub(super) fn preview_available(s: &Session, id: u32) -> bool {
    match id {
        1100 => geometry::info(s, 1100) != 0,
        1400 => geometry::info(s, 1100) == 0 && figure::info(s, 700) == 0,
        _ => false,
    }
}
fn dispatch(s: &mut Session, slot: u32, arg: i32, text: &str) -> u32 {
    let Some(item) = rule(slot) else { return 0 };
    if !ready(s) || item.state(s) & (VISIBLE | DISABLED) != VISIBLE || !item.accepts(arg, text) {
        return 0;
    }
    if !s.command_text(item.op, arg, text) {
        return 0;
    }
    let mut effect = SUCCESS;
    if item.close {
        effect |= CLOSE;
    }
    match item.op {
        1400..=1404 => effect |= PICKED,
        1200 => effect |= BUCKET,
        _ => {}
    }
    effect
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_panel_state(ptr: *const Session, slot: u32) -> u32 {
    let Some(s) = (unsafe { ptr.as_ref() }) else {
        return 0;
    };
    if slot == 0 {
        global(s)
    } else {
        rule(slot).map_or(0, |item| item.state(s))
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_panel_dispatch(
    ptr: *mut Session,
    slot: u32,
    value: i32,
    text: *const c_char,
) -> u32 {
    let Some(s) = (unsafe { ptr.as_mut() }) else {
        return 0;
    };
    let input = if text.is_null() {
        ""
    } else {
        let Ok(input) = unsafe { std::ffi::CStr::from_ptr(text) }.to_str() else {
            return 0;
        };
        input
    };
    dispatch(s, slot, value, input)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_panel_leave(ptr: *mut Session, confirmed: bool) -> bool {
    let Some(s) = (unsafe { ptr.as_mut() }) else {
        return false;
    };
    // Focus can be lost between pointer-down and release. Finish cancelling
    // the transient motion before checking for edits made before that drag.
    if geometry::info(s, 1100) != 0 {
        let _ = geometry::drag(s, 3, 0., 0.);
    } else {
        let _ = colour::drag(s, 3, 0., 0.);
    }
    if !confirmed && global(s) & PROTECTED != 0 {
        return false;
    }
    if geometry::info(s, 1100) != 0 {
        return geometry::action(s, 1112, 0, "");
    }
    if colour::info(s, 1420) != 0 {
        return colour::action(s, 1422, 0, "");
    }
    true
}
