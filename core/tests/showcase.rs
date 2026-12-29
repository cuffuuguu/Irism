use irism_core::*;
use std::{fs, io::Cursor};

fn signature() -> ShowcaseStamp {
    ShowcaseStamp::from_rgba(2, 1, [246, 49, 21, 128].repeat(2)).unwrap()
}

#[test]
fn corner_and_centre_proofs_combine_alpha_with_requested_opacity() {
    use StampPlacement::*;
    let e = Engine::new(100, 80, 1).unwrap();
    for (placement, x, y) in [
        (TopLeft, 2, 2),
        (TopRight, 78, 2),
        (BottomLeft, 2, 68),
        (BottomRight, 78, 68),
        (Center, 40, 35),
    ] {
        let proof = e
            .doc()
            .showcase(&ShowcaseOptions {
                stamp: Some(signature()),
                placement,
                opacity: 128,
                width_percent: 20,
                ..Default::default()
            })
            .unwrap();
        let mut count = 0;
        for (i, c) in proof.rgba().as_chunks::<4>().0.iter().enumerate() {
            if (x..x + 20).contains(&(i % 100)) && (y..y + 10).contains(&(i / 100)) {
                assert_eq!(*c, [246, 49, 21, 64]);
                count += 1;
            } else {
                assert_eq!(*c, [0; 4]);
            }
        }
        assert_eq!(count, 200);
    }
    let limited = e
        .doc()
        .showcase(&ShowcaseOptions {
            max_edge: Some(500),
            ..Default::default()
        })
        .unwrap();
    assert_eq!((limited.width(), limited.height()), (100, 80));
}

#[test]
fn area_filter_preserves_colour_through_transparent_edges() {
    let e = Engine::from_rgba(4, 2, &[255, 5, 17, 255, 0, 0, 0, 0].repeat(4)).unwrap();
    let base = e
        .doc()
        .showcase(&ShowcaseOptions {
            max_edge: Some(2),
            ..Default::default()
        })
        .unwrap();
    assert_eq!((base.width(), base.height()), (2, 1));
    assert_eq!(base.rgba(), [255, 5, 17, 128].repeat(2));
    let stamp = ShowcaseStamp::from_rgba(2, 1, vec![11, 78, 221, 255, 6, 213, 70, 0]).unwrap();
    let marked = base
        .restamp(&ShowcaseOptions {
            stamp: Some(stamp),
            width_percent: 50,
            placement: StampPlacement::TopLeft,
            opacity: 255,
            preserve_alpha: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(&marked.rgba()[..4], &[133, 42, 119, 128]);
    assert_eq!(base.rgba(), [255, 5, 17, 128].repeat(2));
}

#[test]
fn rotated_tiles_respect_alpha_lock_and_restamping_is_repeatable() {
    let mut rgba = [18, 37, 61, 110].repeat(96 * 64);
    for c in rgba.as_chunks_mut::<12>().0 {
        c[..4].fill(0);
    }
    let e = Engine::from_rgba(96, 64, &rgba).unwrap();
    let base = e.doc().showcase(&Default::default()).unwrap();
    let mut options = ShowcaseOptions {
        stamp: Some(signature()),
        placement: StampPlacement::Tiled,
        angle_degrees: 0.,
        preserve_alpha: true,
        ..Default::default()
    };
    let grid = base.restamp(&options).unwrap();
    options.angle_degrees = 33.;
    let tilted = base.restamp(&options).unwrap();
    assert_ne!(tilted.rgba(), grid.rgba());
    assert_eq!(tilted.rgba(), e.doc().showcase(&options).unwrap().rgba());
    for (src, dst) in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(tilted.rgba().as_chunks::<4>().0)
    {
        assert_eq!(src[3], dst[3]);
        if src[3] == 0 {
            assert_eq!(src, dst);
        }
    }
    options.opacity = 0;
    assert_eq!(base.restamp(&options).unwrap().rgba(), rgba);
}

#[test]
fn png_signature_discards_metadata_and_keeps_working_profile_and_public_id() {
    let mut logo = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut logo, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .add_text_chunk("Source".into(), "private/logo/path.png".into())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&[11, 202, 6, 188, 0, 0, 0, 0])
            .unwrap();
        writer.finish().unwrap();
    }
    let mut e = Engine::from_rgba(128, 64, &[23, 44, 80, 255].repeat(128 * 64)).unwrap();
    assert!(e.working_space(RgbSpace::P3, true).unwrap());
    assert!(e.dpi(600));
    let d = e.doc();
    let clean = d.raster_bytes(Raster::Png, false).unwrap();
    let native = d.encode();
    let options = ShowcaseOptions {
        stamp: Some(ShowcaseStamp::from_png(&logo).unwrap()),
        author_id: Some("A_57".into()),
        no_training_notice: true,
        max_edge: Some(64),
        ..Default::default()
    };
    let proof = d.showcase(&options).unwrap();
    assert_eq!((proof.width(), proof.height()), (64, 32));
    let path = std::env::temp_dir().join(format!("irism-showcase-{}.png", d.id()));
    proof.save_png(&path).unwrap();
    assert!(
        matches!(proof.save_png(&path),Err(PublicPngError::Io(e)) if e.kind()==std::io::ErrorKind::AlreadyExists)
    );
    assert_eq!(
        read_public_png(&path).unwrap(),
        PublicPngInfo {
            author_id: Some("A_57".into()),
            no_training_notice: true
        }
    );
    let bytes = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let decoded = image::load_from_memory(&bytes).unwrap().into_rgba8();
    assert_eq!(decoded.as_raw().as_slice(), proof.rgba());
    let file = png::Decoder::new(Cursor::new(&bytes)).read_info().unwrap();
    let reference = png::Decoder::new(Cursor::new(&clean)).read_info().unwrap();
    assert_eq!(file.info().icc_profile, reference.info().icc_profile);
    assert_eq!(
        file.info().pixel_dims.unwrap().xppu,
        reference.info().pixel_dims.unwrap().xppu
    );
    assert_eq!(file.info().uncompressed_latin1_text.len(), 1);
    assert!(
        !bytes
            .windows(b"private/logo/path.png".len())
            .any(|b| b == b"private/logo/path.png")
    );
    assert_eq!(native, d.encode());
    assert_eq!(clean, d.raster_bytes(Raster::Png, false).unwrap());
}

