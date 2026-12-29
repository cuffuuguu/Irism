# Irism(IriSpectrum) 開發與驗證

Windows x64 為本輪交付平台。請先閱讀 [使用條款](LICENSE.md)。只提交程式、合成測試資料與再生工具。私人畫稿、第三方測試素材、個人工作區、模型和建置結果留在本機。

## 依需求閱讀

| 功能 | 檔案 |
| --- | --- |
| 分塊、圖層與復原 | [model.rs](core/src/model.rs)、[engine.rs](core/src/engine.rs)、[storage.rs](core/src/storage.rs) |
| 畫筆、壓力與筆尖 | [brush.rs](core/src/brush.rs)、[parallel.rs](core/src/parallel.rs)、[筆徑調整](core/src/studio/adaptive.rs)、[游標](core/src/studio/cursor.rs) |
| 語意、姿勢、相機、權重、光影 | [構圖模組索引](docs/COMPOSITION.md) |
| 清稿、鋪色與藏色 | [漸進式清稿](core/src/cleanup/mod.rs)、[flats.rs](core/src/flats.rs)、[glaze.rs](core/src/glaze.rs)、[coach.rs](core/src/coach.rs) |
| 作品交換 | [clip.rs](core/src/clip.rs)、[photoshop.rs](core/src/photoshop.rs)、[procreate.rs](core/src/procreate.rs)、[交稿](core/src/delivery.rs) |
| Windows | [入口](windows/src/main.rs)、[視窗](windows/src/app.rs)、[面板](windows/src/paint.rs)、[工作區](windows/src/workspace.rs) |
| Apple 與 C 介面 | [studio.h](core/include/studio.h)、[ffi.rs](core/src/ffi.rs)、[Mac 和 iPad 測試](ipad/README.md) |

## 建置

使用 Rust stable MSVC x64、Visual Studio C++ Build Tools、Windows SDK 與 PowerShell 7。在專案根目錄執行。以下使用單一建置工作，以控制編譯尖峰記憶體。

```powershell
$env:CARGO_BUILD_JOBS = '1'
$env:CARGO_HOME = Join-Path $PWD '.cargo-data'
cargo fetch --locked
cargo build --workspace --offline --locked --release
```

已備妥離線快取時可略過 fetch。在 Windows 執行 `target/release/Irism.exe`。若旁邊沒有 `knowledge` 目錄，會使用即時計算搭配內建文字規則。F7 的本機規則資訊可檢查已啟用的案例庫與讀取次數。

## 重建離線資料

兩個編譯器以專案內的原創人體比例與幾何解算當輸入。使用未混入舊版產物的目錄。第一步求姿勢與鏡位，第二步計算可見面、法線與遮光。兩步均會逐頁寫入，不需要 GPU、Python、網路或外部圖像。若中斷，重新執行會先驗證現有完整頁面。

```powershell
cargo build --offline --locked --release -p irism-core --example build_atlas --example build_relight
& ./target/release/examples/build_atlas.exe target/m3/knowledge-v2
& ./target/release/examples/build_relight.exe target/m3/knowledge-v2
& ./target/release/examples/build_relight.exe target/m3/knowledge-v2 --verify
```

修改關節、人體比例、投影或受光演算法後，請在新資料夾重建並驗證，保留舊資料以便對照。原生作品保存實際人物、道具、燈光及相機，開啟舊作品不需要重跑隨機抽樣。

## 測試與打包

```powershell
cargo fmt --all -- --check
rustfmt --edition 2024 --check windows/src/app.rs
cargo clippy --workspace --offline --locked --all-targets -- -D warnings
cargo test --workspace --offline --locked -- --test-threads=1
cargo build --workspace --offline --locked --release
./tools/test-handoff.ps1
./tools/package.ps1 -Version M3
./tools/check-package.ps1 -Version M3
```

`--smoke-test` 只操作隱藏的測試視窗，在工作目錄的 `target/smoke` 寫入合成測試稿及畫面。若同層有案例庫，另檢查隨機重播、受光查詢與相對鏡頭調整。`--tablet-check` 只探測驅動。兩種模式都不修改一般工作階段。

交接測試在 Windows 以兩種介面依序編輯同一張合成試筆卡。Rust 桌面端建檔，C 程式讀寫後返回 Rust 再加一層，最後由 C 程式切換圖層並核對最初畫面。Apple 交叉編譯、模擬器和真機測試的能力界線見 [iPad 指南](ipad/README.md)。

