//! Process-wide immutable tables shared by all native workspaces.
use crate::{
    Lang,
    workbench::{adjustments, brush, pose},
};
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
            let value = slot.get_or_init(|| $module::catalog(LANGUAGES[i]));
            unsafe { copy(value.as_bytes(), out, capacity) }
        }
    };
}
mod desk {
    use super::LANGUAGES;
    use crate::{Lang, workbench};
    use serde_json::Value;
    use std::collections::HashMap;

    // Controls are grouped here, so a host can use a native menu, a command
    // search, or a touch sheet without maintaining a separate action table.
    pub fn catalog(lang: Lang) -> String {
        let Some(index) = LANGUAGES.iter().position(|&l| l == lang) else {
            return String::new();
        };
        let Ok(mut desk) = serde_json::from_str::<Value>(&workbench::workflow::catalog(lang))
        else {
            return String::new();
        };
        let Ok(mut groups) = serde_json::from_str::<Vec<Value>>(include_str!(
            "../../../resources/editor-actions.json"
        )) else {
            return String::new();
        };
        let words: HashMap<_, _> = include_str!("../../../resources/lab-ui.tsv")
            .lines()
            .filter_map(|s| Some((s.split('\t').next()?, s.split('\t').nth(index)?)))
            .collect();
        let localize = |text: &mut Value| {
            if let Some(s) = text.as_str().and_then(|s| words.get(s)) {
                *text = Value::String((*s).into());
            }
        };
        for group in &mut groups {
            localize(&mut group["title"]);
            for row in group["items"].as_array_mut().into_iter().flatten() {
                localize(&mut row["title"]);
                for option in row
                    .get_mut("options")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    localize(option);
                }
            }
        }
        desk["actions"] = Value::Array(groups);
        desk.to_string()
    }
}
catalog!(iw_workflow, desk);
catalog!(iw_brush_schema, brush);
catalog!(iw_filter_schema, adjustments);
catalog!(iw_pose_schema, pose);
