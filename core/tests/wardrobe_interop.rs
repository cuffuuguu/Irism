use irism_core::reference::{Bottom, Garment, GarmentKind::*};

fn patch(fields: &str) -> String {
    format!(r#"{{"format":"irism-clothes-v2",{fields}}}"#)
}
fn shirt_and_skirt() -> Garment {
    Garment::default().wear_json(&patch(r#""top":{"kind":"LongSleeve","cuff":0.25},"bottom":{"kind":"Skirt","lower_length":-0.86,"pleats":16},"fabric":{"wind":-0.4},"fit":{"waist":-0.7}"#)).unwrap()
}

#[test]
fn interop_separates_preserve_the_other_pattern_and_fabric() {
    let g = shirt_and_skirt();
    let tee = g
        .wear_json(&patch(r#""top":{"kind":"ShortSleeve"}"#))
        .unwrap();
    assert_eq!(
        tee,
        Garment {
            kind: ShortSleeve,
            ..g
        }
    );
    let pants = g
        .wear_json(&patch(r#""bottom":{"kind":"Trousers"}"#))
        .unwrap();
    assert_eq!(
        pants,
        Garment {
            bottom: Bottom::Trousers,
            pleats: 0,
            ..g
        }
    );
    let fabric = g
        .wear_json(&patch(r#""fabric":{"stiffness":0.8}"#))
        .unwrap();
    assert_eq!(
        fabric,
        Garment {
            stiffness: 0.8,
            ..g
        }
    );
    let base = Garment::default();
    let top = base.wear_json(&g.export_json("top").unwrap()).unwrap();
    assert_eq!(top.kind, LongSleeve);
    assert_eq!(top.cut.cuff, 0.25);
    assert_eq!(top.cut.waist, 0.);
    assert_eq!(top.wind, 0.);
    let pair = top.wear_json(&g.export_json("bottom").unwrap()).unwrap();
    assert_eq!(pair.pieces(), g.pieces());
    assert_eq!(pair.pleats, 16);
    assert_eq!(pair.cut.lower_length, -0.86);
    assert_eq!(
        base.wear_json(&g.export_json("fabric").unwrap()).unwrap(),
        Garment { wind: -0.4, ..base }
    );
    let dress = g
        .wear_json(&patch(r#""top":{"kind":"ShortDress"}"#))
        .unwrap();
    assert_eq!((dress.bottom, dress.pleats), (Bottom::Off, 0));
    assert_eq!(
        dress
            .wear_json(&g.export_json("bottom").unwrap())
            .unwrap()
            .kind,
        Skirt
    );
}
#[test]
fn interop_roundtrips_all_cuts_and_legacy_v1() {
    let g = shirt_and_skirt();
    for kind in irism_core::reference::GarmentKind::ALL {
        let source = Garment {
            kind,
            ..Garment::default()
        };
        assert_eq!(
            g.wear_json(&source.export_json("outfit").unwrap()).unwrap(),
            source
        );
    }
    let text = g.to_json().unwrap();
    assert_eq!(Garment::from_json(&text).unwrap(), g);
    assert_eq!(Garment::default().wear_json(&text).unwrap(), g);
    let text = g.export_json("outfit").unwrap();
    assert_eq!(Garment::default().wear_json(&text).unwrap(), g);
    let old = r#"{"format":"irism-clothes-v1","garment":{"kind":"Cape","looseness":0.4,"length":0.5,"stiffness":0.3,"wind":0}}"#;
    assert_eq!(g.wear_json(old).unwrap(), Garment::from_json(old).unwrap());
}
#[test]
fn interop_rejects_malformed_ambiguous_and_conflicting_patches() {
    let g = shirt_and_skirt();
    for fields in [
        r#""top":{}"#,
        r#""bottom":null"#,
        r#""top":{"kind":"Skirt"}"#,
        r#""bottom":{"pleats":7}"#,
        r#""bottom":{"pleats":25}"#,
        r#""bottom":{"pleats":8.5}"#,
        r#""bottom":{"kind":"Trousers","pleats":12}"#,
        r#""top":{"kind":"Off","sailor":true}"#,
        r#""fabric":{"wind":null}"#,
        r#""fabric":{"thickness":1.000000001}"#,
        r#""top":{"cuff":2}"#,
        r#""top":{"cuff":0,"cuff":1}"#,
        r#""top":{"sailor":1}"#,
        r#""fit":{"waist":-1.1}"#,
        r#""fabric":{"stiffness":-0.01}"#,
        r#""top":{"kind":"Cape"},"bottom":{"kind":"Skirt"}"#,
        r#""fabric":[0.1,0.2,0.3]"#,
        r#""foo":true"#,
        r#""fit":{"body":0.3}"#,
    ] {
        assert!(g.wear_json(&patch(fields)).is_err(), "{fields}");
    }
    for n in [0, 8, 24] {
        assert_eq!(
            g.wear_json(&patch(&format!(r#""bottom":{{"pleats":{n}}}"#)))
                .unwrap()
                .pleats,
            n
        );
    }
    assert!(g.export_json("figure").is_err());
    assert!(g.wear_json(&" ".repeat(65537)).is_err());
    assert_eq!(g, shirt_and_skirt());
}

#[test]
fn legacy_collar_reads_as_a_plain_shirt_in_projects_and_presets() {
    use irism_core::reference::Scene;
    let garment = shirt_and_skirt();
    let mut scene = Scene::default();
    scene.figures[0].garment = garment;
    for enabled in [true, false] {
        // The .irsp document stores this scene in the layer metadata.
        let mut saved = serde_json::to_value(&scene).unwrap();
        saved["figures"][0]["garment"]["sailor"] = enabled.into();
        let restored: Scene = serde_json::from_value(saved).unwrap();
        assert_eq!(restored, scene);
        assert!(!serde_json::to_string(&restored).unwrap().contains("sailor"));
        let mut v1: serde_json::Value = serde_json::from_str(&garment.to_json().unwrap()).unwrap();
        v1["garment"]["sailor"] = enabled.into();
        let loaded = Garment::from_json(&v1.to_string()).unwrap();
        assert_eq!(loaded, garment);
        assert!(!loaded.to_json().unwrap().contains("sailor"));
        let mut v2: serde_json::Value =
            serde_json::from_str(&garment.export_json("outfit").unwrap()).unwrap();
        v2["top"]["sailor"] = enabled.into();
        let loaded = Garment::default().wear_json(&v2.to_string()).unwrap();
        assert_eq!(loaded, garment);
        assert!(!loaded.export_json("outfit").unwrap().contains("sailor"));
    }
    let legacy = Garment::default()
        .wear_json(&patch(r#""top":{"sailor":true}"#))
        .unwrap();
    assert_eq!(legacy.kind, LongSleeve);
    for text in [
        include_str!("../resources/outfits/shirt.json"),
        include_str!("../resources/outfits/shirt-pleated-skirt.json"),
    ] {
        let loaded = Garment::default().wear_json(text).unwrap();
        assert_eq!(loaded.kind, LongSleeve);
        assert!(!text.contains("sailor"));
    }
}
