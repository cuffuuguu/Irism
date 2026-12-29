//! cargo run -p irism-core --example delivery -- <new directory>
//! Creates a two-page proof, its raster equivalents and an eight-piece strip.
use irism_core::*;
use std::{env, fs, io, path::PathBuf};

fn publish(
    e: &Engine,
    dir: &std::path::Path,
    name: &str,
    options: DeliveryOptions,
) -> io::Result<()> {
    let plan = e.doc().plan_delivery(options).expect("valid demo layout");
    let paths = plan.publish(&dir.join(name), |_, _| true)?;
    for p in paths {
        println!("{}", p.display());
    }
    Ok(())
}
fn main() -> io::Result<()> {
    let dir = env::args_os().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target");
        let preferred = base.join("delivery-proof");
        if preferred.exists() {
            base.join(format!("delivery-proof-{}", std::process::id()))
        } else {
            preferred
        }
    });
    fs::create_dir(&dir)?;
    let mut rgba = [34, 71, 110, 255].repeat(600 * 450);
    rgba.extend([237, 163, 66, 255].repeat(600 * 450));
    let mut e = Engine::from_rgba(600, 900, &rgba).unwrap();
    assert!(e.rename_page("扉頁 (01)"));
    assert!(e.place_rgba(
        "Guide",
        600,
        900,
        &[255, 0, 255, 255].repeat(600 * 900),
        0,
        0
    ));
    assert!(e.role(Role::Guide));
    assert!(e.add_sized_page(750, 525));
    assert!(e.rename_page("見開き"));
    assert!(e.place_rgba(
        "Colour",
        750,
        525,
        &[45, 144, 101, 255].repeat(750 * 525),
        0,
        0
    ));
    e.doc().save(&dir.join("book.irsp"))?;
    for cmyk in [false, true] {
        let mut options = DeliveryOptions::new(DeliveryMode::Pdf { cmyk }, vec![0, 1]);
        if cmyk {
            options.bleed_mm = 2.54;
            options.margin_mm = 1.27;
        }
        publish(
            &e,
            &dir,
            if cmyk { "print.pdf" } else { "book.pdf" },
            options,
        )?;
    }
    publish(
        &e,
        &dir,
        "page.png",
        DeliveryOptions::new(
            DeliveryMode::Images {
                format: Raster::Png,
                transparent: false,
            },
            vec![0, 1],
        ),
    )?;
    let mut strip = Engine::new(800, 10003, 1).unwrap();
    for i in 1..8 {
        let mut seam = [187, 57, 78, 255].repeat(800 * 10);
        seam.extend([55, 126, 206, 255].repeat(800 * 10));
        assert!(strip.place_rgba(&format!("#{i}"), 800, 20, &seam, 0, i * 1280 - 10));
    }
    strip.doc().save(&dir.join("strip.irsp"))?;
    let mut options = DeliveryOptions::new(
        DeliveryMode::Webtoon {
            format: Raster::Png,
            width: 800,
            height: 1280,
        },
        vec![0],
    );
    options.first = 28;
    publish(&strip, &dir, "strip.png", options)
}
