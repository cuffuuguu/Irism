use irism_core::*;
use std::{fs, io, path::PathBuf};
fn main() -> io::Result<()> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/interchange");
    fs::create_dir_all(&root)?;
    let mut e = Engine::new(384, 256, 1).unwrap();
    for (i, c) in [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255; 4],
        [0, 0, 0, 255],
        [25, 75, 114, 128],
    ]
    .into_iter()
    .enumerate()
    {
        let x = (i as i32 % 3) * 128;
        let y = (i as i32 / 3) * 128;
        e.select_rect([x, y, x + 128, y + 128], false, Combine::Replace);
        assert!(e.fill(c));
    }
    e.deselect();
    e.dpi(350);
    e.rename("色票・swatches");
    for kind in [
        Raster::Png,
        Raster::WebP,
        Raster::Tiff,
        Raster::Jpeg,
        Raster::CmykTiff,
        Raster::CmykJpeg,
    ] {
        let path = root.join(format!(
            "{}-chart.{}",
            if kind.print() { "cmyk" } else { "rgb" },
            kind.ext()
        ));
        e.doc().save_raster(&path, kind, false)?;
    }
    e.doc().save(&root.join("chart.irsp"))?;
    for kind in [Photoshop::PrintPsd, Photoshop::PrintPsb] {
        e.doc()
            .save_psd(&root.join(format!("cmyk-chart.{}", kind.ext())), kind)?;
    }
    e.group("顏色 / グループ");
    e.add_layer("眼睛");
    e.select_rect([30, 20, 140, 190], true, Combine::Replace);
    e.fill([40, 60, 220, 199]);
    e.blend(Blend::Multiply);
    e.opacity(180);
    e.select_rect([0, 0, 124, 180], false, Combine::Replace);
    e.add_mask(false);
    e.deselect();
    e.add_layer("高光");
    e.clipping(true);
    e.select_rect([65, 53, 94, 77], true, Combine::Replace);
    e.fill([255; 4]);
    e.deselect();
    e.add_layer("GUIDE");
    e.fill([10; 4]);
    e.role(Role::Guide);
    e.add_layer("HIDDEN");
    e.fill([255; 4]);
    e.toggle();
    e.doc().export(&root.join("layered.png"), false)?;
    e.doc().save_clip(&root.join("Irism-roundtrip.clip"))?;
    e.doc()
        .save_psd(&root.join("layered.psd"), Photoshop::Psd)?;
    e.doc()
        .save_psd(&root.join("layered.psb"), Photoshop::Psb)?;
    e.doc()
        .save_psd(&root.join("parts.psd"), Photoshop::Parts)?;
    let mut large = Engine::new(30017, 23, 1).unwrap();
    large.begin(Brush::default(), Sample::new(30010., 12., 1.));
    large.end();
    large
        .doc()
        .save_psd(&root.join("large.psb"), Photoshop::Psb)?;
    println!("Wrote sample files to {}", root.display());
    Ok(())
}
