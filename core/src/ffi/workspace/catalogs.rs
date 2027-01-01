//! Process-wide immutable tables shared by all native workspaces.
use crate::{Lang, workbench};
use std::sync::OnceLock;
const LANGUAGES: [Lang; 5] = [Lang::Zh, Lang::Ja, Lang::En, Lang::ZhHans, Lang::Ko];
unsafe fn copy(bytes: &[u8], out: *mut u8, capacity: usize) -> usize {
    if out.is_null() {
        return bytes.len();
    }
    if capacity < bytes.len() || bytes.is_empty() {
        return 0;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
        if capacity > bytes.len() {
            *out.add(bytes.len()) = 0
        }
    }
    bytes.len()
}
macro_rules! catalog {
    ($name:ident,$module:ident) => {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $name(lang: u32, out: *mut u8, capacity: usize) -> usize {
            static TABLE: [OnceLock<String>; 5] = [const { OnceLock::new() }; 5];
            let i = lang as usize;
            let Some(slot) = TABLE.get(i) else { return 0 };
            let value = slot.get_or_init(|| workbench::$module::catalog(LANGUAGES[i]));
            unsafe { copy(value.as_bytes(), out, capacity) }
        }
    };
}
catalog!(iw_workflow, workflow);
catalog!(iw_brush_schema, brush);
catalog!(iw_filter_schema, adjustments);
catalog!(iw_pose_schema, pose);
