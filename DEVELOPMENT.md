# Building Irism 0.2.0 on Windows

Use the x64 MSVC Rust toolchain with Visual Studio C++ Build Tools and the Windows SDK. Build from the repository root in PowerShell.

```powershell
$env:IRISM_RC = '0'
cargo build --locked --release -p irism-win --bin Irism --lib
```

The editor is written to `target/release/Irism.exe`. The drawing engine is in [core/src](core/src), the Windows application is in [windows/src](windows/src), and the local pose runtime scripts are in [tools/pose_lab](tools/pose_lab).

A source build works for manual drawing without the pose models. To enable the local pose tools, place the complete `pose` directory from the matching [Windows release](https://github.com/cuffuuguu/Irism/releases/tag/v0.2.0) next to the executable. See [model notices](tools/pose_lab/MODEL-NOTICES.md) for attribution. The optional lighting and pose reference library is separate. Irism can fetch it after you opt in.

A first build needs the locked dependencies. Once they are cached, add `--offline` to build without contacting the registry. For a separate workspace during development, launch `Irism.exe --separate-workspace`. This disables automatic program replacement in that instance.

The published tree contains the editor and its runtime source. Internal test data, user projects and model weights are excluded. See [the license](LICENSE.md) for redistribution terms.

To opt into Explorer integration, put irism_thumbnail.dll beside Irism.exe in a permanent folder and run Irism.exe --register-irsp. Use Irism.exe --unregister-irsp before moving or removing that installation. Windows can cache thumbnails of the saved page.

## Experimental platforms

The [macOS, Android and Linux preview](https://github.com/cuffuuguu/Irism/releases/tag/v0.2.0-experiment) uses the same drawing core with the experimental-workspace feature. See the [Mac build](macos/README.md), [Android build](android/README.md) and [Linux build](linux/BUILD.md). For the portable model exporters, keep the original Windows v0.1.3 ZIP in dist/github-v0.1.3. The exporters verify the exact upstream model release. Windows v0.2.0 provides the dependency notices for the current Android package. Use your own signing identity for local builds.
