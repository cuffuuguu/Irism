use irism_core::{coach::*, *};
use std::sync::atomic::AtomicBool;

fn capture(s: &Studio) -> Study {
    Study::capture(s.doc(), s.e.selection(), &AtomicBool::new(false)).unwrap()
}

#[test]
fn artwork_trial_scales_the_mark_but_accepts_the_document_size() {
    let mut work = Studio::new(Engine::new(1440, 960, 1).unwrap());
    work.choose(Tool::Ink);
    work.brush.rgb = [0; 3];
    let study = capture(&work);
    let mut pad = study.pad(&work);
    assert_eq!(pad.doc().width(), 720);
    pad.brush.diameter = 80.;
    assert!(study.begin_trial(&mut pad, Sample::new(360., 240., 1.), false));
    assert!(pad.finish());
    assert!(pad.doc().pixel(0, 370, 240)[0] < 128);
    assert_eq!(pad.doc().pixel(0, 390, 240)[0], 255);
    assert!(accept_brush(&mut work, &pad));
    assert_eq!(work.brush.diameter, 80.);
    assert!(!work.e.can_undo());
}

#[test]
fn scanned_lines_use_stable_tapered_strokes_and_ignore_negated_blur() {
    let pixels = (0..128 * 88)
        .flat_map(|i| {
            let value = if (i % 128 == 30 && i / 128 % 10 != 0) || i % 107 == 0 {
                40
            } else {
                245
            };
            [value, value, value, 255]
        })
        .collect::<Vec<u8>>();
    let studio = Studio::new(Engine::from_rgba(128, 88, &pixels).unwrap());
    let before = studio.doc().encode();
    let area = capture(&studio);
    let mut lessons = std::collections::HashSet::new();
    for (l, phrase) in [
        (Lang::Zh, "掃描進來的鉛筆線想清理乾淨，不要模糊"),
        (Lang::ZhHans, "想把扫描线稿整理干净，不想用模糊笔"),
        (Lang::Ja, "スキャンした線画をきれいにしたい。ぼかさないで"),
        (
            Lang::En,
            "Clean up my scanned pencil sketch without blurring it",
        ),
        (
            Lang::Ko,
            "스캔한 선화를 깔끔하게 정리하고 싶어. 흐리게 하지 말고",
        ),
    ] {
        let mut req = Request {
            phrase: phrase.into(),
            ..Default::default()
        };
        let advice = area.recommend(&req);
        assert_eq!(
            (advice.material, advice.stage, advice.effect),
            (Material::LineArt, Stage::Detail, Effect::Sharp),
            "{phrase}"
        );
        assert!(!advice.ambiguous);
        assert!(advice.reason(l).is_some());
        assert_eq!(
            advice.offers.map(|o| o.tool),
            [Tool::Ink, Tool::Pencil, Tool::Marker]
        );
        let nib = advice.offers[0];
        assert!(nib.size <= 3. && nib.dynamics.stabilizer >= 0.3);
        for offer in advice.offers {
            assert!(offer.dynamics.valid());
            assert!(lessons.insert(offer.practice(l, advice.material)));
        }
        req.edge = Edge::Soft;
        assert_eq!(area.recommend(&req).offers[0].tool, Tool::Airbrush);
    }
    assert_eq!(studio.doc().encode(), before);
}

#[test]
fn lift_hair_at_the_roots_before_adding_strands_and_respect_excluded_tools() {
    let area = capture(&Studio::new(Engine::new(250, 250, 1).unwrap()));
    for (l, phrase) in [
        (Lang::Zh, "髮絲扁塌，想畫得更蓬鬆，不要噴槍"),
        (Lang::ZhHans, "头发不够蓬松，不用喷枪"),
        (Lang::Ja, "髪をふんわり。エアブラシは使わないで"),
        (Lang::En, "My hair is not fluffy enough. No airbrush"),
        (Lang::Ko, "머리카락을 풍성하게. 에어브러시 없이"),
    ] {
        let mut req = Request {
            phrase: phrase.into(),
            ..Default::default()
        };
        let a = area.recommend(&req);
        assert_eq!(
            (a.stage, a.material, a.effect),
            (Stage::Model, Material::Hair, Effect::Volume),
            "{phrase}"
        );
        assert_eq!(a.offers[0].tool, Tool::Flat);
        assert!(a.offers.iter().all(|o| o.tool != Tool::Airbrush));
        assert!(a.reason(l).is_some());
        req.stage = Stage::Detail;
        let b = area.recommend(&req);
        assert_eq!(b.offers[0].tool, Tool::Ink);
        assert!(a.offers[0].size > b.offers[0].size);
        assert_ne!(
            a.offers[0].practice(l, a.material),
            b.offers[0].practice(l, b.material)
        );
    }
    for (phrase, effect, material) in [
        ("不要蓬鬆，想要俐落的髮絲", Effect::Sharp, Material::Hair),
        (
            "Not fluffy hair, but polished metal highlights",
            Effect::Glint,
            Material::Metal,
        ),
        ("想用冷暖藏色保持衣褶明暗", Effect::Tint, Material::Fabric),
        ("臉頰想保持明度，只調冷暖", Effect::Tint, Material::Skin),
    ] {
        let a = area.recommend(&Request {
            phrase: phrase.into(),
            ..Default::default()
        });
        assert_eq!((a.effect, a.material), (effect, material), "{phrase}");
        if effect == Effect::Tint {
            assert_eq!(a.offers[0].tool, Tool::Glaze);
        }
    }
}

