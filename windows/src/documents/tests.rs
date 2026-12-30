use super::*;
use std::time::Duration;
use strip::TabButton;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("irism-document-test-{}", blank().doc().id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn app(&self) -> App {
        let mut a = App::init(self.0.clone());
        a.work.install(Engine::new(36, 24, 1).unwrap());
        a.screen.resize(36 * 24 * 4, 255);
        a
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        for entry in fs::read_dir(&self.0).unwrap().flatten() {
            let _ = fs::remove_file(entry.path());
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn second(a: &mut App) {
    a.add_document(Engine::new(44, 26, 1).unwrap(), None, None, true)
        .unwrap();
}

#[test]
fn clipboard_crops_to_selection_and_preserves_two_independent_histories_and_views() {
    let dir = Fixture::new();
    let mut a = dir.app();
    let first = a.work.doc().id();
    let colour = [218, 193, 18, 172];
    assert!(a.work.e.fill(colour));
    assert!(
        a.work
            .e
            .select_rect([2, 3, 21, 18], false, Combine::Replace)
    );
    assert!(a.work.action("copy", "").unwrap());
    a.zoom = 2.25;
    a.pan = (-48, 5);
    a.work.mirror_x = true;
    a.work.angle = -32.;
    a.work.preview = Preview::Greyscale;
    a.work.checkers = true;
    let clipboard = a.work.clip.clone().unwrap();
    unsafe { a.invoke(null_mut(), "file.clipboard") };
    assert_eq!(a.tab_count(), 2);
    assert_ne!(a.work.doc().id(), first);
    assert_eq!((a.work.doc().width(), a.work.doc().height()), (19, 15));
    assert_eq!(a.work.doc().pixel(0, 0, 0), colour);
    assert_eq!(&a.work.doc().rgba(false), clipboard.rgba.as_ref());
    assert_eq!(a.manual, None); // Imported version zero must still prompt on close.
    assert_eq!(a.zoom, 0.); // A new tab starts in fit-to-window mode.
    let (x, y, w, h) = a.frame();
    assert!(
        w > 0
            && h > 0
            && x >= a.left()
            && y >= a.top()
            && x + w <= a.right()
            && y + h <= a.bottom()
    );
    assert!((w as f32 / h as f32 - 19. / 15.).abs() < 0.012);
    assert!(a.work.e.selection().is_none());
    assert!(!a.work.e.can_undo());
    a.work.brush.rgb = [0, 20, 90];
    a.zoom = 4.;
    a.pan = (22, 99);
    assert!(a.work.e.rename("second"));
    unsafe { a.invoke(null_mut(), "tab.next") };
    assert_eq!(a.work.doc().id(), first);
    assert_eq!(a.zoom, 2.25);
    assert_eq!(a.pan, (-48, 5));
    assert!(a.work.mirror_x && a.work.checkers);
    assert_eq!(a.work.angle, -32.);
    assert_eq!(a.work.preview, Preview::Greyscale);
    assert_eq!(a.work.e.selection().unwrap().bounds(), [2, 3, 21, 18]);
    assert_eq!(a.work.brush.rgb, [0, 20, 90]);
    assert_eq!(a.work.clip.as_ref().unwrap().w, 19);
    assert!(a.work.e.undo());
    assert_eq!(a.work.doc().tile_count(), 0);
    unsafe { a.invoke(null_mut(), "tab.previous") };
    assert_eq!(a.zoom, 4.);
    assert_eq!(a.pan, (22, 99));
    assert_eq!(a.work.doc().current().name, "second");
    assert!(a.work.e.undo());
    assert_eq!(a.work.doc().pixel(0, 0, 0), colour);
    assert!(a.flush());
}

#[test]
fn autosaves_remain_bound_to_their_engine_when_switching_and_after_restart() {
    let dir = Fixture::new();
    let mut a = dir.app();
    let original = dir.0.join("畫稿.irsp");
    assert!(a.work.e.fill([11, 22, 33, 255]));
    a.save_native(&original).unwrap();
    assert!(a.work.e.rename("before worker"));
    a.checkpoint.changed = Instant::now() - Duration::from_secs(2);
    a.tick();
    assert!(a.checkpoint.worker.is_some());
    assert!(a.work.e.rename("after worker"));
    a.zoom = 2.75;
    a.pan = (18, -9);
    let first = a.session.clone();
    second(&mut a);
    let other = a.session.clone();
    assert_ne!(first, other);
    assert!(a.work.e.fill([91, 28, 63, 255]));
    assert!(a.work.e.add_page(true));
    assert!(a.work.e.rename("other canvas"));
    assert!(a.work.e.switch_page(0));
    assert!(a.flush());
    let saved = Engine::open(&first).unwrap();
    assert_eq!(saved.doc().current().name, "after worker");
    assert_eq!(Engine::open(&other).unwrap().doc().page_count(), 2);
    drop(a);
    let mut a = App::init(dir.0.clone());
    assert_eq!(a.tab_count(), 2);
    assert_eq!(a.session, other);
    assert_eq!(a.work.doc().page_index(), 0);
    assert!(a.work.e.switch_page(1));
    assert_eq!(a.work.doc().current().name, "other canvas");
    a.activate(0);
    assert_eq!(a.zoom, 2.75);
    assert_eq!(a.pan, (18, -9));
    assert_eq!(a.origin.as_ref().unwrap().0, original);
    assert!(a.tab_info(0).1);
    let mut remote = Engine::open(&original).unwrap();
    assert!(remote.rename("other editor"));
    remote.doc().save(&original).unwrap();
    let out = a.save_native(&original).unwrap();
    assert!(out.conflict);
    assert_ne!(out.path, original);
    assert_eq!(
        Engine::open(&original).unwrap().doc().current().name,
        "other editor"
    );
    assert_eq!(
        Engine::open(&out.path).unwrap().doc().current().name,
        "after worker"
    );
}

#[test]
fn duplicate_open_focuses_existing_tab_and_protects_other_origins_and_slots() {
    let dir = Fixture::new();
    let mut a = dir.app();
    let first = dir.0.join("native.irsp");
    a.save_native(&first).unwrap();
    assert!(a.work.e.rename("keep this edit"));
    let prior = a.session.clone();
    second(&mut a);
    let second = a.session.clone();
    assert!(a.save_native(&first).is_err());
    assert!(a.save_native(&prior).is_err());
    assert!(a.save_native(&second).is_err());
    unsafe {
        a.open_or_create(null_mut(), "file.open", Some(first.clone()))
            .unwrap()
    };
    assert_eq!(a.tab_count(), 2);
    assert_eq!(a.session, prior);
    assert_eq!(a.work.doc().current().name, "keep this edit");
    assert_eq!(a.documents.recent, [first]);
}

#[test]
fn reverting_keeps_current_edits_undoable_and_recovery_copies_detached() {
    let dir = Fixture::new();
    let mut a = dir.app();
    let original = dir.0.join("sketch.irsp");
    assert!(a.work.e.rename("original"));
    a.save_native(&original).unwrap();
    assert!(a.work.e.rename("latest"));
    a.save_native(&original).unwrap();
    assert!(a.work.e.add_page(false));
    assert!(a.work.e.rename("work in progress"));
    a.work.e.select_all();
    a.revert_saved().unwrap();
    assert_eq!(a.work.doc().current().name, "latest");
    assert!(!a.tab_info(0).1);
    assert!(a.work.e.selection().is_none());
    assert!(a.work.e.undo());
    assert_eq!(a.work.doc().current().name, "work in progress");
    assert!(a.work.e.selection().is_some());
    assert!(a.work.e.redo());
    a.open_recovery("recovery.previous").unwrap();
    assert_eq!(a.work.doc().current().name, "work in progress");
    assert!(a.origin.is_none() && a.manual.is_none());
    a.activate(0);
    a.open_recovery("recovery.saved").unwrap();
    assert_eq!(a.work.doc().current().name, "original");
    assert!(a.origin.is_none() && a.manual.is_none());
    assert_eq!(
        Engine::open(&original).unwrap().doc().current().name,
        "latest"
    );
}

#[test]
fn close_removes_only_the_chosen_slot_and_a_cancelled_write_rolls_back() {
    let dir = Fixture::new();
    let mut a = dir.app();
    let first = a.session.clone();
    assert!(a.work.e.rename("keep me"));
    assert!(a.flush());
    second(&mut a);
    let discarded = a.session.clone();
    second(&mut a);
    let last = a.session.clone();
    a.activate(1);
    let index = dir.0.join("tabs-v1.json");
    fs::remove_file(&index).unwrap();
    fs::create_dir(&index).unwrap();
    assert!(a.close_confirmed().is_err());
    assert_eq!(a.tab_count(), 3);
    assert_eq!(a.session, discarded);
    assert!(discarded.is_file());
    fs::remove_dir(index).unwrap();
    unsafe { a.invoke(null_mut(), "file.close") };
    assert_eq!(a.tab_count(), 2);
    assert_eq!(a.session, last);
    assert!(!discarded.exists());
    assert!(first.is_file());
    assert!(a.flush());
    drop(a);
    let mut a = App::init(dir.0.clone());
    assert_eq!(a.tab_count(), 2);
    assert_eq!(a.session, last);
    a.close_confirmed().unwrap();
    assert_eq!(a.work.doc().current().name, "keep me");
    a.close_confirmed().unwrap();
    assert!(a.home.active);
    assert_eq!(a.tab_count(), 0);
    assert_eq!(a.work.doc().tile_count(), 0);
    assert!(a.flush());
    assert!(!a.session.exists());
    let mut next=App::init(dir.0.clone());
    next.prepare_launch();
    assert!(next.home.active);
    assert_eq!(next.tab_count(),0);
}

#[test]
fn home_never_autosaves_an_empty_tab_and_never_hides_a_recovered_work() {
    let dir=Fixture::new();
    let mut app=App::init_workspace(dir.0.clone(),Engine::new(1,1,1).unwrap());
    app.prepare_launch();
    assert!(app.home.active);
    assert!(app.screen.is_empty());
    assert_eq!(app.tab_count(),0);
    assert!(app.flush());
    assert!(!app.session.exists());
    assert!(!app.tick_documents());
    let path=dir.0.join("first.irsp");
    Engine::new(95,75,1).unwrap().doc().save(&path).unwrap();
    unsafe { app.open_or_create(null_mut(),"file.open",Some(path.clone())).unwrap(); }
    assert!(!app.home.active);
    assert_eq!(app.tab_count(),1);
    assert_eq!(app.documents.recent,[path]);
    assert_eq!(app.screen.len(),95*75*4);
    assert!(app.work.e.fill([5,6,7,255]));
    assert!(app.flush());
    drop(app);
    let mut app=App::init_workspace(dir.0.clone(),Engine::new(1,1,1).unwrap());
    app.prepare_launch();
    assert!(!app.home.active);
    assert_eq!(app.tab_count(),1);
    assert_eq!(app.work.doc().pixel(0,0,0),[5,6,7,255]);
    app.close_confirmed().unwrap();
    assert!(app.home.active);
    app.add_document(Engine::new(215,215,1).unwrap(),None,None,true).unwrap();
    assert_eq!(app.tab_count(),1);
    assert_eq!(app.documents.active,0);
    assert_eq!(app.work.doc().width(),215);
}

#[test]
fn legacy_session_and_damaged_index_recover_without_overwriting_a_broken_primary() {
    let dir = Fixture::new();
    let old = dir.0.join("session.irsp");
    let mut e = Engine::new(18, 21, 1).unwrap();
    assert!(e.rename("previous"));
    e.doc().save(&old).unwrap();
    assert!(e.rename("newer"));
    e.doc().save(&old).unwrap();
    fs::write(&old, b"corrupt").unwrap();
    let mut a = App::init(dir.0.clone());
    assert_eq!(a.work.doc().current().name, "previous");
    assert!(a.origin.is_none() && a.manual.is_none());
    assert_eq!(fs::read(&old).unwrap(), b"corrupt");
    second(&mut a);
    assert!(a.work.e.rename("independent"));
    assert!(a.flush());
    drop(a);
    fs::write(dir.0.join("tabs-v1.json"), b"invalid").unwrap();
    let mut recovered = App::init(dir.0.clone());
    assert_eq!(recovered.tab_count(), 2);
    assert_eq!(recovered.work.doc().current().name, "previous");
    recovered.activate(1);
    assert_eq!(recovered.work.doc().current().name, "independent");
}

#[test]
fn recent_files_are_bounded_local_clearable_and_reopening_a_missing_file_is_safe() {
    let dir = Fixture::new();
    let mut a = dir.app();
    for i in 0..15 {
        a.note_recent(&dir.0.join(format!("檔案 & {i}.irsp")));
    }
    let last = dir.0.join("檔案 & 14.irsp");
    a.note_recent(&last);
    a.note_recent(&a.session.clone());
    a.note_recent(Path::new(r"\\server\share\never-open.irsp"));
    a.note_recent(Path::new(r"\\.\PhysicalDrive0"));
    assert_eq!(a.documents.recent.len(), 12);
    assert_eq!(a.documents.recent[0], last);
    assert_eq!(
        a.document_menu("recent").unwrap().items[0].key,
        "recent.open.0"
    );
    assert!(a.flush());
    drop(a);
    let mut a = App::init(dir.0.clone());
    let id = a.work.doc().id();
    assert_eq!(a.documents.recent.len(), 12);
    assert!(unsafe { a.document_action(null_mut(), "recent.open.0") }.is_err());
    assert_eq!(a.work.doc().id(), id);
    unsafe { a.document_action(null_mut(), "recent.clear").unwrap() };
    assert!(App::init(dir.0.clone()).documents.recent.is_empty());
    assert_eq!(fs::read(dir.0.join("recent-files-v1.json")).unwrap(), b"[]");
}

#[test]
fn parked_canvas_autosaves_without_switching_back_or_flushing_the_front_tab() {
    let dir = Fixture::new();
    let mut a = dir.app();
    assert!(a.flush());
    assert!(a.work.e.rename("parked changes"));
    second(&mut a);
    assert!(a.work.e.rename("front changes"));
    a.tick();
    let inactive = &mut a.documents.parked[0];
    assert!(inactive.checkpoint.worker.is_some());
    assert_eq!(inactive.checkpoint.poll(true), Some(true));
    assert_eq!(
        Engine::open(&inactive.session)
            .unwrap()
            .doc()
            .current()
            .name,
        "parked changes"
    );
    assert_eq!(a.work.doc().current().name, "front changes");
    assert!(a.flush());
}

#[test]
fn a_corrupt_slot_does_not_hide_the_other_tabs_or_get_reused() {
    let dir = Fixture::new();
    let mut a = dir.app();
    let damaged = a.session.clone();
    second(&mut a);
    let healthy = a.session.clone();
    assert!(a.work.e.rename("healthy"));
    assert!(a.flush());
    drop(a);
    fs::write(&damaged, b"broken").unwrap();
    let mut a = App::init(dir.0.clone());
    assert_eq!(a.tab_count(), 1);
    assert_eq!(a.session, healthy);
    assert_eq!(a.work.doc().current().name, "healthy");
    second(&mut a);
    assert!(a.flush());
    assert_eq!(fs::read(damaged).unwrap(), b"broken");
}

#[test]
fn reopening_recent_after_close_uses_native_source_and_refreshes_pixels_at_equal_dimensions() {
    let dir = Fixture::new();
    let mut a = dir.app();
    let native = dir.0.join("drawing.irsp");
    assert!(a.work.e.fill([10, 20, 30, 255]));
    a.save_native(&native).unwrap();
    a.add_document(Engine::new(36, 24, 1).unwrap(), None, None, true)
        .unwrap();
    assert!(a.work.e.fill([60, 70, 80, 255]));
    a.work.render(&mut a.screen, false).unwrap();
    assert_eq!(a.screen[..4], [60, 70, 80, 255]);
    a.activate(0);
    a.work.render(&mut a.screen, false).unwrap();
    assert_eq!(a.screen[..4], [10, 20, 30, 255]);
    a.close_confirmed().unwrap();
    a.work.render(&mut a.screen, false).unwrap();
    assert_eq!(a.screen[..4], [60, 70, 80, 255]);
    unsafe {
        a.document_action(null_mut(), "recent.open.0").unwrap();
    }
    assert_eq!(a.tab_count(), 2);
    assert_eq!(a.origin.as_ref().unwrap().0, native);
    assert_eq!(a.work.doc().pixel(0, 0, 0), [10, 20, 30, 255]);
}

#[test]
fn tabs_remain_reachable_in_both_themes_with_overflow_and_hidden_in_focus_mode() {
    let dir = Fixture::new();
    let mut a = dir.app();
    for _ in 0..7 {
        second(&mut a);
    }
    a.w = 880;
    for painter in [true, false] {
        a.work.prefs.painter = painter;
        a.activate(4);
        let y = a.top() - 7;
        let buttons: Vec<_> = (a.left()..a.right())
            .filter_map(|x| a.document_hit(x, y).map(|(_, b)| (x, b)))
            .collect();
        assert!(buttons.iter().any(|(_, b)| *b == TabButton::Select(4)));
        assert!(buttons.iter().any(|(_, b)| *b == TabButton::Close(4)));
        assert!(buttons.iter().any(|(_, b)| *b == TabButton::List));
        let (x, index) = buttons
            .iter()
            .find_map(|&(x, b)| match b {
                TabButton::Select(i) if i != 4 => Some((x, i)),
                _ => None,
            })
            .unwrap();
        unsafe { a.down(null_mut(), x as f32, y as f32, 1., false, Source::Mouse) };
        assert_eq!(a.documents.active, index);
        assert_eq!(a.document_menu("documents").unwrap().items.len(), 8);
        a.focus = true;
        assert!(a.document_hit(x, y).is_none());
        a.focus = false;
    }
}
