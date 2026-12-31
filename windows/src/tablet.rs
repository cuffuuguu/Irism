//! WinTab system context. Coordinates follow the driver's configured monitor mapping.
//! Some Wacom drivers expose a virtual multi-tablet device (lcDevice = UINT_MAX).
use super::*;
mod twist;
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
const WTI_INTERFACE: u32 = 1;
const IFC_NDEVICES: u32 = 4;
const WTI_DEFSYSCTX: u32 = 4;
const WTI_DEVICES: u32 = 100;
const DVC_NPRESSURE: u32 = 15;
const DVC_ORIENTATION: u32 = 17;
const PK_ORIENTATION: u32 = 0x1000;
const PK_CURSOR: u32 = 0x0020;
const PK_BUTTONS: u32 = 0x0040;
const PK_STATUS: u32 = 0x0002;
const TPS_PROXIMITY: u32 = 0x0001;
const TPS_QUEUE_ERR: u32 = 0x0002;
const TPS_INVERT: u32 = 0x0010;
const PK_X: u32 = 0x0080;
const PK_Y: u32 = 0x0100;
const PK_NORMAL_PRESSURE: u32 = 0x0400;
const REQUEST: u32 = PK_STATUS | PK_X | PK_Y | PK_NORMAL_PRESSURE;
const CXO_MESSAGES: u32 = 4;
pub type PacketData = (POINT, f32, bool, (f32, f32));
pub(super) struct Reading {
    pub buttons:u32,
    pub data: PacketData,
    pub twist: Option<f32>,
    pub out_of_range: bool,
    pub overflow: bool,
}

// ORIENTATION uses clockwise azimuth and a signed altitude. Keep the
// pressure-only packet as the first 16 bytes for legacy driver fallback.
fn tilt(angles: [i32; 3], ranges: Option<[i32; 2]>) -> (f32, f32) {
    let Some([az, alt]) = ranges else {
        return (0., 0.);
    };
    if az <= 0 || alt <= 0 {
        return (0., 0.);
    }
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
    if max <= low || pressure == 0 {
        return 0.;
    }
    // Subtract before converting to floats. Adjacent large i32 endpoints
    // can round to the same float, which would yield a NaN.
    let span = i64::from(max) - i64::from(low);
    (i64::from(pressure) - i64::from(low)).clamp(0, span) as f32 / span as f32
}

// WinTab absolute output is measured in device pixels. Preserve the
// configured origin and X direction; flip Y once for the window coordinate
// system. In particular, the monitor left of the primary starts below zero.
fn map_to_screen(log: &mut Log) -> Result<(), String> {
    if log.sys_extent.iter().any(|&n| n == 0 || n == i32::MIN) {
        return Err(format!("stage=screen-mapping extent={:?}", log.sys_extent));
    }
    log.out_origin[..2].copy_from_slice(&log.sys_origin);
    log.out_extent[0] = log.sys_extent[0];
    log.out_extent[1] = -log.sys_extent[1];
    Ok(())
}

impl Packet {

