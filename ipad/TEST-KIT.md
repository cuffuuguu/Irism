# Irism 0.0.1　Apple Silicon 相容性驗收包

這份測試包提供 macOS 的核心測試和 iPad 手繪原型。一般繪師請使用 Windows x64 預覽版。包內不含 macOS 桌面繪圖介面、已簽署的 IPA 或 Windows 的文字構圖推論服務。

## 使用方式

在 Apple Silicon Mac 完整解壓縮，保留資料夾結構。請使用完整 Xcode、iOS 裝置與模擬器 SDK，並先備妥一台 iPad 模擬器，系統版本至少 iOS 16。在此資料夾開啟終端機。

```sh
sh verify.sh
```

腳本不需要另外下載 Rust 或修改開發者帳號。它會檢查 SHA-256，編譯兩份 Mac 橋接測試，然後在獨立的 iPad Simulator 測試 App 試畫、保存、重開與匯出，最後建置未簽署的 iPad 裝置版本。回傳檔及測試記錄位於 `ipad/build/verify.*`。請勿把個人原稿放進測試目錄。

| 單項指令 | 驗收重點 |
|---|---|
| `sh verify.sh mac` | C、Swift 呼叫共用核心，使用合成的四案構圖檔測試壓力筆觸、復原重做及像素一致性 |
| `sh verify.sh smoke` | 啟動獨立模擬器 App，檢查 UIKit 掛載、手繪、圖層切換、原生檔、PNG 與測試稿讀寫 |
| `sh verify.sh sim` | 建置可供手動操作的 iPad 模擬器版本 |
| `sh verify.sh device` | 編譯和連結未簽署裝置版本。實機部署仍需開發團隊與簽署 |

## 如何判讀

包內三份 ARM64 靜態庫從同一版 Rust 核心交叉編譯，未啟用 CLIP 互通功能。Windows 已驗證合成稿通過 C 介面後，3D 參考、四張明暗輔助圖層、可見性和原始像素都能保留。這只涵蓋資料往返。實際 Xcode 連結、模擬器、Apple Pencil 壓力與掌托、背景切換和高解析畫稿記憶體，仍須在原生環境驗收。

可將 `returned-from-mac.irsp` 與 `returned.irsp` 拿回 Windows 重開，應有七層。Mac 加筆檔應多一筆綠色線條，模擬器回傳檔維持原畫面。四張小稿是一般可顯示的輔助層，底下的 3D 圖層保留原設定。

限本機驗收。請參閱 LICENSE.md 與 notices 內的相依元件授權。
