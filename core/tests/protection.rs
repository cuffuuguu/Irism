use irism_core::*;
use std::{fs, io::Cursor, path::PathBuf};

fn path(d: &Snapshot) -> PathBuf {
    std::env::temp_dir().join(format!("irism-public-{}.png", d.id()))
}

#[test]
fn public_copy_preserves_master_transparency_profile_and_helper_exclusion() {
    let mut pixels = [15, 22, 131, 255].repeat(32 * 32);
    for (i, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        p[3] = [0, 1, 128, 254, 255, 255][i % 6];
    }
    let mut e = Engine::from_rgba(32, 32, &pixels).unwrap();
    // Hold the embedded profile (including creation time) fixed for both encodes.
    assert!(e.working_space(RgbSpace::P3, false).unwrap());
    let original = e.doc().rgba(false);
    for role in [Role::Guide, Role::Reference, Role::Practice, Role::Artwork] {
        assert!(e.place_rgba(
            "private_helper",
            32,
            32,
            &[255, 0, 0, 255].repeat(1024),
            0,
            0
        ));
        if role == Role::Artwork {
            assert!(e.toggle())
        } else {
            assert!(e.role(role))
        }
    }
    let doc = e.doc();
    let before = doc.encode();
    let clean = doc.raster_bytes(Raster::Png, false).unwrap();
    let p = path(doc);
    let id = "A-B_1234567890123456789012345678";
    doc.save_public_png(&p, id, true).unwrap();
    assert_eq!(
        read_public_png(&p).unwrap(),
        PublicPngInfo {
            author_id: Some(id.to_string()),
            no_training_notice: true
        }
    );
    let bytes = fs::read(&p).unwrap();
    fs::remove_file(&p).unwrap();
    let a = png::Decoder::new(Cursor::new(&clean)).read_info().unwrap();
    let b = png::Decoder::new(Cursor::new(&bytes)).read_info().unwrap();
    assert_eq!(a.info().icc_profile, b.info().icc_profile);
    let dims = |p: png::PixelDimensions| (p.xppu, p.yppu, p.unit as u8);
    assert_eq!(
        dims(a.info().pixel_dims.unwrap()),
        dims(b.info().pixel_dims.unwrap())
    );
    assert_eq!(b.info().uncompressed_latin1_text.len(), 1);
    let tags = &b.info().utf8_text;
    assert_eq!(tags.len(), 1);
    assert_eq!(tags[0].keyword, "XML:com.adobe.xmp");
    assert!(!tags[0].compressed);
    assert!(tags[0].language_tag.is_empty() && tags[0].translated_keyword.is_empty());
    let packet = tags[0].get_text().unwrap();
    assert!(packet.contains("http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-AIMLTRAINING"));
    assert!(!packet.contains(id) && !packet.contains("private_helper"));
    assert!(b.info().compressed_latin1_text.is_empty());
    let marked = image::load_from_memory(&bytes).unwrap().into_rgba8();
    assert_eq!(marked.dimensions(), (32, 32));
    assert_ne!(marked.as_raw(), &original);
    for (x, y) in original
        .as_chunks::<4>()
        .0
        .iter()
        .zip(marked.as_chunks::<4>().0)
    {
        if x[3] == 255 {
            assert_eq!(&x[..2], &y[..2]);
            assert_eq!(x[3], y[3]);
            assert!(x[2].abs_diff(y[2]) <= 1);
        } else {
            assert_eq!(x, y);
        }
    }
    assert_eq!(doc.encode(), before);
    assert_eq!(doc.raster_bytes(Raster::Png, false).unwrap(), clean);
}

#[test]
fn invalid_input_or_insufficient_opaque_pixels_creates_nothing() {
    let e = Engine::from_rgba(10, 8, &[0, 0, 0, 254].repeat(80)).unwrap();
    let d = e.doc();
    let p = path(d);
    for id in ["", " ", "@mail", "a/b", "a\n", "a:b", &"a".repeat(33)] {
        assert!(matches!(
            d.save_public_png(&p, id, true),
            Err(PublicPngError::InvalidId)
        ));
    }
    assert!(matches!(
        d.save_public_png(&p, "A", false),
        Err(PublicPngError::Capacity(80))
    ));
    assert!(!p.exists());
    assert!(matches!(
        d.save_public_png(&p.with_extension("irsp"), "A", true),
        Err(PublicPngError::InvalidPath)
    ));
}

#[test]
fn exact_capacity_no_notice_no_overwrite_and_damaged_id() {
    let e = Engine::from_rgba(10, 8, &[11, 22, 33, 255].repeat(80)).unwrap();
    let d = e.doc();
    let p = path(d);
    d.save_public_png(&p, "A", false).unwrap();
    let bytes = fs::read(&p).unwrap();
    assert_eq!(
        read_public_png(&p).unwrap(),
        PublicPngInfo {
            author_id: Some("A".into()),
            no_training_notice: false
        }
    );
    assert!(
        matches!(d.save_public_png(&p,"B",true),Err(PublicPngError::Io(e)) if e.kind()==std::io::ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read(&p).unwrap(), bytes);
    let mut image = image::load_from_memory(&bytes).unwrap().into_rgba8();
    image.get_pixel_mut(0, 4)[2] ^= 1;
    image.save(&p).unwrap();
    assert_eq!(read_public_png(&p).unwrap().author_id, None);
    fs::write(&p, d.raster_bytes(Raster::Png, false).unwrap()).unwrap();
    assert_eq!(read_public_png(&p).unwrap().author_id, None);
    fs::write(&p, &bytes[..bytes.len() - 10]).unwrap();
    assert!(read_public_png(&p).is_err());
    fs::remove_file(&p).unwrap();
}
