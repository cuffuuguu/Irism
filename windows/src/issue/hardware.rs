//! On-demand public labels. Device paths, instance IDs and raw registry names
//! stay local to the lookup and never become fields of a report.
use super::*;
use std::collections::BTreeSet;
use windows_sys::Win32::{
    Devices::{DeviceAndDriverInstallation::*, Properties::*},
    Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    },
    System::Registry::*,
    UI::Controls::{
        POINTER_DEVICE_INFO, POINTER_DEVICE_TYPE_EXTERNAL_PEN, POINTER_DEVICE_TYPE_INTEGRATED_PEN,
    },
};

#[derive(Default, Debug)]
pub(super) struct Hardware {
    pub models: BTreeSet<String>,
    pub pens: BTreeSet<String>,
    pub packages: BTreeSet<String>,
    pub drivers: BTreeSet<String>,
    pub components: BTreeSet<String>,
    pub wintab: Option<String>,
    pub windows: Option<String>,
    pub monitors: i32,
    pub dpi: u32,
    pub pnp: bool,
}
fn vendor(s: &str) -> Option<&'static str> {
    match s.trim().to_ascii_lowercase().as_str() {
        "wacom"
        | "wacom co ltd."
        | "wacom co., ltd."
        | "wacom co.,ltd."
        | "wacom technology"
        | "wacom technology corp."
        | "wacom technology corporation"
        | "wacom technology, corp." => Some("Wacom"),
        "huion"
        | "huiontablet"
        | "shenzhen huion animation technology co.,ltd."
        | "shenzhen huion animation technology co., ltd." => Some("Huion"),
        "xp-pen" | "xppen" | "xp pen" | "xp-pen technology co., ltd." => Some("XP-Pen"),
        "gaomon" | "gaomon technology corporation" => Some("Gaomon"),
        "xencelabs" | "xencelabs technologies ltd." => Some("Xencelabs"),
        "veikk" => Some("VEIKK"),
        "ugee" => Some("UGEE"),
        "parblo" => Some("Parblo"),
        "microsoft" | "microsoft corporation" => Some("Microsoft"),
        _ => None,
    }
}
fn version(s: &str) -> Option<&str> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    (s.len() <= 32
        && s.contains('.')
        && s.split(['.', '-', '_']).all(|part| {
            !part.is_empty() && part.len() <= 8 && part.bytes().all(|b| b.is_ascii_digit())
        }))
    .then_some(s)
}
fn package(s: &str) -> Option<&'static str> {
    match s.trim().to_ascii_lowercase().as_str() {
        "wacom tablet" | "wacom tablet driver" | "wacom タブレット" | "wacom 數位板" => {
            Some("Wacom Tablet")
        }
        "wacom driver" => Some("Wacom Driver"),
        "huiontablet" | "huion tablet" | "huion tablet driver" => Some("HuionTablet"),
        "xppen" | "xp-pen" | "xp-pen pentablet" | "xppen pentablet" => Some("XP-Pen"),
        "pentablet" | "pen tablet" => Some("PenTablet"),
        "gaomontablet" | "gaomon tablet" => Some("GaomonTablet"),
        "veikk tablet" | "veikktablet" => Some("VEIKK Tablet"),
        "xencelabs" | "xencelabs tablet" | "xencelabs driver" => Some("Xencelabs"),
        "ugee" | "ugee tablet" => Some("UGEE"),
        "parblo tablet" | "parblotablet" => Some("Parblo"),
        _ => None,
    }
}
fn name(s: &str) -> String {
    s.to_ascii_lowercase().replace([' ', '-', '_'], "")
}
fn public_label(s: &str) -> Option<String> {
    let key = name(s);
    let std = match key.as_str() {
        "wacomintuosprom" | "wacomintuospromedium" => Some("Wacom Intuos Pro M"),
        "wacomintuospros" | "wacomintuosprosmall" => Some("Wacom Intuos Pro S"),
        "wacomintuosprol" | "wacomintuosprolarge" => Some("Wacom Intuos Pro L"),
        "wacomintuosbtm" => Some("Wacom Intuos BT M"),
        "wacomintuosbts" => Some("Wacom Intuos BT S"),
        "wacomintuoss" => Some("Wacom Intuos S"),
        "wacomintuosm" => Some("Wacom Intuos M"),
        "gaomonpd1561"
        | "gaomonpd1561v2"
        | "veikkvk1060"
        | "veikkcreatorvk1060"
        | "ugeem908"
        | "parblointangbom"
        | "parblointangbos"
        | "xencelabspentabletmedium"
        | "xencelabspentabletsmall"
        | "xppenartistpro22(gen2)"
        | "xppenartistpro22(gen2)qhd"
        | "xppenartistpro16(gen2)"
        | "huionkamvas13(gen3)" => Some(s),
        _ => None,
    };
    if s.len() > 64
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" -_()".contains(&b))
    {
        return None;
    }
    if let Some(v) = std {
        return Some(v.into());
    }
    let canonical = pen_identity::product(&wide(s))?;
    let (brand, id) = canonical.split_once(':')?;
    let label = match brand {
        "wacom" => "Wacom",
        "huion" => "Huion",
        "xppen" => "XP-Pen",
        _ => return None,
    };
    // Only return whitelisted model tokens, not arbitrary device friendly names.
    Some(if key.starts_with(brand) {
        s.to_string()
    } else {
        format!("{label} {}", id.to_ascii_uppercase())
    })
}
pub(super) fn public_pen(s: &str) -> Option<&'static str> {
    Some(match name(s).as_str() {
        "wacompropen2" | "propen2" => "Wacom Pro Pen 2",
        "wacompropen3" | "propen3" => "Wacom Pro Pen 3",
        "wacompropen3d" | "propen3d" => "Wacom Pro Pen 3D",
        "wacomgrippen" => "Wacom Grip Pen",
        "wacomartpen" => "Wacom Art Pen",
        "surfacepen" | "microsoftsurfacepen" => "Surface Pen",
        "surfaceslimpen2" | "microsoftsurfaceslimpen2" => "Surface Slim Pen 2",
        "huionpw517" | "pw517" => "Huion PW517",
        "huionpw600s" | "pw600s" => "Huion PW600S",
        "xppenx3pro" | "x3prostylus" => "XP-Pen X3 Pro",
        _ => return None,
    })
}
fn component(s: &str) -> Option<&'static str> {
    match name(s).as_str() {
        "wacomtablet" => Some("Tablet"),
        "wacompointer" => Some("Pointer"),
        "wacompaperdata" => Some("Paper Data"),
        "wacompen" | "hidcompliantpen" => Some("Pen"),
        "huiontablet" | "pentablet" | "xppentablet" | "gaomontablet" => Some("Tablet"),
        _ => None,
    }
}
unsafe fn property(node: u32, key: &DEVPROPKEY) -> String {
    let mut data = [0u16; 256];
    let mut len = 512u32;
    let mut kind = 0;
    if CM_Get_DevNode_PropertyW(node, key, &mut kind, data.as_mut_ptr().cast(), &mut len, 0)
        != CR_SUCCESS
        || kind != DEVPROP_TYPE_STRING
        || len > 512
    {
        return String::new();
    }
    String::from_utf16_lossy(&data[..data.iter().position(|&v| v == 0).unwrap_or(0)])
}
impl Hardware {
    fn device(&mut self, bus: &str, desc: &str, provider: &str, ver: &str) {
        let model = public_label(bus).or_else(|| public_label(desc));
        let pen = public_pen(bus).or_else(|| public_pen(desc));
        let identified = model.is_some() || pen.is_some();
        if let Some(model) = model {
            self.models.insert(model);
        }
        if let Some(pen) = pen {
            self.pens.insert(pen.into());
        }
        let (Some(provider), Some(ver)) = (vendor(provider), version(ver)) else {
            return;
        };
        let part = component(desc);
        if provider == "Microsoft" && !identified || !identified && part.is_none() {
            return;
        }
        let label = format!(
            "{} {} {}",
            provider,
            part.unwrap_or(if provider == "Microsoft" {
                "system"
            } else {
                "device"
            }),
            ver
        );
        if provider == "Microsoft" {
            self.components.insert(label);
        } else {
            self.drivers.insert(label);
        }
    }
    unsafe fn devices(&mut self) {
        // Query locally present devices only; never retain the PnP instance path.
        for family in ["HID", "USB", "BTHENUM", "ROOT", "I2C"] {
            let filter = wide(family);
            let flags = CM_GETIDLIST_FILTER_PRESENT | CM_GETIDLIST_FILTER_ENUMERATOR;
            let mut size = 0;
            if CM_Get_Device_ID_List_SizeW(&mut size, filter.as_ptr(), flags) != CR_SUCCESS
                || !(2..=1_048_576).contains(&size)
            {
                continue;
            }
            let mut ids = vec![0u16; size as usize];
            if CM_Get_Device_ID_ListW(filter.as_ptr(), ids.as_mut_ptr(), size, flags) != CR_SUCCESS
            {
                continue;
            }
            self.pnp = true;
            let mut cursor = 0;
            for _ in 0..2048 {
                let Some(end) = ids[cursor..].iter().position(|&v| v == 0) else {
                    break;
                };
                if end == 0 {
                    break;
                }
                let mut node = 0;
                let got =
                    CM_Locate_DevNodeW(&mut node, ids[cursor..].as_ptr(), CM_LOCATE_DEVNODE_NORMAL);
                cursor += end + 1;
                if got != CR_SUCCESS {
                    continue;
                }
                let bus = property(node, &DEVPKEY_Device_BusReportedDeviceDesc);
                let desc = property(node, &DEVPKEY_Device_DeviceDesc);
                if component(&desc).is_none()
                    && public_label(&bus).is_none()
                    && public_label(&desc).is_none()
                    && public_pen(&desc).is_none()
                    && public_pen(&bus).is_none()
                {
                    continue;
                }
                self.device(
                    &bus,
                    &desc,
                    &property(node, &DEVPKEY_Device_DriverProvider),
                    &property(node, &DEVPKEY_Device_DriverVersion),
                );
            }
        }
        let mut count = 0;
        if GetPointerDevices(&mut count, null_mut()) != 0 && (1..=128).contains(&count) {
            let mut info = vec![POINTER_DEVICE_INFO::default(); count as usize];
            if GetPointerDevices(&mut count, info.as_mut_ptr()) != 0 {
                for d in &info {
                    if !matches!(
                        d.pointerDeviceType,
                        POINTER_DEVICE_TYPE_EXTERNAL_PEN | POINTER_DEVICE_TYPE_INTEGRATED_PEN
                    ) {
                        continue;
                    }
                    let text = String::from_utf16_lossy(
                        &d.productString
                            [..d.productString.iter().position(|&c| c == 0).unwrap_or(0)],
                    );
                    if let Some(model) = public_label(&text) {
                        self.models.insert(model);
                    }
                    if let Some(pen) = public_pen(&text) {
                        self.pens.insert(pen.into());
                    }
                }
            }
        }
    }
    pub(super) unsafe fn read(h: HWND) -> Self {
        let mut out = Self {
            monitors: GetSystemMetrics(SM_CMONITORS),
            dpi: GetDpiForWindow(h),
            ..Default::default()
        };
        out.devices();
        out.software();
        out
    }
}

