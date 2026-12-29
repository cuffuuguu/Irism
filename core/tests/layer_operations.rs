use irism_core::*;

fn studio(layers: usize) -> Studio {
    Studio::new(Engine::new(67, 39, layers).unwrap())
}
fn action(w: &mut Studio, key: &str) {
    assert_eq!(w.action(key, ""), Ok(true), "{key}");
}
fn ids(e: &Engine) -> Vec<u32> {
    (0..e.doc().layer_count())
        .map(|i| e.doc().info(i).unwrap().id)
        .collect()
}
#[test]
fn drop_multiple_layers_into_folder_then_rasterize_preserves_visibility_and_masks() {
    let mut w = studio(3);
    w.e.select(2);
    w.e.fill([80, 90, 100, 170]);
    action(&mut w, "layer.folder");
    let group = w.doc().current().id;
    assert!(w.e.select_layer_rows(&[0, 2]));
    assert!(w.e.drop_selected_layers(2, 3));
    assert_eq!(w.e.selected_layers(), [1, 2]);
    assert_eq!(w.doc().current().parent, Some(group));
    assert!(w.e.select(3));
    assert!(!w.e.drop_selected_layers(3, 2));
    assert!(w.e.opacity(180));
    assert!(w.e.select_rect([0, 0, 40, 30], false, Combine::Replace));
    action(&mut w, "mask.add");
    let expected = w.doc().rgba(false);
    action(&mut w, "layer.rasterize");
    assert_eq!(w.doc().current().kind, Kind::Paint);
    assert_eq!(w.doc().current().id, group);
    assert!(w.doc().current().mask);
    assert_eq!(w.doc().rgba(false), expected);
    action(&mut w, "undo");
    assert_eq!(w.doc().layer_count(), 4);
    assert_eq!(w.doc().current().kind, Kind::Group);
}
#[test]
fn transfer_and_live_adjustments_do_not_orphan_existing_clips() {
    let mut w = studio(2);
    w.e.fill([100, 50, 25, 100]);
    w.e.select(1);
    w.e.fill([20, 30, 40, 255]);
    action(&mut w, "layer.clip");
    let expected = w.doc().rgba(false);
    action(&mut w, "layer.transfer");
    assert_eq!(w.doc().active(), 1);
    assert_eq!(w.doc().pixel(1, 0, 0), [0; 4]);
    assert_eq!(w.doc().rgba(false), expected);
    action(&mut w, "undo");
    w.e.select(0);
    action(&mut w, "tone.invert");
    assert_eq!(w.doc().active(), 2);
    assert_eq!(&w.doc().rgba(false)[..4], &[235, 225, 215, 100]);
    w.e.select(1);
    w.e.lock(true);
    assert!(!w.e.can_transfer_down());
}
#[test]
fn one_step_properties_and_selection_do_not_leak_between_pages() {
    let mut w = studio(3);
    assert!(w.e.select_layer_rows(&[1, 2]));
    let mut settings = LayerProperties::from(w.doc().current());
    settings.name = "漸層".to_string();
    settings.opacity = 120;
    settings.locked = true;
    settings.blend = Blend::Multiply;
    assert!(w.e.set_layer_properties(settings));
    assert_eq!(w.e.history_position(), (1, 1));
    assert_eq!(w.doc().current().opacity, 120);
    assert_eq!(w.doc().current().blend, Blend::Multiply);
    assert_eq!(w.doc().info(2).unwrap().opacity, 255);
    assert!(w.e.add_page(true));
    assert_eq!(w.e.selected_layers(), [1]);
    assert!(w.e.switch_page(0));
    assert_eq!(w.e.selected_layers(), [1]);
}
#[test]
fn panel_selection_anchor_toggle_and_multilayer_undo() {
    let mut w = studio(6);
    assert!(w.e.select_layer_modified(2, true, false));
    assert_eq!(w.e.selected_layers(), [0, 2]);
    assert!(w.e.select_layer_modified(5, false, true));
    assert_eq!(w.e.selected_layers(), [2, 3, 4, 5]);
    assert!(w.e.select_layer_modified(4, false, true));
    assert_eq!(w.e.selected_layers(), [2, 3, 4]);
    assert!(w.e.select_layer_modified(3, true, false));
    assert_eq!(w.e.selected_layers(), [2, 4]);
    action(&mut w, "layer.front");
    assert_eq!(ids(&w.e), [1, 2, 4, 6, 3, 5]);
    assert_eq!(w.e.selected_layers(), [4, 5]);
    action(&mut w, "layer.duplicate");
    assert_eq!(ids(&w.e), [1, 2, 4, 6, 3, 7, 5, 8]);
    assert_eq!(w.e.selected_layers(), [5, 7]);
    action(&mut w, "layer.remove");
    assert_eq!(ids(&w.e), [1, 2, 4, 6, 3, 5]);
    action(&mut w, "undo");
    assert_eq!(ids(&w.e), [1, 2, 4, 6, 3, 7, 5, 8]);
    assert_eq!(w.e.selected_layers().len(), 1);
    action(&mut w, "undo");
    action(&mut w, "undo");
    assert_eq!(ids(&w.e), [1, 2, 3, 4, 5, 6]);
}
#[test]
fn nested_group_selection_and_locked_descendants() {
    let mut w = studio(4);
    assert!(w.e.select_layer_rows(&[0, 2]));
    action(&mut w, "layer.group");
    assert_eq!(ids(&w.e), [2, 1, 3, 5, 4]);
    assert_eq!(w.doc().depth(2), 1);
    assert!(w.e.select_layer_rows(&[2, 3]));
    action(&mut w, "layer.duplicate");
    assert_eq!(w.doc().layer_count(), 8);
    assert_eq!(w.doc().info(5).unwrap().parent, Some(8));
    assert!(w.e.select(5));
    action(&mut w, "layer.lock");
    assert!(w.e.select(6));
    let original = w.doc().encode();
    for key in [
        "layer.remove",
        "layer.merge",
        "layer.merge_visible",
        "layer.flatten",
    ] {
        assert_eq!(w.action(key, ""), Ok(false), "{key}");
        assert_eq!(original, w.doc().encode());
    }
    assert!(w.e.select(3));
    action(&mut w, "layer.lock");
    assert!(w.e.select(1));
    for key in [
        "layer.remove",
        "mask.hide",
        "layer.duplicate",
        "layer.folder",
    ] {
        assert_eq!(w.action(key, ""), Ok(false), "{key}");
    }
}
#[test]
fn empty_group_mask_selection_and_find() {
    let mut w = studio(1);
    action(&mut w, "layer.folder");
    assert_eq!(w.doc().current().kind, Kind::Group);
    action(&mut w, "layer.add");
    assert_eq!(w.doc().depth(1), 1);
    assert!(w.e.fill([91, 87, 123, 150]));
    assert!(w.e.rename("Yuki 雪"));
    assert!(w.e.select_rect([0, 0, 20, 21], false, Combine::Replace));
    action(&mut w, "mask.add");
    action(&mut w, "mask.invert");
    assert_eq!(w.doc().mask_at(1, 65, 4), 255);
    assert_eq!(w.doc().mask_at(1, 2, 3), 0);
    action(&mut w, "mask.select");
    assert_eq!(w.e.selection().unwrap().sample(3, 3), 0);
    action(&mut w, "mask.invert");
    action(&mut w, "layer.opaque");
    let s = w.e.selection().unwrap();
    assert_eq!(s.bounds(), [0, 0, 20, 21]);
    assert_eq!(s.sample(5, 5), 150);
    assert_eq!(w.doc().find_layers(" YUKI ", LayerFilter::Masked), [1]);
    assert_eq!(w.doc().find_layers("雪", LayerFilter::Any), [1]);
    action(&mut w, "layer.choose.6");
    assert_eq!(w.doc().current().kind, Kind::Group);
    action(&mut w, "layer.opaque");
    assert_eq!(w.e.selection().unwrap().sample(6, 7), 150);
    assert!(w.action("layer.find", "yuki").unwrap());
    action(&mut w, "layer.draft");
    assert!(w.doc().rgba(false).iter().all(|x| *x == 0));
    assert!(w.doc().preview(false).iter().any(|x| *x != 0));
    assert_eq!(w.doc().find_layers("", LayerFilter::Draft), [1]);
}
#[test]
fn live_tone_roundtrip_masks_clipping_and_dirty_region() {
    let mut w = studio(1);
    assert!(w.e.fill([20, 90, 140, 160]));
    let original = w.doc().rgba(false);
    assert!(w.e.select_rect([0, 0, 20, 10], false, Combine::Replace));
    let mut surface = vec![0; 67 * 39 * 4];
    w.e.render(&mut surface, false);
    action(&mut w, "tone.invert");
    assert_eq!(w.doc().current().kind, Kind::Adjustment);
    assert_eq!(w.doc().pixel(0, 1, 1), [20, 90, 140, 160]);
    assert_eq!(&w.doc().rgba(false)[..4], &[235, 165, 115, 160]);
    assert_eq!(
        &w.doc().rgba(false)[65 * 4..66 * 4],
        &original[65 * 4..66 * 4]
    );
    assert!(w.e.render(&mut surface, false) > 0);
    assert_eq!(surface, w.doc().rgba(true));
    assert!(w.e.opacity(128));
    assert!(w.e.clipping(true));
    let adjusted = w.doc().rgba(false);
    assert_eq!(&adjusted[..4], &[128, 128, 127, 160]);
    let doc = w.doc().encode();
    let reopened = Engine::decode(&doc).unwrap();
    assert_eq!(reopened.doc().rgba(false), adjusted);
    assert_eq!(
        reopened.doc().current().adjustment,
        Some(ToneAdjustment::Invert)
    );
    assert!(w.e.edit_tone_layer(ToneAdjustment::Greyscale));
    assert!(w.e.render(&mut surface, false) > 0);
    assert_eq!(surface, w.doc().rgba(true));
    action(&mut w, "undo");
    assert_eq!(w.doc().rgba(false), adjusted);
    action(&mut w, "layer.visible");
    assert_eq!(w.doc().rgba(false), original);
    assert!(w.e.select(0));
    w.e.deselect();
    assert!(w.e.fill([255, 0, 0, 255]));
    assert!(w.e.select(1));
    action(&mut w, "layer.visible");
    assert_eq!(&w.doc().rgba(false)[..4], &[127, 128, 128, 255]);
}
#[test]
fn adjustment_validation_curve_identity_and_preview_isolation() {
    let mut w = studio(1);
    assert!(w.e.fill([128, 64, 192, 255]));
    let before = w.doc().encode();
    let identity = ToneAdjustment::Curves([0, 64, 128, 192, 255]);
    assert_eq!(identity.ramp(), std::array::from_fn(|n| n as u8));
    assert!(w.action("tone.levels", "0 0 100 0 255").is_err());
    assert!(w.action("tone.hsv", "360 0 0").is_err());
    assert!(!w.e.add_tone_layer(ToneAdjustment::Posterize(1), Lang::En));
    assert_eq!(before, w.doc().encode());
    for (key, op) in ToneAdjustment::PRESETS {
        for l in [Lang::Zh, Lang::Ja, Lang::En] {
            let values = op
                .controls(l)
                .into_iter()
                .map(|c| c.value)
                .collect::<Vec<_>>();
            assert_eq!(op.with_values(&values), Some(op));
            assert!(!op.title(l).is_empty());
        }
        let mut preview = TonePreview::new(&w.e, op, false, 128).unwrap();
        assert_eq!(preview.dimensions(), (67, 39));
        assert_eq!(preview.render(None), w.doc().rgba(true));
        let expected = preview.render(Some(op));
        assert_eq!(before, w.doc().encode());
        let mut copy = Studio::new(Engine::decode(&before).unwrap());
        action(&mut copy, key);
        assert_eq!(copy.doc().rgba(true), expected);
    }
    assert!(w.action("tone.curves", "0 64 193 200 255").unwrap());
    assert_eq!(&w.doc().rgba(false)[..4], &[193, 64, 200, 255]);
    assert!(w.action("tone.edit", "0 64 160 192 255").unwrap());
    assert_eq!(&w.doc().rgba(false)[..4], &[160, 64, 192, 255]);
}
#[test]
fn adjustment_isolated_to_siblings_and_unchanged_export_source() {
    let mut w = studio(1);
    assert!(w.e.fill([200, 210, 220, 255]));
    action(&mut w, "layer.folder");
    action(&mut w, "layer.add");
    assert!(w.e.select_rect([0, 0, 1, 1], false, Combine::Replace));
    assert!(w.e.fill([10, 20, 30, 255]));
    w.e.deselect();
    action(&mut w, "tone.invert");
    let rgba = w.doc().rgba(false);
    assert_eq!(&rgba[..8], &[245, 235, 225, 255, 200, 210, 220, 255]);
    let bytes = w.doc().encode();
    let baked = w.doc().bake_adjustments_for_export().unwrap();
    assert_eq!(baked.rgba(false), rgba);
    assert_eq!(w.doc().encode(), bytes);
    assert!(baked.bake_adjustments_for_export().is_none());
    assert!(Engine::decode(&baked.encode()).is_ok());
    action(&mut w, "layer.merge");
    assert_eq!(w.doc().rgba(false), rgba);
    assert_eq!(w.doc().depth(1), 1);
    action(&mut w, "undo");
    assert_eq!(w.doc().current().adjustment, Some(ToneAdjustment::Invert));
}
#[test]
fn merge_visible_preserves_hidden_and_helpers_flatten_protects_them() {
    let mut w = studio(4);
    for (i, c) in [
        [20, 10, 5, 120],
        [10, 110, 20, 255],
        [200, 20, 80, 106],
        [20, 30, 230, 255],
    ]
    .into_iter()
    .enumerate()
    {
        assert!(w.e.select(i));
        assert!(w.e.fill(c));
    }
    action(&mut w, "layer.reference");
    assert!(w.e.select(1));
    action(&mut w, "layer.visible");
    let original = w.doc().rgba(false);
    action(&mut w, "layer.stamp");
    assert_eq!(w.doc().layer_count(), 5);
    assert_eq!(w.doc().layer_rgba(4).unwrap(), original);
    action(&mut w, "undo");
    assert!(!w.e.can_combine_layers(LayerMerge::Flatten));
    action(&mut w, "layer.merge_visible");
    assert_eq!(w.doc().layer_count(), 3);
    assert!(w.doc().info(0).unwrap().hidden);
    assert_eq!(w.doc().info(1).unwrap().role, Role::Reference);
    assert_eq!(w.doc().rgba(false), original);
    action(&mut w, "undo");
    assert_eq!(w.doc().layer_count(), 4);
    assert!(w.e.select(3));
    action(&mut w, "layer.reference");
    let before = w.doc().rgba(true);
    action(&mut w, "layer.flatten");
    assert_eq!(w.doc().layer_count(), 1);
    assert_eq!(w.doc().rgba(false), before);
    action(&mut w, "undo");
    assert_eq!(w.doc().layer_count(), 4);
}
#[test]
fn single_edit_merge_selected_and_localized_menu_coverage() {
    let mut w = studio(3);
    assert!(w.e.fill([33, 28, 222, 100]));
    assert!(w.e.select(2));
    assert!(w.e.fill([94, 126, 3, 200]));
    let before = w.doc().rgba(false);
    assert!(w.e.select_layer_rows(&[2, 0]));
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        w.prefs.lang = lang;
        let menus = w.menus();
        let main = menus.iter().find(|m| m.key == "layer").unwrap();
        for item in &main.items {
            if let Some(menu) = item.key.strip_prefix("menu.") {
                assert!(menus.iter().any(|m| m.key == menu && !m.items.is_empty()));
            }
            assert!(!item.title.is_empty());
        }
        assert!(
            main.items
                .iter()
                .any(|i| i.key == "layer.merge_selected" && i.enabled)
        );
    }
    assert_eq!(
        w.prefs.shortcut("CTRL+SHIFT+E").as_deref(),
        Some("layer.merge_visible")
    );
    let pos = w.e.history_position().0;
    action(&mut w, "layer.merge_selected");
    assert_eq!(w.doc().rgba(false), before);
    assert_eq!(w.doc().layer_count(), 2);
    assert_eq!(w.e.history_position().0, pos + 1);
    action(&mut w, "undo");
    assert_eq!(w.doc().layer_count(), 3);
}
