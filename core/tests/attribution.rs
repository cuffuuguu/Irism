use image::{
    RgbaImage,
    imageops::{self, FilterType},
};
use irism_core::{
    Engine, PublicPngError, ShowcaseOptions,
    attribution::{embed, read, read_file, read_file_cancellable},
    read_public_png,
};
use std::{fs, path::PathBuf, sync::atomic::AtomicBool};

// Original synthetic fixture. No files, personal IDs or user artwork as inputs.
fn landscape(w: usize, h: usize, seed: usize) -> Vec<u8> {
    let mut data = Vec::with_capacity(w * h * 4);
    for j in 0..h {
        let y = (j as f32 + 0.5) / h as f32;
        for i in 0..w {
            let x = (i as f32 + 0.5) / w as f32;
            let ridge = (x * 10. + seed as f32).sin() * 0.1 + (x * 31.).sin() * 0.025;
            let grain = ((i * 17 + j * 31 + i * j * 7) % 13) as i16 - 6;
            let rgb = if y > 0.74 {
                if (((j / 4) * 73 + i / 43) % 11) < 2 && (x - 0.67).abs() < 0.14 {
                    [242, 186, 129]
                } else {
                    [37, 99, 129]
                }
            } else if y > 0.63 - ridge {
                [18, 50, 73]
            } else if y > 0.48 + ridge {
                [89, 106, 143]
            } else if (x - 0.67).powi(2) + (y - 0.34).powi(2) < 0.011 {
                [255, 239, 181]
            } else {
                [
                    246 - (140. * y) as i16,
                    119 + (121. * y) as i16,
                    107 + (200. * y) as i16,
                ]
            };
            for c in rgb {
                data.push((c + grain).clamp(0, 255) as u8);
            }
            data.push(255);
        }
    }
    data
}

#[test]
fn explicit_opt_in_preserves_transparency_and_rejects_missing_capacity() {
    assert!(!ShowcaseOptions::default().resilient);
    let mut rgba = [255, 255, 255, 255].repeat(512 * 512);
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if i % 11 == 0 {
            pixel[3] = 0;
        } else if i % 17 == 0 {
            pixel[3] = 128;
        }
    }
    let src = rgba.clone();
    for id in ["", "Not an ID", "123456789012345678901234567890123"] {
        assert!(matches!(
            embed(512, 512, &mut rgba, id),
            Err(PublicPngError::InvalidId)
        ));
        assert_eq!(rgba, src);
    }
    assert_eq!(read(512, 512, &src), None);
    let id = "Artist_1-23456789012345678901234";
    assert_eq!(id.len(), 32);
    embed(512, 512, &mut rgba, id).unwrap();
    assert_eq!(read(512, 512, &rgba).as_deref(), Some(id));
    for (p, q) in rgba.as_chunks::<4>().0.iter().zip(src.as_chunks::<4>().0) {
        assert_eq!(p[3], q[3]);
        if q[3] != 255 {
            assert_eq!(p, q);
        }
        assert!(p.iter().zip(q).all(|(x, y)| x.abs_diff(*y) <= 5));
    }
    for (w, h) in [(512, 512), (511, 600)] {
        let mut empty = vec![0; w * h * 4];
        assert!(matches!(
            embed(w, h, &mut empty, "Demo"),
            Err(PublicPngError::Capacity(_))
        ));
        assert!(empty.iter().all(|v| *v == 0));
    }
    let mut sparse = [255, 82, 91, 255].repeat(512 * 512);
    for p in sparse[..512 * 400 * 4].as_chunks_mut::<4>().0 {
        p[3] = 0;
    }
    let unmarked = sparse.clone();
    assert!(matches!(
        embed(512, 512, &mut sparse, "Demo"),
        Err(PublicPngError::Capacity(_))
    ));
    assert_eq!(sparse, unmarked);
    assert!(read(usize::MAX, 512, &[]).is_none());
}

