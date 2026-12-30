use irism_core::*;
fn paint() -> Studio {
    let img = image::RgbaImage::from_fn(200, 160, |x, y| image::Rgba([x as u8, y as u8, 137, 255]));
    Studio::new(Engine::from_rgba(200, 160, &img).unwrap())
}
#[test]
fn warp_inversion_matches_controls_and_rejects_folds() {
    let mut grid = MeshGrid::new([20, 10, 380, 270], 5, 4).unwrap();
    assert!(!grid.changed());
    assert!(!grid.set(400, [3., 2.]));
    assert!(!grid.set(0, [f64::NAN, 2.]));
    assert!(grid.set(7, [222., 112.]));
    for smooth in [false, true] {
        grid.smooth = smooth;
        let warp = grid.prepare().unwrap();
        for i in 0..=20 {
            for j in 0..=18 {
                let p = [20. + i as f64 * 18., 10. + j as f64 * (260. / 18.)];
                let q = grid.point(p);
                let from = warp.inverse(q).unwrap();
                assert!((from[0] - p[0]).hypot(from[1] - p[1]) < 0.32);
            }
        }
        assert!(warp.inverse([-5., 40.]).is_none());
    }
    assert!(grid.set(7, [27., 32.]));
    assert!(grid.prepare().is_none());
    assert!(MeshGrid::new([0, 0, 5, 9], 99, 5).is_none());
}
#[test]
fn warp_no_seams_and_preview_commit_are_identical() {
    let mut s = paint();
    let before = s.doc().encode();
    let mut grid = MeshGrid::new(s.active_bounds(), 3, 3).unwrap();
    assert!(grid.set(4, [127., 69.]));
    let warp = grid.prepare().unwrap();
    let mut preview = TransformPreview::new(&s, [0, 0, 200, 160]).unwrap();
    preview.render_mesh(&warp).unwrap();
    assert_eq!(before, s.doc().encode());
    assert!(s.e.mesh_transform(&warp));
    assert!(
        !s.doc().rgba(false).chunks_exact(4).any(|p| p[3] != 255),
        "mesh left a seam"
    );
    let p = s.doc().pixel(0, 127, 69);
    assert!(p[0].abs_diff(100) <= 1 && p[1].abs_diff(80) <= 1);
    let mut pixels = vec![0; 200 * 160 * 4];
    s.render(&mut pixels, true).unwrap();
    assert!(preview.surface().0 == pixels);
    assert!(s.e.undo());
    assert_eq!(s.doc().pixel(0, 127, 69), [127, 69, 137, 255]);
    assert!(s.e.redo());
    assert_eq!(s.doc().pixel(0, 127, 69), p);
}
#[test]
fn selected_ink_moves_as_one_edit_and_locked_content_stays_safe() {
    let mut s = paint();
    assert!(s.e.select_rect([10, 10, 60, 85], true, Combine::Replace));
    let before = s.doc().rgba(false);
    let mut g = MeshGrid::new(s.active_bounds(), 4, 4).unwrap();
    for (i, p) in g.knots().to_vec().iter().enumerate() {
        g.set(i, [p[0] + 70., p[1] + 5.]);
    }
    let warp = g.prepare().unwrap();
    assert!(s.e.mesh_transform(&warp));
    assert_eq!(s.doc().pixel(0, 31, 29)[3], 0);
    assert_eq!(s.doc().pixel(0, 101, 34), [31, 29, 137, 255]);
    assert_eq!(s.doc().pixel(0, 145, 95), [145, 95, 137, 255]);
    assert_eq!(s.e.selection().unwrap().sample(101, 34), 255);
    assert!(s.e.undo());
    assert!(s.doc().rgba(false) == before);
    s.e.deselect();
    assert!(s.e.lock(true));
    assert!(!s.e.mesh_transform(&warp));
    assert!(s.doc().rgba(false) == before);
}
#[test]
fn grid_dimensions_and_flip_preserve_knots() {
    let mut grid = MeshGrid::new([0, 0, 256, 128], 3, 3).unwrap();
    grid.set(4, [103., 60.]);
    let mut h = grid.remesh(5, 5).unwrap();
    assert_eq!(h.knots()[12], [103., 60.]);
    for (i, pt) in h.knots().to_vec().into_iter().enumerate() {
        h.set(i, [256. - pt[0], pt[1]]);
    }
    let m = h.prepare().unwrap();
    let p = m.inverse([153., 60.]).unwrap();
    assert!((p[0] - 128.).abs() + (p[1] - 64.).abs() < 0.0001);
}
