//! The host owns an independent profile per workspace. Inputs are native key
//! codes, never key text. Only explicit mappings override platform defaults.
const COUNT: usize = 128;
const SPEEDS: usize = 12;
type State = [u32; COUNT];
fn key(kind: u32, code: u32, mods: u32) -> Option<u32> {
    if mods > 7
        || !match kind {
            1..=3 => (1..=65535).contains(&code),
            4 | 5 => code == 0,
            _ => false,
        }
    {
        return None;
    }
    Some((kind << 19) | (mods << 16) | code)
}
fn valid_speed(n: i32) -> bool {
    (10..=400).contains(&n.unsigned_abs())
}
fn valid(s: &State) -> bool {
    if s[..SPEEDS]
        .iter()
        .any(|&v| v != 0 && !valid_speed(v as i32))
    {
        return false;
    }
    for (i, &x) in s.iter().enumerate().skip(SPEEDS) {
        if x == 0 {
            continue;
        }
        if !(1..=11).contains(&(x >> 24))
            || key((x >> 19) & 31, x & 65535, (x >> 16) & 7).is_none()
            || s[SPEEDS..i].iter().any(|&v| v & 0xffffff == x & 0xffffff)
        {
            return false;
        }
    }
    true
}
fn action(s: &State, id: u32) -> i32 {
    s[SPEEDS..]
        .iter()
        .find(|&&v| v & 0xffffff == id)
        .map_or(0, |&v| (v >> 24) as i32)
}
fn speed(s: &State, a: i32) -> i32 {
    s.get(a as usize)
        .map(|&v| v as i32)
        .filter(|v| valid_speed(*v))
        .unwrap_or(100)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_pen_bind(p: *mut State, kind: u32, code: u32, mods: u32, a: i32) -> i32 {
    let (Some(s), Some(id)) = (unsafe { p.as_mut() }, key(kind, code, mods)) else {
        return -1;
    };
    if a == -1 {
        return action(s, id);
    }
    if !(0..=11).contains(&a) {
        return -1;
    }
    let slots = &mut s[SPEEDS..];
    let Some(i) = slots
        .iter()
        .position(|&v| v & 0xffffff == id)
        .or_else(|| slots.iter().position(|&v| v == 0))
    else {
        return -1;
    };
    slots[i] = if a == 0 { 0 } else { id | ((a as u32) << 24) };
    a
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_pen_speed(p: *mut State, a: u32, n: i32) -> i32 {
    let Some(s) = (unsafe { p.as_mut() }) else {
        return 0;
    };
    if !(1..=11).contains(&a) {
        return 0;
    }
    if n != 0 {
        if !valid_speed(n) {
            return 0;
        }
        s[a as usize] = n as u32;
    }
    speed(s, a as i32)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_pen_event(
    p: *const State,
    kind: u32,
    code: u32,
    mods: u32,
    flags: u32,
    delta: f32,
    amount: *mut f32,
) -> i32 {
    if !amount.is_null() {
        unsafe {
            *amount = 0.;
        }
    }
    let (Some(s), Some(id)) = (unsafe { p.as_ref() }, key(kind, code, mods)) else {
        return 0;
    };
    if flags & !4 != 0 || !delta.is_finite() || delta.abs() > 65536. {
        return 0;
    }
    let a = action(s, id);
    if !(1..=11).contains(&a) {
        return 0;
    }
    if flags & 4 != 0 && a < 8 {
        return 6;
    }
    if !amount.is_null() {
        unsafe {
            *amount = delta * (speed(s, a) as f32 / 100.);
        }
    }
    a
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_pen_encode(p: *const State, out: *mut u8, cap: usize) -> usize {
    let Some(s) = (unsafe { p.as_ref() }).filter(|s| valid(s)) else {
        return 0;
    };
    let Ok(bytes) = serde_json::to_vec(&(1, &s[..])) else {
        return 0;
    };
    unsafe { super::export_bytes(&bytes, out, cap) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_pen_decode(p: *mut State, data: *const u8, len: usize) -> bool {
    if p.is_null() || data.is_null() || !(1..=8192).contains(&len) {
        return false;
    }
    let Ok((1, v)) =
        serde_json::from_slice::<(u8, Vec<u32>)>(unsafe { std::slice::from_raw_parts(data, len) })
    else {
        return false;
    };
    let Ok(state) = State::try_from(v) else {
        return false;
    };
    if !valid(&state) {
        return false;
    }
    unsafe {
        *p = state;
    }
    true
}
