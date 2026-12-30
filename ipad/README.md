# Irism(IriSpectrum) 在 Mac 測試 iPad 原型

Mac 可執行共用 Rust 核心的測試，也可透過 Xcode 跑 iPad Simulator 和部署到真機。目前沒有 macOS 原生繪圖視窗、Catalyst 目標或已簽署的 IPA。目前已從 Windows 交叉編譯三個 Apple ARM64 靜態庫並測試合成稿的 C 介面往返。原生連結、啟動和 Pencil 尚待實機確認。使用預編譯驗收包可直接執行 `sh verify.sh`，請見[驗收包說明](TEST-KIT.md)。下列步驟供完整原始碼工作區使用。

## 準備

使用原生 arm64 終端機的 Apple Silicon Mac。保留整個工作區的相對位置，包括 `Cargo.toml`、`Cargo.lock`、`.cargo/`、`core/`、`windows/` 和 `ipad/`。路徑有中文或空格時請加引號。Windows 的 target/ 不必搬過去。

- 預先準備好完整 Xcode、iOS 與 Simulator SDK、至少一台 iOS 16 以上的 iPad 模擬器。若找不到裝置，可在 Xcode 的 Window → Devices and Simulators → Simulators 建立 iPad。腳本只使用已備妥的環境。
- 需要能建置這份鎖定檔的 arm64 Rust、Cargo、對應的本機依賴快取，以及 `aarch64-apple-ios-sim` 和 `aarch64-apple-ios` 標準庫。單跑 mac 不需要 iOS target。腳本採用 `--frozen`，缺件時會停止，不會下載套件、切換 Xcode、建立帳號或設定開發團隊。
- 全部指令在工作區根目錄執行。使用 `sh` 不需要更改權限。先確認使用哪套 Xcode，再跑基礎檢查和驗證。

```sh
xcode-select -p
sh ipad/build.sh doctor
sh ipad/build.sh verify
```

| 指令參數 | 涵蓋範圍 |
| --- | --- |
| `doctor` | 檢查主機架構、Xcode、Rust、兩套 SDK 與 target、專案格式和 iPad 裝置。實際依賴是否齊全要到建置時才能確認。 |
| `mac` | 在 Mac 跑 Rust 的 apple_bridge_roundtrip_with_active_work 測試，涵蓋筆跡、圖層、復原、快照寫入與重開。 |
| `sim` | 建置一般 iPad Simulator App，供手動測試。 |
| `smoke` | 建置、安裝、啟動獨立測試 App，讀回自動檢查結果。 |
| `device` | 編譯並連結未簽署的真機 App。部署仍需在 Xcode 選取裝置和開發團隊。 |
| `all` 或省略參數 | 建置一般 sim 和 device。 |
| `verify` | 依序執行 mac、smoke、device。遇錯立即停下，可單跑失敗項。 |

## 模擬器自動檢查

```sh
sh ipad/build.sh smoke
# 有 Windows 試筆卡時，改用以下指令，路徑可換成自己的測試副本
sh ipad/build.sh smoke "dist/Irism-M2.6-pen-test/Irism-Pen-Test.irsp"
```

若未帶試筆卡，只測自動生成的稿件。試筆卡是選配的本機檔案，可能未隨原始碼提供。也可在 verify 後附上檔案。腳本優先使用已啟動的 iPad，再選較新的可用系統。如需指定裝置，先用 `xcrun simctl list devices available` 查詢，再把實際 UDID 填入 `IRISM_IPAD_UDID="裝置識別碼" sh ipad/build.sh smoke`。

每次執行只會重啟指定模擬器上的 `studio.irism.Drawing.smoke`，使用獨立的 UUID 資料夾並停用原型工作階段保存。程式等待 UIKit 畫布掛載，在 192 × 128 三圖層文件上由 C 橋接注入帶壓力的筆跡，檢查中心像素、復原、重做、圖層顯隱、原生檔重開後的屬性和白底像素、PNG 可解碼性與尺寸，另存 UIKit 畫布預覽。這不會模擬實際 Pencil 觸控事件、檔案選擇器或背景保存。

