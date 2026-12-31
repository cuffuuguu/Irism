//! Embed original multiresolution icon and Windows Explorer metadata.
#[path = "assets/document_icon.rs"]
mod document_icon;
// The drawing executable does not need a resource folder at runtime.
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
    let version = include_str!("VERSION").trim();
    let digits = version
        .split('.')
        .map(|s| {
            let n = s.parse::<u16>().expect("VERSION");
            assert_eq!(n.to_string(), s, "VERSION must be canonical");
            n
        })
        .collect::<Vec<_>>();
    assert_eq!(digits.len(), 3);
    let numeric = format!("{},{},{},0", digits[0], digits[1], digits[2]);
    // Keep the numeric FILEVERSION used by the stable updater separate from
    // the channel visible to artists. IRISM_RC=0 selects an explicit stable build.
    println!("cargo:rerun-if-env-changed=IRISM_RC");
    let rc = match env::var("IRISM_RC") {
        Ok(s) => s.parse::<u16>().expect("IRISM_RC must be a number"),
        Err(env::VarError::NotPresent) => 0,
        Err(e) => panic!("Invalid IRISM_RC: {e}"),
    };
    println!("cargo:rerun-if-env-changed=IRISM_RC_BUILD");
    // An omitted revision is rcN. An explicit 1 must have its own rcN.1 workspace.
    let revision = env::var("IRISM_RC_BUILD").ok().map(|s| {
        let n = s.parse::<u16>().expect("IRISM_RC_BUILD must be a number");
        assert!(n > 0 && (rc != 0 || n == 1));
        n
    });
    let product = if rc == 0 {
        version.to_owned()
    } else if let Some(revision) = revision {
        format!("{version}-rc{rc}.{revision}")
    } else {
        format!("{version}-rc{rc}")
    };
    println!("cargo:rustc-env=IRISM_VERSION={version}");
    println!("cargo:rustc-env=IRISM_RC={rc}");
    println!("cargo:rustc-env=IRISM_PRODUCT_VERSION={product}");
    println!("cargo:rerun-if-changed=assets/irism.ico");
    println!("cargo:rerun-if-changed=assets/document_icon.rs");
    println!("cargo:rerun-if-env-changed=RC");
    if !env::var("TARGET").unwrap().ends_with("windows-msvc") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("irism.ico"), include_bytes!("assets/irism.ico")).unwrap();
    fs::write(out.join("irsp.ico"), document_icon::create()).unwrap();
    fs::write(
        out.join("irism.rc"),
        r#"1 ICON "irism.ico"
2 ICON "irsp.ico"
1 VERSIONINFO
 FILEVERSION {numeric}
 PRODUCTVERSION {numeric}
 FILEFLAGSMASK 0x3fL
 FILEFLAGS {flags}
 FILEOS 0x40004L
 FILETYPE 0x1L
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Irism(IriSpectrum) - Painting Studio"
   VALUE "InternalName", "Irism"
   VALUE "FileVersion", "{version}"
   VALUE "OriginalFilename", "Irism.exe"
   VALUE "ProductName", "Irism(IriSpectrum)"
   VALUE "ProductVersion", "{product}"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#
        .replace("{numeric}", &numeric)
        .replace("{flags}", if rc == 0 { "0x0L" } else { "0x2L" })
        .replace("{version}", version)
        .replace("{product}", &product),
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
    println!("cargo:rustc-link-arg-cdylib={}",out.join("irism.res").display());
    println!(
        "cargo:rustc-link-arg-bin=Irism={}",
        out.join("irism.res").display()
    )
}
