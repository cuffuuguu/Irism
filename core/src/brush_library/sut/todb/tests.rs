use super::*;

const FIRST: &str = ".:paint110:0000000001-0000-0000-0000-0000000001:data:material_0.layer";
const OTHER: &str = ".:49:24:0000000002-0000-0000-0000-0000000002:data:material.layer";

#[test]
fn todb_material_paths_are_exact() {
    assert_eq!(
        material_path(FIRST),
        material_path(&FIRST.replace(".:paint", ".:install:paint"))
    );
    assert!(material_path(OTHER).is_some());
    for key in [
        FIRST.replace("paint110", ".."),
        FIRST.replace("paint110", "C"),
        FIRST.replace("paint110", "paint1/0"),
        FIRST.replace("data", "../data"),
        FIRST.replace("material_0.layer", "other.layer"),
        FIRST.replace("material_0.layer", "material.layer:stream"),
        FIRST.replace("0000000001", "..\\foreign"),
        OTHER.replace("49", "a9"),
        OTHER.replace("24", ".."),
    ] {
        assert!(material_path(&key).is_none());
    }
}

fn refs(key: &str) -> Vec<u8> {
    let b: Vec<_> = key.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut data = vec![0, 0, 0, 8, 0, 0, 0, 1];
    data.extend((b.len() as u32 + 8).to_be_bytes());
    data.extend((b.len() as u32).to_be_bytes());
    data.extend(b);
    data
}

#[test]
fn todb_exact_variant_and_brush_ops_only() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE Node(NodeVariantID INTEGER,NodeName TEXT,NodeInputOp INTEGER,NodeOutputOp INTEGER);
        CREATE TABLE Variant(VariantID INTEGER,BrushSize REAL,BrushUsePatternImage INTEGER,BrushPatternImageArray BLOB,TextureImage BLOB);
        INSERT INTO Node VALUES(23,'Erase',12,12),(11,'Pen',11,11),(90,'Missing',10,10),(7,'Wrong',11,12),(8,'Other',42,42),(12,'Wash',10,10);
        INSERT INTO Variant VALUES(12,28,0,NULL,NULL),(23,13,0,NULL,NULL);").unwrap();
    for (id, key) in [
        (
            7,
            ".:paint003:0000000003-0000-0000-0000-0000000003:data:material.layer",
        ),
        (
            8,
            ".:paint003:0000000004-0000-0000-0000-0000000004:data:material.layer",
        ),
        (90, OTHER),
        (11, FIRST),
    ] {
        db.execute(
            "INSERT INTO Variant VALUES(?,63,1,?,?)",
            rusqlite::params![id, refs(key), refs(FIRST)],
        )
        .unwrap();
    }
    let mut png = Cursor::new(vec![]);
    image::RgbaImage::from_fn(8, 8, |x, _| {
        image::Rgba([0, 0, 0, if x < 4 { 255 } else { 0 }])
    })
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    let pack = decode(&db.serialize("main").unwrap(), |path| {
        if path == material_path(FIRST).unwrap() {
            return Ok(png.get_ref().clone());
        }
        assert_eq!(path, material_path(OTHER).unwrap());
        Err(BrushIssue::Read)
    })
    .unwrap();
    assert_eq!((pack.brushes.len(), pack.skipped), (3, 1));
    let find = |name: &str| pack.brushes.iter().find(|b| b.preset.name == name).unwrap();
    assert_eq!(find("Erase").preset.tool, Tool::Erase);
    assert_eq!(find("Wash").preset.size, 28.);
    assert_eq!(find("Pen").tip_size(), Some([8, 8]));
    assert_eq!(find("Pen").grain_size(), Some([8, 8]));
}

#[test]
#[ignore = "Requires local CSP and explicit permission to read referenced brush assets"]
fn local_csp_todb() {
    let path = local_root().unwrap().join(TOOL);
    let mut budget = MAX_FILE as u64;
    let pack = import_local_todb(&path, &mut budget).unwrap();
    let count = |predicate: fn(&ImportedBrush) -> bool| {
        pack.brushes.iter().filter(|b| predicate(b)).count()
    };
    let tips = count(|b| b.tip_count() > 0);
    let grains = count(|b| b.grain_size().is_some());
    let seconds = count(ImportedBrush::has_secondary);
    let erasers = count(|b| b.preset.tool == Tool::Erase);
    let mut staged = BrushBatch::default();
    let total = pack.brushes.len();
    for b in pack.brushes {
        assert!(matches!(
            b.preset.tool,
            Tool::Ink | Tool::Water | Tool::Erase
        ));
        staged.stage(b).unwrap();
    }
    println!(
        "decoded={total} unique={} tips={tips} textures={grains} dual={seconds} erasers={erasers} skipped={}",
        staged.len(),
        pack.skipped
    );
    assert!(tips > 0 && grains > 0);
}
