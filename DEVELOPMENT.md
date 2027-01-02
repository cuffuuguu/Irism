# Building Irism 0.2.1 on Windows

Use the x64 MSVC Rust toolchain with Visual Studio C++ Build Tools and the Windows SDK. Build from the repository root in PowerShell.

```powershell
$env:IRISM_RC = '0'
cargo build --locked --release -p irism-win --bin Irism --lib
```

The editor is written to `target/release/Irism.exe`. The drawing engine is in [core/src](core/src), the Windows application is in [windows/src](windows/src).\n\nThe built-in pose library and rule-based composition tools work offline. The [optional lighting and pose reference tables](https://github.com/cuffuuguu/Irism/releases/tag/reference-data1) can be downloaded separately.\n\nA first build needs the locked dependencies. Once they are cached, add `--offline` to build without contacting the registry. For a separate workspace during development, launch `Irism.exe --separate-workspace`. This disables automatic program replacement in that instance.

The published tree contains the editor and its runtime source. Internal test data and user projects are excluded. See [the license](LICENSE.md) for redistribution terms.

To opt into Explorer integration, put irism_thumbnail.dll beside Irism.exe in a permanent folder and run Irism.exe --register-irsp. Use Irism.exe --unregister-irsp before moving or removing that installation. Windows can cache thumbnails of the saved page.

## Experimental platforms

The [macOS, Android and Linux preview](https://github.com/cuffuuguu/Irism/releases/tag/v0.2.1-experiment) uses the same drawing core with the experimental-workspace feature. See the [Mac build](macos/README.md), [Android build](android/README.md) and [Linux build](linux/BUILD.md). Use your own signing identity for local builds.