    fn reading(self, low: i32, high: i32, ranges: Option<[i32; 2]>) -> Reading {
        // Out-of-range packets may repeat the last nonzero pressure.
        let out_of_range = self.status & TPS_PROXIMITY != 0;
        let pressure = if out_of_range {
            0.
        } else {
            normal_pressure(low, high, self.pressure)
        };
        Reading {
            buttons:0,
            twist: None,
            data: (
                POINT {
                    x: self.x,
                    y: self.y,
                },
                pressure,
                self.status & TPS_INVERT != 0,
                tilt(self.orientation, ranges),
            ),
            out_of_range,
            overflow: self.status & TPS_QUEUE_ERR != 0,
        }
    }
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
type Read = unsafe extern "system" fn(Context, u32, *mut std::ffi::c_void) -> i32;
type Close = unsafe extern "system" fn(Context) -> i32;
type Enable = unsafe extern "system" fn(Context, i32) -> i32;
pub const PACKET: u32 = 0x7e00;
pub const PROXIMITY: u32 = PACKET + 5;
pub const INFO_CHANGE: u32 = PACKET + 6;

unsafe fn device_count(info: Info) -> Option<u32> {
    let mut count = 0u32;
    let size = size_of::<u32>() as u32;
    (info(WTI_INTERFACE, IFC_NDEVICES, null_mut()) == size
        && info(WTI_INTERFACE, IFC_NDEVICES, (&raw mut count).cast()) == size)
        .then_some(count)
}

unsafe fn system_context(info: Info) -> Result<Log, String> {
    let count = device_count(info);
    if count == Some(0) {
        return Err("stage=devices IFC_NDEVICES=0".into());
    }
    let expected = size_of::<Log>() as u32;
    let size = info(WTI_DEFSYSCTX, 0, null_mut());
    if size != expected {
        return Err(format!(
            "stage=default-context bytes={size} expected={expected} devices={count:?} driver_bytes={}",
            info(0, 0, null_mut())
        ));
    }
    let mut log: Log = std::mem::zeroed();
    let read = info(WTI_DEFSYSCTX, 0, (&raw mut log).cast());
    if read != expected {
        return Err(format!(
            "stage=read-context bytes={read} expected={expected}"
        ));
    }
    Ok(log)
}

unsafe fn configure_queue(resize: SetQueue, ctx: Context) -> bool {
    // A failed WTQueueSizeSet discards the previous queue. Drivers with
    // small queues should still be usable, including after a reconnect.
    for size in [128, 64, 32, 16, 8, 4, 2, 1] {
        if resize(ctx, size) != 0 {
            return true;
        }
    }
    false
}

pub(super) unsafe fn diagnostics(hwnd: HWND) -> String {
    match Tablet::open(hwnd) {
        Err(reason) => format!("WinTab unavailable {reason}"),
        Ok(tab) => {
            let enabled = tab.active(true);
            let stage = if enabled { "ready" } else { "WTEnable" };
            format!(
                "WinTab={enabled} device={} axis={}..{} XY={:?} tilt={:?} stage={stage} pressure_samples=not_tested twist_axis={} twist_samples=not_tested",
                tab.device,
                tab.low,
                tab.max,
                tab.mapping,
                tab.tilt_range,
                tab.twist.is_some()
            )
        }
    }
}
struct Library(HMODULE);
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}
pub struct Tablet {
    pub(super) profile_key: Option<String>,
    cursor:Option<CursorReader>,
    _dll: Library,
    ctx: Context,
    pub low: i32,
    pub max: i32,
    pub device: u32,
    pub mapping: [i32; 4],
    pub tilt_range: Option<[i32; 2]>,
    twist: Option<twist::Decoder>,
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
        Self::open(hwnd).ok()
    }
    unsafe fn open(hwnd: HWND) -> Result<Self, String> {
        let handle = LoadLibraryExW(
            wide("Wintab32.dll").as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if handle.is_null() {
            return Err(format!(
                "stage=load-Wintab32.dll error={}",
                std::io::Error::last_os_error()
            ));
        }
        let dll = Library(handle);
        macro_rules! get {
            ($name:literal,$ty:ty) => {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(
                    GetProcAddress(handle, concat!($name, "\0").as_ptr())
                        .ok_or_else(|| concat!("stage=missing-export symbol=", $name).to_owned())?,
                )
            };
        }
        let info = get!("WTInfoW", Info);
        let open = get!("WTOpenW", Open);
        let packet = get!("WTPacket", Read);
        let get_context = get!("WTGetW", Get);
        let close = get!("WTClose", Close);
        let enable = get!("WTEnable", Enable);
        let overlap = get!("WTOverlap", Enable);
        let mut log = system_context(info)?;
        let name = wide("Irism Pen");
        log.name.fill(0);
        log.name[..name.len()].copy_from_slice(&name);
        log.base = PACKET;
        log.options |= CXO_MESSAGES;
        log.data = REQUEST;
        log.mode = 0;
        log.movement = REQUEST;
        map_to_screen(&mut log)?;
        // Open disabled and check what the driver actually negotiated before
        // reading any packet via this particular repr(C) layout.
        let ranges = orientation(info, log.device);
        let mut twist = twist::Decoder::new(info, log.device);
        let mut ctx = null_mut();
        let mut tilt_range = None;
        let base = log;
        let mut accepted = None;
        let mut failure = format!("stage=WTOpenW device={}", base.device);
        // Cursor identity also describes the inverted end of a non-rotating pen.
        // Negotiate exact packet layouts. Old drivers may decline the extra fields.
        for extras in [PK_ORIENTATION|PK_CURSOR|PK_BUTTONS,PK_ORIENTATION|PK_CURSOR,PK_ORIENTATION,PK_CURSOR|PK_BUTTONS,PK_CURSOR,0] {
            if extras & PK_ORIENTATION != 0 && ranges.is_none() && twist.is_none()
            {
                continue;
            }
            let mut candidate = base;
            let request = REQUEST | extras;
            candidate.data = request;
            candidate.movement = request;
            if extras & PK_BUTTONS != 0 {
                // Ask for press and release packets even while hovering still.
                candidate.down |= 0xff;
                candidate.up |= 0xff;
            }
            ctx = open(hwnd, &mut candidate, 0);
            if ctx.is_null() {
                continue;
            }
            let read = get_context(ctx, &mut candidate);
            if read != 0
                && candidate.data == request
                && candidate.mode & request == 0
                && (extras & PK_CURSOR == 0 || candidate.device == base.device)
                && candidate.base == PACKET
                && candidate.options & CXO_MESSAGES != 0
            {
                accepted = Some(candidate);
                if extras & PK_ORIENTATION != 0 {
                    tilt_range = ranges
                }
                if extras & PK_CURSOR == 0 {
                    twist = None;
                }
                break;
            }
            failure = format!(
                "stage=negotiate WTGetW={read} request={request:#x} data={:#x} mode={:#x} base={:#x} options={:#x}",
                candidate.data, candidate.mode, candidate.base, candidate.options
            );
            close(ctx);
        }
        let log = accepted.ok_or(failure)?;
        let Some((low, max)) = axis(info, log.device) else {
            close(ctx);
            return Err(format!(
                "stage=pressure-axis device={} DVC_NPRESSURE unavailable or invalid",
                log.device
            ));
        };
        if let Some(raw) = GetProcAddress(handle, c"WTQueueSizeSet".as_ptr().cast()) {
            let resize = std::mem::transmute::<unsafe extern "system" fn() -> isize, SetQueue>(raw);
            if !configure_queue(resize, ctx) {
                close(ctx);
                return Err("stage=WTQueueSizeSet".into());
            }
        }
        Ok(Self {
            profile_key: crate::pen_identity::wintab(info, log.device),
            cursor:(log.data&PK_CURSOR!=0).then(||CursorReader{info,buttons:log.data&PK_BUTTONS!=0,orientation:log.data&PK_ORIENTATION!=0,last:Default::default()}),
            _dll: dll,
            ctx,
            low,
            max,
            device: log.device,
            tilt_range,
            twist,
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
        self.reset_cursor();
        let ok = (self.enable)(self.ctx, on as i32) != 0;
        if ok && on {
            (self.overlap)(self.ctx, 1);
        }
        ok
    }
    pub(super) fn reset_cursor(&self) {
        if let Some(reader)=&self.cursor{reader.last.set(None);}
        if let Some(decoder) = &self.twist {
            decoder.reset();
        }
    }
    pub unsafe fn read(&self, w: usize, l: isize) -> Option<PacketData> {
        self.read_status(w, l).map(|reading| reading.data)
    }
    pub(super) unsafe fn read_status(&self, w: usize, l: isize) -> Option<Reading> {
        if l as Context != self.ctx {
            return None;
        }
        if let Some(reader) = &self.cursor {
            let mut raw=[0u32;9];
            if (self.packet)(self.ctx,w as u32,raw.as_mut_ptr().cast())==0{return None;}
            let mut v=reader.decode(raw,self.low,self.max,self.tilt_range);
            if let Some(decoder)=&self.twist && reader.orientation && !v.out_of_range {
                v.twist=decoder.angle(raw[1],raw[7+reader.buttons as usize] as i32);
            }
            return Some(v);
        }
        let mut p = Packet::default();
        if (self.packet)(self.ctx, w as _, (&raw mut p).cast()) == 0 {
            return None;
        }
        Some(p.reading(self.low, self.max, self.tilt_range))
    }
}
struct CursorReader{
    info:Info,
    buttons:bool,
    orientation:bool,
    last:std::cell::Cell<Option<(u32,bool)>>,
}
impl CursorReader{
    unsafe fn inverted(&self,cursor:u32)->bool{
        if let Some((id,value))=self.last.get() && id==cursor{return value;}
        let Some(category)=200u32.checked_add(cursor) else{return false};
        let mut flags=0u32;
        // WTI_CURSORS + pkCursor, CSR_CAPABILITIES, CRC_INVERT.
        let inverted=(self.info)(category,19,null_mut())==4 &&
            (self.info)(category,19,(&raw mut flags).cast())==4 && flags&0x4!=0;
        self.last.set(Some((cursor,inverted)));inverted
    }
    unsafe fn decode(&self,p:[u32;9],low:i32,high:i32,tilt:Option<[i32;2]>)->Reading{
        let i=2+self.buttons as usize;
        let status=p[0]|if self.inverted(p[1]){TPS_INVERT}else{0};
        let mut r=Packet{status,x:p[i] as i32,y:p[i+1] as i32,pressure:p[i+2],
            orientation:std::array::from_fn(|j|p[i+3+j]as i32)}.reading(low,high,if self.orientation{tilt}else{None});
        if self.buttons&&!r.out_of_range {r.buttons=p[2];}
        if r.out_of_range{self.last.set(None);}
        r
    }
}
