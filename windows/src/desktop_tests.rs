use super::*;
fn fresh() -> App {
    App::init(std::env::temp_dir().join(format!("iris-ui-{}", blank().doc().id())))
}
#[test]
fn desktop_docks_and_view_inverses() {
    let mut a = fresh();
    for (w, h) in [
        (880, 600),
        (1024, 720),
        (1280, 800),
        (1920, 1038),
        (2560, 1320),
    ] {
        for i in 0..8 {
            a.w = w;
            a.h = h;
            a.spaces.current.columns[0].collapsed = i & 1 != 0;
            a.spaces.current.columns[2].collapsed = i & 2 != 0;
            a.spaces.current.columns[3].collapsed = i & 4 != 0;
            let dock = a.dock();
            assert!(a.right() > a.left() + 270);
            for (r, button) in a.layout() {
                assert!(
                    r.left >= 0
                        && r.right <= w
                        && r.bottom <= h
                        && r.bottom > r.top
                        && r.right > r.left,
                    "{w} {h} {i} {},{} / {},{}",
                    r.left,
                    r.top,
                    r.right,
                    r.bottom
                );
                let x = (r.left + r.right) / 2;
                let y = (r.top + r.bottom) / 2;
                assert!(!a.in_view(x, y));
                if let Click::Slider(kind) = button {
                    let s = dock.slider(kind);
                    assert!(s.right - s.left > 44)
                }
            }
            for angle in [0., 37., -90., 173.] {
                a.work.angle = angle;
                a.work.mirror_x = i % 2 == 0;
                let (x, y) = a.center();
                let p = a.point((x + 43) as f32, (y - 21) as f32, 1.);
                assert_eq!(a.project([p.x, p.y]), (x + 43, y - 21));
            }
        }
    }
}
#[test]
fn panel_drag_resize_persistence_and_display_recovery() {
    let mut a = fresh();
    a.w = 1640;
    a.h = 960;
    let s = a.regions().area(Pane::Wheel).unwrap();
    let dest = a.regions().area(Pane::Brush).unwrap();
    unsafe {
        a.down(
            null_mut(),
            (s.left + 48) as f32,
            (s.top + 12) as f32,
            1.,
            false,
            Source::Mouse,
        )
    }
    a.motion((dest.left + 53) as f32, (dest.top + 12) as f32, 1.);
    a.finish(false);
    assert_eq!(
        a.spaces.current.columns[0].stack.first().unwrap().pane,
        Pane::Wheel
    );
    let start = a.left();
    unsafe {
        a.down(
            null_mut(),
            (start - 2) as f32,
            200.,
            1.,
            false,
            Source::Mouse,
        )
    }
    a.motion((start + 28) as f32, 200., 1.);
    a.finish(false);
    assert_eq!(a.left(), start + 30);
    let r = a.regions().area(Pane::Wheel).unwrap();
    unsafe {
        a.down(
            null_mut(),
            (r.left + 33) as f32,
            (r.bottom - 2) as f32,
            1.,
            false,
            Source::Mouse,
        )
    }
    a.motion((r.left + 33) as f32, (r.bottom + 16) as f32, 1.);
    a.finish(false);
    assert!(a.regions().area(Pane::Wheel).unwrap().bottom > r.bottom);
    a.drop_panel(Pane::Navigator, 800, 530);
    assert_eq!(a.spaces.current.floating.len(), 1);
    assert!(a.spaces.snapshot("左撇子"));
    let decoded = Workspaces::from_data(&serde_json::to_vec(&a.spaces).unwrap()).unwrap();
    assert_eq!(a.spaces.current, decoded.named[0].1);
    a.spaces.current.hidden.push(Pane::Sizes);
    assert!(Workspaces::from_data(&serde_json::to_vec(&a.spaces).unwrap()).is_none());
    assert!(Workspaces::from_data(b"damaged").is_none());
}
#[test]
fn pressure_colour_sizes_navigation_history() {
    let mut a = fresh();
    a.w = 1440;
    a.h = 960;
    let d = a.dock();
    let click = |a: &mut App, r: RECT| unsafe {
        a.down(
            null_mut(),
            ((r.left + r.right) / 2) as f32,
            ((r.top + r.bottom) / 2) as f32,
            1.,
            false,
            Source::Mouse,
        );
        a.finish(false)
    };
    click(&mut a, d.palette_cell(20));
    assert_eq!(a.work.brush.rgb, Dock::palette_color(20));
    let q = d.wheel();
    click(&mut a, rect(q.right - 10, (q.top + q.bottom) / 2, 1, 1));
    assert!((a.hue - 150.).abs() < 2.);
    click(&mut a, d.sv());
    let [_, s, v] = rgb_hsv(a.work.brush.rgb);
    assert!((s - 0.5).abs() < 0.02 && (v - 0.5).abs() < 0.02);
    let slider = d.slider(Slider::Opacity);
    click(&mut a, rect(slider.right - 48, slider.top + 4, 1, 1));
    assert_eq!(a.work.brush.opacity, 255);
    let cmd = |a: &App, key: &str| {
        a.layout()
            .into_iter()
            .find(|(_, c)| matches!(c,Click::Cmd(name)if *name==key))
            .unwrap()
            .0
    };
    let add = cmd(&a, "layer.add");
    click(&mut a, add);
    assert_eq!(a.work.doc().layer_count(), 2);
    click(&mut a, add);
    assert_eq!(a.work.doc().layer_count(), 3);
    let history = cmd(&a, "dock.history");
    click(&mut a, history);
    assert!(a.history);
    let undo = a
        .layout()
        .into_iter()
        .find(|(_, c)| matches!(c, Click::History(0)))
        .unwrap()
        .0;
    click(&mut a, undo);
    assert_eq!(a.work.doc().layer_count(), 1);
    a.zoom = 2.;
    let r = d.nav_paper(&a);
    click(&mut a, rect(r.left + 2, r.top + 2, 1, 1));
    assert!(a.pan.0 > 0 && a.pan.1 > 0);
}
#[test]
fn brand_migration_copies_local_settings_once_and_never_changes_existing_art() {
    let root = std::env::temp_dir().join(format!("irism-migrate-{}", blank().doc().id()));
    let old = root.join("old");
    let new = root.join("new");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir(&new).unwrap();
    std::fs::write(old.join("pen-input-v1.txt"), b"wintab").unwrap();
    std::fs::write(new.join("preferences.json"), b"current").unwrap();
    std::fs::write(old.join("preferences.json"), b"old").unwrap();
    let art = Engine::new(120, 82, 3).unwrap();
    art.doc().save(&old.join("session.irsp")).unwrap();
    migrate_workspace(&old, &new).unwrap();
    assert_eq!(
        std::fs::read(new.join("preferences.json")).unwrap(),
        b"current"
    );
    assert_eq!(
        std::fs::read(new.join("pen-input-v1.txt")).unwrap(),
        b"wintab"
    );
    assert_eq!(
        Engine::open(&new.join("session.irsp")).unwrap().doc().id(),
        art.doc().id()
    );
    std::fs::write(new.join("pen-input-v1.txt"), b"ink").unwrap();
    migrate_workspace(&old, &new).unwrap();
    assert_eq!(std::fs::read(new.join("pen-input-v1.txt")).unwrap(), b"ink");
    assert_eq!(
        std::fs::read(old.join("pen-input-v1.txt")).unwrap(),
        b"wintab"
    );
    for dir in [old, new] {
        for i in std::fs::read_dir(&dir).unwrap() {
            std::fs::remove_file(i.unwrap().path()).unwrap()
        }
        std::fs::remove_dir(dir).unwrap()
    }
    std::fs::remove_dir(root).unwrap()
}
