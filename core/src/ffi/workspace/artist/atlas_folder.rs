use super::*;
use std::fs;
fn acceptable(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| {
        #[cfg(windows)]
        if {
            use std::os::windows::fs::MetadataExt;
            m.file_attributes() & 0x400 != 0
        } {
            return false;
        }
        !m.is_symlink() && (m.is_file() || m.is_dir())
    })
}
pub(super) fn atlas(path: &Path) -> bool {
    if !path.is_absolute() || !acceptable(path) || !path.is_dir() {
        return false;
    }
    for i in 0..reference::Pose::ALL.len() {
        if !acceptable(&path.join(format!("pose-{i:02}.irsa"))) {
            return false;
        }
        let light = path.join(format!("light-{i:02}.irsl"));
        if light.exists() && !acceptable(&light) {
            return false;
        }
    }
    let Ok(library) = reference::atlas::Catalog::open(path) else {
        return false;
    };
    reference::atlas::activate(Some(library));
    true
}
