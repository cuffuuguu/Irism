# Linux 工作區建置

Linux x86_64 使用系統 GTK 3.24、Cairo、GDK、C 編譯器和 Python 3。Rust 工具鏈需支援 2024 edition。Ubuntu 開發套件為 build-essential、pkg-config、libgtk-3-dev 和 libjson-c-dev。WSL 請在 Ubuntu 內建置，並將 Cargo 快取和 target 放在 Linux 檔案系統。

在儲存庫根目錄執行以下指令。

```sh
export CARGO_TARGET_DIR="$HOME/.cache/irism-linux/build"
cargo fetch --locked
sh linux/build.sh build
"$CARGO_TARGET_DIR/desktop/Irism" --lang=zh-TW
```

啟動時可以指定一個檔案路徑。尚未實作的功能不應出現在可點擊的選單中。GTK_CC 可指向已設定好 GTK 標頭和連結參數的獨立編譯器包裝程式。標準建置使用 pkg-config。

打包後可用 `sh start.sh --smoke-test` 檢查啟動。實體筆壓、側鍵、傾斜、筆尾和裝置熱插拔仍需真機確認。

## Linux 實驗版打包

執行 `python3 -B linux/package.py "$CARGO_TARGET_DIR/desktop/Irism"`（Python 3.11 以上），會在 `dist/` 產生 `Irism-0.2.0-Linux-x86_64.zip` 和 `Irism-0.2.0-Linux-x86_64.tar.gz`，分別驗證內容並寫出 SHA-256。版本取自 `windows/VERSION`。建置時會重映射 Rust 與 C 編譯路徑，打包時會檢查是否殘留家目錄。

預設讀取 `dist/Irism-0.2.0-win-x64-lite/notices`，可用 `--notices /path/to/notices` 指定其他位置。授權資料夾須包含與這次 Cargo.lock 對應的 dependencies.txt、各套件授權文件、COPYRIGHT-library.html 和 PROFILES.md。完整包會驗證並附上 target/pose-mobile/pose、target/photo-mobile/photo 的離線模型與歸屬文件。缺少模型時可明確加上 `--no-models` 建立規則版。執行檔使用系統 GTK 和 json-c，不附 Windows DLL 或字型。

`--skip-setup` 只跳過本次啟動的引導。執行測試時不會改寫使用者設定。
