//! WinTab system context. Coordinates follow the driver's configured monitor mapping.
//! Some Wacom drivers expose a virtual multi-tablet device (lcDevice = UINT_MAX).
use super::*;
use windows_sys::Win32::{
    Foundation::FreeLibrary,
    System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
};
type Context = *mut std::ffi::c_void;
#[repr(C)]
#[derive(Clone, Copy)]
struct Log {
    name: [u16; 40],
    options: u32,
    status: u32,
    locks: u32,
    base: u32,
    device: u32,
    rate: u32,
    data: u32,
    mode: u32,
    movement: u32,
    down: u32,
    up: u32,
    in_origin: [i32; 3],
    in_extent: [i32; 3],
    out_origin: [i32; 3],
    out_extent: [i32; 3],
    sense: [u32; 3],
    sys_mode: i32,
    sys_origin: [i32; 2],
    sys_extent: [i32; 2],
    sys_sense: [u32; 2],
}
#[repr(C)]
#[derive(Default)]
struct Packet {
    status: u32,
    x: i32,
    y: i32,
    pressure: u32,
    orientation: [i32; 3],
}
type Info = unsafe extern "system" fn(u32, u32, *mut std::ffi::c_void) -> u32;
type Open = unsafe extern "system" fn(HWND, *mut Log, i32) -> Context;
type Get = unsafe extern "system" fn(Context, *mut Log) -> i32;
type SetQueue = unsafe extern "system" fn(Context, u32) -> i32;
const WTI_DEFSYSCTX: u32 = 4;
const WTI_DEVICES: u32 = 100;
const DVC_NPRESSURE: u32 = 15;
const DVC_ORIENTATION: u32 = 17;
const PK_ORIENTATION: u32 = 0x1000;
const PK_STATUS: u32 = 0x0002;
const PK_X: u32 = 0x0080;
const PK_Y: u32 = 0x0100;
const PK_NORMAL_PRESSURE: u32 = 0x0400;
const REQUEST: u32 = PK_STATUS | PK_X | PK_Y | PK_NORMAL_PRESSURE;
const CXO_MESSAGES: u32 = 4;
pub type PacketData = (POINT, f32, bool, (f32, f32));

// ORIENTATION uses clockwise azimuth and a signed altitude. Keep the
// pressure-only packet as the first 16 bytes for legacy driver fallback.
fn tilt(angles: [i32; 3], ranges: Option<[i32; 2]>) -> (f32, f32) {
    let Some([az, alt]) = ranges else {
        return (0., 0.);
    };
    let (s, c) = (angles[0] as f32 * std::f32::consts::TAU / az as f32).sin_cos();
    let elevation =
        ((angles[1] as f32).abs() / alt as f32).clamp(0., 1.) * std::f32::consts::FRAC_PI_2;
    let (z, radial) = elevation.sin_cos();
    let component = |f: f32| {
        (f * radial)
            .atan2(z.max(1e-6))
            .to_degrees()
            .clamp(-90., 90.)
    };
    (component(s), component(-c))
}
unsafe fn orientation(info: Info, device: u32) -> Option<[i32; 2]> {
    for category in [category(device), WTI_DEVICES] {
        let mut raw = [0i32; 12];
        if info(category, DVC_ORIENTATION, null_mut()) == 48
            && info(category, DVC_ORIENTATION, raw.as_mut_ptr().cast()) == 48
            && raw[0] == 0
            && raw[1] > 0
            && raw[5] > 0
            && raw[3] != 0
            && raw[7] != 0
        {
            return Some([raw[1], raw[5]]);
        }
    }
    None
}

fn category(device: u32) -> u32 {
    WTI_DEVICES.wrapping_add(device)
}
fn normal_pressure(low: i32, max: i32, pressure: u32) -> f32 {
    if max <= low {
        return 0.;
    }
    ((pressure as f32 - low as f32) / (max as f32 - low as f32)).clamp(0., 1.)
}

