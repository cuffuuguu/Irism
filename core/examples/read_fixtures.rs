//! Inspect only explicitly selected interoperability fixtures.
use irism_core::*;
use std::{fs, path::PathBuf};
fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/fixtures");
    let extensions = std::env::args().skip(1).collect::<Vec<_>>();
    let mut failed = 0;
    let mut paths = fs::read_dir(root)
        .unwrap()
        .flatten()
        .map(|r| r.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|s| extensions.iter().any(|x| s == x.as_str()))
        })
        .collect::<Vec<_>>();
    paths.sort();
    for path in paths {
        let label = path.file_name().unwrap().to_string_lossy();
        match Engine::open(&path) {
            Ok(e) => {
                let snap = e.doc();
                let names: Vec<_> = (0..snap.layer_count().min(5))
                    .map(|i| snap.info(i).unwrap().name.as_str())
                    .collect();
                let rgba = snap.rgba(false);
                let n = rgba.as_chunks::<4>().0.iter().filter(|c| c[3] != 0).count();
                println!(
                    "{label}: {}x{} {} layers, {} non-empty pixels, {:?}, {:?}",
                    snap.width(),
                    snap.height(),
                    snap.layer_count(),
                    n,
                    names,
                    e.import.warnings
                );
                assert!(Engine::decode(&snap.encode()).unwrap().doc().rgba(false) == rgba);
            }
            Err(err) => {
                failed += 1;
                println!("{label}: error {err}")
            }
        }
    }
    assert_eq!(failed, 0)
}
