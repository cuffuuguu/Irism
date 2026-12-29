use irism_core::*;
use std::f32::consts::TAU;

fn studio() -> Studio {
    let mut s = Studio::new(Engine::new(256, 244, 1).unwrap());
    s.brush = Brush {
        diameter: 5.,
        rgb: [29, 138, 106],
        opacity: 218,
        ..Brush::default()
    };
    s
}
fn path(points: &[[f32; 2]]) -> Vec<Sample> {
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let t = i as f32 / (points.len() - 1) as f32;
            Sample::new(p[0], p[1], 0.15 + 0.8 * t).pen(20. * t, -15., i as u32 * 5)
        })
        .collect()
}
fn line() -> Vec<Sample> {
    path(
        &(0..=80)
            .map(|i| {
                let t = i as f32 / 80.;
                [26. + 190. * t, 60. + 31. * t + 3.7 * (TAU * 2. * t).sin()]
            })
            .collect::<Vec<_>>(),
    )
}
fn oval(x: f32, y: f32, angle: f32, phase: f32, winding: f32) -> Vec<Sample> {
    let (s, c) = angle.sin_cos();
    path(
        &(0..=120)
            .map(|i| {
                let t = i as f32 / 120.;
                let a = phase + winding * TAU * t.powf(1.4);
                let jitter = 1. + 0.023 * (a * 7.).sin();
                let (u, v) = (x * a.cos() * jitter, y * a.sin() * jitter);
                [128. + u * c - v * s, 122. + v * c + u * s]
            })
            .collect::<Vec<_>>(),
    )
}
fn polygon(points: &[[f32; 2]]) -> Vec<Sample> {
    let mut list = vec![points[0]];
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        for j in 1..=22 {
            let t = j as f32 / 22.;
            list.push([
                a[0] + (b[0] - a[0]) * t + 1.25 * (4. * TAU * t).sin(),
                a[1] + (b[1] - a[1]) * t + 1.1 * (TAU * t).sin(),
            ]);
        }
    }
    path(&list)
}
fn trace(s: &mut Studio, points: &[Sample]) {
    assert!(s.begin(points[0], false, None));
    for &p in &points[1..] {
        s.update(p);
    }
}

#[test]
fn reversible_live_fit_pressure_and_comparison() {
    let mut s = studio();
    s.prefs.gamma = 1.35;
    s.dynamics.stabilizer = 0.52;
    s.dynamics.opacity_pressure = 0.65;
    s.dynamics.nib = Nib::Flat;
    let points = line();
    trace(&mut s, &points);
    let mut pixels = vec![0; 256 * 244 * 4];
    s.render(&mut pixels, true).unwrap();
    let hand = pixels.clone();
    let mut fit = s.fit_stroke(false).unwrap();
    assert!(fit.live());
    assert_eq!(fit.kind(), FitKind::Line);
    fit.render(&mut s, &mut pixels, true).unwrap();
    assert_ne!(pixels, hand);
    assert!(s.e.snapshot().is_none());
    assert_eq!(s.e.history_position(), (0, 0));
    fit.invalidate(&mut s);
    s.render(&mut pixels, true).unwrap();
    assert_eq!(pixels, hand);
    assert!(fit.constrain(&mut s, true));
    fit.render(&mut s, &mut pixels, true).unwrap();
    assert!(fit.apply(&mut s));
    assert!(!s.busy());
    assert_eq!(s.e.history_position(), (2, 2));
    let fitted = s.doc().traces(0).unwrap()[0].clone();
    assert_eq!(fitted.brush, s.brush);
    assert_eq!(fitted.dynamics, s.dynamics);
    let a = fitted.path.first().unwrap();
    let b = fitted.path.last().unwrap();
    assert!(((b.y - a.y).atan2(b.x - a.x).to_degrees() - 15.).abs() < 0.005);
    let mut fresh = vec![0; pixels.len()];
    s.e.invalidate();
    s.render(&mut fresh, true).unwrap();
    assert_eq!(fresh, pixels);
    let output = s.doc().rgba(false);
    assert!(s.e.undo());
    let original = s.doc().traces(0).unwrap()[0].clone();
    assert_eq!(fitted.path.len(), original.path.len());
    for (a, b) in fitted.path.iter().zip(&original.path) {
        assert_eq!(
            (a.pressure, a.tilt_x, a.tilt_y, a.ms),
            (b.pressure, b.tilt_x, b.tilt_y, b.ms)
        );
    }
    assert_ne!(s.doc().rgba(false), output);
    assert!(s.e.redo());
    assert_eq!(s.doc().rgba(false), output);
    assert!(s.e.undo());
    assert!(s.e.undo());
    assert_eq!(s.doc().tile_count(), 0);
}

#[test]
fn circular_and_rotated_elliptical_loops_with_uneven_packet_spacing() {
    for winding in [-1., 1.] {
        for angle in [0., 0.36, 1.44, 2.81] {
            let mut s = studio();
            trace(&mut s, &oval(83., 42., angle, -0.6, winding));
            assert!(s.finish());
            let mut fit = s.fit_stroke(false).unwrap();
            assert_eq!(fit.kind(), FitKind::Ellipse);
            assert!(fit.constrain(&mut s, true));
            assert_eq!(fit.kind(), FitKind::Circle);
            assert!(fit.apply(&mut s));
            let points = &s.doc().traces(0).unwrap()[0].path;
            let end = points.last().unwrap();
            assert_eq!((points[0].x, points[0].y), (end.x, end.y));
            for p in points {
                assert!(((p.x - 128.).hypot(p.y - 122.) - 62.5).abs() < 0.9);
            }
        }
    }
    let mut s = studio();
    trace(&mut s, &oval(58., 59., 0.49, 0.2, -1.));
    assert_eq!(s.fit_stroke(false).unwrap().kind(), FitKind::Circle);
}

