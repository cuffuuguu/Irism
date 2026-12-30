//! Embed original multiresolution icon and Windows Explorer metadata.
//! The drawing executable does not need a resource folder at runtime.
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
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
    println!("cargo:rerun-if-changed=VERSION");
    let version=include_str!("VERSION").trim();
    let digits=version.split('.').map(|s|s.parse::<u16>().expect("VERSION")).collect::<Vec<_>>();
    assert_eq!(digits.len(),3);
    let numeric=format!("{},{},{},0",digits[0],digits[1],digits[2]);
    println!("cargo:rustc-env=IRISM_VERSION={version}");
    println!("cargo:rerun-if-changed=assets/irism.ico");
    println!("cargo:rerun-if-env-changed=RC");
    if !env::var("TARGET").unwrap().ends_with("windows-msvc") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("irism.ico"), include_bytes!("assets/irism.ico")).unwrap();
    fs::write(
        out.join("irism.rc"),
        r#"1 ICON "irism.ico"
1 VERSIONINFO
 FILEVERSION 0,0,1,0
 PRODUCTVERSION 0,0,1,0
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
   VALUE "FileVersion", "0.0.1"
   VALUE "OriginalFilename", "Irism.exe"
   VALUE "ProductName", "Irism(IriSpectrum)"
   VALUE "ProductVersion", "0.0.1"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#.replace("0,0,1,0",&numeric).replace("0.0.1",version),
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
