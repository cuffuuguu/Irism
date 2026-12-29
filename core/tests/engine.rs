use irism_core::*;
use std::fs;
fn engine() -> Engine {
    Engine::new(137, 91, 3).unwrap()
}
fn dot(e: &mut Engine, x: f32, p: f32) {
    assert!(e.begin(Brush::default(), Sample::new(x, 40., p)));
    assert!(e.end())
}
#[test]
fn sparse_pressure_seams() {
    let mut e = engine();
    assert_eq!(e.doc().tile_count(), 0);
    dot(&mut e, 20., 0.14);
    dot(&mut e, 40., 1.);
    assert_eq!(e.doc().pixel(0, 20, 44)[3], 0);
    assert_eq!(e.doc().pixel(0, 40, 44)[3], 255);
    e.begin(Brush::default(), Sample::new(-2., 64., 1.));
    e.push(Sample::new(149., 64., 1.));
    e.end();
    for x in 0..137 {
        assert_eq!(e.doc().pixel(0, x, 64)[3], 255)
    }
    assert_eq!(e.doc().tile_count(), 6)
}
#[test]
fn stroke_undo_cow_redo_cancel() {
    let mut e = engine();
    dot(&mut e, 12., 1.);
    let old = e.snapshot().unwrap();
    e.begin(
        Brush {
            tip: Tip::Eraser,
            ..Brush::default()
        },
        Sample::new(12., 40., 1.),
    );
    assert!(e.snapshot().is_none());
    assert!(!e.select(1));
    e.end();
    assert_eq!(e.doc().pixel(0, 12, 40)[3], 0);
    assert_eq!(old.pixel(0, 12, 40)[3], 255);
    assert!(e.undo());
    assert_eq!(e.doc().rgba(false), old.rgba(false));
    assert!(e.redo());
    e.undo();
    e.begin(Brush::default(), Sample::new(110., 40., 1.));
    e.cancel();
    assert_eq!(e.doc().rgba(false), old.rgba(false));
    dot(&mut e, 20., 1.);
    assert!(!e.can_redo())
}
#[test]
fn composite_incremental_and_edge() {
    let mut e = engine();
    let mut buf = vec![0; 137 * 91 * 4];
    assert_eq!(e.render(&mut buf, false), 6);
    dot(&mut e, 40., 1.);
    assert_eq!(e.render(&mut buf, false), 1);
    assert!(e.select(1));
    e.begin(
        Brush {
            rgb: [255, 80, 54],
            opacity: 128,
            ..Brush::default()
        },
        Sample::new(40., 40., 1.),
    );
    e.end();
    e.render(&mut buf, false);
    assert_eq!(buf, e.doc().rgba(true));
    let j = (40 * 137 + 40) * 4;
    assert_eq!(buf[j], 144);
    assert!(e.toggle());
    assert!(!e.begin(Brush::default(), Sample::new(40., 40., 1.)));
    e.render(&mut buf, false);
    assert_eq!(buf[j], 33);
    e.undo();
    e.begin(Brush::default(), Sample::new(136., 90., 1.));
    e.end();
    e.render(&mut buf, false);
    assert_eq!(buf, e.doc().rgba(true));
    e.clear_layer();
    e.undo();
    e.render(&mut buf, false);
    assert_eq!(buf, e.doc().rgba(true));
}
#[test]
fn finite_and_limits() {
    assert!(Engine::new(0, 1, 1).is_none());
    assert!(Engine::new(8192, 8192, 1).is_some());
    assert!(Engine::new(10000, 10000, 1).is_none());
    assert!(Engine::new(512, 512, MAX_LAYERS).is_some());
    assert!(Engine::new(512, 512, MAX_LAYERS + 1).is_none());
    assert!(Engine::new(1080, 40000, 1).is_some());
    assert!(Engine::new(10, MAX_DIM + 1, 1).is_none());
    let mut e = engine();
    assert!(!e.begin(Brush::default(), Sample::new(f32::NAN, 0., 1.)));
    e.begin(Brush::default(), Sample::new(40., 40., 0.));
    assert!(!e.end());
    assert!(!e.can_undo())
}
#[test]
fn format_roundtrip_and_corruption() {
    let mut e = engine();
    dot(&mut e, 15., 0.6);
    e.select(2);
    dot(&mut e, 123., 1.);
    e.toggle();
    let mut bytes = e.doc().encode();
    let f = Engine::decode(&bytes).unwrap();
    assert_eq!(bytes, f.doc().encode());
    assert_eq!(f.doc().rgba(true), e.doc().rgba(true));
    assert!(!f.doc().visible(2));
    for i in 0..bytes.len() {
        assert!(Engine::decode(&bytes[..i]).is_err())
    }
    bytes[0] ^= 1;
    assert!(Engine::decode(&bytes).is_err());
}
#[test]
fn interrupted_save_recovery_and_png() {
    let dir = std::env::temp_dir().join(format!("gw-test-{}", engine().doc().id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("稿件.gwh");
    let img = dir.join("稿件.png");
    let mut e = engine();
    dot(&mut e, 17., 1.);
    e.doc().save(&path).unwrap();
    let first = e.doc().encode();
    let partial = dir.join("interrupted.part");
    fs::write(&partial, &first[..15]).unwrap();
    assert_eq!(Engine::open(&path).unwrap().doc().encode(), first);
    dot(&mut e, 80., 1.);
    e.doc().save(&path).unwrap();
    assert_eq!(
        Engine::open(&path).unwrap().doc().encode(),
        e.doc().encode()
    );
    e.doc().export(&img, false).unwrap();
    let mut png = png::Decoder::new(std::io::BufReader::new(fs::File::open(&img).unwrap()))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; png.output_buffer_size().unwrap()];
    png.next_frame(&mut pixels).unwrap();
    assert_eq!(pixels, e.doc().rgba(false));
    drop(png);
    fs::write(&path, b"bad").unwrap();
    assert!(Engine::open(&path).is_err());
    assert_eq!(Engine::recover(&path).unwrap().doc().encode(), first);
    for p in [img, backup(&path), path, partial] {
        fs::remove_file(p).unwrap()
    }
    fs::remove_dir(dir).unwrap()
}
#[test]
fn repeat_taps_and_long_history() {
    let mut e = engine();
    for i in 0..150 {
        e.select(i % 3);
        e.toggle();
    }
    let mut n = 0;
    while e.undo() {
        n += 1
    }
    assert_eq!(n, 128);
    for i in 0..3 {
        e.select(i);
        if !e.doc().visible(i) {
            e.toggle();
        }
    }
    e.select(0);
    for i in 0..20 {
        dot(&mut e, 4. + i as f32 * 6., 0.2)
    }
    for i in 0..20 {
        assert!(e.doc().pixel(0, 4 + i * 6, 40)[3] > 0)
    }
}
#[test]
fn invalidation_is_bounded_and_tracks_undo() {
    let mut e = engine();
    let mut screen = vec![255; 137 * 91 * 4];
    assert_eq!(e.dirty_bounds(), Some([0, 0, 137, 91]));
    e.render(&mut screen, false);
    assert_eq!(e.dirty_bounds(), None);
    e.begin(Brush::default(), Sample::new(136., 90., 0.5));
    e.end();
    assert_eq!(e.dirty_bounds(), Some([128, 64, 137, 91]));
    e.render(&mut screen, false);
    e.undo();
    assert_eq!(e.dirty_bounds(), Some([128, 64, 137, 91]));
}
#[test]
fn damaged_blocks_with_valid_checksum_are_rejected() {
    let mut e = engine();
    dot(&mut e, 23., 0.7);
    let input = e.doc().encode();
    for (index, value) in [(8, 0u32), (20, 5), (53, 500), (57, 0), (57, u32::MAX)] {
        let mut v = input.clone();
        let end = v.len() - 4;
        v[index..index + 4].copy_from_slice(&value.to_le_bytes());
        let checksum = crc32fast::hash(&v[..end]);
        v[end..].copy_from_slice(&checksum.to_le_bytes());
        assert!(Engine::decode(&v).is_err());
    }
}
#[test]
fn failed_save_does_not_damage_previous_document() {
    let dir = std::env::temp_dir().join(format!("gw-blocked-{}", engine().doc().id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("untouched.gwh");
    let mut e = engine();
    dot(&mut e, 10., 1.);
    e.doc().save(&path).unwrap();
    let first = fs::read(&path).unwrap();
    fs::write(backup(&path), b"unrelated").unwrap();
    dot(&mut e, 82., 1.);
    assert!(e.doc().save(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), first);
    assert_eq!(fs::read(backup(&path)).unwrap(), b"unrelated");
    fs::remove_file(backup(&path)).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
