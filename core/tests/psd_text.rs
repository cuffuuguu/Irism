use irism_core::*;
use rust_motion_psd::{PsdFile, VersionedDescriptor, descriptor::Value};

fn mask() -> GlyphMask {
    GlyphMask {
        origin: [0, 0],
        size: [4, 4],
        alpha: vec![255; 16],
    }
}

fn sample(stroke: u8) -> Engine {
    let mut e = Engine::new(480, 360, 1).unwrap();
    for vertical in [false, true] {
        let text = TextBlock {
            content: if vertical {
                "縦書き\n直排".into()
            } else {
                "Hi (\\)🦊\n橫排".into()
            },
            vertical,
            at: if vertical { [300., 45.] } else { [24., 18.] },
            family: "Arial".into(),
            size: 23,
            stroke,
            bold: true,
            italic: false,
            leading: 140,
            color: [32, 71, 204],
            wrap: if vertical { 140 } else { 0 },
            ..TextBlock::default()
        };
        assert!(e.put_lettering(
            None,
            if vertical { "Vertical" } else { "Horizontal" },
            ComicObject::Text(text),
            Some(&mask())
        ));
    }
    e
}

#[test]
fn text_is_real_type_and_remains_editable_after_reopen() {
    let source = sample(0);
    for kind in [Photoshop::Psd, Photoshop::Psb] {
        let warnings = source.doc().psd_preflight(kind).warnings;
        assert!(warnings.contains(&Warning::PsdText));
        assert!(!warnings.contains(&Warning::RasterText));
        let bytes = source.doc().photoshop(kind).unwrap();
        let file = PsdFile::from_bytes(&bytes).unwrap();
        for (i, dir) in [(1, "Hrzn"), (2, "Vrtc")] {
            let block = file.layers()[i]
                .blocks
                .iter()
                .find(|v| &v.key == b"TySh")
                .unwrap();
            let (desc, _) = VersionedDescriptor::parse_prefix(&block.data[52..]).unwrap();
            let d = desc.descriptor;
            assert!(d.class_id.is("TxLr"));
            assert!(matches!(d.get("Ornt"), Some(Value::Enumerated{value,..}) if value.is(dir)));
            assert!(
                matches!(d.get("EngineData"), Some(Value::RawData(v)) if v.starts_with(b"\n\n<<"))
            );
        }
        let mut e = Engine::decode_photoshop(&bytes).unwrap();
        assert_eq!(e.doc().rgba(false), source.doc().rgba(false));
        for i in [1, 2] {
            let ComicObject::Text(mut t) = e.doc().lettering(i).unwrap().object().clone() else {
                panic!()
            };
            assert_eq!(
                &ComicObject::Text(t.clone()),
                source.doc().lettering(i).unwrap().object()
            );
            e.select(i);
            let id = e.doc().current().id;
            t.content.push('改');
            assert!(e.put_lettering(Some(id), "", ComicObject::Text(t.clone()), Some(&mask())));
            assert_eq!(
                e.doc().lettering(i).unwrap().object(),
                &ComicObject::Text(t)
            );
        }
        if let Some(dir) = std::env::var_os("IRISM_PSD_TEXT_PROBE") {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("type.{}", kind.ext())),
                bytes,
            )
            .unwrap();
        }
    }
}

#[test]
fn unsupported_and_damaged_text_keep_the_display_pixels() {
    let outlined = sample(2);
    for kind in [
        Photoshop::Psd,
        Photoshop::Psb,
        Photoshop::Parts,
        Photoshop::PrintPsd,
    ] {
        assert!(
            outlined
                .doc()
                .psd_preflight(kind)
                .warnings
                .contains(&Warning::RasterText)
        );
    }
    let bytes = outlined.doc().photoshop(Photoshop::Psd).unwrap();
    assert!(!bytes.windows(8).any(|v| v == b"8BIMTySh"));
    let e = Engine::decode_photoshop(&bytes).unwrap();
    assert_eq!(e.doc().rgba(false), outlined.doc().rgba(false));
    let source = sample(0);
    let mut bytes = source.doc().photoshop(Photoshop::Psd).unwrap();
    let i = bytes.windows(8).position(|v| v == b"8BIMTySh").unwrap();
    bytes[i + 13] = 99;
    let e = Engine::decode_photoshop(&bytes).unwrap();
    assert!(e.import.warnings.contains(&Warning::RasterText));
    assert_eq!(e.doc().rgba(false), source.doc().rgba(false));
    assert_eq!(e.doc().info(1).unwrap().kind, Kind::Paint);
    assert_eq!(e.doc().info(2).unwrap().kind, Kind::Lettering);
}