unsafe fn reg(root: HKEY, path: &str, field: &str) -> String {
    let mut data = [0u16; 256];
    let mut size = 512;
    if RegGetValueW(
        root,
        wide(path).as_ptr(),
        wide(field).as_ptr(),
        RRF_RT_REG_SZ,
        null_mut(),
        data.as_mut_ptr().cast(),
        &mut size,
    ) != 0
        || size > 512
    {
        return String::new();
    }
    String::from_utf16_lossy(&data[..data.iter().position(|&x| x == 0).unwrap_or(0)])
}
unsafe fn file_version(path: &str) -> Option<String> {
    let name = wide(path);
    let n = GetFileVersionInfoSizeW(name.as_ptr(), null_mut());
    if !(1..=4194304).contains(&n) {
        return None;
    }
    let mut data = vec![0u32; n.div_ceil(4) as usize];
    if GetFileVersionInfoW(name.as_ptr(), 0, n, data.as_mut_ptr().cast()) == 0 {
        return None;
    }
    let mut fixed = null_mut();
    let mut len = 0;
    if VerQueryValueW(
        data.as_ptr().cast(),
        wide("\\").as_ptr(),
        &mut fixed,
        &mut len,
    ) == 0
        || fixed.is_null()
        || len < size_of::<VS_FIXEDFILEINFO>() as u32
    {
        return None;
    }
    let v = fixed.cast::<VS_FIXEDFILEINFO>().read_unaligned();
    if v.dwSignature != 0xfeef04bd {
        return None;
    }
    // Prefer the producer's version spelling (e.g. a dash before the build).
    let mut translations = null_mut();
    if VerQueryValueW(
        data.as_ptr().cast(),
        wide(r"\VarFileInfo\Translation").as_ptr(),
        &mut translations,
        &mut len,
    ) != 0
        && !translations.is_null()
        && len >= 4
    {
        let pair = translations.cast::<[u16; 2]>().read_unaligned();
        let field = format!(
            r"\StringFileInfo\{:04x}{:04x}\FileVersion",
            pair[0], pair[1]
        );
        let mut text = null_mut();
        if VerQueryValueW(
            data.as_ptr().cast(),
            wide(&field).as_ptr(),
            &mut text,
            &mut len,
        ) != 0
            && !text.is_null()
            && (2..=33).contains(&len)
        {
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(
                text.cast::<u16>(),
                len as usize,
            ));
            if let Some(v) = version(s.trim_end_matches('\0')) {
                return Some(v.into());
            }
        }
    }
    Some(format!(
        "{}.{}.{}.{}",
        v.dwFileVersionMS >> 16,
        v.dwFileVersionMS & 65535,
        v.dwFileVersionLS >> 16,
        v.dwFileVersionLS & 65535
    ))
}
impl Hardware {
    unsafe fn software(&mut self) {
        let os = reg(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "CurrentBuildNumber",
        );
        if !os.is_empty() && os.len() <= 6 && os.bytes().all(|b| b.is_ascii_digit()) {
            self.windows = Some(os);
        }
        let mut dir = [0u16; 512];
        let n = windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
            dir.as_mut_ptr(),
            512,
        );
        if n > 0 && n < 512 {
            let path = format!(
                "{}\\Wintab32.dll",
                String::from_utf16_lossy(&dir[..n as usize])
            );
            self.wintab = file_version(&path);
        }
        let base = wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall");
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let mut key = null_mut();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                base.as_ptr(),
                0,
                KEY_READ | view,
                &mut key,
            ) != 0
            {
                continue;
            }
            for idx in 0..4096 {
                let mut name = [0u16; 256];
                let mut n = 256;
                let code = RegEnumKeyExW(
                    key,
                    idx,
                    name.as_mut_ptr(),
                    &mut n,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                if code == ERROR_NO_MORE_ITEMS {
                    break;
                }
                if code != 0 || n >= 256 {
                    continue;
                }
                let sub = String::from_utf16_lossy(&name[..n as usize]);
                let Some(title) = package(&reg(key, &sub, "DisplayName")) else {
                    continue;
                };
                let value = reg(key, &sub, "DisplayVersion");
                if let Some(v) = version(&value) {
                    self.packages.insert(format!("{title} {v}"));
                }
            }
            RegCloseKey(key);
        }
    }
}
