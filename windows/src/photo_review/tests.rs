use super::*;

fn person(x: f32) -> PhotoPose {
    let mut p = PhotoPose {
        score: 0.97,
        points: [[x, 0.17, 0., 0.98, 0.98]; 33],
        world: [[0.; 3]; 33],
    };
    for (i, u, v) in [
        (7, 0.04, 0.16),
        (8, -0.04, 0.16),
        (11, 0.08, 0.26),
        (12, -0.08, 0.26),
        (13, 0.12, 0.36),
        (14, -0.12, 0.36),
        (15, 0.14, 0.47),
        (16, -0.14, 0.47),
        (23, 0.05, 0.55),
        (24, -0.05, 0.55),
        (25, 0.06, 0.74),
        (26, -0.06, 0.74),
        (27, 0.07, 0.93),
        (28, -0.07, 0.93),
    ] {
        p.points[i] = [x + u, v, 0., 0.99, 0.99];
        p.world[i] = [u * 2., (v - 0.55) * 2., 0.];
    }
    for (i, j) in [
        (17, 15),
        (18, 16),
        (19, 15),
        (20, 16),
        (21, 15),
        (22, 16),
        (29, 27),
        (30, 28),
        (31, 27),
        (32, 28),
    ] {
        p.points[i] = p.points[j];
    }
    assert!(p.valid());
    p
}

#[test]
fn validation_and_depth_confidence_agree_with_retargeting() {
    let mut p = person(0.5);
    p.points[14][3] = 0.48;
    p.world[27][2] = 3.;
    assert!(uncertain(&p, 14) && uncertain(&p, 27) && !uncertain(&p, 11));
    assert_eq!(p.uncertain(), 2);
    let people = [p];
    assert!(Review::new(Lang::Zh, &[5; 6], [2, 1], &[], false).is_err());
    assert!(Review::new(Lang::Zh, &[5; 6], [usize::MAX, 2], &people, false).is_err());
    assert!(Review::new(Lang::Zh, &[5; 4], [2, 1], &people, false).is_err());
    assert!(Review::new(Lang::Zh, &[5; 6], [2, 1], &vec![person(0.5); 7], false).is_err());
    let mut invalid = person(0.5);
    invalid.points[11][0] = f32::NAN;
    assert!(Review::new(Lang::Zh, &[5; 6], [2, 1], &[invalid], false).is_err());
    let rgb = [255, 40, 0, 0, 150, 255];
    let bitmap = Bitmap::new(&rgb, [2, 1]).unwrap();
    assert_eq!(bitmap.pixels, [[0, 40, 255, 255], [255, 150, 0, 255]]);
}

#[test]
fn rgb_photo_and_low_confidence_joint_are_drawn_into_a_private_dib() {
    let mut p = person(0.5);
    p.points[14][3] = 0.25;
    let people = [p];
    let r = rect(0, 0, 400, 300);
    let elbow = point(r, people[0].points[14]).unwrap();
    let other = point(r, people[0].points[13]).unwrap();
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        assert!(!dc.is_null());
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = 400;
        info.bmiHeader.biHeight = -300;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!dib.is_null());
        let previous = SelectObject(dc, dib);
        draw_preview(dc, r, &[79, 40, 127].repeat(12), [4, 3], &people, &[0]).unwrap();
        let observed = [
            GetPixel(dc, 4, 4),
            GetPixel(dc, elbow.0, elbow.1),
            GetPixel(dc, other.0, other.1),
        ];
        SelectObject(dc, previous);
        DeleteObject(dib);
        DeleteDC(dc);
        assert_eq!(
            observed,
            [paint::cr(0x4f287f), paint::cr(CHECK), paint::cr(ACTIVE)]
        );
    }
}

