use super::*;

fn scene(panes: &[Pane]) -> App {
    let mut a = App::init(std::env::temp_dir().join(format!("irism-panel-{}", blank().doc().id())));
    a.w = 1640;
    a.h = 982;
    for &pane in panes {
        a.spaces.current.dock(pane, pane.home(), None);
    }
    a
}
fn find(a: &App, kind: Control) -> RECT {
    a.layout()
        .into_iter()
        .find_map(|(r, c)| matches!(c,Click::Color(action) if action == kind).then_some(r))
        .unwrap_or_else(|| panic!("{kind:?}"))
}
fn center(r: RECT) -> (i32, i32) {
    (
        r.left + (r.right - r.left) / 2,
        r.top + (r.bottom - r.top) / 2,
    )
}
fn down(a: &mut App, x: i32, y: i32) {
    unsafe { a.down(null_mut(), x as f32, y as f32, 1., false, Source::Mouse) }
}
fn tap(a: &mut App, kind: Control) {
    let (x, y) = center(find(a, kind));
    down(a, x, y);
    a.finish(false);
}

#[test]
fn custom_swatches_reach_last_slot_in_docked_and_floating_views() {
    let mut a = scene(&[Pane::Swatches]);
    a.work.prefs.painter = true;
    a.work.prefs.swatches = (0..MAX_SWATCHES)
        .map(|i| [(i >> 8) as u8, i as u8, 77])
        .collect();
    a.work.prefs.swatch_groups = vec![SwatchGroup {
        name: "Test".into(),
        indices: (0..199).map(|i| (MAX_SWATCHES - 1 - i) as u16).collect(),
    }];
    let bytes = serde_json::to_vec_pretty(&a.work.prefs).unwrap();
    assert!(Preferences::parse(&bytes).is_some());
    for floating in [false, true] {
        if floating {
            a.spaces.current.float(Pane::Swatches, 290, 220);
        }
        a.select_palette(true, None);
        let r = a.dock().area(Pane::Swatches);
        let (x, y) = center(r);
        for _ in 0..100 {
            a.dock_scroll(x, y, -120);
        }
        assert_eq!(a.visible_swatches().last(), Some(MAX_SWATCHES - 1));
        let bar = a.panel_track(Pane::Swatches, &a.dock()).unwrap();
        assert_eq!(bar.thumb.bottom, bar.rail.bottom);
        let last = a.dock().palette_cell(127);
        assert!(last.right <= bar.rail.left);
        let (x, y) = center(last);
        down(&mut a, x, y);
        a.finish(false);
        assert_eq!(a.work.brush.rgb, a.work.prefs.swatches[MAX_SWATCHES - 1]);
        a.select_palette(true, Some(0));
        assert_eq!(a.visible_swatches().next(), Some(MAX_SWATCHES - 1));
        a.panel_start(Pane::Swatches, bar.rail.bottom - 1);
        a.finish(false);
        assert_eq!(a.visible_swatches().last(), Some(MAX_SWATCHES - 199));
        a.select_palette(false, None);
        assert!(a.panel_track(Pane::Swatches, &a.dock()).is_none());
    }
}

#[test]
fn workspace_migrates_and_resizes_optional_panels() {
    let mut original = Workspaces::default();
    original.current.hidden.clear();
    original.current.float(Pane::Wheel, 122, 543);
    assert!(original.snapshot("初始"));
    let mut data = serde_json::to_value(original).unwrap();
    data.as_object_mut().unwrap().remove("colors");
    let mut restored = Workspaces::from_data(&serde_json::to_vec(&data).unwrap()).unwrap();
    assert_eq!(restored.current.hidden, Pane::ALL[7..]);
    assert_eq!(restored.current.floating[0].x, 122);
    assert_eq!(restored.current, restored.named[0].1);
    restored.colors.anchors[3] = [4, 67, 188];
    restored.colors.history.push([22, 73, 18]);
    for &p in &Pane::ALL[7..] {
        restored.current.dock(p, p.home(), None);
    }
    restored.current.float(Pane::Info, 42, 150);
    restored.current.columns[1].width = 305;
    assert!(restored.snapshot("數位"));
    let saved = Workspaces::from_data(&serde_json::to_vec_pretty(&restored).unwrap()).unwrap();
    assert_eq!(saved.current, saved.named[1].1);
    assert_eq!(saved.colors.history, vec![[22, 73, 18]]);
    assert_eq!(saved.colors.anchors, restored.colors.anchors);
    let mut a = scene(&[]);
    a.spaces = saved;
    for (width, height) in [(880, 600), (1640, 982), (2200, 1560)] {
        a.w = width;
        a.h = height;
        let regions = a.regions();
        for (r, action) in a.layout() {
            if let Click::Color(_) = action {
                let (x, y) = center(r);
                let p = regions.zone(x, y).unwrap().rect;
                assert!(
                    r.left >= p.left
                        && r.top >= p.top + 22
                        && r.right <= p.right
                        && r.bottom <= p.bottom
                );
                assert!(!a.in_view(x, y));
            }
        }
    }
}