#[test]
fn trial_copies_an_imported_nib_and_accepts_it_only_on_request() {
    let tip = image::RgbaImage::from_fn(24, 24, |x, _| {
        image::Rgba([45, 64, 33, if x < 8 { 255 } else { 0 }])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    tip.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let mut pack =
        decode_brushes(std::path::Path::new("trial tip.png"), &bytes.into_inner()).unwrap();
    let mut original = Studio::new(Engine::new(720, 420, 1).unwrap());
    original.select_brush(pack.brushes.remove(0)).unwrap();
    original.prefs.gamma = 1.75;
    let mut pad = blank_pad(&original);
    assert_eq!(pad.brush_title(), "trial tip");
    let tap = |s: &mut Studio| {
        assert!(s.begin(Sample::new(120., 60., 0.8).pen(30., 32., 0), false, None));
        assert!(s.finish());
    };
    tap(&mut pad);
    assert!(!original.e.can_undo());
    tap(&mut original);
    let expected = original.doc().rgba(false);
    assert_eq!(pad.doc().rgba(false), expected);
    let mut other = Studio::new(Engine::new(720, 420, 1).unwrap());
    other.prefs.gamma = original.prefs.gamma;
    assert!(accept_brush(&mut other, &pad));
    assert_eq!(other.brush_title(), "trial tip");
    tap(&mut other);
    assert_eq!(other.doc().rgba(false), expected);
    let offer = capture(&original).recommend(&Request::default()).offers[0];
    offer.try_on(&mut pad);
    assert_ne!(pad.brush_title(), "trial tip");
    assert_eq!(original.brush_title(), "trial tip");
}

#[test]
fn optional_skin_hint_depends_on_the_scene_in_all_languages() {
    let s = Studio::new(Engine::new(48, 48, 1).unwrap());
    let a = capture(&s);
    let warm = Some([210, 162, 57]);
    let cool = Some([41, 62, 176]);
    for l in [Lang::Zh, Lang::Ja, Lang::En] {
        let evening = Lesson::Light.practice(l, &a, warm, cool);
        let moon = Lesson::Light.practice(l, &a, cool, warm);
        let diffuse = Lesson::Light.practice(l, &a, warm, warm);
        assert_ne!(evening, moon);
        assert_ne!(moon, diffuse);
        assert_ne!(evening, diffuse);
    }
}

#[test]
fn small_art_only_lasso_excludes_neighbours_helpers_and_holes() {
    let mut s = Studio::new(Engine::new(154, 121, 1).unwrap());
    s.e.fill([20, 45, 90, 255]);
    s.e.select_lasso(
        &[[49., 40.], [111., 40.], [111., 92.], [69., 92.], [49., 66.]],
        Combine::Replace,
    );
    s.e.select_rect([71, 56, 84, 81], false, Combine::Subtract);
    s.e.fill([188, 120, 63, 255]);
    for role in [Role::Practice, Role::Reference] {
        s.e.add_layer("ignore");
        s.e.role(role);
        s.e.fill([12, 255, 0, 255]);
    }
    let initial = s.doc().encode();
    let study = capture(&s);
    assert!(study.selected);
    assert_eq!(study.local.mean, [188, 120, 63]);
    assert_eq!(study.nearby.unwrap().mean, [20, 45, 90]);
    assert!(study.local.warmth > 0);
    assert!(study.nearby.unwrap().warmth < 0);
    assert_eq!(study.local.edges, 0);
    assert_eq!(study.page.rgba(), s.doc().rgba(true));
    let mut pad = study.pad(&s);
    assert!(!pad.e.can_undo());
    assert!(pad.e.fill([255, 0, 255, 255]));
    let trial = pad.doc().rgba(true);
    let after = study.after(&trial).unwrap();
    assert_eq!(study.read_trial(&trial).unwrap().mean, [255, 0, 255]);
    for (i, c) in after.rgba().as_chunks::<4>().0.iter().enumerate() {
        let expected = if s.e.selection().unwrap().sample(i % 154, i / 154) > 0 {
            [255, 0, 255, 255]
        } else {
            [20, 45, 90, 255]
        };
        assert_eq!(*c, expected);
    }
    assert!(pad.e.undo());
    assert_eq!(
        study.after(&pad.doc().rgba(true)).unwrap().rgba(),
        study.page.rgba()
    );
    assert_eq!(s.doc().encode(), initial);
}

#[test]
fn antialiased_selection_is_weighted_once_for_sampling_and_respects_partial_paint() {
    let mut s = Studio::new(Engine::new(154, 121, 1).unwrap());
    s.e.fill([20, 45, 90, 255]);
    s.e.select_rect([49, 40, 111, 92], true, Combine::Replace);
    s.e.fill([188, 120, 63, 255]);
    let a = capture(&s);
    let mut red = 0u64;
    let mut count = 0u64;
    for (i, p) in s.doc().rgba(true).as_chunks::<4>().0.iter().enumerate() {
        let weight = u64::from(s.e.selection().unwrap().sample(i % 154, i / 154));
        red += u64::from(p[0]) * weight;
        count += weight;
    }
    assert_eq!(a.local.mean[0], ((red + count / 2) / count) as u8);
    let mut pad = a.pad(&s);
    pad.e.fill([255, 0, 255, 255]);
    s.e.fill([255, 0, 255, 255]);
    assert_eq!(
        a.after(&pad.doc().rgba(true)).unwrap().rgba(),
        s.doc().rgba(true)
    );
}

#[test]
fn phrase_stage_is_advisory_and_substrings_do_not_suggest_skin() {
    let a = capture(&Studio::new(Engine::new(56, 56, 1).unwrap()));
    for phrase in [
        "細化蓬鬆的頭髮",
        "ふわっとした髪の仕上げ",
        "Detail fluffy hair",
    ] {
        let mut req = Request {
            phrase: phrase.into(),
            ..Request::default()
        };
        let r = a.recommend(&req);
        assert_eq!(
            (r.stage, r.material, r.offers[0].tool),
            (Stage::Detail, Material::Hair, Tool::Ink)
        );
        req.stage = Stage::Model;
        assert_eq!(a.recommend(&req).offers[0].tool, Tool::Flat);
    }
    for phrase in ["粗糙肌理", "rough surface"] {
        let req = Request {
            phrase: phrase.into(),
            ..Request::default()
        };
        assert_eq!(a.recommend(&req).material, Material::General);
    }
}

#[test]
fn three_languages_stages_and_explicit_edge_correction() {
    let mut s = Studio::new(Engine::new(800, 200, 1).unwrap());
    s.e.fill([104, 104, 104, 255]);
    let study = capture(&s);
    assert!(study.recommend(&Request::default()).ambiguous);
    for (l, text) in [
        (Lang::Zh, "想畫出蓬鬆感"),
        (Lang::Ja, "ふわっとした感じ"),
        (Lang::En, "Soft, fluffy locks"),
    ] {
        let mut request = Request {
            phrase: text.into(),
            material: Material::Hair,
            ..Request::default()
        };
        let a = study.recommend(&request);
        assert_eq!(a.stage, Stage::Model);
        assert_eq!(a.effect, Effect::Volume);
        assert_eq!(a.offers[0].tool, Tool::Flat);
        request.stage = Stage::Detail;
        let b = study.recommend(&request);
        assert_eq!(b.offers[0].tool, Tool::Ink);
        assert!(b.offers[0].size < a.offers[0].size);
        for (i, c) in b.offers.iter().enumerate() {
            assert!(c.dynamics.valid());
            assert!(!c.practice(l, b.material).is_empty());
            assert!(b.offers[..i].iter().all(|prior| prior.tool != c.tool));
        }
        request.material = Material::Mist;
        request.edge = Edge::Soft;
        assert_eq!(study.recommend(&request).offers[0].tool, Tool::Airbrush);
        request.material = Material::Metal;
        request.edge = Edge::Crisp;
        assert_eq!(study.recommend(&request).offers[0].tool, Tool::Ink);
    }
}

#[test]
fn pressure_and_nib_are_identical_with_independent_history_and_favourites() {
    let mut s = Studio::new(Engine::new(720, 420, 1).unwrap());
    s.e.fill([10, 145, 5, 255]);
    s.e.undo();
    s.choose(Tool::Pencil);
    s.brush.diameter = 34.;
    s.prefs.gamma = 1.92;
    s.dynamics.stabilizer = 0.42;
    for name in ["first", "second"] {
        s.prefs.favorites.push(StoredBrush {
            library_id: None,
            tip_controls: None,
            name: name.into(),
            tool: s.tool,
            size: s.brush.diameter,
            opacity: s.brush.opacity,
            dynamics: s.dynamics,
        });
    }
    let initial = serde_json::to_vec(&s.prefs).unwrap();
    let mut p = blank_pad(&s);
    let draw = |pad: &mut Studio| {
        assert!(pad.begin(Sample::new(50., 87., 0.32).pen(-16., 35., 7), false, None));
        pad.update(Sample::new(200., 87., 0.77).pen(-11., 26., 14));
        assert!(pad.finish());
    };
    draw(&mut p);
    assert!(s.e.can_redo() && !s.e.can_undo());
    assert_eq!(serde_json::to_vec(&s.prefs).unwrap(), initial);
    draw(&mut s);
    assert_eq!(s.doc().rgba(false), p.doc().rgba(false));
    let orig = s.doc().encode();
    assert!(p.e.undo());
    assert!(p.e.redo());
    s.choose(Tool::Lasso);
    assert_eq!(blank_pad(&s).tool, Tool::Pencil);
    let offer = capture(&s)
        .recommend(&Request {
            stage: Stage::Block,
            ..Request::default()
        })
        .offers[0];
    offer.try_on(&mut p);
    assert_eq!(s.tool, Tool::Lasso);
    p.brush.rgb = [120, 101, 56];
    let fg = s.brush.rgb;
    assert!(accept_brush(&mut s, &p));
    assert_eq!(s.brush.rgb, fg);
    assert_eq!(s.tool, offer.tool);
    assert_eq!(s.dynamics, p.dynamics);
    assert_eq!(s.brush.diameter, p.brush.diameter);
    assert_eq!(s.doc().encode(), orig);
    assert_eq!(
        s.prefs
            .favorites
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        ["first", "second"]
    );
}

#[test]
fn stable_value_picker_and_context_sensitive_palette() {
    let mut p = Picker::new([209, 124, 67]);
    let base = p.rgb();
    p.toggle_lock();
    for i in 0..720 {
        p.hsv[0] = i as f32;
        assert!(grey(p.rgb()).abs_diff(grey(base)) <= 1);
    }
    let last = p.rgb();
    p.toggle_lock();
    assert_eq!(p.rgb(), last);
    let mut s = Studio::new(Engine::new(75, 49, 1).unwrap());
    s.e.fill([138, 148, 161, 255]);
    let study = capture(&s);
    let evening = study.palette(last, Some([244, 129, 60]), Some([118, 80, 51]));
    let moon = study.palette(last, Some([75, 99, 232]), Some([4, 135, 243]));
    for i in 0..4 {
        assert_ne!(evening[i], moon[i]);
    }
    assert!(grey(evening[0].1).abs_diff(study.local.value) <= 1);
    assert!(grey(evening[1].1) < grey(evening[0].1));
    assert!(grey(evening[2].1) > grey(evening[0].1));
    assert!(warmth(evening[3].1) > warmth(moon[3].1));
}

#[test]
fn both_glaze_directions_preserve_fold_values_and_leave_art_untouched() {
    let mut src = vec![];
    for _ in 0..48 {
        for v in [62, 127, 198] {
            src.extend([v, v, v, 255].repeat(32));
        }
    }
    let s = Studio::new(Engine::from_rgba(96, 48, &src).unwrap());
    let study = capture(&s);
    for (from, to) in [(6., 90.), (90., 6.)] {
        let mut pad = study.pad(&s);
        pad.choose(Tool::Glaze);
        pad.brush.diameter = 16.;
        pad.brush.rgb = [146, 54, 193];
        pad.begin(Sample::new(from, 24., 1.), false, None);
        pad.update(Sample::new(to, 24., 1.));
        assert!(pad.finish());
        let after = study.after(&pad.doc().rgba(true)).unwrap();
        for (x, v) in [(16, 62), (48, 127), (80, 198)] {
            let pos = (24 * 96 + x) * 4;
            let c: Rgb = after.rgba()[pos..pos + 3].try_into().unwrap();
            assert!(c[2] > c[1]);
            assert!(grey(c).abs_diff(v) <= 1);
        }
        assert_eq!(after.rgba()[0..96 * 12 * 4], src[0..96 * 12 * 4]);
        assert_eq!(s.doc().rgba(true), src);
    }
}

#[test]
fn cancellation_and_bounded_large_crop_projection() {
    let mut s = Studio::new(Engine::new(4096, 1025, 1).unwrap());
    assert!(Study::capture(s.doc(), None, &AtomicBool::new(true)).is_none());
    s.e.select_rect([80, 25, 4015, 987], false, Combine::Replace);
    let a = capture(&s);
    assert!(a.crop.width() <= 720 && a.crop.height() <= 480);
    assert!(a.page.width() <= 280 && a.page.height() <= 180);
    assert_eq!(a.after(a.crop.rgba()).unwrap().rgba(), a.page.rgba());
    assert!(a.after(&[0; 8]).is_none());
    assert!(a.read_trial(&[]).is_none());
}
