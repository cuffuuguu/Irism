//! Windows Explorer loads this optional provider through its isolated thumbnail
//! host. It accepts only a read-only stream. It never opens a path or starts Irism.
#![cfg(windows)]
#![allow(unsafe_op_in_unsafe_fn)]
use irism_core::Engine;
use std::{
    ffi::c_void as Void,
    io::{self, Read},
    ptr::{addr_of_mut, null_mut},
    sync::atomic::{AtomicU32, Ordering},
};
use windows_sys::{
    Win32::{Foundation::*, Graphics::Gdi::*},
    core::GUID,
};

type Hr = i32;
type Ptr = *mut Void;
const CLASS: GUID = GUID::from_u128(0x7424411f_b03d_451d_83da_f45ea8fac89a);
const UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const FACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_c000_000000000046);
const INIT: GUID = GUID::from_u128(0xb824b49d_22ac_4161_ac8a_9916e8fa3f7f);
const PROVIDER: GUID = GUID::from_u128(0xe357fccd_a995_4576_b01f_234630154e96);
static ACTIVE: AtomicU32 = AtomicU32::new(0);
unsafe fn is(p: *const GUID, k: GUID) -> bool {
    !p.is_null()
        && (*p).data1 == k.data1
        && (*p).data2 == k.data2
        && (*p).data3 == k.data3
        && (*p).data4 == k.data4
}
#[repr(C)]
struct Unknown {
    query: unsafe extern "system" fn(Ptr, *const GUID, *mut Ptr) -> Hr,
    add: unsafe extern "system" fn(Ptr) -> u32,
    release: unsafe extern "system" fn(Ptr) -> u32,
}
#[repr(C)]
struct ClassVtable {
    base: Unknown,
    create: unsafe extern "system" fn(Ptr, Ptr, *const GUID, *mut Ptr) -> Hr,
    lock: unsafe extern "system" fn(Ptr, i32) -> Hr,
}
#[repr(C)]
struct InitVtable {
    base: Unknown,
    initialize: unsafe extern "system" fn(Ptr, Ptr, u32) -> Hr,
}
#[repr(C)]
struct ProviderVtable {
    base: Unknown,
    thumbnail: unsafe extern "system" fn(Ptr, u32, *mut HBITMAP, *mut i32) -> Hr,
}
// Only the IStream prefix through Seek is needed.
#[repr(C)]
struct StreamVtable {
    base: Unknown,
    read: unsafe extern "system" fn(Ptr, Ptr, u32, *mut u32) -> Hr,
    _write: Ptr,
    seek: unsafe extern "system" fn(Ptr, i64, u32, *mut u64) -> Hr,
}
struct Stream(Ptr);
impl Stream {
    fn vt(&self) -> &StreamVtable {
        unsafe { &**self.0.cast::<*const StreamVtable>() }
    }
    fn seek(&self, whence: u32) -> io::Result<u64> {
        let mut pos = 0;
        if unsafe { (self.vt().seek)(self.0, 0, whence, &mut pos) } < 0 {
            return Err(io::ErrorKind::Unsupported.into());
        }
        Ok(pos)
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            (self.vt().base.release)(self.0);
        }
    }
}
impl Read for &Stream {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        let len = out.len().min(u32::MAX as usize) as u32;
        let hr = unsafe { (self.vt().read)(self.0, out.as_mut_ptr().cast(), len, &mut n) };
        if hr < 0 || n > len {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(n as usize)
    }
}
fn preview(stream: &Stream, edge: u32) -> io::Result<irism_core::PageThumbnail> {
    let length = stream.seek(2)?;
    if !(57..=192 * 1024 * 1024).contains(&length) || stream.seek(0)? != 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut reader = io::BufReader::with_capacity(64 * 1024, stream);
    let mut head = [0u8; 52];
    reader.read_exact(&mut head)?;
    if !matches!(
        &head[..8],
        b"IRSP2\0\r\n" | b"IRSP3\0\r\n" | b"IRSP4\0\r\n" | b"IRSP5\0\r\n" | b"GWHM1\0\r\n"
    ) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if !head.starts_with(b"GWHM1")
        && u32::from_le_bytes(head[48..52].try_into().unwrap()) > 12 * 1024 * 1024
    {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    // This DLL has its own engine and memory budget, independent of the editor.
    irism_core::memory::configure_mib(512);
    let e = Engine::read_native(head.as_slice().chain(reader), length)?;
    let d = e.doc();
    d.page_thumbnail(d.page_index(), edge.clamp(1, 512) as usize)
}

#[repr(C)]
struct Interface<V: 'static> {
    table: &'static V,
    owner: *mut Object,
}
#[repr(C)]
struct Object {
    provider: Interface<ProviderVtable>,
    init: Interface<InitVtable>,
    refs: AtomicU32,
    stream: Option<Stream>,
}
unsafe fn owner(this: Ptr) -> *mut Object {
    // Both interfaces have the same two-pointer layout.
    (*this.cast::<InterfaceHeader>()).object
}
#[repr(C)]
struct InterfaceHeader {
    vtable: Ptr,
    object: *mut Object,
}
unsafe extern "system" fn query(this: Ptr, iid: *const GUID, out: *mut Ptr) -> Hr {
    if out.is_null() {
        return E_POINTER;
    }
    *out = null_mut();
    let obj = owner(this);
    if is(iid, UNKNOWN) || is(iid, PROVIDER) {
        *out = addr_of_mut!((*obj).provider).cast();
    } else if is(iid, INIT) {
        *out = addr_of_mut!((*obj).init).cast();
    } else {
        return E_NOINTERFACE;
    }
    add(this);
    S_OK
}
unsafe extern "system" fn add(this: Ptr) -> u32 {
    (*owner(this)).refs.fetch_add(1, Ordering::Relaxed) + 1
}
unsafe extern "system" fn release(this: Ptr) -> u32 {
    let obj = owner(this);
    let left = (*obj).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        drop(Box::from_raw(obj));
        ACTIVE.fetch_sub(1, Ordering::Release);
    }
    left
}
unsafe extern "system" fn initialize(this: Ptr, stream: Ptr, _: u32) -> Hr {
    if stream.is_null() {
        return E_POINTER;
    }
    let obj = owner(this);
    if (*obj).stream.is_some() {
        return E_UNEXPECTED;
    }
    let s = Stream(stream);
    (s.vt().base.add)(stream);
    (*obj).stream = Some(s);
    S_OK
}
unsafe extern "system" fn thumbnail(
    this: Ptr,
    edge: u32,
    out: *mut HBITMAP,
    alpha: *mut i32,
) -> Hr {
    if out.is_null() || alpha.is_null() {
        return E_POINTER;
    }
    *out = null_mut();
    *alpha = 0;
    if edge == 0 {
        return E_INVALIDARG;
    }
    let Some(stream) = (*owner(this)).stream.as_ref() else {
        return E_UNEXPECTED;
    };
    let Ok(Ok(mut img)) = std::panic::catch_unwind(|| preview(stream, edge)) else {
        return E_FAIL;
    };
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = img.width as i32;
    info.bmiHeader.biHeight = -(img.height as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    for p in img.rgba.chunks_exact_mut(4) {
        p.swap(0, 2);
        p[3] = 255;
    }
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bitmap.is_null() {
        return E_OUTOFMEMORY;
    }
    if bits.is_null() {
        DeleteObject(bitmap);
        return E_FAIL;
    }
    std::ptr::copy_nonoverlapping(img.rgba.as_ptr(), bits.cast(), img.rgba.len());
    *out = bitmap;
    *alpha = 1; // WTSAT_RGB, ownership of the bitmap passes to Windows.
    S_OK
}
static INIT_VT: InitVtable = InitVtable {
    base: Unknown {
        query,
        add,
        release,
    },
    initialize,
};
static PROVIDER_VT: ProviderVtable = ProviderVtable {
    base: Unknown {
        query,
        add,
        release,
    },
    thumbnail,
};
unsafe extern "system" fn create(_: Ptr, outer: Ptr, iid: *const GUID, out: *mut Ptr) -> Hr {
    if out.is_null() {
        return E_POINTER;
    }
    *out = null_mut();
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    let obj = Box::into_raw(Box::new(Object {
        provider: Interface {
            table: &PROVIDER_VT,
            owner: null_mut(),
        },
        init: Interface {
            table: &INIT_VT,
            owner: null_mut(),
        },
        refs: AtomicU32::new(1),
        stream: None,
    }));
    (*obj).provider.owner = obj;
    (*obj).init.owner = obj;
    ACTIVE.fetch_add(1, Ordering::Relaxed);
    let src = addr_of_mut!((*obj).provider).cast();
    let hr = query(src, iid, out);
    release(src);
    hr
}
#[repr(C)]
struct Factory {
    table: &'static ClassVtable,
    refs: AtomicU32,
}
unsafe extern "system" fn factory_query(this: Ptr, iid: *const GUID, out: *mut Ptr) -> Hr {
    if out.is_null() {
        return E_POINTER;
    }
    *out = null_mut();
    if !is(iid, UNKNOWN) && !is(iid, FACTORY) {
        return E_NOINTERFACE;
    }
    *out = this;
    factory_add(this);
    S_OK
}
unsafe extern "system" fn factory_add(this: Ptr) -> u32 {
    (*this.cast::<Factory>())
        .refs
        .fetch_add(1, Ordering::Relaxed)
        + 1
}
unsafe extern "system" fn factory_release(this: Ptr) -> u32 {
    let f = this.cast::<Factory>();
    let left = (*f).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        drop(Box::from_raw(f));
        ACTIVE.fetch_sub(1, Ordering::Release);
    }
    left
}
unsafe extern "system" fn lock(_: Ptr, on: i32) -> Hr {
    if on != 0 {
        ACTIVE.fetch_add(1, Ordering::Relaxed);
    } else {
        ACTIVE.fetch_sub(1, Ordering::Release);
    }
    S_OK
}
static FACTORY_VT: ClassVtable = ClassVtable {
    base: Unknown {
        query: factory_query,
        add: factory_add,
        release: factory_release,
    },
    create,
    lock,
};
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    cls: *const GUID,
    iid: *const GUID,
    out: *mut Ptr,
) -> Hr {
    if out.is_null() {
        return E_POINTER;
    }
    *out = null_mut();
    if !is(cls, CLASS) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    if !is(iid, FACTORY) && !is(iid, UNKNOWN) {
        return E_NOINTERFACE;
    }
    ACTIVE.fetch_add(1, Ordering::Relaxed);
    *out = Box::into_raw(Box::new(Factory {
        table: &FACTORY_VT,
        refs: AtomicU32::new(1),
    }))
    .cast();
    S_OK
}
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> Hr {
    if ACTIVE.load(Ordering::Acquire) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}