#[test]
fn polygons_keep_winding_and_mid_edge_start() {
    for (raw, normal, constrained) in [
        (
            vec![
                [98., 48.],
                [42., 48.],
                [42., 182.],
                [215., 182.],
                [215., 48.],
            ],
            FitKind::Rectangle,
            FitKind::Square,
        ),
        (
            vec![[40., 51.], [144., 30.], [206., 157.], [55., 196.]],
            FitKind::Quad,
            FitKind::Square,
        ),
        (
            vec![[94., 30.], [32., 171.], [217., 201.]],
            FitKind::Triangle,
            FitKind::Equilateral,
        ),
    ] {
        let mut s = studio();
        let points = polygon(&raw);
        trace(&mut s, &points);
        assert!(s.finish());
        let mut fit = s.fit_stroke(false).unwrap();
        assert_eq!(fit.kind(), normal);
        assert!(fit.constrain(&mut s, true));
        assert_eq!(fit.kind(), constrained);
        assert!(fit.constrain(&mut s, false));
        assert!(fit.apply(&mut s));
        let p = &s.doc().traces(0).unwrap()[0].path;
        assert!((p[0].x - points[0].x).hypot(p[0].y - points[0].y) < 3.);
        let end = p.last().unwrap();
        assert_eq!((p[0].x, p[0].y), (end.x, end.y));
        let area = |v: &[Sample]| {
            v.windows(2)
                .map(|w| w[0].x * w[1].y - w[1].x * w[0].y)
                .sum::<f32>()
        };
        assert_eq!(area(p).signum(), area(&points).signum());
    }
}

#[test]
fn unreliable_or_unsupported_input_is_never_replaced() {
    let mut arc = oval(72., 68., 0., 0., 1.);
    arc.truncate(71);
    for points in [
        arc,
        path(&[
            [7., 9.],
            [7.1, 9.1],
            [7.2, 9.3],
            [7.1, 9.2],
            [7.1, 9.4],
            [7.4, 9.5],
        ]),
        polygon(&[[30., 40.], [210., 170.], [200., 40.], [20., 170.]]),
        polygon(&[
            [50., 50.],
            [80., 62.],
            [175., 96.],
            [63., 148.],
            [130., 149.],
            [22., 54.],
        ]),
        oval(64., 66., 0., 0., 2.),
    ] {
        let mut s = studio();
        trace(&mut s, &points);
        let hand = s.doc().rgba(false);
        assert!(s.fit_stroke(false).is_none());
        assert!(s.finish());
        assert!(s.fit_stroke(true).is_none());
        assert_eq!(s.doc().rgba(false), hand);
        assert_eq!(s.e.history_position(), (1, 1));
    }
    for tool in [Tool::Erase, Tool::Smudge, Tool::Water, Tool::Spray] {
        let mut s = studio();
        s.choose(tool);
        trace(&mut s, &line());
        assert!(s.fit_stroke(false).is_none());
        s.cancel();
    }
}

#[test]
fn stale_history_layer_or_selection_cannot_be_overwritten() {
    let mut s = studio();
    assert!(s.e.add_layer("Second"));
    assert!(s.e.select_rect([16, 14, 99, 210], false, Combine::Replace));
    trace(&mut s, &line());
    assert!(s.finish());
    let original = s.doc().rgba(false);
    let fit = s.fit_stroke(false).unwrap();
    s.e.deselect();
    assert!(!fit.apply(&mut s));
    assert!(s.fit_stroke(false).is_none());
    assert_eq!(s.doc().rgba(false), original);
    assert!(s.e.select_rect([16, 14, 99, 210], false, Combine::Replace));
    let fit = s.fit_stroke(false).unwrap();
    assert!(s.choose_layer(0));
    assert!(!fit.apply(&mut s));
    assert!(s.choose_layer(1));
    let fit = s.fit_stroke(false).unwrap();
    assert!(fit.apply(&mut s));
    for y in 0..244 {
        for x in 99..256 {
            assert_eq!(s.doc().pixel(1, x, y), [0; 4]);
        }
    }
    assert!(s.e.undo());
    assert_eq!(s.doc().rgba(false), original);
    assert!(s.fit_stroke(false).is_none());
    assert!(s.e.can_redo());
}

#[test]
fn previous_custom_tip_and_colour_survive_tool_changes() {
    let mut s = studio();
    let img = image::RgbaImage::from_fn(16, 16, |x, _| {
        image::Rgba([23, 57, 107, if x < 6 { 255 } else { 0 }])
    });
    let mut bytes = std::io::Cursor::new(vec![]);
    img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let tip = decode_brushes(std::path::Path::new("asym.png"), bytes.get_ref())
        .unwrap()
        .brushes
        .remove(0);
    s.select_brush(tip).unwrap();
    let pen = s.brush;
    trace(&mut s, &line());
    assert!(s.finish());
    s.choose(Tool::Pencil);
    s.color([255, 0, 0]);
    let fit = s.fit_stroke(false).unwrap();
    assert!(fit.apply(&mut s));
    let fitted = &s.doc().traces(0).unwrap()[0];
    assert_eq!(fitted.brush, pen);
    assert_eq!(fitted.imported_brush.as_deref(), Some("asym"));
    assert_eq!(s.tool, Tool::Pencil);
    assert_eq!(s.brush.rgb, [255, 0, 0]);
    let encoded = s.doc().encode();
    assert_eq!(
        Engine::decode(&encoded).unwrap().doc().rgba(false),
        s.doc().rgba(false)
    );
}