unsafe fn axis(info: Info, device: u32) -> Option<(i32, i32)> {
    // WTI_DEVICES-1 is valid for the virtual tablet. Some legacy drivers
    // only publish the axis of device zero.
    for cat in [category(device), WTI_DEVICES] {
        let mut axis = [0i32; 4];
        if info(cat, DVC_NPRESSURE, null_mut()) == 16
            && info(cat, DVC_NPRESSURE, axis.as_mut_ptr().cast()) == 16
            && axis[1] > axis[0]
        {
            return Some((axis[0], axis[1]));
        }
    }
    None
}
type Read = unsafe extern "system" fn(Context, u32, *mut Packet) -> i32;
type Close = unsafe extern "system" fn(Context) -> i32;
type Enable = unsafe extern "system" fn(Context, i32) -> i32;
pub const PACKET: u32 = 0x7e00;
pub const PROXIMITY: u32 = PACKET + 5;
struct Library(HMODULE);
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}
pub struct Tablet {
    _dll: Library,
    ctx: Context,
    pub low: i32,
    pub max: i32,
    pub device: u32,
    pub mapping: [i32; 4],
    pub tilt_range: Option<[i32; 2]>,
    packet: Read,
    close: Close,
    enable: Enable,
    overlap: Enable,
}
impl Drop for Tablet {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.ctx);
        }
    }
}
impl Tablet {
    pub unsafe fn new(hwnd: HWND) -> Option<Self> {
        let handle = LoadLibraryExW(
            wide("Wintab32.dll").as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if handle.is_null() {
            return None;
        }
        let dll = Library(handle);
        macro_rules! get {
            ($name:literal,$ty:ty) => {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(GetProcAddress(
                    handle,
                    concat!($name, "\0").as_ptr(),
                )?)
            };
        }
        let info = get!("WTInfoW", Info);
        let open = get!("WTOpenW", Open);
        let packet = get!("WTPacket", Read);
        let get_context = get!("WTGetW", Get);
        let close = get!("WTClose", Close);
        let enable = get!("WTEnable", Enable);
        let overlap = get!("WTOverlap", Enable);
        if info(WTI_DEFSYSCTX, 0, null_mut()) as usize != size_of::<Log>() {
            return None;
        }
        let mut log: Log = std::mem::zeroed();
        if info(WTI_DEFSYSCTX, 0, (&raw mut log).cast()) as usize != size_of::<Log>() {
            return None;
        }
        let name = wide("Irism Pen");
        log.name.fill(0);
        log.name[..name.len()].copy_from_slice(&name);
        log.base = PACKET;
        log.options |= CXO_MESSAGES;
        log.data = REQUEST;
        log.mode = 0;
        log.movement = REQUEST;
        if log.sys_extent.contains(&0) {
            return None;
        }
        log.out_origin[0] = log.sys_origin[0];
        log.out_origin[1] = log.sys_origin[1];
        log.out_extent[0] = log.sys_extent[0];
        log.out_extent[1] = log.sys_extent[1].checked_neg()?;
        // Open disabled and check what the driver actually negotiated before
        // reading any packet via this particular repr(C) layout.
        let ranges = orientation(info, log.device);
        let mut ctx = null_mut();
        let mut tilt_range = None;
        let base = log;
        let mut accepted = None;
        for use_tilt in [true, false] {
            if use_tilt && ranges.is_none() {
                continue;
            }
            let mut candidate = base;
            let request = if use_tilt {
                REQUEST | PK_ORIENTATION
            } else {
                REQUEST
            };
            candidate.data = request;
            candidate.movement = request;
            ctx = open(hwnd, &mut candidate, 0);
            if ctx.is_null() {
                continue;
            }
            if get_context(ctx, &mut candidate) != 0
                && candidate.data == request
                && candidate.mode & request == 0
                && candidate.base == PACKET
                && candidate.options & CXO_MESSAGES != 0
            {
                accepted = Some(candidate);
                if use_tilt {
                    tilt_range = ranges
                }
                break;
            }
            close(ctx);
        }
        let log = accepted?;
        let Some((low, max)) = axis(info, log.device) else {
            close(ctx);
            return None;
        };
        if let Some(raw) = GetProcAddress(handle, c"WTQueueSizeSet".as_ptr().cast()) {
            let resize = std::mem::transmute::<unsafe extern "system" fn() -> isize, SetQueue>(raw);
            if resize(ctx, 128) == 0 && resize(ctx, 32) == 0 {
                close(ctx);
                return None;
            }
        }
        Some(Self {
            _dll: dll,
            ctx,
            low,
            max,
            device: log.device,
            tilt_range,
            mapping: [
                log.out_origin[0],
                log.out_origin[1],
                log.out_extent[0],
                log.out_extent[1],
            ],
            packet,
            close,
            enable,
            overlap,
        })
    }
    pub fn matches(&self, w: usize) -> bool {
        w == self.ctx as usize
    }
    pub unsafe fn active(&self, on: bool) -> bool {
        let ok = (self.enable)(self.ctx, on as i32) != 0;
        if ok && on {
            (self.overlap)(self.ctx, 1);
        }
        ok
    }
    pub unsafe fn read(&self, w: usize, l: isize) -> Option<PacketData> {
        let mut p = Packet::default();
        if l as Context != self.ctx || (self.packet)(self.ctx, w as _, &mut p) == 0 {
            return None;
        }
        let pressure = normal_pressure(self.low, self.max, p.pressure);
        Some((
            POINT { x: p.x, y: p.y },
            pressure,
            p.status & 0x10 != 0,
            tilt(p.orientation, self.tilt_range),
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    // A virtual-device driver reporting the pressure axis on device zero only.
    // Returning the wrong byte count for orientation must force pressure-only.
    unsafe extern "system" fn fake_info(
        category: u32,
        field: u32,
        out: *mut std::ffi::c_void,
    ) -> u32 {
        if field == DVC_ORIENTATION {
            return 32;
        }
        if field != DVC_NPRESSURE || category != WTI_DEVICES {
            return 0;
        }
        if !out.is_null() {
            out.cast::<[i32; 4]>().write([64, 8256, 0, 1]);
        }
        16
    }

    #[test]
    fn virtual_device_falls_back_without_reading_a_short_orientation_record() {
        let (lo, hi) = unsafe { axis(fake_info, u32::MAX) }.unwrap();
        assert_eq!((lo, hi), (64, 8256));
        assert_eq!(normal_pressure(lo, hi, 63), 0.);
        assert_eq!(normal_pressure(lo, hi, 4160), 0.5);
        assert_eq!(normal_pressure(lo, hi, 9999), 1.);
        assert!(unsafe { orientation(fake_info, u32::MAX) }.is_none());
    }

    #[test]
    fn wintab_packet_rejects_foreign_context_and_preserves_inverted_end() {
        unsafe extern "system" fn packet(_: Context, serial: u32, p: *mut Packet) -> i32 {
            if serial == 0 {
                return 0;
            }
            p.write(Packet {
                status: if serial == 2 { 0x10 } else { 0x01 },
                x: -840,
                y: 480,
                pressure: 2048,
                orientation: [2700, -450, 0],
            });
            1
        }
        unsafe extern "system" fn close(_: Context) -> i32 {
            1
        }
        unsafe extern "system" fn enable(_: Context, _: i32) -> i32 {
            1
        }
        // No module is loaded: do not call a real FreeLibrary on the sentinel.
        let ctx: Context = std::ptr::dangling_mut::<u8>().cast();
        let tablet = std::mem::ManuallyDrop::new(Tablet {
            _dll: Library(null_mut()),
            ctx,
            low: 0,
            max: 4096,
            device: 0,
            mapping: [-1920, 0, 1920, -1080],
            tilt_range: Some([3600, 900]),
            packet,
            close,
            enable,
            overlap: enable,
        });
        unsafe {
            assert!(tablet.read(2, 0).is_none());
            assert!(tablet.read(0, ctx as isize).is_none());
            assert!(!tablet.read(1, ctx as isize).unwrap().2);
            let (pt, p, eraser, (x, y)) = tablet.read(2, ctx as isize).unwrap();
            assert_eq!((pt.x, pt.y, p, eraser), (-840, 480, 0.5, true));
            assert!((x + 45.).abs() < 0.01 && y.abs() < 0.01);
        }
    }
    #[test]
    fn context_layout_and_category() {
        assert_eq!(size_of::<Log>(), 212);
        assert_eq!(size_of::<Packet>(), 28);
        assert_eq!(std::mem::offset_of!(Packet, orientation), 16);
        assert_eq!(tilt([10, 20, 30], None), (0., 0.));
        let (x, y) = tilt([900, 450, 0], Some([3600, 900]));
        assert!((x - 45.).abs() < 0.01 && y.abs() < 0.01);
        let (x, y) = tilt([1800, -900, 0], Some([3600, 900]));
        assert!(x.abs() < 0.01 && y.abs() < 0.01);
        assert_eq!(category(u32::MAX), 99);
        assert_eq!(category(0), 100);
        assert_eq!(category(7), 107);
    }
    #[test]
    fn driver_ranges_normalize_without_assuming_8192_levels() {
        for n in [1023, 2047, 8191, 32767] {
            assert_eq!(normal_pressure(0, n, 0), 0.);
            assert_eq!(normal_pressure(0, n, n as u32 + 1), 1.);
            assert!((normal_pressure(0, n, n as u32 / 2) - 0.5).abs() < 0.001);
        }
        assert_eq!(normal_pressure(16, 80, 48), 0.5);
        assert_eq!(normal_pressure(16, 16, 42), 0.);
    }
}
