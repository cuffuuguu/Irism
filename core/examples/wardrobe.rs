//! Physical fit comparison. Every cut comes from an unmodified text instruction.
//! The same lens, light and floor under every figure make lengths comparable.
use image::{Rgba, RgbaImage};
use irism_core::reference::*;
use std::{env, fs, path::PathBuf};
fn main() {
    let root = PathBuf::from(
        env::args_os()
            .nth(1)
            .unwrap_or_else(|| "target/m3/outfits".into()),
    );
    fs::create_dir_all(&root).unwrap();
    let (w, h, gap) = (358, 522, 5);
    let mut plate = RgbaImage::from_pixel(w * 4 + 3 * gap, h * 2 + gap, Rgba([41, 49, 64, 255]));
    let mut shoulder =
        RgbaImage::from_pixel(w * 3 + 2 * gap, 365 * 2 + gap, Rgba([41, 49, 64, 255]));
    for (i, top) in ["T 恤", "襯衫"].into_iter().enumerate() {
        for (j, (bottom, label)) in [
            ("長裙", "long-skirt"),
            ("短裙", "short-skirt"),
            ("長褲", "trousers"),
            ("短褲", "shorts"),
        ]
        .into_iter()
        .enumerate()
        {
            let text = format!("一位女性，站立，穿{top}和{bottom}，正面全身");
            let study = interpret_scene(&text).unwrap_or_else(|e| panic!("{text} {e:?}"));
            assert!(
                study.unsupported.is_empty(),
                "{text}: {:?}",
                study.unsupported
            );
            let mut s = study.scenes[0].clone();
            let fitted = s.figures[0].garment;
            assert_eq!(
                fitted.pieces().0,
                [GarmentKind::ShortSleeve, GarmentKind::LongSleeve][i]
            );
            assert_eq!(
                fitted.pieces().1,
                if j < 2 {
                    Bottom::Skirt
                } else {
                    Bottom::Trousers
                }
            );
            assert_eq!(fitted.short_bottom(), j % 2 == 1);
            let preset = fitted.to_json().unwrap();
            assert_eq!(Garment::from_json(&preset).unwrap(), fitted);
            fs::write(
                root.join(format!("{}-{label}.json", ["tee", "shirt"][i])),
                preset,
            )
            .unwrap();
            s.grid = false;
            s.camera = Camera {
                yaw: 14.,
                pitch: 3.,
                distance: 2.94,
                fov: 39.,
                focus: vec3(0., 0.895, 0.),
                roll: 0.,
            };
            s.light = Light {
                aim: s.camera.focus,
                position: vec3(-1.18, 2.98, 2.12),
                power: 1.28,
                cone: 94.,
                ambient: 0.34,
                warmth: 0.02,
            };
            let b = RgbaImage::from_raw(
                w,
                h,
                s.render(s.camera, w as usize, h as usize, Quality::Fine),
            )
            .unwrap();
            image::imageops::replace(
                &mut plate,
                &b,
                j as i64 * (w + gap) as i64,
                i as i64 * (h + gap) as i64,
            );
            if j == 2 {
                for (k, (pose, yaw)) in [
                    (Gesture3::Relax, 4.),
                    (Gesture3::Fold, 24.),
                    (Gesture3::Wave, -15.),
                ]
                .into_iter()
                .enumerate()
                {
                    let mut sample = s.clone();
                    sample.figures[0].set_gesture(pose);
                    let cam = Camera {
                        yaw,
                        distance: 1.22,
                        focus: vec3(0., 1.409, 0.05),
                        ..s.camera
                    };
                    let bytes = sample.render(cam, w as usize, 365, Quality::Fine);
                    image::imageops::replace(
                        &mut shoulder,
                        &RgbaImage::from_raw(w, 365, bytes).unwrap(),
                        k as i64 * (w + gap) as i64,
                        i as i64 * (365 + gap) as i64,
                    );
                }
            }
        }
    }
    plate.save(root.join("wardrobe.png")).unwrap();
    shoulder.save(root.join("shoulders.png")).unwrap();
}
