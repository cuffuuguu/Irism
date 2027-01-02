# Linux 工作區建置

Linux x86_64 使用系統 GTK 3.24、Cairo、GDK、C 編譯器和 Python 3。Rust 工具鏈需支援 2024 edition。Ubuntu 開發套件為 build-essential、pkg-config、libgtk-3-dev 和 libjson-c-dev。WSL 請在 Ubuntu 內建置，並將 Cargo 快取和 target 放在 Linux 檔案系統。

在儲存庫根目錄執行以下指令。

```sh
export CARGO_TARGET_DIR="$HOME/.cache/irism-linux/build"
cargo fetch --locked
sh linux/build.sh build
"$CARGO_TARGET_DIR/desktop/Irism" --lang=zh-TW
```

啟動時可以指定一個檔案路徑。尚未實作的功能不應出現在可點擊的選單中。GTK_CC 可指向已設定好 GTK 標頭和連結參數的獨立編譯器包裝程式。標準建置使用 pkg-config。若要在已填入 Cargo 快取的原生 Linux 主機上統一管理平台輸出，可執行 `python3 -B tools/platform_builds.py build linux-x64`。

## 驗收

```sh
python3 -B tools/desktop_ui.py
python3 -B -m unittest tools.tests.test_platform_builds
cargo test --locked -p irism-core --features experimental-workspace --lib
GDK_BACKEND=x11 IRISM_LANG=zh-TW sh linux/build.sh check
GDK_BACKEND=wayland IRISM_LANG=ja sh linux/build.sh check
```

兩種後端均須有可用的圖形工作階段。測試程式只使用新建暫存目錄和合成圖，透過 GTK 事件處理器測試滑鼠操作，再以合成壓力資料測試共用筆刷引擎。實體筆壓、側鍵、傾斜、筆尾和裝置熱插拔仍需真機確認。試用包可用 `sh start.sh --smoke-test` 檢查啟動。

## 桌面視覺規格

Windows 的 `windows/src/icons.rs` 與 `windows/src/paint/dark.rs` 提供 24 單位路徑和色票。使用 `tools/desktop_ui.py` 維護四端對應、工具排序和 AppKit 名稱。GTK 建置會從這些資料生成標頭。修改後執行 `python3 -B tools/desktop_ui.py --write` 更新 Swift 和 Android 內嵌資源，再不帶參數執行一次檢查。macOS 的工具索引維持不變，只改檢視順序。選單、按鍵修飾符及檔案對話框沿用各系統習慣。

## Linux 實驗版打包

執行 `python3 -B linux/package.py "$CARGO_TARGET_DIR/desktop/Irism"`（Python 3.11 以上），會在 `dist/` 產生 `Irism-0.2.1-Linux-x86_64.zip` 和 `Irism-0.2.1-Linux-x86_64.tar.gz`，分別驗證內容並寫出 SHA-256。版本取自 `windows/VERSION`。建置時會重映射 Rust 與 C 編譯路徑，打包時會檢查是否殘留家目錄。

預設讀取 `dist/Irism-0.2.1-win-x64-lite/notices`，可用 `--notices /path/to/notices` 指定其他位置。授權資料夾須包含與這次 Cargo.lock 對應的 dependencies.txt、各套件授權文件、COPYRIGHT-library.html 和 PROFILES.md。套件只包含主程式、啟動腳本、說明、授權與校驗清單。執行檔使用系統 GTK 和 json-c，不附 Windows DLL 或字型。

`--skip-setup` 只跳過本次啟動的引導。執行測試時不會改寫使用者設定。測試會在新建的暫存目錄裡透過本機規則建立三張及四張構圖，驗證動作庫縮圖、翻頁、套用與復原，並測試調整現有人偶、重新生成、切換光源、插入人偶及明暗稿、逐步復原和參考圖片取色。不必安裝額外資料。
