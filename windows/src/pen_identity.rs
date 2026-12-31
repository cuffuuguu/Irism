//! Ephemeral pen profile hints. Handles are only live lookup tokens.
//! Never copy identity or driver strings into the pen recording stream.
use std::ffi::c_void;
use windows_sys::Win32::{
    Foundation::HANDLE,
    UI::{
        Controls::{
            POINTER_DEVICE_INFO, POINTER_DEVICE_TYPE_EXTERNAL_PEN,
            POINTER_DEVICE_TYPE_INTEGRATED_PEN,
        },
        Input::Pointer::GetPointerDevices,
    },
};
type Info = unsafe extern "system" fn(u32, u32, *mut c_void) -> u32;
#[derive(Clone, Copy)]
enum Source {
    Ink,
    WinTab,
}

// Only recognize an entire public model designation. Do not derive even a
// hash from free-form friendly names, serial numbers or device paths.
pub(crate) fn product(wide: &[u16]) -> Option<String> {
    let end = wide.iter().position(|&ch| ch == 0)?;
    if !(4..=64).contains(&end) {
        return None;
    }
    let mut name = String::new();
    let mut separator = false;
    for &ch in &wide[..end] {
        let c = u8::try_from(ch).ok()?;
        match c {
            b' ' | b'-' | b'_' => separator = true,
            c if c.is_ascii_alphanumeric() => {
                // A trailing instance number must not become an extra
                // product digit (e.g. "CTL-472 2" is not "CTL-4722").
                if separator
                    && c.is_ascii_digit()
                    && name.as_bytes().last().is_some_and(u8::is_ascii_digit)
                {
                    return None;
                }
                name.push(c.to_ascii_lowercase().into());
                separator = false;
            }
            _ => return None,
        }
    }
    let body = name.strip_suffix("pen").unwrap_or(&name);
    fn model(s: &str, prefixes: &[&str], sizes: std::ops::RangeInclusive<usize>) -> bool {
        prefixes.iter().any(|prefix| {
            s.strip_prefix(*prefix).is_some_and(|digits| {
                sizes.contains(&digits.len()) && digits.bytes().all(|v| v.is_ascii_digit())
            })
        })
    }
    let wacom = body.strip_prefix("wacom").unwrap_or(body);
    if model(
        wacom,
        &[
            "ctl", "cth", "pth", "ptk", "dtk", "dth", "dtc", "dtu", "dtuq", "dthw",
        ],
        3..=4,
    ) {
        return Some(format!("wacom:{wacom}"));
    }
    if let Some(rest) = body.strip_prefix("wacom") {
        if let Some(size) = rest.strip_prefix("intuospro") {
            let size = match size {
                "s" | "small" => "s",
                "m" | "medium" => "m",
                "l" | "large" => "l",
                _ => return None,
            };
            return Some(format!("wacom:intuospro{size}"));
        }
        if matches!(
            rest,
            "cintiq16"
                | "cintiq22"
                | "cintiqpro13"
                | "cintiqpro16"
                | "cintiqpro17"
                | "cintiqpro22"
                | "cintiqpro24"
                | "cintiqpro27"
                | "one12"
                | "one13"
        ) {
            return Some(format!("wacom:{rest}"));
        }
    }
    if let Some(rest) = body.strip_prefix("huion") {
        if model(
            rest.strip_suffix('p').unwrap_or(rest),
            &["hs", "h", "wh"],
            2..=4,
        ) || matches!(
            rest,
            "kamvas12"
                | "kamvas13"
                | "kamvas16"
                | "kamvas20"
                | "kamvas22"
                | "kamvas24"
                | "kamvaspro12"
                | "kamvaspro13"
                | "kamvaspro16"
                | "kamvaspro20"
                | "kamvaspro22"
                | "kamvaspro24"
        ) {
            return Some(format!("huion:{rest}"));
        }
    }
    if let Some(rest) = body.strip_prefix("xppen") {
        if matches!(
            rest,
            "deco01"
                | "deco01v2"
                | "deco01v3"
                | "deco02"
                | "deco03"
                | "decom"
                | "decol"
                | "decomw"
                | "decolw"
                | "artist12"
                | "artist12pro"
                | "artist13pro"
                | "artist16"
                | "artist16pro"
                | "artist22"
                | "artist22pro"
                | "star06"
                | "starg640"
                | "starg640s"
        ) {
            return Some(format!("xppen:{rest}"));
        }
    }
    None
}

