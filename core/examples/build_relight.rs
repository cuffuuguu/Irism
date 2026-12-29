//! Build and fully audit the local relighting evidence.
use irism_core::reference::atlas;
use std::{env, path::PathBuf, time::Instant};
fn main() -> std::io::Result<()> {
    let mut args = env::args_os().skip(1);
    let dir = PathBuf::from(args.next().expect("directory containing pose-*.irsa"));
    let check = args.next().is_some_and(|s| s == "--verify");
    let t = Instant::now();
    let first = atlas::verify(&dir)?;
    if !check {
        println!("Built {:?}", atlas::build_light(&dir)?);
    }
    let light = atlas::verify_light(&dir)?;
    println!("Pose {first:?}\nLight {light:?}\nTime {:?}", t.elapsed());
    let bytes = first.measured + light.compressed;
    println!("Measurement bytes without indexes, light payload counted compressed: {bytes}");
    assert_eq!(first.cases, light.cases);
    assert!(bytes >= 4u64 << 30);
    Ok(())
}
