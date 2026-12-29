use super::*;

fn page() -> Snapshot {
    let mut pixels = Vec::with_capacity(320 * 200 * 4);
    for y in 0..200 {
        for x in 0..320 {
            pixels.extend_from_slice(&[
                48 + (x / 2) as u8,
                42 + y as u8,
                135,
                if x < 20 { 0 } else { 255 },
            ]);
        }
    }
    Engine::from_rgba(320, 200, &pixels)
        .unwrap()
        .snapshot()
        .unwrap()
}

#[test]
fn signature_coverage_and_transparent_png_make_distinct_proofs() {
    let doc = page();
    let before = doc.encode();
    let base = doc.showcase(&Default::default()).unwrap();
    let stamp = preview::signature(Lang::En, "© June & Sky", 0).unwrap();
    let settings = ShowcaseOptions {
        stamp: Some(stamp),
        placement: StampPlacement::Tiled,
        width_percent: 32,
        angle_degrees: -23.,
        preserve_alpha: true,
        ..Default::default()
    };
    let marked = base.preview(&settings).unwrap();
    assert_ne!(marked.rgba(), base.rgba());
    assert!(
        marked
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(base.rgba().as_chunks::<4>().0)
            .all(|(a, b)| a[3] == b[3])
    );
    let logo = ShowcaseStamp::from_png(&marked.png_bytes().unwrap()).unwrap();
    let second = base
        .preview(&ShowcaseOptions {
            stamp: Some(logo),
            ..Default::default()
        })
        .unwrap();
    assert_ne!(second.rgba(), marked.rgba());
    assert_eq!(before, doc.encode());
}

#[test]
fn native_showcase_dialog_updates_proof_and_blocks_invalid_settings() {
    for l in [Lang::Zh, Lang::Ja, Lang::En] {
        let mut dialog = Setup::new(page(), l).unwrap();
        unsafe {
            publishing::test_form(form::template(l), &mut dialog, l != Lang::En, |h, _| {
                let refresh = || {
                    SendMessageW(h, WM_TIMER, 1, 0);
                };
                let select = |id: i32, i: usize| {
                    SendDlgItemMessageW(h, id, CB_SETCURSEL, i, 0);
                    SendMessageW(
                        h,
                        WM_COMMAND,
                        id as usize | ((CBN_SELCHANGE as usize) << 16),
                        0,
                    );
                };
                let enabled = |id| IsWindowEnabled(GetDlgItem(h, id)) != 0;
                assert!(enabled(IDOK));
                assert!(!enabled(ANGLE));
                select(POSITION, 5);
                assert!(enabled(ANGLE));
                caption(h, WIDTH, "0");
                refresh();
                assert!(!enabled(IDOK));
                caption(h, WIDTH, "34");
                select(GRAIN, 2);
                assert!(enabled(STRENGTH) && enabled(SCALE) && enabled(IDOK));
                caption(h, SCALE, "301");
                refresh();
                assert!(!enabled(IDOK));
                caption(h, SCALE, "110");
                caption(h, AUTHOR, "Test-Author");
                SendDlgItemMessageW(h, TRACE, BM_SETCHECK, 1, 0);
                refresh();
                assert!(!enabled(IDOK));
                SendDlgItemMessageW(h, TRACE, BM_SETCHECK, 0, 0);
                select(MODE, 1);
                assert!(!enabled(IDOK));
                select(MODE, 2);
                assert!(enabled(IDOK));
                select(MODE, 0);
                SendDlgItemMessageW(h, DETAIL, BM_SETCHECK, 1, 0);
                refresh();
                assert!(enabled(IDOK));
            });
        }
        assert!(dialog.result.is_none() && dialog.frame.is_some());
    }
}