#[test]
fn photo_hit_testing_uses_the_fitted_image_and_keeps_original_indices() {
    let people = [person(0.25), person(0.76)];
    let mut review = Review::new(Lang::Ja, &[90; 24], [4, 2], &people, false).unwrap();
    for dpi in [96, 144, 192] {
        let r = rect(12, 21, 4 * dpi, 4 * dpi);
        let gate = review.photo.image(r);
        assert_eq!(gate.top, 21 + dpi);
        assert_eq!(review.pick(r, (12 + dpi, 21 + 5), units(dpi as u32)), None);
        for (i, p) in people.iter().enumerate() {
            for index in [0, 13, 24, 28] {
                let pt = point(gate, p.points[index]).unwrap();
                assert_eq!(review.pick(r, pt, units(dpi as u32)), Some(i));
            }
        }
    }
    assert_eq!(
        review.choice(IDOK),
        Some(Choice {
            selected: vec![0, 1],
            replace: false
        })
    );
    assert_eq!(review.choice(IDCANCEL), None);
    review.enabled[0] = false;
    assert_eq!(
        review.choice(IDOK),
        Some(Choice {
            selected: vec![1],
            replace: false
        })
    );
    assert_eq!(review.choice(REPLACE), None);
    review.existing = true;
    assert_eq!(
        review.choice(REPLACE),
        Some(Choice {
            selected: vec![1],
            replace: true
        })
    );
    review.enabled.fill(true);
    assert!(review.choice(REPLACE).is_none());
    review.enabled.fill(false);
    assert!(review.choice(IDOK).is_none() && review.choice(REPLACE).is_none());
}

#[test]
fn native_photo_controls_gate_replace_and_cancel_in_five_languages() {
    let people = [person(0.25), person(0.76)];
    for (index, l) in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko]
        .into_iter()
        .enumerate()
    {
        let mut review = Review::new(l, &[81; 24], [4, 2], &people, true).unwrap();
        let f = form(l, &people, true, index % 2 == 0);
        unsafe {
            publishing::test_form(f, &mut review, true, |h, _| {
                let enabled = |id| IsWindowEnabled(GetDlgItem(h, id)) != 0;
                assert!(enabled(REPLACE) && enabled(IDOK));
                SendMessageW(h, WM_COMMAND, ALL as _, 0);
                assert!(enabled(IDOK) && !enabled(REPLACE));
                SendMessageW(h, WM_COMMAND, CLEAR as _, 0);
                assert!(!enabled(IDOK) && !enabled(REPLACE));
                let image = GetDlgItem(h, PREVIEW);
                let mut r = RECT::default();
                GetClientRect(image, &mut r);
                let pt = ((r.right * 3 / 4) | ((r.bottom / 2) << 16)) as isize;
                SendMessageW(h, AT, 0, pt);
                SendMessageW(h, AT, 1, pt);
                assert!(enabled(REPLACE) && enabled(IDOK));
                assert_eq!(SendDlgItemMessageW(h, PERSON + 1, BM_GETCHECK, 0, 0), 1);
                SendMessageW(GetDlgItem(h, IDOK), WM_KEYDOWN, VK_1 as _, 0);
                assert!(!enabled(REPLACE));
            });
        }
        assert_eq!(review.choice(0), None);
        assert_eq!(review.choice(IDOK).unwrap().selected, [0, 1]);
    }
}

#[test]
fn six_candidates_fit_both_dialog_sizes_and_new_layer_only_does_not_expose_replace() {
    let people = vec![person(0.5); LIMIT];
    for small in [true, false] {
        let mut review = Review::new(Lang::En, &[81; 24], [4, 2], &people, false).unwrap();
        unsafe {
            publishing::test_form(
                form(Lang::En, &people, false, small),
                &mut review,
                true,
                |h, _| {
                    assert!(GetDlgItem(h, REPLACE).is_null());
                    let mut controls = vec![];
                    for id in [PREVIEW, ALL, CLEAR, STATUS, IDOK, IDCANCEL]
                        .into_iter()
                        .chain(PERSON..PERSON + LIMIT as i32)
                    {
                        let mut r = RECT::default();
                        assert_ne!(GetWindowRect(GetDlgItem(h, id), &mut r), 0);
                        for &b in &controls {
                            let mut overlap = RECT::default();
                            assert_eq!(IntersectRect(&mut overlap, &r, &b), 0);
                        }
                        controls.push(r);
                    }
                },
            );
        }
    }
}
