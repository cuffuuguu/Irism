use super::*;

unsafe fn fixture() -> (App, u32) {
    let mut a = App::init(std::env::temp_dir().join(format!("irism-limbs-{}", blank().doc().id())));
    a.work.install(Engine::new(108, 96, 1).unwrap());
    let scene = Scene::default();
    let id = a.work.e.add_scene("Figure", scene, 128).unwrap();
    // Only a hidden client rectangle, no desktop captures or artwork.
    let h = CreateWindowExW(
        0,
        wide("STATIC").as_ptr(),
        wide("limb fixture").as_ptr(),
        WS_POPUP,
        0,
        0,
        868,
        694,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    assert!(!h.is_null());
    a.hwnd = h;
    a.observer.hwnd = h;
    a.observer.choose(a.work.doc(), id);
    a.observer.tab = Tab::Pose;
    a.observer_action(h, "limbs").unwrap();
    (a, id)
}
fn button<'a>(p: &'a Panel, id: &str) -> &'a Button {
    p.buttons.iter().find(|b| b.id == id).unwrap()
}

#[test]
fn limbs_layout_handles_minimum_width_and_actor_relative_locks() {
    unsafe {
        let (mut a, id) = fixture();
        let h = a.hwnd;
        assert_eq!(selection(&a.observer), Some((0, 0)));
        for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
            a.work.prefs.lang = l;
            for (w, h) in [(285, 236), (370, 336), (412, 382), (625, 590), (1020, 950)] {
                let p = Panel::layout(&a, w, h);
                for (i, b) in p.buttons.iter().enumerate() {
                    assert!(b.r.left >= 0 && b.r.right <= w && b.r.top >= 0 && b.r.bottom <= h);
                    assert!(b.r.top >= p.view.bottom || b.r.bottom <= p.view.top);
                    for other in &p.buttons[..i] {
                        assert!(
                            b.r.right <= other.r.left
                                || b.r.left >= other.r.right
                                || b.r.bottom <= other.r.top
                                || b.r.top >= other.r.bottom,
                            "{}",
                            b.id
                        );
                    }
                }
                if p.compact {
                    assert!(button(&p, "compact").enabled);
                    continue;
                }
                for k in PARTS.into_iter().chain(MOVE).chain(ROTATE).chain(V) {
                    let b = button(&p, k);
                    assert!(b.r.right - b.r.left >= 82 && !b.title.is_empty());
                }
            }
        }
        for (i, key) in PARTS.into_iter().enumerate() {
            a.observer_action(h, key).unwrap();
            a.observer_action(h, "limb_others").unwrap();
            let scene = a.work.doc().scene(id).unwrap();
            assert_eq!(scene.figures[0].limb_locks, [0, 1, 2, 3].map(|n| i != n));
            let pts = observer_handles(scene, &a.observer);
            assert!(!pts.is_empty());
            assert!(
                pts.iter()
                    .all(|&(_, k)| matches!(k,Handle::Joint(0,j) if CHAINS[i].contains(&j)))
            );
            assert!(handles(scene, Tab::Pose).iter().all(|&(_, k)| match k {
                Handle::Joint(_, j) => !scene.figures[0].joint_locked(j),
                _ => true,
            }));
        }
        a.observer_action(h, "limb_lock").unwrap();
        let p = Panel::layout(&a, 370, 336);
        assert!(!button(&p, "limb_roll").enabled);
        assert!(!button(&p, "ya_both").enabled);
        assert!(button(&p, "limb_free").enabled);
        a.observer_action(h, "limb_free").unwrap();
        a.observer_action(h, "lockpose").unwrap();
        let p = Panel::layout(&a, 370, 336);
        for key in
            MOVE.into_iter()
                .chain(ROTATE)
                .chain(V)
                .chain(["limb_lock", "limb_others", "joint"])
        {
            assert!(!button(&p, key).enabled, "{key}");
        }
        let v = a.work.doc().version();
        a.observer_action(h, "limb_others").unwrap();
        a.observer_action(h, "ya_l").unwrap();
        assert_eq!(a.work.doc().version(), v);
        a.observer_action(h, "limb_back").unwrap();
        assert_eq!(selection(&a.observer), None);
        DestroyWindow(h);
    }
}

#[test]
fn limb_drag_commits_once_or_cancels_and_stale_actor_cannot_receive_it() {
    unsafe {
        let (mut a, id) = fixture();
        let h = a.hwnd;
        let p = Panel::build(&a, h);
        let b = button(&p, "limb_roll").r;
        let (x, y) = ((b.left + b.right) / 2, b.top + 10);
        let old = a.work.doc().scene(id).unwrap().clone();
        let v = a.work.doc().version();
        for cancel in [true, false] {
            a.observer_down(h, x, y, false);
            a.observer_move(h, x + 25, y);
            a.observer_move(h, x + 46, y);
            assert!(a.observer.gesture.as_ref().unwrap().edit.is_some());
            assert_eq!(a.work.doc().version(), v);
            a.observer_finish(cancel);
            if cancel {
                assert_eq!(a.work.doc().scene(id), Some(&old));
            }
        }
        assert_eq!(a.work.doc().version(), v + 1);
        let changed = &a.work.doc().scene(id).unwrap().figures[0];
        assert!(changed.limb_roll[0].abs() > 0.1);
        assert_eq!(changed.limb_roll[1..], old.figures[0].limb_roll[1..]);
        assert!(a.work.e.undo());
        assert_eq!(a.work.doc().scene(id), Some(&old));
        a.observer_down(h, x + 10, y, false);
        a.observer_finish(false);
        assert!((a.work.doc().scene(id).unwrap().figures[0].limb_roll[0] - 3.).abs() < 0.001);
        assert!(a.work.e.undo());
        a.observer_down(h, x, y, false);
        a.observer_move(h, x + 28, y);
        a.observer.limb = Some(1);
        a.observer_finish(false);
        assert_eq!(a.work.doc().scene(id), Some(&old));
        a.observer_action(h, "addfig").unwrap();
        assert_eq!(a.observer.figure, 1);
        assert!(a.observer.limb.is_none());
        a.observer_action(h, "limbs").unwrap();
        a.observer_action(h, "limb_lf").unwrap();
        let end = button(&Panel::build(&a, h), "limb_y").r;
        a.observer_down(h, end.left + 15, end.top + 10, false);
        a.observer_move(h, end.left + 37, end.top + 10);
        assert!(a.observer.gesture.as_ref().unwrap().edit.is_some());
        a.observer_finish(false);
        let pair = a.work.doc().scene(id).unwrap();
        assert_eq!(pair.figures[0], old.figures[0]);
        a.observer_action(h, "view").unwrap();
        assert!(a.observer.limb.is_none());
        DestroyWindow(h);
    }
}

#[test]
fn v_signs_use_the_actors_right_and_left_and_are_undoable() {
    unsafe {
        let (mut a, id) = fixture();
        for key in ["ya_l", "ya_r", "ya_both", "ya_off"] {
            let prev = a.work.doc().scene(id).unwrap().clone();
            a.observer_action(a.hwnd, key).unwrap();
            assert_eq!(
                a.work.doc().scene(id).unwrap().figures[0]
                    .peace
                    .map(|v| v.is_some()),
                sign(key).unwrap()
            );
            assert!(a.work.e.undo());
            assert_eq!(a.work.doc().scene(id), Some(&prev));
            assert!(a.work.e.redo());
        }
        DestroyWindow(a.hwnd);
    }
}
