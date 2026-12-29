use super::*;
fn app() -> App {
    let mut a =
        App::init(std::env::temp_dir().join(format!("irism-lettering-{}", blank().doc().id())));
    a.w = 1440;
    a.h = 960;
    a.work.install(Engine::new(480, 480, 1).unwrap());
    a
}
fn drag(a: &mut App, tool: Tool, from: [f32; 2], to: [f32; 2], cancel: bool) {
    a.work.choose(tool);
    let (x, y) = a.project(from);
    let (u, v) = a.project(to);
    unsafe {
        a.down(null_mut(), x as f32, y as f32, 1., false, Source::Mouse);
    }
    a.motion(u as f32, v as f32, 1.);
    a.finish(cancel);
}
#[test]
fn gestures_create_edit_cancel_and_paint_inside_panel() {
    let mut a = app();
    drag(&mut a, Tool::Balloon, [20., 30.], [220., 140.], true);
    assert_eq!(a.work.doc().layer_count(), 1);
    drag(&mut a, Tool::Balloon, [20., 30.], [220., 140.], false);
    let id = a.work.doc().current().id;
    drag(&mut a, Tool::Tail, [110., 90.], [150., 230.], false);
    assert_eq!(id, a.work.doc().current().id);
    assert!(matches!(a.active_comic(),Some(ComicObject::Balloon(b)) if b.tail.is_some()));
    unsafe {
        a.comic_command(null_mut(), "comic.notail").unwrap();
    }
    assert!(matches!(a.active_comic(),Some(ComicObject::Balloon(b)) if b.tail.is_none()));
    drag(&mut a, Tool::Frame, [60., 175.], [420., 430.], false);
    drag(&mut a, Tool::Split, [130., 240.], [380., 320.], false);
    assert!(matches!(a.active_comic(),Some(ComicObject::Frame(f)) if f.panel_count()==2));
    drag(&mut a, Tool::PanelMask, [90., 365.], [90., 365.], false);
    assert_eq!(a.work.tool, Tool::Ink);
    let d = a.work.doc();
    assert_eq!(d.current().kind, Kind::Paint);
    let group = d.find(d.current().parent.unwrap()).unwrap();
    assert_eq!(d.mask_at(group, 90, 365), 255);
    assert_eq!(d.mask_at(group, 380, 210), 0);
    drag(&mut a, Tool::Ink, [90., 365.], [110., 350.], false);
    let d = a.work.doc();
    assert!(d.pixel(d.active(), 100, 358)[3] > 0);
    drag(&mut a, Tool::SpeedLines, [100., 315.], [300., 370.], false);
    assert!(matches!(a.active_comic(),Some(ComicObject::Lines(m)) if !m.focus));
    drag(&mut a, Tool::FocusLines, [130., 340.], [170., 370.], false);
    assert!(matches!(a.active_comic(),Some(ComicObject::Lines(m)) if m.focus));
}
#[test]
fn native_text_edits_survive_save_and_undo() {
    let mut a = app();
    a.work.choose(Tool::Text);
    let mut t = TextBlock {
        family: "Segoe UI".into(),
        at: [40., 50.],
        content: "美術\n音楽\nDrawing".into(),
        size: 32,
        stroke: 2,
        ..TextBlock::default()
    };
    t.color = [109, 62, 42];
    a.save_object(ComicObject::Text(t.clone()), true).unwrap();
    let initial = a.work.doc().rgba(false);
    let path = std::env::temp_dir().join(format!("irism-type-{}.irsp", a.work.doc().id()));
    a.work.doc().save(&path).unwrap();
    a.work.install(Engine::open(&path).unwrap());
    std::fs::remove_file(path).unwrap();
    assert_eq!(a.work.doc().rgba(false), initial);
    assert_eq!(a.active_comic(), Some(&ComicObject::Text(t)));
    unsafe {
        a.comic_command(null_mut(), "comic.vertical").unwrap();
    }
    assert!(matches!(a.active_comic(),Some(ComicObject::Text(t)) if t.vertical));
    assert_ne!(a.work.doc().rgba(false), initial);
    assert!(a.work.e.undo());
    assert_eq!(a.work.doc().rgba(false), initial);
}
#[test]
fn controls_fit_both_workspaces() {
    let mut a = app();
    for dark in [false, true] {
        a.work.prefs.painter = dark;
        for (w, h) in [(880, 600), (1024, 720), (1440, 960)] {
            a.w = w;
            a.h = h;
            for tool in Tool::COMICS {
                a.work.choose(tool);
                let all = a.layout();
                assert!(
                    all.iter()
                        .any(|(_, click)| matches!(click, Click::Tool(Tool::Text)))
                );
                for (area, click) in all {
                    if let Click::Cmd(id) = click
                        && id.starts_with("comic.")
                    {
                        assert!(!a.comic_label(id).is_empty());
                        assert!(
                            area.left >= 0 && area.right <= w && area.top > 0 && area.bottom <= h
                        );
                        assert!(area.right > area.left && area.bottom > area.top);
                        assert!(
                            !a.in_view((area.left + area.right) / 2, (area.top + area.bottom) / 2)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn handles_rebuild_the_selected_object_without_new_layers() {
    let mut a = app();
    drag(&mut a, Tool::Balloon, [40., 50.], [170., 150.], false);
    drag(&mut a, Tool::Balloon, [170., 150.], [230., 180.], false);
    assert_eq!(a.work.doc().layer_count(), 2);
    assert!(matches!(a.active_comic(),Some(ComicObject::Balloon(b)) if b.b[0]>225.));
    drag(&mut a, Tool::Tail, [120., 110.], [170., 220.], false);
    drag(&mut a, Tool::Tail, [170., 220.], [250., 250.], false);
    assert!(matches!(a.active_comic(),Some(ComicObject::Balloon(b)) if b.tail.unwrap()[1][0]>245.));
    drag(&mut a, Tool::Frame, [30., 30.], [400., 400.], false);
    drag(&mut a, Tool::Split, [200., 42.], [200., 390.], false);
    drag(&mut a, Tool::Split, [200., 42.], [270., 55.], false);
    let Some(ComicObject::Frame(f)) = a.active_comic() else {
        panic!()
    };
    assert_eq!(f.panel_count(), 2);
    assert!(f.split_guides().next().unwrap()[0][0] > 265.);
    drag(&mut a, Tool::Frame, [400., 400.], [450., 440.], false);
    let Some(ComicObject::Frame(f)) = a.active_comic() else {
        panic!()
    };
    assert_eq!(f.panel_count(), 2);
    assert!(f.split_guides().next().unwrap()[0][0] > 295.);
    assert_eq!(a.work.doc().layer_count(), 3);
}

#[test]
fn missing_fonts_never_replace_the_backing_pixels() {
    let mut a = app();
    a.work.choose(Tool::Text);
    let text = TextBlock {
        content: "Missing".into(),
        family: "Missing Irism Face 0123".into(),
        ..TextBlock::default()
    };
    let shape = GlyphMask {
        origin: [0, 0],
        size: [1, 1],
        alpha: vec![255],
    };
    let obj = ComicObject::Text(text);
    assert!(
        a.work
            .e
            .put_lettering(None, "Missing", obj.clone(), Some(&shape))
    );
    let version = a.work.doc().version();
    assert!(a.save_object(obj, false).is_err());
    assert_eq!(a.work.doc().version(), version);
    assert_eq!(a.work.doc().pixel(1, 0, 0)[3], 255);
}
