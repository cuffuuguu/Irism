//! Check the shipped PNG paths using fixed synthetic inputs only.
use irism_core::*;
use std::{fs, io::Cursor};

const NS: &str = "http://ns.useplus.org/ldf/xmp/1.0/";
const URI: &str = "http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-AIMLTRAINING";
const XMP: &str = "XML:com.adobe.xmp";

fn image_chunks(bytes: &[u8]) -> Vec<&[u8]> {
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let mut p = 8;
    let mut chunks = vec![];
    while p < bytes.len() {
        let len = u32::from_be_bytes(bytes[p..p + 4].try_into().unwrap()) as usize;
        let end = p + len + 12;
        if !matches!(&bytes[p + 4..p + 8], b"tEXt" | b"iTXt") {
            chunks.push(&bytes[p..end]);
        }
        p = end;
    }
    chunks
}

#[test]
fn opt_in_changes_only_the_two_notice_fields() {
    let mut engine = Engine::from_rgba(640, 512, &[117, 108, 203, 255].repeat(640 * 512)).unwrap();
    // Pin one ICC profile. Rebuilding a default profile for each encode
    // would stamp it with the wall clock and make byte comparisons flaky.
    assert!(engine.working_space(RgbSpace::P3, false).unwrap());
    let d = engine.doc();
    let original = d.encode();
    let ordinary = d.raster_bytes(Raster::Png, false).unwrap();
    let jpeg = d.raster_bytes(Raster::Jpeg, true).unwrap();
    for (author_id, resilient) in [
        (None, false),
        (Some("TEST_32".into()), false),
        (Some("TEST_32".into()), true),
    ] {
        let mut opts = ShowcaseOptions {
            author_id,
            resilient,
            ..Default::default()
        };
        let plain = d.showcase(&opts).unwrap();
        let a = plain.png_bytes().unwrap();
        if opts.author_id.is_none() {
            assert_eq!(a, ordinary);
        }
        let reader = png::Decoder::new(Cursor::new(&a)).read_info().unwrap();
        assert!(
            reader.info().utf8_text.is_empty() && reader.info().uncompressed_latin1_text.is_empty()
        );
        opts.no_training_notice = true;
        let opted = d.showcase(&opts).unwrap();
        assert_eq!(opted.rgba(), plain.rgba());
        let b = opted.png_bytes().unwrap();
        assert_eq!(image_chunks(&a), image_chunks(&b));
        let r = png::Decoder::new(Cursor::new(&b)).read_info().unwrap();
        let t = &r.info().uncompressed_latin1_text;
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].keyword, "Copyright");
        assert_eq!(t[0].text, NO_TRAINING_NOTICE);
        let x = &r.info().utf8_text;
        assert_eq!(x.len(), 1);
        assert_eq!(x[0].keyword, XMP);
        let packet = x[0].get_text().unwrap();
        assert_eq!(packet.matches(URI).count(), 1);
        assert!(!packet.contains("TEST_32"));
        assert!(packet.contains(&format!("xmlns:plus=\"{NS}\"")));
        opts.no_training_notice = false;
        assert_eq!(a, d.showcase(&opts).unwrap().png_bytes().unwrap());
    }
    assert_eq!(original, d.encode());
    assert_eq!(ordinary, d.raster_bytes(Raster::Png, false).unwrap());
    assert_eq!(jpeg, d.raster_bytes(Raster::Jpeg, true).unwrap());
}

#[test]
fn distinguishes_legacy_external_and_out_of_scope_notices() {
    let engine = Engine::new(24, 24, 1).unwrap();
    let fixture = |legacy: Option<&str>, tags: &[(&str, &str)]| {
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, 24, 24);
            enc.set_color(png::ColorType::Rgb);
            if let Some(text) = legacy {
                enc.add_text_chunk("Copyright".into(), text.into()).unwrap();
            }
            for &(k, v) in tags {
                enc.add_itxt_chunk(k.into(), v.into()).unwrap();
            }
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[36, 54, 104].repeat(24 * 24)).unwrap();
            w.finish().unwrap();
        }
        let p = std::env::temp_dir().join(format!("irism-xmp-{}.png", engine.doc().id()));
        fs::write(&p, &bytes).unwrap();
        let out = read_public_png(&p);
        fs::remove_file(&p).unwrap();
        let out = out.unwrap();
        assert!(out.author_id.is_none());
        out.no_training_notice
    };
    let packet = format!(
        r#"<r:RDF xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
        <r:Description xmlns:x="{NS}" r:about="" x:DataMining="{URI}"/>
    </r:RDF>"#
    );
    assert!(fixture(Some(NO_TRAINING_NOTICE), &[]));
    assert!(!fixture(Some("Other copyright text"), &[]));
    assert!(fixture(None, &[(XMP, &packet)]));
    assert!(fixture(None, &[("Other", "custom"), (XMP, &packet)]));
    assert!(!fixture(None, &[("Description", &packet)]));
    assert!(!fixture(None, &[(XMP, &packet.replace(NS, "urn:other"))]));
    assert!(!fixture(
        None,
        &[(XMP, &packet.replace("AIMLTRAINING", "GENAIMLTRAINING"))]
    ));
    assert!(!fixture(None, &[(XMP, &packet), (XMP, &packet)]));
    assert!(!fixture(None, &[(XMP, &format!("<!-- {packet} -->"))]));
    assert!(!fixture(
        None,
        &[(XMP, &format!("{packet}{}", " ".repeat(256 * 1024)))]
    ));
}