// Fixed FNV-1a for a repeatable local preference key. Independent devices
// advertising the same model cannot be told apart. Do not choose either.
fn code(source: Source, wide: &[u16]) -> Option<String> {
    let model = product(wide)?;
    let domain = match source {
        Source::Ink => "ink/",
        Source::WinTab => "wintab/",
    };
    let hash = domain
        .bytes()
        .chain(model.bytes())
        .fold(0xcbf29ce484222325u64, |h, v| {
            (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
        });
    Some(format!("{hash:016x}"))
}
type Index = Vec<(usize, String)>;
fn ink_index(records: &[POINTER_DEVICE_INFO]) -> Index {
    let mut candidates = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for record in records {
        if !matches!(
            record.pointerDeviceType,
            POINTER_DEVICE_TYPE_EXTERNAL_PEN | POINTER_DEVICE_TYPE_INTEGRATED_PEN
        ) {
            continue;
        }
        let handle = record.device as usize;
        if handle == 0 || !seen.insert(handle) {
            return vec![];
        }
        if let Some(key) = code(Source::Ink, &record.productString) {
            candidates.push((handle, key));
        }
    }
    let mut result = Vec::new();
    for (handle, key) in &candidates {
        if candidates.iter().filter(|(_, k)| k == key).count() == 1 {
            result.push((*handle, key.clone()));
        }
    }
    result
}
fn list_ink() -> Index {
    let mut count = 0;
    if unsafe { GetPointerDevices(&mut count, std::ptr::null_mut()) } == 0
        || !(1..=128).contains(&count)
    {
        return vec![];
    }
    let mut records = vec![POINTER_DEVICE_INFO::default(); count as usize];
    if unsafe { GetPointerDevices(&mut count, records.as_mut_ptr()) } == 0
        || count as usize != records.len()
    {
        return vec![];
    }
    ink_index(&records)
}

#[derive(Default)]
pub(crate) struct PenIdentity {
    // Cache failures too. WM_POINTERDEVICECHANGE and input mode changes
    // invalidate the complete snapshot before another lookup.
    ink: Option<Index>,
}
impl PenIdentity {
    pub(crate) fn reset(&mut self) {
        self.ink = None;
    }
    pub(crate) fn ink(&mut self, source_device: HANDLE) -> Option<&str> {
        self.lookup(source_device, list_ink)
    }
    fn lookup(&mut self, source: HANDLE, list: impl FnOnce() -> Index) -> Option<&str> {
        if source.is_null() {
            return None;
        }
        self.ink
            .get_or_insert_with(list)
            .iter()
            .find(|(h, _)| *h == source as usize)
            .map(|(_, s)| s.as_str())
    }
}

/// Read the public DVC_NAME once while the WinTab DLL is loaded. Never query
/// DVC_PNPID, context names, cursor physical IDs, or other instance fields.
///
/// # Safety
/// `info` must be a live WTInfoW function from the open driver.
pub(crate) unsafe fn wintab(info: Info, device: u32) -> Option<String> {
    const WTI_INTERFACE: u32 = 1;
    const IFC_NDEVICES: u32 = 4;
    const WTI_DEVICES: u32 = 100;
    const DVC_NAME: u32 = 1;
    // WTInfoW has no buffer length parameter. Use its reported maximum
    // response size as well as checking each individual response twice.
    let max = unsafe { info(0, 0, std::ptr::null_mut()) };
    if !(4..=65536).contains(&max) {
        return None;
    }
    let mut data = vec![0u32; max.div_ceil(4) as usize];
    let mut read = |cat, field, limit| {
        let n = unsafe { info(cat, field, std::ptr::null_mut()) };
        if n == 0 || n > max || n > limit {
            return None;
        }
        data.fill(u32::MAX);
        let got = unsafe { info(cat, field, data.as_mut_ptr().cast()) };
        if got != n {
            return None;
        }
        Some(
            data.iter()
                .take(n.div_ceil(4) as usize)
                .flat_map(|word| word.to_le_bytes())
                .take(n as usize)
                .collect::<Vec<_>>(),
        )
    };
    let count = u32::from_le_bytes(read(WTI_INTERFACE, IFC_NDEVICES, 4)?.try_into().ok()?);
    // Higher categories are cursor data, not device names.
    if !(1..=100).contains(&count) {
        return None;
    }
    let target = if device == u32::MAX && count == 1 {
        0
    } else {
        device
    };
    if target >= count {
        return None;
    }
    let mut keys = Vec::with_capacity(count as usize);
    for index in 0..count {
        let raw = read(WTI_DEVICES + index, DVC_NAME, 1040)?;
        if raw.len() % 2 != 0 {
            return None;
        }
        let name: Vec<u16> = raw
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        keys.push(code(Source::WinTab, &name));
    }
    let selected = keys.get(target as usize)?.as_ref()?;
    (keys.iter().flatten().filter(|k| *k == selected).count() == 1).then(|| selected.clone())
}
