use LiquifyMode::*;
use irism_core::*;
fn ramp() -> Studio {
    let mut e = Engine::new(193, 157, 1).unwrap();
    assert!(e.gradient(
        [0.5, 0.5],
        [255.5, 0.5],
        [0, 80, 255, 255],
        [255, 80, 0, 255],
        false
    ));
    Studio::new(e)
}
fn settings(mode: LiquifyMode) -> LiquifyBrush {
    LiquifyBrush {
        mode,
        diameter: 92.,
        strength: 1.,
        pressure: true,
    }
}
#[test]
fn rendering_during_a_long_stroke_matches_deferred_resampling() {
    let s = ramp();
    let mut early = s.liquify().unwrap();
    let mut deferred = s.liquify().unwrap();
    let mut frame = vec![0; 193 * 157 * 4];
    early.render(&mut frame, true).unwrap();
    assert!(early.dirty_bounds().is_none());
    let brush = LiquifyBrush {
        diameter: 280.,
        ..settings(Push)
    };
    for q in [&mut early, &mut deferred] {
        assert!(q.begin(brush, Sample::new(30.5, 67.5, 0.5)));
    }
    for x in [65.5, 92.5, 141.5] {
        let p = Sample::new(x, 77.5, 0.8);
        early.update(p);
        deferred.update(p);
        assert!(early.dirty_bounds().is_some());
        assert!(early.render(&mut frame, true).unwrap() > 0);
        assert!(early.dirty_bounds().is_none());
    }
    early.end(false);
    deferred.end(false);
    assert!(early.preview().layer_rgba(0) == deferred.preview().layer_rgba(0));
}
fn press(q: &mut LiquifySession, mode: LiquifyMode, x: f32, y: f32) {
    assert!(q.begin(settings(mode), Sample::new(x, y, 1.)));
    q.end(false);
}
fn drag(q: &mut LiquifySession, p: f32) {
    assert!(q.begin(settings(Push), Sample::new(56.5, 71.5, p)));
    q.update(Sample::new(72.5, 71.5, p));
    q.end(false);
}
#[test]
fn multiple_strokes_and_local_history_commit_as_one_edit() {
    let mut s = ramp();
    let source = s.doc().encode();
    let history = s.e.history_position();
    let mut session = s.liquify().unwrap();
    drag(&mut session, 1.);
    let after = session.preview().layer_rgba(0).unwrap();
    assert_eq!(session.preview().pixel(0, 72, 71), [56, 80, 199, 255]);
    assert_eq!(session.preview().pixel(0, 12, 14), s.doc().pixel(0, 12, 14));
    press(&mut session, Clockwise, 71.5, 80.5);
    assert!(session.preview().layer_rgba(0).unwrap() != after);
    session.undo();
    assert!(session.preview().layer_rgba(0).unwrap() == after);
    session.redo();
    let expected = session.preview().layer_rgba(0).unwrap();
    assert!(s.doc().encode() == source);
    assert_eq!(s.e.history_position(), history);
    assert!(session.apply(&mut s));
    assert_eq!(s.e.history_position().0, history.0 + 1);
    assert!(s.doc().layer_rgba(0).unwrap() == expected);
    assert!(s.e.undo());
    assert!(s.doc().layer_rgba(0) == ramp().doc().layer_rgba(0));
    assert!(s.e.redo());
    assert!(s.doc().layer_rgba(0).unwrap() == expected);
}
#[test]
fn radial_directions_and_restore() {
    let s = ramp();
    let mut expand = s.liquify().unwrap();
    press(&mut expand, Expand, 80.5, 70.5);
    assert!(expand.preview().pixel(0, 96, 70)[0] < 95);
    press(&mut expand, Restore, 96.5, 70.5);
    assert_eq!(expand.preview().pixel(0, 96, 70), s.doc().pixel(0, 96, 70));
    let mut pinch = s.liquify().unwrap();
    press(&mut pinch, Pinch, 80.5, 70.5);
    assert!(pinch.preview().pixel(0, 96, 70)[0] > 97);
    let mut cw = s.liquify().unwrap();
    let mut ccw = s.liquify().unwrap();
    press(&mut cw, Clockwise, 80.5, 70.5);
    press(&mut ccw, CounterClockwise, 80.5, 70.5);
    assert!(cw.preview().pixel(0, 80, 86)[0] > 83);
    assert!(ccw.preview().pixel(0, 80, 86)[0] < 77);
    let prior = cw.preview().layer_rgba(0);
    cw.reset();
    assert!(!cw.changed());
    assert!(cw.preview().layer_rgba(0) == s.doc().layer_rgba(0));
    cw.undo();
    assert!(cw.preview().layer_rgba(0) == prior);
}
#[test]
fn pressure_strength_and_cancel_are_non_destructive() {
    let mut s = ramp();
    let mut q = s.liquify().unwrap();
    drag(&mut q, 0.);
    assert!(!q.changed());
    drag(&mut q, 0.5);
    let n = q.preview().pixel(0, 72, 71)[0];
    assert!((62..=67).contains(&n), "{n}");
    let mut b = settings(Push);
    b.pressure = false;
    b.strength = 0.5;
    let mut t = s.liquify().unwrap();
    t.begin(b, Sample::new(56.5, 71.5, 0.1));
    t.update(Sample::new(72.5, 71.5, 0.1));
    t.end(false);
    assert!(t.preview().layer_rgba(0) == q.preview().layer_rgba(0));
    let previous = t.preview().layer_rgba(0);
    t.begin(settings(Expand), Sample::new(56.5, 71.5, 1.));
    assert!(t.hold());
    assert!(t.preview().layer_rgba(0) != previous);
    t.end(true);
    assert!(t.preview().layer_rgba(0) == previous);
    t.undo();
    let version = s.doc().version();
    assert!(t.apply(&mut s));
    assert_eq!(version, s.doc().version());
    assert!(!t.begin(
        LiquifyBrush {
            diameter: f32::NAN,
            ..b
        },
        Sample::new(1., 1., 1.)
    ));
    assert!(!t.begin(b, Sample::new(f32::NAN, 4., 1.)));
}
#[test]
fn selection_masks_and_stale_sessions_are_safe() {
    let mut s = ramp();
    s.e.select_rect([35, 50, 89, 94], true, Combine::Replace);
    s.e.feather(3);
    s.e.add_mask(false);
    s.e.set_target(Target::Pixels);
    let old = s.doc().clone();
    let selection = s.e.selection().cloned().unwrap();
    let mut q = s.liquify().unwrap();
    drag(&mut q, 1.);
    let mut feathered = false;
    for y in 0..157 {
        for x in 0..193 {
            let p = old.pixel(0, x, y);
            let new = q.preview().pixel(0, x, y);
            let f = selection.sample(x, y);
            if f == 0 {
                assert_eq!(p, new);
            }
            if (1..255).contains(&f) && p != new {
                feathered = true;
            }
            assert_eq!(old.mask_at(0, x, y), q.preview().mask_at(0, x, y));
        }
    }
    assert!(feathered);
    assert!(q.apply(&mut s));
    assert_eq!(s.e.selection(), Some(&selection));
    let mut stale = s.liquify().unwrap();
    drag(&mut stale, 1.);
    s.e.deselect();
    assert!(!stale.apply(&mut s));
    s.e.set_target(Target::Mask);
    assert!(s.liquify().is_none());
    s.e.set_target(Target::Pixels);
    s.e.lock(true);
    assert!(s.liquify().is_none());
    s.e.lock(false);
    s.e.alpha_lock(true);
    assert!(s.liquify().is_none());
    s.e.alpha_lock(false);
    s.e.start_quick_mask();
    assert!(s.liquify().is_none());
    s.e.finish_quick_mask(false);
    s.e.add_layer("B");
    s.e.fill([0, 0, 0, 255]);
    s.e.select_layer_rows(&[0, 1]);
    assert!(s.liquify().is_none());
}
#[test]
fn premultiplied_edges_match_preview_and_avoid_dark_fringe() {
    let mut e = Engine::new(167, 129, 1).unwrap();
    e.select_rect([35, 30, 64, 90], false, Combine::Replace);
    e.fill([240, 63, 18, 214]);
    e.deselect();
    let mut s = Studio::new(e);
    s.checkers = true;
    let mut q = s.liquify().unwrap();
    drag(&mut q, 0.85);
    let mut semi = 0;
    for p in q.preview().layer_rgba(0).unwrap().as_chunks::<4>().0 {
        if p[3] != 0 {
            assert_eq!(p[..3], [240, 63, 18]);
            if p[3] < 214 {
                semi += 1;
            }
        }
    }
    assert!(semi > 0);
    let mut preview = vec![0; 167 * 129 * 4];
    q.render(&mut preview, true).unwrap();
    assert_eq!(q.render(&mut preview, true).unwrap(), 0);
    assert!(q.apply(&mut s));
    let mut committed = vec![0; preview.len()];
    s.render(&mut committed, true).unwrap();
    assert!(preview == committed);
}
