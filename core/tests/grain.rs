use irism_core::{
    Engine, ShowcaseOptions,
    grain::{GrainOptions, GrainStyle, apply, author_seed},
};

const STYLES: [GrainStyle; 3] = [GrainStyle::Chroma, GrainStyle::Paper, GrainStyle::Screen];

fn card() -> Vec<u8> {
    let mut data = Vec::with_capacity(256 * 256 * 4);
    for r in 0..=255u8 {
        for g in 0..=255u8 {
            data.extend([
                r,
                g,
                r.wrapping_mul(31) ^ g,
                [0, 1, 128, 254, 255, 255][g as usize % 6],
            ]);
        }
    }
    data
}

#[test]
fn disabled_zero_and_bad_inputs_never_modify_pixels() {
    let original = card();
    let mut pixels = original.clone();
    let mut o = GrainOptions::default();
    apply(256, 256, &mut pixels, &o, None).unwrap();
    for style in STYLES {
        o.style = style;
        o.strength = 0;
        apply(256, 256, &mut pixels, &o, Some("studio")).unwrap();
    }
    o.strength = 101;
    assert!(apply(256, 256, &mut pixels, &o, None).is_err());
    o.strength = 99;
    for scale in [0, 49, 301, u16::MAX] {
        o.scale = scale;
        assert!(apply(256, 256, &mut pixels, &o, None).is_err());
    }
    o.scale = 100;
    for (w, h) in [(usize::MAX, 1), (0, 0), (1, 0), (50000, 50000), (256, 257)] {
        assert!(apply(w, h, &mut pixels, &o, None).is_err());
    }
    assert_eq!(pixels, original);
}

#[test]
fn extreme_settings_bound_luma_and_keep_every_alpha() {
    let original = card();
    let luma = |p: &[u8]| 2126 * p[0] as i32 + 7152 * p[1] as i32 + 722 * p[2] as i32;
    for style in STYLES {
        for scale in [50, 300] {
            let mut pixels = original.clone();
            let o = GrainOptions {
                style,
                scale,
                strength: 100,
                seed: u32::MAX,
            };
            apply(256, 256, &mut pixels, &o, Some("artist_A")).unwrap();
            let mut visible = 0;
            for (a, b) in original
                .as_chunks::<4>()
                .0
                .iter()
                .zip(pixels.as_chunks::<4>().0)
            {
                assert_eq!(a[3], b[3]);
                if a[3] == 0 {
                    assert_eq!(a, b);
                }
                assert!(
                    (luma(a) - luma(b)).abs() <= 45001,
                    "{style:?} {a:?} -> {b:?}"
                );
                visible += usize::from(a != b);
            }
            assert!(visible > 40000, "{style:?} {scale} {visible}");
        }
    }
}

#[test]
fn author_proof_seed_and_export_are_repeatable() {
    for style in STYLES {
        let original = [134, 153, 174, 255].repeat(241 * 131);
        let render = |seed, strength, author: Option<&str>| {
            let mut pixels = original.clone();
            let o = GrainOptions {
                style,
                strength,
                seed,
                ..Default::default()
            };
            apply(241, 131, &mut pixels, &o, author).unwrap();
            pixels
        };
        let a = render(43, 55, Some("Artist-A"));
        assert_eq!(a, render(43 ^ author_seed("Artist-A"), 55, None));
        assert_ne!(a, render(43, 55, Some("Artist-B")));
        assert_ne!(a, render(44, 55, Some("Artist-A")));
        let delta = |p: &[u8]| {
            p.iter()
                .zip(&original)
                .map(|(&a, &b)| a.abs_diff(b) as usize)
                .sum::<usize>()
        };
        assert!(delta(&a) > 2 * delta(&render(43, 20, Some("Artist-A"))));
        assert!(delta(&render(43, 100, Some("Artist-A"))) > delta(&a));
        let mut extremes = vec![0, 0, 0, 255, 255, 255, 255, 255];
        apply(
            2,
            1,
            &mut extremes,
            &GrainOptions {
                style,
                strength: 100,
                ..Default::default()
            },
            None,
        )
        .unwrap();
        assert_eq!(extremes, [0, 0, 0, 255, 255, 255, 255, 255]);
    }
}

#[test]
fn preview_matches_resized_export_and_never_touches_master() {
    let engine = Engine::from_rgba(256, 256, &card()).unwrap();
    let doc = engine.doc();
    let original = doc.encode();
    let mut o = ShowcaseOptions {
        max_edge: Some(137),
        ..Default::default()
    };
    let proof = doc.showcase(&o).unwrap();
    for style in STYLES {
        o.grain.style = style;
        let finished = doc.showcase(&o).unwrap();
        assert_eq!(finished.rgba(), proof.restamp(&o).unwrap().rgba());
        assert_eq!(finished.rgba(), proof.preview(&o).unwrap().rgba());
        assert_ne!(finished.rgba(), proof.rgba());
        let decoded = image::load_from_memory(&finished.png_bytes().unwrap())
            .unwrap()
            .into_rgba8();
        assert_eq!(decoded.as_raw().as_slice(), finished.rgba());
        let mut seeded = o.clone();
        seeded.author_id = Some("Studio-A".to_owned());
        let preview = proof.preview(&seeded).unwrap();
        assert_ne!(preview.rgba(), finished.rgba());
        seeded.author_id = None;
        seeded.grain.seed ^= author_seed("Studio-A");
        assert_eq!(preview.rgba(), doc.showcase(&seeded).unwrap().rgba());
    }
    assert_eq!(doc.encode(), original);
}
