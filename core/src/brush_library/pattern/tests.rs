use super::*;
use rusqlite::Connection;

fn brush(fields: &str) -> ImportedBrush {
    let mut tip = ImportedBrush::new("Pattern", BrushFormat::Sut);
    tip.shapes = (0..3)
        .map(|_| Mask::new(2, 1, vec![255, 0]).unwrap())
        .collect();
    tip.grain = Some(Mask::new(3, 1, vec![0, 128, 255]).unwrap());
    let db = Connection::open_in_memory().unwrap();
    let mut stmt = db.prepare(&format!("SELECT {fields}")).unwrap();
    let mut rows = stmt.query([]).unwrap();
    tip.load_pattern(rows.next().unwrap().unwrap());
    assert!(tip.mapping.valid());
    tip
}

#[test]
fn cycling_reversal_flip_and_exhaustion() {
    let ping = brush("1 BrushPatternOrderType2, 3 BrushPatternReverseHorizontal");
    assert_eq!(
        (1..=7).map(|i| ping.tip_slot(i)).collect::<Vec<_>>(),
        [0, 1, 2, 2, 1, 0, 0]
    );
    assert_ne!(ping.tip_cache_key(3), ping.tip_cache_key(4));
    assert_eq!(ping.dab(2., 3).shape(-0.5, 0.), 1.);
    assert_eq!(ping.dab(2., 4).shape(-0.5, 0.), 0.);
    let hold = brush("2 BrushPatternOrderType");
    assert_eq!(hold.tip_slot(5), 2);
    for mode in [4, 5] {
        let once = brush(&format!("{mode} BrushPatternOrderType2"));
        let mut order = [1, 2, 3].map(|serial| once.tip_slot(serial));
        order.sort();
        assert_eq!(order, [0, 1, 2]);
        assert!(once.dab(2., 4).shaped());
        assert_eq!(once.dab(2., 4).shape(-0.5, 0.), 0.);
    }
}

#[test]
fn random_and_fixed_angles_respect_enable_flags() {
    let fixed =
        brush("3 BrushRotationEffector,100 BrushRotationRandomScale,0 BrushPatternOrderType2");
    assert_eq!(fixed.rotation(1, 1.), 0.);
    let follow =
        brush("67 BrushRotationEffector,3 BrushPatternOrderType2,2 BrushPatternReverseHorizontal");
    assert_eq!(follow.rotation(4, 1.4), 1.4);
    assert!(follow.controls().random_tips);
    assert!((2..40).any(|i| follow.tip_cache_key(i) != follow.tip_cache_key(1)));
    let random = brush("131 BrushRotationEffector,25 BrushRotationRandomScale");
    assert_ne!(random.rotation(1, 0.), random.rotation(2, 0.));
    assert!(random.rotation(1, 0.).abs() <= std::f32::consts::FRAC_PI_4);
}

#[test]
fn texture_pressure_scale_and_composite_are_bounded() {
    let mut response = vec![0u8; 44];
    response[..4].copy_from_slice(&44u32.to_be_bytes());
    response[8..12].copy_from_slice(&16u32.to_be_bytes());
    response[12..16].copy_from_slice(&20u32.to_be_bytes());
    response.extend([12u32, 2, 16].into_iter().flat_map(u32::to_be_bytes));
    response.extend([0f64, 0., 1., 1.].into_iter().flat_map(f64::to_be_bytes));
    let hex: String = response.iter().map(|byte| format!("{byte:02x}")).collect();
    let tip = brush(&format!(
        "1 TextureCompositeMode, x'{hex}' TextureDensityEffector"
    ));
    let dab = tip.dab(2., 1);
    assert!((dab.apply_texture(0, 0, 0.5, 0.) - 0.4).abs() < 1e-5);
    assert_eq!(dab.apply_texture(0, 0, 0.5, 1.), 0.);
    assert_eq!(dab.apply_texture(2, 0, 0.5, 1.), 0.5);
    assert_eq!(
        dab.apply_texture(1, 0, 0.5, 0.25),
        dab.apply_texture(4, 0, 0.5, 0.25)
    );
    let mut samples = Vec::new();
    for mode in 0..=9 {
        let tip = brush(&format!(
            "{mode} TextureCompositeMode, 10 TextureBrightness, 20 TextureContrast, 1 TextureStressDensity, 1 TextureForPlot"
        ));
        assert!(tip.preset.dynamics.build_up);
        let dab = tip.dab(2., 1);
        assert_eq!(dab.apply_texture(1, 0, 0., 1.), 0.);
        let value = dab.apply_texture(1, 0, 0.42, 1.);
        assert!((0. ..=1.).contains(&value));
        samples.push((value * 255.).round() as u8);
    }
    samples.sort();
    samples.dedup();
    assert!(samples.len() >= 6);
}

