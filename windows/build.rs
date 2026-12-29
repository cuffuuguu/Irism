//! Embed original multiresolution icon and Windows Explorer metadata.
//! The drawing executable does not need a resource folder at runtime.
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
fn short(b: &mut Vec<u8>, v: u16) {
    b.extend(v.to_le_bytes())
}
fn long(b: &mut Vec<u8>, v: u32) {
    b.extend(v.to_le_bytes())
}
fn iris(side: usize) -> Vec<u8> {
    let mut image = Vec::new();
    let colors = [
        0x515ed2, 0x7b62e8, 0xad69d7, 0xef7591, 0xfab362, 0x72ceb0, 0x32b3c4, 0x4688e9,
    ];
    let mask = side.div_ceil(32) * 4 * side;
    for v in [
        40,
        side as u32,
        (2 * side) as u32,
        0x0020_0001,
        0,
        (4 * side * side + mask) as u32,
        0,
        0,
        0,
        0,
    ] {
        long(&mut image, v)
    }
    for y in (0..side).rev() {
        for x in 0..side {
            let mut rgb = [0u32; 3];
            let mut a = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let f = |v: usize, i: usize| {
                        ((v as f32 + (i as f32 + 0.5) * 0.25) / side as f32 - 0.5) * 2.
                    };
                    let u = f(x, sx);
                    let v = f(y, sy);
                    let r = u.hypot(v);
                    if r > 0.952 {
                        continue;
                    }
                    let angle = (v.atan2(u) + std::f32::consts::PI) * 4. / std::f32::consts::PI;
                    let blade = (angle + 1.16 * r) % 8.;
                    let c = if r < 0.34 {
                        0xf7fbff
                    } else if blade.fract() < 0.047 {
                        0x26344c
                    } else {
                        colors[blade.floor() as usize]
                    };
                    for (k, n) in rgb.iter_mut().enumerate() {
                        *n += (c >> (8 * k)) & 255u32
                    }
                    a += 1;
                }
            }
            for c in rgb {
                image.push((c / a.max(1)) as u8)
            }
            image.push((a * 255 / 16) as u8);
        }
    }
    image.resize(image.len() + mask, 0);
    image
}
fn icon() -> Vec<u8> {
    let sizes = [16usize, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let mut out = vec![0, 0, 1, 0];
    short(&mut out, sizes.len() as u16);
    let mut bytes = Vec::new();
    for n in sizes {
        let image = iris(n);
        out.extend([n as u8, n as u8, 0, 0]);
        short(&mut out, 1);
        short(&mut out, 32);
        long(&mut out, image.len() as u32);
        long(&mut out, (6 + 16 * sizes.len() + bytes.len()) as u32);
        bytes.extend(image)
    }
    out.extend(bytes);
    out
}
fn sdk(root: &Path) -> Option<PathBuf> {
    let mut kits: Vec<_> = fs::read_dir(root.join("Windows Kits/10/bin"))
        .ok()?
        .flatten()
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|f| f.is_file())
        .collect();
    kits.sort();
    kits.pop()
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RC");
    if !env::var("TARGET").unwrap().ends_with("windows-msvc") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("irism.ico"), icon()).unwrap();
    fs::write(
        out.join("irism.rc"),
        r#"1 ICON "irism.ico"
1 VERSIONINFO
 FILEVERSION 0,3,0,0
 PRODUCTVERSION 0,3,0,0
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x2L
 FILEOS 0x40004L
 FILETYPE 0x1L
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Irism(IriSpectrum) - Painting Studio"
   VALUE "InternalName", "Irism"
   VALUE "FileVersion", "0.3.0"
   VALUE "OriginalFilename", "Irism.exe"
   VALUE "ProductName", "Irism(IriSpectrum)"
   VALUE "ProductVersion", "M3 (0.3.0)"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#,
    )
    .unwrap();
    let rc = env::var_os("RC")
        .map(PathBuf::from)
        .or_else(|| env::var_os("ProgramFiles(x86)").and_then(|root| sdk(Path::new(&root))))
        .unwrap_or_else(|| "rc.exe".into());
    let status = Command::new(rc)
        .args(["/nologo", "/fo", "irism.res", "irism.rc"])
        .current_dir(&out)
        .status()
        .expect("Windows SDK resource compiler");
    assert!(status.success(), "rc.exe failed to embed version and icon");
    println!(
        "cargo:rustc-link-arg-bin=Irism={}",
        out.join("irism.res").display()
    )
}