看到 `PASS` 和當次 UUID、產物路徑且指令結束碼為 0，才表示該項通過。查看 `ipad/build/smoke.*/` 或 `verify.*/` 下的 `result.txt`、`作畫.irsp`、`試筆.png` 與 `canvas.png`。有提供卡片時另有 `returned.irsp`，請在 Windows 開啟核對。測試只比較目前頁的可見合成、尺寸、層數、作用層及可見狀態。測試檔會保留在 Mac 與測試 App 的容器內，請使用不含敏感內容的測試稿。

## 手動驗證

先跑 `sh ipad/build.sh sim` 或 `sh ipad/build.sh device`，再以 `open "ipad/Studio.xcodeproj"` 開啟專案。選取 Studio 和對應 iPad 後按 Run。修改核心或切換目標時要先重建相應 Rust 靜態庫。一般 App 的識別碼是 `studio.irism.Drawing`，請勿在獨立的 Irism Smoke App 試畫或保存。

模擬器中可用滑鼠拖曳畫線，檢查直橫向排版、筆徑、不透明度、色票、墨筆、鉛筆、橡皮擦、復原重做、圖層選取與顯隱。由「另存」匯出 `.irsp`，再用「開啟」載入副本，並確認 PNG 能在其他檢視器查看。等顯示「已保存」後關閉再重啟，確認恢復最新工作階段。

### 真機與 Apple Pencil

實機需要相容的 iPad 和支援壓感的 Pencil。由裝置擁有者完成配對、信任或開發者模式提示，於 Xcode 的 Signing & Capabilities 選取自己的 Team 和可用的 Bundle Identifier。腳本不會代為授權或部署。

- [ ] 斷網後用同一筆徑畫輕重輕長線、短點、快速折返和邊緣線，檢查壓感、延遲、斷線和抬筆收尾。
- [ ] 手指和手掌直接接觸不應留下墨跡。兩指平移、縮放、旋轉裝置，再測筆尖落點與「置中」。紀錄中斷手勢時有無殘線。
- [ ] 換圖層後作畫、顯隱、復原和重做。切到其他 App 再返回，確認已保存版本可在重開後恢復。只用測試副本做中斷保存測試。
- [ ] 從「檔案」匯入 Windows 試筆卡副本，在試筆層加一筆、切換可見性，另存不同名稱的 `.irsp` 和 PNG。回 Windows 比對層序、透明度、可見性與新增筆跡，再反向重開一次。
- [ ] 記錄裝置、Pencil 型號、系統與 Xcode 版本、稿件尺寸與重現步驟。大畫布請用 Instruments 留意峰值記憶體及輸入停頓。

## 原型界線與排錯

目前是繁中 SwiftUI 工具列搭配 UIKit 畫布。新稿固定為 2048 × 2048、30 層，顯示採白底 RGBA8，重繪會複製整頁。原型接收合併觸點與壓力，未接入傾角、懸停、Windows 完整筆刷管理、多頁翻閱、跨頁出稿、CMYK 或動畫介面。多頁稿只能看到目前頁。工作階段使用 App 內的 session.irsp，自動保存不會回寫外部原稿，重要作品請另存。

每次指令會列出專屬診斷目錄。先看最後失敗步驟的日誌。若 Xcode 工具選錯，可僅對此次指令設定 `DEVELOPER_DIR="/Applications/Xcode.app/Contents/Developer" sh ipad/build.sh doctor`。鏈結失敗時核對 target 下兩份 libirism_core.a 是否配對正確。模擬器逾時時查看 udid.txt、launch.log 及該裝置的 App 狀態。分享診斷前請移除含個人路徑的內容及稿件。
