use irism_core::knowledge::*;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct Pack {
    dir: PathBuf,
    tsv: PathBuf,
    store: Store,
}
impl Pack {
    fn new() -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "irism-knowledge-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self {
            store: Store::new(&dir),
            tsv: dir.join("pack.tsv"),
            dir,
        }
    }
    fn import(&self, s: impl AsRef<[u8]>) -> Result<Stats, ImportError> {
        fs::write(&self.tsv, s).unwrap();
        self.store.import(&self.tsv, |_| true)
    }
}
impl Drop for Pack {
    fn drop(&mut self) {
        let _ = self.store.remove();
        let _ = fs::remove_file(&self.tsv);
        let _ = fs::remove_dir(&self.dir);
    }
}

#[test]
fn indexed_prefix_context_priority_and_boundaries() {
    let p = Pack::new();
    assert_eq!(p.store.stats().unwrap(), None);
    let rows = "\u{feff}# pack\r\n\r\nscene\t猫\tcat\r\nscene\t猫咪\tkitten\tYES\tNO\t50\nscene\t猫咪\tkitty\tagain\t\t1\nscene\t猫咪\ttie\tagain\t\t1\nscene\t猫咪一下\tdistractor\nbrush\t猫咪\tbrush\nscene\tTOKEN\tword\nscene\tTOKEN\talternate\t\t\t-5\nscene\t猫咪呀\tlongest\t\t\t-99";
    let stats = p.import(rows).unwrap();
    assert_eq!(
        stats,
        Stats {
            rules: 9,
            bytes: rows.len() as u64
        }
    );
    assert_eq!(p.store.stats().unwrap(), Some(stats));
    for (a, b) in [
        ("猫咪", "cat咪"),
        ("猫咪世界 YES again", "kitten世界 YES again"),
        ("猫咪 YES NO again", "kitty YES NO again"),
        ("猫咪呀 YES", "longest YES"),
        ("tokenX token xTOKEN", "tokenX word xTOKEN"),
    ] {
        assert_eq!(p.store.expand("scene", a).unwrap(), b);
    }
    assert_eq!(p.store.expand("brush", "猫咪").unwrap(), "brush");
    assert!(
        p.store
            .lookup("scene", &"x".repeat(4097))
            .unwrap()
            .is_empty()
    );
    assert!(p.store.lookup("scene", "猫\0").unwrap().is_empty());
    p.store.remove().unwrap();
    p.store.remove().unwrap();
    assert_eq!(fs::read_to_string(&p.tsv).unwrap(), rows);
    assert_eq!(p.store.stats().unwrap(), None);
}

#[test]
fn global_activation_single_pass_and_io_fallback() {
    let p = Pack::new();
    let original = expand_scene("垂首");
    assert_ne!(original, "垂首");
    p.import("scene\t垂首\talpha\nscene\talpha\tbeta\n")
        .unwrap();
    activate(Some(p.store.clone()));
    assert_eq!(expand_scene("垂首"), "alpha");
    assert_eq!(expand_scene("alpha"), "beta");
    p.import("scene\t垂首\tlower\t\t\t-10").unwrap();
    assert_eq!(expand_scene("垂首"), original);
    fs::write(p.dir.join("irism-rules-v1.sqlite3"), b"damaged").unwrap();
    assert!(p.store.lookup("scene", "垂首").is_err());
    assert_eq!(expand_scene("垂首"), original);
    activate(None);
}

#[test]
fn repeated_unicode_windows_and_maximum_context_variants() {
    let p = Pack::new();
    let mut data = "scene\t狐狸\tX\tmissing\n".repeat(63);
    data.push_str("scene\t狐狸\tY\n");
    p.import(data).unwrap();
    assert_eq!(
        p.store.expand("scene", &"狐狸".repeat(500)).unwrap(),
        "Y".repeat(500)
    );
}

#[test]
fn failed_or_cancelled_import_preserves_snapshot() {
    let p = Pack::new();
    let before = p.import("scene\tfoo\told").unwrap();
    for (bytes, line) in [
        (b"scene\tfoo\tinvalid\n\xff".to_vec(), 2),
        ("scene\tfoo\tX\n".repeat(65).into_bytes(), 65),
        (vec![b'x'; 1 << 20], 1),
        (b"# no rules\n".to_vec(), 1),
        (b"scene\tfoo\tX\t\t\t101".to_vec(), 1),
        (b"SQLite format 3\0".to_vec(), 1),
    ] {
        assert!(matches!(p.import(bytes),Err(ImportError::InvalidLine(n)) if n==line));
    }
    let next = "scene\tfoo\tnew\n".to_owned() + &"# comment\n".repeat(2048);
    fs::write(&p.tsv, &next).unwrap();
    for cutoff in [0, 1, next.len() as u64] {
        let result = p.store.import(&p.tsv, |s| {
            assert_eq!(p.store.expand("scene", "foo").unwrap(), "old");
            assert!(p.store.remove().is_err());
            s.bytes < cutoff
        });
        assert!(matches!(result, Err(ImportError::Cancelled)));
        assert_eq!(p.store.stats().unwrap(), Some(before));
        assert_eq!(fs::read_dir(&p.dir).unwrap().count(), 2);
    }
    p.import(next).unwrap();
    assert_eq!(p.store.expand("scene", "foo").unwrap(), "new");
}