#[test]
fn hue_secondary_and_per_stroke_colour_survive_serialization() {
    let red = [255, 0, 0];
    let blue = [0, 0, 255];
    let fixed = brush("0 BrushChangePatternColor,120 BrushHueChange");
    assert_eq!(fixed.pattern_color(red, blue, 1, 1.), red);
    let hue = brush("1 BrushChangePatternColor,120 BrushHueChange");
    assert_eq!(hue.pattern_color(red, blue, 1, 1.), [0, 255, 0]);
    let mixed = brush("1 BrushChangePatternColor,50 BrushSubColor");
    assert_eq!(mixed.pattern_color(red, blue, 1, 1.), [128, 0, 128]);
    let stroke = brush("1 BrushChangeStrokeColor,90 BrushStrokeHueChange");
    let c = |serial, seed| stroke.pattern_color_seeded(red, blue, serial, 1., seed);
    assert_eq!(c(1, 82), c(100, 82));
    assert_ne!(c(1, 82), c(1, 17));
    let saved = serde_json::to_vec(&stroke.mapping).unwrap();
    let mut copy = stroke.clone();
    copy.mapping = serde_json::from_slice(&saved).unwrap();
    assert!(copy.mapping.valid());
    assert_eq!(copy.pattern_color_seeded(red, blue, 9, 1., 82), c(1, 82));
}

#[test]
fn a_colour_mask_loses_its_original_inks_but_keeps_coverage() {
    let rgba = image::RgbaImage::from_fn(2, 2, |x, _| {
        if x == 0 {
            image::Rgba([255, 0, 0, 77])
        } else {
            image::Rgba([0, 0, 255, 255])
        }
    });
    let mut bytes = Cursor::new(Vec::new());
    rgba.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let mut preset = ImportedBrush::new("Colour", BrushFormat::Sut);
    preset
        .shapes
        .push(Mask::decode(bytes.get_ref(), Polarity::Auto).unwrap());
    let db = Connection::open_in_memory().unwrap();
    let mut stmt = db.prepare("SELECT 1 BrushUsePatternImage").unwrap();
    let mut rows = stmt.query([]).unwrap();
    preset.load_pattern(rows.next().unwrap().unwrap());
    assert!(preset.partial);
    assert!(preset.notices().contains(&BrushNotice::Colour));
    assert_eq!(preset.shapes[0].bytes(), &[77, 255, 77, 255]);
}

#[test]
fn colour_pressure_and_signed_random_floor_are_independent() {
    let mut data = vec![0u8; 44];
    data[..4].copy_from_slice(&44u32.to_be_bytes());
    data[8..12].copy_from_slice(&0x90u32.to_be_bytes());
    data[24..28].copy_from_slice(&(-100i32).to_be_bytes());
    data.extend([12u32, 2, 16].into_iter().flat_map(u32::to_be_bytes));
    data.extend([0f64, 0., 1., 1.].into_iter().flat_map(f64::to_be_bytes));
    let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
    let tip = brush(&format!(
        "1 BrushChangePatternColor, 90 BrushHueChange, x'{hex}' BrushHueChangeEffector"
    ));
    let main = [255, 0, 0];
    let at = |i| tip.pattern_color(main, [0; 3], i, 1.);
    assert_eq!(tip.pattern_color(main, [0; 3], 1, 0.), main);
    assert!((1..32).any(|i| at(i)[1] > 0));
    assert!((1..32).any(|i| at(i)[2] > 0));
    let bad = brush("1 BrushChangePatternColor, 10 BrushHueChange, x'0001' BrushHueChangeEffector");
    assert!(bad.partial && bad.notices().contains(&BrushNotice::Control));
}
