use super::*;
use geometry::{Mode::*, edge, length, rotate_knob};

fn sheet() -> App {
    let mut a =
        App::init(std::env::temp_dir().join(format!("irism-transform-{}", blank().doc().id())));
    a.w = 1376;
    a.h = 900;
    let mut e = Engine::new(128, 128, 1).unwrap();
    assert!(e.select_rect([24, 36, 72, 68], false, Combine::Replace));
    assert!(e.fill([223, 7, 3, 255]));
    e.deselect();
    a.work = Studio::new(e);
    a.screen = vec![255; 128 * 128 * 4];
    a.work.render(&mut a.screen, true).unwrap();
    a
}
fn invoke(a: &mut App, id: &str) {
    unsafe { a.invoke(null_mut(), id) }
}
fn down(a: &mut App, p: P) {
    unsafe {
        a.down(
            null_mut(),
            p[0] as f32,
            p[1] as f32,
            1.,
            false,
            Source::Mouse,
        )
    }
}
fn key(a: &mut App, k: u16) {
    unsafe { a.key(null_mut(), k) }
}
fn screen(a: &App, x: f32, y: f32) -> P {
    let (x, y) = a.project([x, y]);
    [x as f64, y as f64]
}
fn drag(a: &mut App, from: P, to: P) {
    down(a, from);
    assert!(a.drag == Drag::Transform);
    a.transform_motion(to[0] as f32, to[1] as f32, false, false, false);
    a.finish(false);
}
fn click(a: &mut App, id: &str) {
    for y in (a.top()..a.bottom()).step_by(12) {
        let x = a.center().0;
        for x in (x - 192..=x + 192).step_by(12) {
            if let Some((r, cmd)) = a.transform_button(x, y)
                && cmd == id
            {
                down(
                    a,
                    [
                        (r.left + r.right) as f64 * 0.5,
                        (r.top + r.bottom) as f64 * 0.5,
                    ],
                );
                return;
            }
        }
    }
    panic!("missing button {id}");
}

#[test]
fn move_tool_live_pixels_and_selection_commit_once() {
    let mut a = sheet();
    a.work.choose(Tool::Move);
    assert!(
        a.work
            .e
            .select_rect([24, 36, 46, 68], false, Combine::Replace)
    );
    let history = a.work.e.history_position();
    let original = a.work.doc().encode();
    let p = screen(&a, 30., 45.);
    let q = screen(&a, 90., 65.);
    down(&mut a, p);
    assert!(a.drag == Drag::Transform);
    a.motion(q[0] as f32, q[1] as f32, 1.);
    a.refresh_transform();
    let preview = a.transform_pixels().unwrap();
    assert_eq!(preview.bgra(90, 65), Some(0xffdf0703));
    assert_eq!(preview.bgra(30, 45), Some(0xffffffff));
    assert_eq!(preview.bgra(55, 45), Some(0xffdf0703));
    assert_eq!(a.work.doc().encode(), original);
    assert_eq!(a.work.e.history_position(), history);
    key(&mut a, VK_ESCAPE);
    assert!(a.transform_ui.is_none());
    assert_eq!(a.work.doc().encode(), original);
    assert_eq!(a.work.e.history_position(), history);
    drag(&mut a, p, q);
    assert!(a.transform_ui.is_none());
    assert_eq!(a.work.e.history_position().0, history.0 + 1);
    assert_eq!(a.work.e.selection().unwrap().bounds(), [84, 56, 106, 88]);
    assert_eq!(a.work.doc().pixel(0, 90, 65), [223, 7, 3, 255]);
    assert!(a.work.e.undo());
    assert_eq!(a.work.e.selection().unwrap().bounds(), [24, 36, 46, 68]);
    assert_eq!(a.work.doc().pixel(0, 30, 45), [223, 7, 3, 255]);
    assert!(a.work.e.redo());
    assert!(a.work.e.crop_selection());
    assert_eq!((a.work.doc().width(), a.work.doc().height()), (22, 32));
}