## 量測和人工檢查

```powershell
cargo run --release --locked --offline -p irism-core --example watercolor -- m3
cargo run --release --locked --offline -p irism-core --example assist_latency
cargo run --release --locked --offline -p irism-core --example cleanup_timing
cargo run --release --locked --offline -p irism-core --example attribution_study -- target/m3/study.csv
cargo run --release --locked --offline -p irism-core --example wardrobe -- target/m3/wardrobe
cargo run --release --locked --offline -p irism-core --example composition_survey -- target/m3/survey core/examples/compositions.tsv --images --seed=2026 --atlas=target/m3/knowledge-v2
./tools/composition-report.ps1 -Result target/m3/survey
```

計時從核心取樣到畫面緩衝區，不能當成手寫筆到螢幕的端到端延遲。將條件通過率和人工目視評語分開報告，避免把「能產生結果」當成「能用來起稿」。未標 `--seed` 時使用標準構圖，測量種子時應同時記錄版本、規則及案例庫。

## 原稿與復原

原生檔使用 IRSP2 或帶有進階資料的 IRSP3，保留舊 GWH 讀取。請保留舊版獨立副本。Windows 工作資料在 `%LOCALAPPDATA%\Irism\Workspace-M3`。草稿復原點、分頁目錄、設定、動作與筆刷庫分開保存。自動保存只寫工作階段。手動儲存會檢查原檔版本，偵測到外部改動會分開保留。

## 筆刷預覽

- 核心以 `brush::dab_geometry` 同時計算實際筆觸與筆尖預覽。`core/src/studio/cursor.rs` 以 96 × 96 樣本和相對峰值 20% 的閾值描出匯入筆尖，最多顯示 48 條輪廓。輸出筆跡仍使用原素材。試畫使用獨立 240 × 48 畫布，改動筆刷設定才重新繪製。
- `windows/src/pointer_preview.rs` 只在應用程式的用戶區上繪製雙色筆尖。每次懸停從乾淨的畫面緩衝區恢復上一位置，筆畫時使用 Windows 局部更新區。圖層、分頁和儲存檔都不會收到游標像素。
- `cargo test --offline --locked -p irism-win -- pointer_preview` 會測試三種游標、縮放比例、筆壓、視角、工具切換和移動後逐像素比對。`cargo test --offline --locked -p irism-core --test brush_import` 包含不對稱及中空筆尖，另可在本機提供 SUT 樣本。

單獨量測懸停時，可在 PowerShell 設定 `$env:IRISM_HOVER_METRICS = '1'`，然後執行 `cargo test --offline --locked --release -p irism-win -- wide_watercolor_hover --test-threads=1 --nocapture`。使用兩張記憶體點陣圖，不擷取螢幕，也不會接觸既有作品。

## 獨立讀取器和實際檔案

```powershell
cargo run --release --offline --locked -p irism-core --example interchange
cargo run --offline --locked --manifest-path tools/clipcheck/Cargo.toml --target-dir target/clip-validation -- target/interchange/Irism-roundtrip.clip
py-cuff sandbox run --with Pillow --with psd-tools --with pypdf tools/inspect_exports.py
py-cuff sandbox run --with Pillow --with psd-tools tools/compare_exports.py
cargo run --release --offline --locked -p irism-core --example delivery -- target/multipage-trial
py-cuff sandbox run --with Pillow --with pypdf tools/inspect_delivery.py target/multipage-trial
cargo run --release --offline --locked -p irism-core --example watercolor -- repeat
```

驗證用的 Python 依賴由 py-cuff 暫存環境管理。獨立 CLIP 讀取器有自己的 Cargo.lock，不連結主程式的寫檔函式庫。交稿範例需要新的輸出目錄。請在取得權限後單獨準備公開格式測試素材。

已準備外部資料的開發機也可執行下列測試。這些檔案不隨應用程式散布。

```powershell
$env:IRISM_SUT_FIXTURE = (Resolve-Path 'target/fixtures/sample.sut').Path
cargo test --offline --locked -p irism-core --test procreate --test blend_interchange --test brush_import -- --include-ignored
cargo run --release --offline --locked -p irism-core --example read_fixtures -- clip psd psb procreate
```