#[test]
fn sliders_preserve_hue_at_black_and_history_records_endpoints() {
    let mut a = scene(&[Pane::Sliders, Pane::ColorHistory]);
    let ver = a.work.doc().version();
    a.work.color([0; 3]);
    tap(&mut a, Control::Model(true));
    a.set_channel(3, 120.);
    a.set_channel(4, 100.);
    let r = find(&a, Control::Track(5));
    down(&mut a, r.left, r.top + 4);
    for n in 1..=20 {
        a.motion(
            (r.left + (r.right - r.left - 1) * n / 20) as f32,
            r.top as f32 + 4.,
            1.,
        );
    }
    a.finish(false);
    assert_eq!(a.work.brush.rgb, [0, 255, 0]);
    assert_eq!(a.spaces.colors.history, vec![[0, 255, 0], [0, 0, 0]]);
    tap(&mut a, Control::Model(false));
    let r = find(&a, Control::Track(0));
    down(&mut a, r.right - 1, r.top + 4);
    a.finish(false);
    assert_eq!(a.work.brush.rgb, [255, 255, 0]);
    let r = find(&a, Control::History);
    let (cols, rows, _, _) = a.history_layout(r);
    let (x, y) = center(cell(r, 1, 0, cols, rows));
    down(&mut a, x, y);
    a.finish(false);
    assert_eq!(a.work.brush.rgb, [0, 255, 0]);
    assert_eq!(a.spaces.colors.history.len(), 3);
    for i in 0..200 {
        a.pick_panel([3, 4, i]);
    }
    assert_eq!(a.spaces.colors.history.len(), HISTORY_LIMIT);
    a.h = 480;
    let r = find(&a, Control::History);
    a.dock_scroll(r.left, r.top, -120);
    assert!(a.colors.offset > 0);
    assert_eq!(a.work.doc().version(), ver);
}

#[test]
fn grids_set_all_four_anchors_and_use_selected_neighbor_axes() {
    let mut a = scene(&[Pane::Intermediate, Pane::Approximate]);
    for (i, c) in [[0; 3], [200, 0, 0], [0, 200, 0], [0, 0, 200]]
        .into_iter()
        .enumerate()
    {
        a.work.color(c);
        tap(&mut a, Control::Anchor(i));
        assert_eq!(
            a.grid_color(false, (i % 2) as i32 * 8, (i / 2) as i32 * 8),
            c
        );
    }
    tap(&mut a, Control::Grid(false));
    assert_eq!(a.work.brush.rgb, [50, 50, 50]);
    a.pick_panel([162, 134, 80]);
    let center_color = a.work.brush.rgb;
    assert_eq!(a.grid_color(true, 4, 4), center_color);
    let first = a.grid_color(true, 8, 0);
    tap(&mut a, Control::Axes);
    tap(&mut a, Control::Span);
    let second = a.grid_color(true, 8, 0);
    assert_ne!(first, second);
    let r = find(&a, Control::Grid(true));
    down(&mut a, r.right - 1, r.top);
    a.finish(false);
    assert_eq!(a.work.brush.rgb, second);
    assert_eq!(a.spaces.colors.history[0], second);
}

