//! Generate an exact MiB-sized TSV in a new private scratch directory.
//! cargo run -j1 --offline --locked -p irism-core --example knowledge_stress -- C:\scratch 1024
use irism_core::knowledge::{Stats, Store};
use std::{
    env, fs,
    io::{BufWriter, Write},
    path::PathBuf,
    time::Instant,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let base = PathBuf::from(
        args.next()
            .ok_or("Supply a scratch directory and MiB (1..=4096)")?,
    );
    let mib: u64 = args
        .next()
        .ok_or("Missing size in MiB")?
        .to_str()
        .ok_or("Expected size in MiB")?
        .parse()?;
    if !(1..=4096).contains(&mib) || args.next().is_some() {
        return Err("Expected 1..=4096 MiB".into());
    }
    let dir = base.join(format!("irism-stress-{}", std::process::id()));
    fs::create_dir_all(&base)?;
    fs::create_dir(&dir)?;
    let tsv = dir.join("synthetic.tsv");
    let store = Store::new(&dir);
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut out = BufWriter::with_capacity(1 << 20, fs::File::create_new(&tsv)?);
        let target = mib << 20;
        let rules = target / 256;
        let start = Instant::now();
        // 256 bytes per row, fixed-width ASCII and a distinct indexed phrase.
        let padding =
            "x".repeat(256 - "scene\tterm00000000\toutput00000000\tneed\tdeny\t7\n".len());
        for i in 0..rules {
            writeln!(
                out,
                "scene\tterm{i:08}\toutput{i:08}{padding}\tneed\tdeny\t7"
            )?;
        }
        out.flush()?;
        drop(out);
        assert_eq!(tsv.metadata()?.len(), target);
        println!(
            "TSV {target} bytes, {rules} rules generated in {:?}",
            start.elapsed()
        );
        let start = Instant::now();
        let mut reported = 0;
        let summary = store.import(&tsv, |s| {
            if s.bytes - reported >= 64 << 20 {
                eprintln!("{} MiB indexed in {:?}", s.bytes >> 20, start.elapsed());
                reported = s.bytes;
            }
            true
        })?;
        assert_eq!(
            summary,
            Stats {
                rules,
                bytes: target
            }
        );
        assert_eq!(store.stats()?, Some(summary));
        println!(
            "Imported in {:?}, index {} bytes",
            start.elapsed(),
            dir.join("irism-rules-v1.sqlite3").metadata()?.len()
        );
        let start = Instant::now();
        for i in [0, rules / 2, rules - 1] {
            let text = format!("need TERM{i:08}");
            assert_eq!(
                store.expand("scene", &text)?,
                format!("need output{i:08}{padding}")
            );
            assert!(store.lookup("scene", &format!("{text} deny"))?.is_empty());
            assert!(store.lookup("scene", &format!("term{i:08}"))?.is_empty());
            assert!(store.lookup("brush", &text)?.is_empty());
        }
        assert!(store.lookup("scene", "need term99999999")?.is_empty());
        println!("13 lookup checks passed in {:?}", start.elapsed());
        Ok(())
    })();
    let cleanup = store.remove();
    let source = fs::remove_file(tsv);
    let empty = fs::remove_dir(dir);
    result?;
    cleanup?;
    source?;
    empty?;
    Ok(())
}