#[test]
fn no_id_is_required_for_a_notice_and_invalid_settings_fail_early() {
    let e = Engine::new(4, 4, 1).unwrap();
    let d = e.doc();
    let options = ShowcaseOptions {
        no_training_notice: true,
        ..Default::default()
    };
    let proof = d.showcase(&options).unwrap();
    assert_eq!(proof.rgba(), d.rgba(false));
    let path = std::env::temp_dir().join(format!("irism-notice-{}.png", d.id()));
    proof.save_png(&path).unwrap();
    assert_eq!(
        read_public_png(&path).unwrap(),
        PublicPngInfo {
            author_id: None,
            no_training_notice: true
        }
    );
    fs::remove_file(&path).unwrap();
    assert!(matches!(
        d.showcase(&ShowcaseOptions {
            resilient: true,
            ..Default::default()
        }),
        Err(PublicPngError::InvalidId)
    ));
    for bad in [
        ShowcaseOptions {
            width_percent: 0,
            ..Default::default()
        },
        ShowcaseOptions {
            angle_degrees: f32::NAN,
            ..Default::default()
        },
        ShowcaseOptions {
            max_edge: Some(0),
            ..Default::default()
        },
    ] {
        assert!(d.showcase(&bad).is_err());
    }
    assert!(ShowcaseStamp::from_png(b"invalid").is_err());
    assert!(ShowcaseStamp::from_rgba(usize::MAX, 1, vec![]).is_err());
    assert!(ShowcaseStamp::from_rgba(1, 1, vec![0; 4]).is_err());
}

#[test]
fn small_preview_uses_the_same_artistic_texture_seed_without_embedding_payloads() {
    let e = Engine::from_rgba(96, 48, &[121, 90, 73, 255].repeat(96 * 48)).unwrap();
    let base = e.doc().showcase(&Default::default()).unwrap();
    let mut options = ShowcaseOptions {
        stamp: Some(signature()),
        grain: grain::GrainOptions {
            style: grain::GrainStyle::Chroma,
            ..Default::default()
        },
        author_id: Some("artist_7".to_owned()),
        resilient: true,
        ..Default::default()
    };
    let preview = base.preview(&options).unwrap();
    assert!(matches!(
        base.restamp(&options),
        Err(PublicPngError::Capacity(_))
    ));
    options.resilient = false;
    let proof = e.doc().showcase(&options).unwrap();
    for (a, b) in preview
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(proof.rgba().as_chunks::<4>().0)
    {
        assert_eq!(&a[..2], &b[..2]);
        assert_eq!(a[3], b[3]);
        assert!(a[2].abs_diff(b[2]) <= 1);
    }
    assert_ne!(preview.rgba()[..96 * 4], base.rgba()[..96 * 4]);
}