#[test]
fn mixing_smears_and_undoes_locally() {
    let mut a = scene(&[Pane::Mixing]);
    let ver = a.work.doc().version();
    let history = a.work.e.history_position();
    let (x, y) = center(find(&a, Control::Pad));
    a.work.color([255, 255, 0]);
    tap(&mut a, Control::Pad);
    a.work.color([0, 0, 255]);
    tap(&mut a, Control::Pad);
    tap(&mut a, Control::Mode(MixMode::Pick));
    tap(&mut a, Control::Pad);
    let [r, g, b] = a.work.brush.rgb;
    assert!(g > r && b > r);
    tap(&mut a, Control::MixUndo);
    tap(&mut a, Control::Pad);
    assert_eq!(a.work.brush.rgb, [255, 255, 0]);
    tap(&mut a, Control::Mode(MixMode::Smear));
    down(&mut a, x, y);
    a.motion(x as f32 + 51., y as f32, 1.);
    a.finish(false);
    tap(&mut a, Control::Mode(MixMode::Pick));
    a.work.color([52; 3]);
    down(&mut a, x + 49, y);
    a.finish(false);
    assert_eq!(a.work.brush.rgb, [255, 255, 0]);
    let pixels = a.colors.pad.pixels.clone();
    tap(&mut a, Control::MixClear);
    assert!(a.colors.pad.pixels.is_empty());
    tap(&mut a, Control::MixUndo);
    assert_eq!(a.colors.pad.pixels, pixels);
    tap(&mut a, Control::Mode(MixMode::Paint));
    down(&mut a, x - 50, y);
    a.finish(true);
    assert_eq!(a.colors.pad.pixels, pixels);
    assert_eq!(a.work.doc().version(), ver);
    assert_eq!(a.work.e.history_position(), history);
}

fn test_reference() -> Reference {
    let mut rgba = Vec::new();
    for _ in 0..16 {
        for x in 0..32 {
            rgba.extend(if x < 16 {
                [25, 48, 231, 255]
            } else {
                [235, 91, 31, 255]
            });
        }
    }
    let e = Engine::from_rgba(32, 16, &rgba).unwrap();
    Reference::decode(&e.doc().raster_bytes(Raster::Png, true).unwrap()).unwrap()
}

#[test]
fn sub_view_load_zoom_pan_pick_and_info_are_read_only() {
    assert!(Reference::decode(b"bad").is_err());
    let mut a = scene(&[Pane::SubView, Pane::Info]);
    a.spaces.current.float(Pane::SubView, 350, 200);
    let version = a.work.doc().version();
    let nav = (a.zoom, a.pan);
    a.colors.reference = Some(test_reference());
    let r = find(&a, Control::View);
    let view = |app: &App| app.colors.reference.as_ref().unwrap().frame(r);
    let first = view(&a);
    let (x, y) = center(first);
    a.dock_scroll(x, y, 240);
    let zoomed = view(&a);
    assert!(zoomed.left < first.left);
    down(&mut a, x, y);
    a.motion((x + 36) as f32, y as f32, 1.);
    a.finish(false);
    assert_eq!(view(&a).left, zoomed.left + 36);
    tap(&mut a, Control::Sample);
    down(&mut a, x, y);
    a.finish(false);
    assert_eq!(a.work.brush.rgb, [25, 48, 231]);
    tap(&mut a, Control::Fit);
    assert_eq!(view(&a).left, first.left);
    down(&mut a, x + 40, y);
    a.finish(false);
    assert_eq!(a.work.brush.rgb, [235, 91, 31]);
    assert_eq!(
        a.colors
            .reference
            .as_ref()
            .unwrap()
            .sample(r, r.left, r.top),
        None
    );
    tap(&mut a, Control::Remove);
    assert!(a.colors.reference.is_none());
    a.hover = Some(a.center());
    let (u, v, _) = a.cursor_rgb().unwrap();
    let i = 4 * (u + v * a.work.doc().width());
    a.screen[i..i + 4].copy_from_slice(&[5, 16, 97, 255]);
    assert_eq!(a.cursor_rgb(), Some((u, v, [97, 16, 5])));
    assert_eq!(a.work.doc().version(), version);
    assert_eq!((a.zoom, a.pan), nav);
}