#[test]
fn handles_and_toolbar_work_in_rotated_mirrored_view() {
    let mut a = sheet();
    a.work.angle = 37.;
    a.work.mirror_x = true;
    let original = a.work.doc().encode();
    let history = a.work.e.history_position();
    invoke(&mut a, "transform");
    let q = a.transform_screen();
    let next = screen(&a, 88., 78.);
    drag(&mut a, q[2], next);
    let resized = a.transform_ui.as_ref().unwrap().quad;
    assert!(length(sub(resized[2], [88., 78.])) < 0.65);
    assert_eq!(resized[0], [24., 36.]);
    a.refresh_transform();
    assert_eq!(a.transform_pixels().unwrap().bgra(81, 71), Some(0xffdf0703));
    let q = a.transform_screen();
    let next = screen(&a, 96., 57.);
    drag(&mut a, edge(q, 1), next);
    let stretched = a.transform_ui.as_ref().unwrap().quad;
    assert!(length(sub(stretched[2], [96., 78.])) < 0.65);
    let q = a.transform_screen();
    let knob = rotate_knob(q);
    let c = center(q);
    let d = sub(knob, c);
    drag(&mut a, knob, add(c, [-d[1], d[0]]));
    let rotated = a.transform_ui.as_ref().unwrap().quad;
    assert!(sub(rotated[1], rotated[0])[0].abs() < 0.3);
    invoke(&mut a, "undo");
    assert_eq!(a.transform_ui.as_ref().unwrap().quad, stretched);
    invoke(&mut a, "redo");
    assert_eq!(a.transform_ui.as_ref().unwrap().quad, rotated);
    assert_eq!(a.work.doc().encode(), original);
    assert_eq!(a.work.e.history_position(), history);
    click(&mut a, "transform.reset");
    assert!(!a.transform_ui.as_ref().unwrap().changed());
    a.refresh_transform();
    assert!(a.transform_pixels().is_none());
    key(&mut a, VK_RIGHT);
    click(&mut a, "transform.cancel");
    assert!(a.transform_ui.is_none());
    assert_eq!(a.work.doc().encode(), original);
    assert_eq!(a.work.e.history_position(), history);
    invoke(&mut a, "transform");
    key(&mut a, VK_RIGHT);
    click(&mut a, "transform.apply");
    assert_eq!(a.work.e.history_position().0, history.0 + 1);
    assert!(a.work.e.undo());
    assert_eq!(a.work.active_bounds(), [24, 36, 72, 68]);
}

#[test]
fn free_transform_enter_escape_and_numeric_input() {
    let mut a = sheet();
    let history = a.work.e.history_position();
    invoke(&mut a, "transform.free");
    let q = a.transform_screen();
    let p = screen(&a, 34., 30.);
    drag(&mut a, q[0], p);
    let s = a.transform_ui.as_ref().unwrap();
    assert_eq!(s.quad[1..], [[72., 36.], [72., 68.], [24., 68.]]);
    assert!(length(sub(s.quad[0], [34., 30.])) < 0.4);
    invoke(&mut a, "layer.add");
    assert_eq!(a.work.doc().layer_count(), 1);
    key(&mut a, VK_ESCAPE);
    assert_eq!(a.work.e.history_position(), history);
    invoke(&mut a, "transform");
    let s = a.transform_ui.as_mut().unwrap();
    assert!(s.numeric("transform.values", "10 5 100 100 0"));
    assert!(!s.numeric("transform.values", "10 5 100 0 0"));
    assert!(!s.numeric("warp", "24 36 72 68 72 36 24 68"));
    assert_eq!(s.quad[0], [34., 41.]);
    assert!(s.numeric("warp", "18 24 70 40 72 68 24 68"));
    key(&mut a, VK_RETURN);
    assert!(a.transform_ui.is_none());
    assert_eq!(a.work.e.history_position().0, history.0 + 1);
    assert!(a.work.e.undo());
    invoke(&mut a, "transform");
    key(&mut a, VK_RETURN);
    assert_eq!(a.work.e.history_position(), (history.0, history.0 + 1));
    assert!(a.work.e.redo());
}

