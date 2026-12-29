use irism_core::*;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

struct Temp(PathBuf);
impl Temp {
    fn new(e: &Engine) -> Self {
        let path = std::env::temp_dir().join(format!("irism-delivery-{}", e.doc().id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        for entry in fs::read_dir(&self.0).unwrap() {
            fs::remove_file(entry.unwrap().path()).unwrap()
        }
        fs::remove_dir(&self.0).unwrap()
    }
}
fn rgba(path: &Path) -> Vec<u8> {
    image::open(path).unwrap().to_rgba8().into_raw()
}
fn pattern(w: usize, h: usize) -> Engine {
    let pixels = (0..h)
        .flat_map(|y| (0..w).flat_map(move |x| [x as u8, y as u8, (x ^ y) as u8, 255]))
        .collect::<Vec<_>>();
    Engine::from_rgba(w, h, &pixels).unwrap()
}
fn images() -> DeliveryMode {
    DeliveryMode::Images {
        format: Raster::Png,
        transparent: true,
    }
}
fn toon(w: usize, h: usize) -> DeliveryMode {
    DeliveryMode::Webtoon {
        format: Raster::Png,
        width: w,
        height: h,
    }
}
fn pdf(cmyk: bool) -> DeliveryMode {
    DeliveryMode::Pdf { cmyk }
}

#[test]
fn tall_strip_crosses_16_bit_row_index_and_ends_without_padding() {
    let mut e = Engine::new(10, 70_007, 1).unwrap();
    let temp = Temp::new(&e);
    let seam = [19, 42, 221, 255];
    let end = [228, 81, 24, 255];
    assert!(e.place_rgba("seam", 10, 2, &seam.repeat(20), 0, 65_535));
    assert!(e.place_rgba("end", 10, 1, &end.repeat(10), 0, 70_006));
    let plan = e
        .doc()
        .plan_delivery(DeliveryOptions::new(toon(10, 8192), vec![0]))
        .unwrap();
    assert_eq!(plan.file_count(), 9);
    let paths = plan.publish(&temp.at("scroll.png"), |_, _| true).unwrap();
    let penultimate = rgba(&paths[7]);
    let last = rgba(&paths[8]);
    assert_eq!(penultimate.len(), 10 * 8192 * 4);
    assert_eq!(last.len(), 10 * (70_007 - 65_536) * 4);
    assert_eq!(&penultimate[penultimate.len() - 40..], &seam.repeat(10));
    assert_eq!(&last[..40], &seam.repeat(10));
    assert_eq!(&last[last.len() - 40..], &end.repeat(10));
}

#[test]
fn every_batch_encoder_keeps_the_native_page_dimensions() {
    let e = pattern(51, 89);
    let temp = Temp::new(&e);
    for format in [
        Raster::Png,
        Raster::Jpeg,
        Raster::Tiff,
        Raster::WebP,
        Raster::CmykTiff,
        Raster::CmykJpeg,
    ] {
        let mode = DeliveryMode::Images {
            format,
            transparent: false,
        };
        let plan = e
            .doc()
            .plan_delivery(DeliveryOptions::new(mode, vec![0]))
            .unwrap();
        let name = format!("{format:?}.{}", mode.extension());
        let paths = plan.publish(&temp.at(&name), |_, _| true).unwrap();
        let decoded = Engine::decode_raster(&fs::read(&paths[0]).unwrap()).unwrap();
        assert_eq!((decoded.doc().width(), decoded.doc().height()), (51, 89));
        if format.print() {
            assert_eq!(decoded.doc().proof_bytes(), e.doc().proof_bytes());
        } else if format != Raster::Jpeg {
            assert_eq!(decoded.doc().rgba(false), e.doc().rgba(true));
        }
    }
}

#[test]
fn ordered_ranges_invalid_numbers_and_bounds() {
    assert_eq!(delivery_pages("2，4–3、1", 4).unwrap(), [1, 3, 2, 0]);
    assert_eq!(delivery_pages("*", 2).unwrap(), [0, 1]);
    for arg in [
        "", "1-", "-2", "1,1", "2-3-4", "2.5", "0", "１", "4", "1-2,2", "2,",
    ] {
        assert_eq!(
            delivery_pages(arg, 3),
            Err(DeliveryIssue::PageRange),
            "{arg}"
        );
    }
    let e = Engine::new(800, 12801, 1).unwrap();
    let bad = |opt, reason| assert_eq!(e.doc().plan_delivery(opt).err(), Some(reason));
    for indices in [vec![], vec![0, 0], vec![1]] {
        bad(
            DeliveryOptions::new(pdf(false), indices),
            DeliveryIssue::PageRange,
        );
    }
    let mut opt = DeliveryOptions::new(toon(800, 1280), vec![0]);
    opt.first = u32::MAX;
    bad(opt, DeliveryIssue::Numbering);
    bad(
        DeliveryOptions::new(toon(800, 1), vec![0]),
        DeliveryIssue::TooManyFiles,
    );
    bad(
        DeliveryOptions::new(toon(0, 8), vec![0]),
        DeliveryIssue::Dimensions,
    );
    let mut opt = DeliveryOptions::new(images(), vec![0]);
    opt.margin_mm = f64::NAN;
    bad(opt, DeliveryIssue::Insets);
    let mut opt = DeliveryOptions::new(pdf(false), vec![0]);
    opt.bleed_mm = 35.0;
    bad(opt, DeliveryIssue::Insets);
}

#[test]
fn page_order_thumbnails_undo_and_native_roundtrip() {
    let mut s = Studio::new(pattern(81, 65));
    for (id, arg) in [
        ("page.name", "表紙"),
        ("page.copy", ""),
        ("page.name", "扉頁"),
        ("page.long", "800 × 120000"),
        ("page.name", "縦スクロール"),
        ("page.move", "1"),
    ] {
        assert!(s.action(id, arg).unwrap())
    }
    assert!(s.action("page.move", "1.5").is_err());
    assert!(s.action("page.long", "800 120001").is_err());
    assert_eq!(s.doc().width(), 800);
    assert_eq!(s.doc().height(), 120000);
    let thumb = s.doc().page_thumbnail(0, 96).unwrap();
    assert_eq!((thumb.width, thumb.height), (1, 96));
    assert_eq!(thumb.rgba, vec![255; 96 * 4]);
    assert!(s.action("undo", "").unwrap());
    assert_eq!(s.doc().page_index(), 2);
    assert!(s.action("redo", "").unwrap());
    assert!(s.action("page.go.2", "").unwrap());
    assert!(s.e.place_rgba("cover", 81, 65, &[0, 255, 33, 255].repeat(81 * 65), 0, 0));
    let mut s = Studio::new(Engine::decode(&s.doc().encode()).unwrap());
    assert_eq!(
        s.doc().sheets().map(Page::label).collect::<Vec<_>>(),
        ["縦スクロール", "表紙", "扉頁"]
    );
    assert_ne!(s.doc().sheet(1).unwrap().rgba(true), s.doc().rgba(true));
    let color = s.doc().page_thumbnail(2, 61).unwrap();
    assert_eq!(
        color.rgba,
        [0, 255, 33, 255].repeat(color.width * color.height)
    );
    assert!(s.action("page.delete", "").unwrap());
    assert!(s.action("page.add", "").unwrap());
    assert_eq!(s.doc().page_count(), 3);
    for l in [Lang::Zh, Lang::Ja, Lang::En] {
        s.prefs.lang = l;
        let menus = s.menus();
        for key in ["pages", "export"] {
            let menu = menus.iter().find(|m| m.key == key).unwrap();
            for id in ["publish.pdf", "publish.pages", "publish.webtoon"] {
                assert!(menu.items.iter().any(|i| i.key == id));
            }
        }
    }
}

#[test]
fn selected_alpha_crosses_tiles_bleed_trim_and_extra_margin() {
    let mut e = pattern(147, 172);
    let temp = Temp::new(&e);
    assert!(e.dpi(254)); // 10 pixels/mm.
    assert!(e.select_rect([45, 49, 143, 162], true, Combine::Replace));
    let sel = e.selection().unwrap().clone();
    let mut opts = DeliveryOptions::new(images(), vec![0]);
    opts.selection = Some(sel.clone());
    opts.bleed_mm = 0.2;
    opts.margin_mm = 0.3;
    let plan = e.doc().plan_delivery(opts).unwrap();
    let files = plan.publish(&temp.at("alpha.png"), |_, _| true).unwrap();
    let [x, y, r, b] = sel.bounds();
    let (w, h) = (r - x + 2, b - y + 2);
    let out = rgba(&files[0]);
    assert_eq!(out.len(), w * h * 4);
    for j in 0..h {
        for i in 0..w {
            let src = (i + x - 1, j + y - 1);
            let expected = if i >= 3 && j >= 3 && i < w - 3 && j < h - 3 {
                sel.sample(src.0, src.1)
            } else {
                0
            };
            let p = &out[(j * w + i) * 4..(j * w + i + 1) * 4];
            assert_eq!(p[3], expected);
            if expected != 0 {
                assert_eq!(&p[..3], &e.doc().pixel(0, src.0, src.1)[..3]);
            } else {
                assert_eq!(p, [0; 4]);
            }
        }
    }
    let mut opts = DeliveryOptions::new(images(), vec![0]);
    opts.selection = Some(sel);
    assert!(e.add_page(true));
    assert_eq!(
        e.doc().plan_delivery(opts).err(),
        Some(DeliveryIssue::Selection)
    );
}

#[test]
fn webtoon_unscaled_and_resized_slices_have_no_seams() {
    let mut e = pattern(93, 261);
    let temp = Temp::new(&e);
    let original = e.doc().rgba(true);
    for role in [Role::Reference, Role::Guide, Role::Practice] {
        assert!(e.place_rgba("helper", 93, 261, &[0, 255, 12, 255].repeat(93 * 261), 0, 0));
        assert!(e.role(role));
    }
    assert_eq!(e.doc().page_thumbnail(0, 512).unwrap().rgba, original);
    let source = e.doc().encode();
    for w in [93, 61, 150, 1] {
        let mut opt = DeliveryOptions::new(toon(w, 31), vec![0]);
        opt.first = 98;
        opt.digits = 2;
        let plan = e.doc().plan_delivery(opt).unwrap();
        let files = plan
            .publish(&temp.at(&format!("漫畫{w}.png")), |_, _| true)
            .unwrap();
        if files.len() > 2 {
            assert!(files[0].ends_with(format!("漫畫{w}_098.png")));
        }
        let parts = files.iter().flat_map(|p| rgba(p)).collect::<Vec<_>>();
        let h = ((w * 261 + 46) / 93).max(1);
        assert_eq!(parts.len(), w * h * 4);
        assert_eq!(files.len(), h.div_ceil(31));
        if w == 93 {
            assert_eq!(parts, original);
        }
        let whole = e
            .doc()
            .plan_delivery(DeliveryOptions::new(toon(w, 1000), vec![0]))
            .unwrap()
            .publish(&temp.at(&format!("one{w}.png")), |_, _| true)
            .unwrap();
        assert_eq!(parts, rgba(&whole[0]));
    }
    assert_eq!(e.doc().encode(), source);
}

#[test]
fn ordered_image_batch_and_conflicts_keep_external_files() {
    let mut e = pattern(100, 88);
    let temp = Temp::new(&e);
    assert!(e.add_sized_page(85, 129));
    let plan = e
        .doc()
        .plan_delivery(DeliveryOptions::new(images(), vec![1, 0]))
        .unwrap();
    let name = temp.at("book.png");
    let paths = plan.output_paths(&name).unwrap();
    assert_eq!(paths, [temp.at("book_001.png"), temp.at("book_002.png")]);
    let conflict = &paths[1];
    let err = plan
        .publish(&name, |n, _| {
            if n == 1 && !conflict.exists() {
                fs::write(conflict, b"someone else's version").unwrap();
            }
            true
        })
        .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert!(!paths[0].exists());
    assert_eq!(fs::read(conflict).unwrap(), b"someone else's version");
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
    let err = plan
        .publish(&temp.at("cancel.png"), |n, _| n == 0)
        .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
    let paths = plan.publish(&temp.at("ok.png"), |_, _| true).unwrap();
    assert_eq!(rgba(&paths[0]), e.doc().sheet(1).unwrap().rgba(false));
    assert_eq!(rgba(&paths[1]), e.doc().sheet(0).unwrap().rgba(false));
}

fn stream(data: &[u8], start: &str) -> Vec<u8> {
    let pos = data
        .windows(start.len())
        .position(|v| v == start.as_bytes())
        .unwrap()
        + start.len();
    let chunk = &data[pos..];
    let mut decoder = flate2::read::ZlibDecoder::new(chunk);
    let mut output = Vec::new();
    decoder.read_to_end(&mut output).unwrap();
    output
}
#[test]
fn pdf_dpi_boxes_icc_offsets_and_decoded_pixels() {
    let mut e = pattern(254, 127);
    let temp = Temp::new(&e);
    assert!(e.dpi(254));
    assert!(e.working_space(RgbSpace::P3, false).unwrap());
    assert!(e.rename_page("(封面)"));
    assert!(e.place_rgba(
        "helper",
        254,
        127,
        &[255, 0, 255, 255].repeat(254 * 127),
        0,
        0
    ));
    assert!(e.role(Role::Practice));
    let rgb = e
        .doc()
        .rgba(true)
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| p[..3].iter().copied())
        .collect::<Vec<_>>();
    let cmyk = e.doc().print_pixels().unwrap();
    assert!(e.add_sized_page(180, 220));
    let original = e.doc().encode();
    for print in [false, true] {
        let mut opts = DeliveryOptions::new(pdf(print), vec![0, 1]);
        opts.bleed_mm = 2.54;
        opts.margin_mm = 1.27;
        let plan = e.doc().plan_delivery(opts).unwrap();
        let path = temp.at(if print { "CMYK.pdf" } else { "P3.pdf" });
        plan.publish(&path, |_, _| true).unwrap();
        let data = fs::read(&path).unwrap();
        assert_eq!(
            plan.publish(&path, |_, _| true).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&path).unwrap(), data);
        let icc = if print {
            e.doc().proof_bytes().to_vec()
        } else {
            e.doc().profile_bytes().unwrap()
        };
        let prefix = format!("/Length {} >>\nstream\n", icc.len());
        let off = data
            .windows(prefix.len())
            .position(|v| v == prefix.as_bytes())
            .unwrap()
            + prefix.len();
        assert_eq!(&data[off..off + icc.len()], icc);
        assert_eq!(
            &stream(&data, "/Length 8 0 R >>\nstream\n"),
            if print { &cmyk } else { &rgb }
        );
        let text = String::from_utf8_lossy(&data);
        assert!(text.contains("/MediaBox [0 0 79.200000 43.200000]"));
        assert!(text.contains("/TrimBox [10.800000 10.800000 68.400000 32.400000]"));
        assert!(text.contains("/BleedBox [3.600000 3.600000 75.600000 39.600000]"));
        assert!(text.contains("/Title <FEFF00285C0197620029>"));
        assert!(text.contains("/Count 2 /Kids [ 5 0 R 10 0 R ]"));
        let start = text
            .rsplit_once("startxref\n")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let table = std::str::from_utf8(&data[start..]).unwrap();
        assert!(table.starts_with("xref\n0 15\n"));
        for (i, row) in table.lines().skip(3).take(14).enumerate() {
            let pos = row[..10].parse::<usize>().unwrap();
            assert!(data[pos..].starts_with(format!("{} 0 obj\n", i + 1).as_bytes()));
        }
    }
    assert_eq!(e.doc().encode(), original);
}
