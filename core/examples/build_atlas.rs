//! Build or verify the offline pose atlas, one file per stance.
use irism_core::reference::atlas;
use std::{env, path::PathBuf, time::Instant};
fn main() -> std::io::Result<()> {
    let mut args = env::args_os().skip(1);
    let path = PathBuf::from(args.next().expect("supply a directory"));
    let verify = args.next().is_some_and(|s| s == "--verify");
    let t = Instant::now();
    if !verify {
        let built = atlas::build(&path)?;
        println!("Built {built:?} in {:?}", t.elapsed());
    }
    let started = Instant::now();
    let stats = atlas::verify(&path)?;
    println!("Verified {stats:?} in {:?}", started.elapsed());
    if stats.measured < 1u64 << 30 {
        return Err(std::io::Error::other("measured payload below 1 GiB"));
    }
    Ok(())
}
