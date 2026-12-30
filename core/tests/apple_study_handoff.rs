//! Test the exact opaque C boundary used by UIKit, without relying on real artwork.
use irism_core::{reference::*, *};
use std::ffi::{CString, c_char, c_void};
unsafe extern "C" {
    fn gw_open(path: *const c_char, recover: bool) -> *mut c_void;
    fn gw_info(p: *const c_void, property: u32) -> usize;
    fn gw_begin(
        p: *mut c_void,
        x: f32,
        y: f32,
        pressure: f32,
        tip: u32,
        diameter: f32,
        rgb: u32,
        opacity: u8,
    ) -> bool;
    fn gw_move(p: *mut c_void, x: f32, y: f32, pressure: f32);
    fn gw_action(p: *mut c_void, action: u32, arg: usize) -> bool;
    fn gw_snapshot(p: *const c_void) -> *mut c_void;
    fn gw_write_and_release(p: *mut c_void, path: *const c_char, png: bool) -> bool;
    fn gw_drop(p: *mut c_void);
}
#[test]
fn desktop_scene_and_four_value_guides_survive_tablet_stroke() {
    let mut e = Engine::new(336, 432, 1).unwrap();
    e.init_workflow(WorkflowKind::Illustration);
    let mut s = interpret_scene("兩個人坐著，右邊的人用左手比耶")
        .unwrap()
        .scenes
        .remove(0);
    s.begin_character_study();
    s.fit_new_study([336, 432]);
    s.figures[0].limb_locks = [true, false, false, true];
    let id = e.add_scene("3D 構圖", s, 170).unwrap();
    let sheet = ValueSheet::compositions(e.doc(), id, &[], true).unwrap();
    assert!(e.add_value_study(&sheet, 3, true, "明暗"));
    assert!(e.add_layer("試畫"));
    let first = e.doc().active();
    let count = e.doc().layer_count();
    let path = std::env::temp_dir().join(format!("irism-apple-{}-測試", e.doc().id()));
    std::fs::create_dir(&path).unwrap();
    let src = path.join("構圖.irsp");
    let dst = path.join("戻り.irsp");
    e.doc().save(&src).unwrap();
    if let Some(folder) = std::env::var_os("IRISM_GENERATE_HANDOFF") {
        let folder = std::path::Path::new(&folder);
        std::fs::create_dir_all(folder).unwrap();
        e.doc().save(&folder.join("four-studies.irsp")).unwrap();
    }
    let name = |file: &std::path::Path| CString::new(file.to_str().unwrap()).unwrap();
    unsafe {
        let p = gw_open(name(&src).as_ptr(), false);
        assert!(!p.is_null());
        assert_eq!(gw_info(p, 2), count);
        assert_eq!(gw_info(p, 3), first);
        assert!(gw_begin(p, 15., 15., 0.2, 0, 16., 0x137560, 255));
        assert!(gw_snapshot(p).is_null());
        for j in 1..=80 {
            gw_move(p, 15. + j as f32, 15., 0.2 + j as f32 * 0.01);
        }
        assert!(gw_action(p, 0, 0));
        assert!(gw_action(p, 2, 0));
        assert!(gw_action(p, 3, 0));
        let snap = gw_snapshot(p);
        assert!(!snap.is_null());
        gw_drop(p);
        assert!(gw_write_and_release(snap, name(&dst).as_ptr(), false));
    }
    let received = Engine::open(&dst).unwrap();
    let d = received.doc();
    assert_eq!(d.scene(id), e.doc().scene(id));
    assert_eq!(d.layer_count(), count);
    assert_eq!(d.workflow(), WorkflowKind::Illustration);
    assert_eq!(
        (0..count)
            .filter(|&i| d.info(i).unwrap().role == Role::Guide)
            .count(),
        4
    );
    for i in 0..count {
        assert_eq!(d.visible(i), e.doc().visible(i));
        if i == first {
            assert!(d.layer_rgba(i) != e.doc().layer_rgba(i));
        } else {
            assert!(d.layer_rgba(i) == e.doc().layer_rgba(i));
        }
    }
    std::fs::remove_file(src).unwrap();
    std::fs::remove_file(dst).unwrap();
    std::fs::remove_dir(path).unwrap();
}