#[test]
fn affine_free_skew_and_perspective_constraints() {
    let start = rect_quad([0, 0, 100, 50]);
    let g = Grip {
        start,
        handle: Handle::Corner(0),
        from: [0., 0.],
    };
    let d = [10., 3.];
    let uniform = g.drag(d, ScaleRotate, true, false, false);
    assert_eq!(uniform[2], start[2]);
    assert!((uniform[0][0] - uniform[0][1] * 2.).abs() < 1e-6);
    let alt = g.drag(d, Scale, false, false, true);
    assert_eq!(center(alt), center(start));
    let free = g.drag(d, ScaleRotate, false, true, false);
    assert_eq!(free, [d, start[1], start[2], start[3]]);
    assert_eq!(
        g.drag(d, Skew, false, false, false),
        [[10., 0.], start[1], start[2], start[3]]
    );
    assert_eq!(
        g.drag(d, Parallel, false, false, false),
        [[10., 0.], [110., 0.], start[2], start[3]]
    );
    assert_eq!(
        g.drag(d, Perspective, false, false, false),
        [[10., 0.], [90., 0.], start[2], start[3]]
    );
    let edge = Grip {
        handle: Handle::Edge(0),
        from: [50., 0.],
        ..g
    };
    assert_eq!(
        edge.drag([63., 9.], Scale, false, false, false),
        [[0., 9.], [100., 9.], start[2], start[3]]
    );
    let moving = Grip {
        handle: Handle::Move,
        ..g
    };
    assert_eq!(
        moving.drag(d, ScaleRotate, true, false, false)[0],
        [10., 0.]
    );
    let rot = Grip {
        handle: Handle::Rotate,
        from: [50., -25.],
        ..g
    };
    let q = rot.drag([63., -20.], Rotate, true, false, false);
    let axis = sub(q[1], q[0]);
    assert!((axis[1].atan2(axis[0]).to_degrees() - 15.).abs() < 1e-6);
}

#[test]
fn menus_modal_state_language_and_workspace_sizes() {
    let mut a = sheet();
    for l in [Lang::Zh, Lang::Ja, Lang::En] {
        a.work.prefs.lang = l;
        let mut menu = a
            .work
            .menus()
            .into_iter()
            .find(|m| m.key == "transform")
            .unwrap();
        a.transform_menu(&mut menu);
        assert!(
            menu.items
                .iter()
                .filter(|i| matches!(i.key.as_str(), "transform.apply" | "transform.cancel"))
                .all(|i| !i.enabled)
        );
        for mode in [
            "transform",
            "transform.scale",
            "transform.rotate",
            "transform.free",
            "transform.skew",
            "transform.parallel",
            "transform.perspective",
        ] {
            invoke(&mut a, mode);
            a.transform_menu(&mut menu);
            assert_eq!(menu.items.iter().filter(|item| item.checked).count(), 1);
            assert!(
                menu.items
                    .iter()
                    .all(|item| item.enabled && !item.title.is_empty())
            );
            assert!(menu.items.iter().any(|i| i.key == mode && i.checked));
        }
        for painter in [true, false] {
            a.work.prefs.painter = painter;
            for w in [880, 1120, 1780] {
                a.w = w;
                a.h = 640;
                click(&mut a, "transform.reset");
            }
        }
        invoke(&mut a, "transform.cancel");
    }
    assert!(a.work.e.lock(true));
    invoke(&mut a, "transform");
    assert!(a.transform_ui.is_none());
}

#[test]
fn full_canvas_strip_keeps_handles_accessible_and_capture_loss_discards_move() {
    let mut a = sheet();
    a.work.e.select_all();
    for (w, h) in [(880, 640), (1366, 768), (1920, 1080)] {
        (a.w, a.h) = (w, h);
        invoke(&mut a, "transform");
        let q = a.transform_screen();
        for i in 0..4 {
            for p in [q[i], edge(q, i)] {
                assert!(a.transform_button(p[0] as i32, p[1] as i32).is_none());
            }
        }
        invoke(&mut a, "transform.cancel");
    }
    a.work.choose(Tool::Move);
    let h = a.work.e.history_position();
    let p = screen(&a, 30., 45.);
    let q = screen(&a, 91., 85.);
    down(&mut a, p);
    a.motion(q[0] as f32, q[1] as f32, 1.);
    a.finish(true);
    assert!(a.transform_ui.is_none());
    assert_eq!(a.work.e.history_position(), h);
}