#[test]
fn public_copy_round_trip_and_measured_distortion() {
    let capture = std::env::var_os("IRISM_ATTRIBUTION_CAPTURE").map(PathBuf::from);
    let sizes = [(1024, 768), (768, 512), (960, 720), (998, 682), (512, 512)];
    let mut summary = String::from(
        "Width,Height,RGB_PSNR_dB,Max_RGB_change,Original_ID,JPEG90_ID,Half_size_ID,Half_JPEG90_ID\n",
    );
    let mut recovered = [0usize; 4];
    for (seed, (w, h)) in sizes.into_iter().enumerate() {
        let src = landscape(w, h, seed);
        let id = format!("Irism-Demo_{seed}");
        let engine = Engine::from_rgba(w, h, &src).unwrap();
        let options = ShowcaseOptions {
            author_id: Some(id.clone()),
            resilient: true,
            no_training_notice: true,
            ..Default::default()
        };
        let proof = engine.doc().showcase(&options).unwrap();
        let marked = proof.rgba();
        assert_eq!(read(w, h, &src), None);
        assert_eq!(engine.doc().rgba(false), src);
        let mut sse = 0_u64;
        let mut max_delta = 0;
        for (a, b) in src.iter().zip(marked) {
            let delta = a.abs_diff(*b);
            max_delta = max_delta.max(delta);
            sse += u64::from(delta).pow(2);
        }
        let psnr = 10. * (255_f64.powi(2) * (w * h * 3) as f64 / sse as f64).log10();
        assert!(psnr > 41. && max_delta <= 6);
        let jpeg = |pix: &[u8], w: usize, h: usize| {
            let mut out = Vec::new();
            jpeg_encoder::Encoder::new(&mut out, 90)
                .encode(pix, w as u16, h as u16, jpeg_encoder::ColorType::Rgba)
                .unwrap();
            out
        };
        let jpg = jpeg(marked, w, h);
        let image = RgbaImage::from_raw(w as u32, h as u32, marked.to_vec()).unwrap();
        let small = imageops::resize(&image, (w / 2) as u32, (h / 2) as u32, FilterType::Triangle);
        let half_jpg = jpeg(&small, w / 2, h / 2);
        let from_jpeg = |bytes: &[u8]| {
            let decoded = image::load_from_memory(bytes).unwrap().into_rgba8();
            read(
                decoded.width() as usize,
                decoded.height() as usize,
                &decoded,
            )
        };
        let ids = [
            read(w, h, marked),
            from_jpeg(&jpg),
            read(w / 2, h / 2, &small),
            from_jpeg(&half_jpg),
        ];
        let found = ids.map(|v| {
            if let Some(v) = &v {
                assert_eq!(v, &id);
            }
            usize::from(v.is_some())
        });
        for i in 0..4 {
            recovered[i] += found[i];
        }
        summary.push_str(&format!(
            "{w},{h},{psnr:.2},{max_delta},{},{},{},{}\n",
            found[0], found[1], found[2], found[3]
        ));
        if seed == 0 {
            let work =
                std::env::temp_dir().join(format!("irism-attribution-{}", engine.doc().id()));
            fs::create_dir(&work).unwrap();
            let png = proof.png_bytes().unwrap();
            let path = work.join("demo.png");
            let jpeg_path = work.join("demo.jpg");
            fs::write(&path, &png).unwrap();
            fs::write(&jpeg_path, &jpg).unwrap();
            assert_eq!(
                read_file_cancellable(&path, &AtomicBool::new(true)).unwrap(),
                None
            );
            assert_eq!(read_file(&path).unwrap(), Some(id.clone()));
            assert_eq!(read_file(&jpeg_path).unwrap(), Some(id.clone()));
            let legacy = read_public_png(&path).unwrap();
            assert_eq!(legacy.author_id, Some(id));
            assert!(legacy.no_training_notice);
            assert!(png.windows(4).any(|v| v == b"iCCP"));
            fs::remove_file(&path).unwrap();
            fs::remove_file(&jpeg_path).unwrap();
            fs::remove_dir(&work).unwrap();
            if let Some(dir) = &capture {
                fs::create_dir_all(dir).unwrap();
                fs::write(dir.join("public.png"), png).unwrap();
                fs::write(dir.join("jpeg90.jpg"), jpg).unwrap();
                small.save(dir.join("half.png")).unwrap();
                fs::write(dir.join("half-jpeg90.jpg"), half_jpg).unwrap();
                RgbaImage::from_raw(w as u32, h as u32, src)
                    .unwrap()
                    .save(dir.join("original.png"))
                    .unwrap();
            }
        }
    }
    eprintln!(
        "{summary}Recovered from {} images (original, JPEG90, half, half then JPEG90) {recovered:?}",
        sizes.len()
    );
    if let Some(dir) = &capture {
        fs::write(dir.join("measurements.csv"), summary).unwrap();
    }
    assert_eq!(recovered[0], sizes.len());
    assert_eq!(recovered[1], sizes.len());
    assert_eq!(recovered[2], sizes.len());
}