fn lattice(a: &App) -> &mesh::Lattice {
    a.transform_ui.as_ref().unwrap().mesh.as_ref().unwrap()
}
#[test]
fn mesh_grips_density_and_cancel_are_local_until_enter() {
    let mut a = sheet();
    a.work.angle = 22.;
    a.work.mirror_x = true;
    let saved = a.work.doc().encode();
    let initial_pixels = a.work.doc().rgba(false);
    let before = a.work.e.history_position();
    invoke(&mut a, "transform.mesh");
    assert_eq!(lattice(&a).map.grid().dimensions(), [4, 4]);
    let start = lattice(&a).map.grid().clone();
    let [x, y] = start.knots()[0];
    let p = screen(&a, x as f32, y as f32);
    let q = screen(&a, x as f32 - 4., y as f32 - 3.);
    drag(&mut a, p, q);
    assert_ne!(lattice(&a).map.grid(), &start);
    assert_eq!(lattice(&a).selected, vec![0]);
    a.refresh_transform();
    assert!(a.transform_pixels().is_some());
    assert!(a.work.doc().encode() == saved);
    invoke(&mut a, "undo");
    assert_eq!(lattice(&a).map.grid(), &start);
    invoke(&mut a, "redo");
    assert_ne!(lattice(&a).map.grid(), &start);
    invoke(&mut a, "transform.mesh.x+");
    assert_eq!(lattice(&a).map.grid().dimensions(), [5, 4]);
    let smooth = lattice(&a).map.grid().smooth;
    invoke(&mut a, "transform.mesh.smooth");
    assert_ne!(lattice(&a).map.grid().smooth, smooth);
    key(&mut a, VK_ESCAPE);
    assert_eq!(a.work.e.history_position(), before);
    assert!(a.work.doc().encode() == saved);
    invoke(&mut a, "transform.mesh");
    drag(&mut a, p, q);
    key(&mut a, VK_RETURN);
    assert!(a.transform_ui.is_none());
    assert_eq!(a.work.e.history_position().0, before.0 + 1);
    assert!(a.work.doc().encode() != saved);
    assert!(a.work.e.undo());
    // Undo restores the drawing, while the document revision advances.
    assert!(a.work.doc().rgba(false) == initial_pixels);
    assert_eq!(a.work.e.history_position().0, before.0);
}

#[test]
fn mesh_multi_selection_is_not_lost_when_dragging_inside_the_group() {
    let mut a = sheet();
    invoke(&mut a, "transform.mesh");
    let start = lattice(&a).map.grid().clone();
    for &i in &[0, 1] {
        let [x, y] = start.knots()[i];
        let s = screen(&a, x as f32, y as f32);
        a.mesh_down(s[0] as f32, s[1] as f32, Source::Mouse, true);
    }
    assert_eq!(lattice(&a).selected, vec![0, 1]);
    let [x, y] = start.knots()[0];
    let p = screen(&a, x as f32, y as f32);
    let q = screen(&a, x as f32, y as f32 - 4.);
    drag(&mut a, p, q);
    let next = lattice(&a).map.grid().knots();
    assert_eq!(&next[2..], &start.knots()[2..]);
    assert!((next[0][1] - next[1][1]).abs() < 1e-5);
    assert!(next[0][1] < y - 3.);
    let before = next.to_vec();
    let p = screen(&a, next[0][0] as f32, next[0][1] as f32);
    down(&mut a, p);
    a.transform_motion(q[0] as f32, q[1] as f32 - 2., false, false, false);
    a.finish(true);
    assert_eq!(lattice(&a).map.grid().knots(), &before);
}
