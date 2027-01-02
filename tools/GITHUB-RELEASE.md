# Irism Windows release operator notes

These notes stay in the development tree. Nothing in the packaging tools creates a repository, pushes commits, publishes drafts or changes GitHub settings.

## 每次發行必附五語安裝說明

每一版 GitHub Release 都要在**正文最上方**放該版 ZIP 下載連結，接著依序列出繁體中文、日文、簡體中文、韓文、英文的首次安裝步驟，最後才寫更新內容。即使安裝方式沒有改變，也要完整保留五語說明。README 或附件不能取代 Release 正文。

1. 維護 [五語安裝範本](RELEASE-INSTALL.md)。安裝包名稱、平台、首次啟動流程或選用資料庫改變時，一併更新五語內容和檢查。每種語言都須說明下載 ZIP、完整解壓、啟動 `Irism.exe`、可略過的設定與選用下載。區分首次安裝包、自動更新檔及校驗碼。
2. `python tools/github_release.py` 會用 `windows/VERSION` 產生 `dist/github-vMAJOR.MINOR.PATCH.md`。也可執行 `python tools/github_release.py --notes-only` 預先產生。將本版更新內容接在安裝說明下方，與上一段之間留一個空行。工具保留已有的更新內容。若既有範本過期，先備份更新內容，再重新產生。
3. 建立 GitHub 草稿時，將這份 Markdown 寫入 `body`。上傳該版 ZIP 後，讀回 GitHub 草稿 JSON，執行 `python tools/github_release.py --check-release draft.json`。自動化發行工具可直接呼叫 `tools.github_release.check_release(draft)`。**檢查失敗就停止發布**，修正並重新讀回。手動發布或重新發布也適用。
4. 發布後，先確認公開頁面上的五語說明、下載連結和舊版自動更新，再依下節完成最後驗證與清理。

## 正式發布後自動清理

每次正式發行都要在**原打包工作區**執行下列流程。手動從 GitHub 網頁發布也要回到本機完成最後驗證。

1. `python tools/github_release.py` 成功產出正式附件後，會在附件資料夾旁建立 `dist/.cleanup-vMAJOR.MINOR.PATCH.pending`，記錄打包時間和校驗清單的 SHA-256。不要上傳這份紀錄。只建置、打包或檢查草稿都不會清理。
2. 發布後將 GitHub 公開 API 讀回的正式版 JSON 交給 `python tools/github_release.py --check-release published.json`，或由發行工具呼叫 `tools.github_release.check_release(published)`。這是發行的最後一步，成功後自動清理一次，無須另外執行刪除指令。
3. 工具會重新確認最新正式版、不可變狀態、作者、標籤指向的提交、五語正文，以及 ZIP、更新檔、校驗清單的公開下載與 SHA-256。驗證失敗時保留待辦與檔案，修正後重新驗證。沒有待辦、草稿、預發行版及已處理過的版本不會觸發清理。
4. 核對輸出的釋放空間與 `Kept` 略過原因。`.verified` 代表已通過公開驗證並啟動這次清理。使用中、不符清單或無法確認的項目留待下次正式發行檢查，勿整批刪除 `dist` 或 `target`。

清理範圍限於下列兩類。

- `dist` 首層中，版本不晚於此次正式版、可核對校驗碼與封裝內容的 Windows RC ZIP、對應的校驗檔，以及逐檔比對相同的解壓副本。已註冊為 Irism 開檔程式、加入過其他檔案或內容改過的候選版整組保留。
- 本機 `target`、`target/lanes/*/target` 和 `target/irism-r4-ci` 的 Cargo 編譯快取。只處理有 Cargo 標記且可取得鎖的 `debug`、`release` 之下的 `build`、`deps`、`incremental`、`examples` 和 `.fingerprint`。遇到目錄接合點、符號連結、新產物或未知檔案時停止處理該項。

保留所有正式版、打包基底、獨立模型與參考庫、程式原始碼、畫稿、Git 備份、驗收資料與頂層發行執行檔。清理只作用於本機，不會刪除 GitHub 發行或標籤。

## 內建動作與第三方授權

1. 用空白使用者目錄測試 16 個動作、文字構圖、光影和撤銷。不安裝參考庫也要能執行。
2. 四端只打包內建規則及繪圖程式，禁止夾帶舊版 pose、photo、Python、推論權重與測試資料。
3. 比對實際相依項目與 notices 內的程式庫、色彩設定檔和授權。更新程式只替換執行檔，舊版殘留的檔案不會載入。

## Feed contract

The portable Windows build looks only at the public stable release of `cuffuuguu/Irism`. The matching GitHub account must publish it as the author (`cuffuuguu`, numeric ID `119902881`). Keep the repository spelling and owner unchanged. A release authored by a bot, a mutable release, an invalid tag, an asset without a SHA-256 digest or a different data generation is ineligible. In particular, publishing the first release does not update a client that is already the same version.

The updater trusts GitHub over HTTPS and the selected account. The digest is obtained from that same public release. There is no separate publisher signature. No tokens, editor files or drawings are sent. The default is a release metadata check at startup and every 24 hours while running. Automatic downloads and installation on normal exit require a separate opt-in under Help. Preserve previous on/off choices. Artists can turn off checking or skip a queued download. Manual checking does not turn on automatic updates. A 404 yields an informational status.

## Build and validate locally

1. Set `windows/VERSION` to a strictly increasing three-part version. Do not use the Cargo workspace version or change just the release filename. Set `IRISM_RC=0` and unset `IRISM_RC_BUILD` before running the locked tests and the stable release build. Verify FileVersion and ProductVersion before staging.
2. Validate changes to the runtime, weights and knowledge data. The data1 manifest locks filenames, lengths and ZIP CRCs for compatibility. It is a packaging check, not an authenticity signature. If any runtime files change, distribute a fresh full package under a new data ID. Do not issue a data1 executable for incompatible files.
3. Run `python tools/package_preview.py stage`. Test the resulting release executable with those assets. Run `python tools/package_preview.py finish` and `python tools/github_release.py`. Never publish private test materials or the temporary staging file.
4. Verify the single `Irism-MAJOR.MINOR.PATCH-win-x64-lite.zip` as a new user. It contains the built-in pose library and composition rules. The optional data1 library is shared under `%LOCALAPPDATA%/Irism/Reference/data1`. The application asks once and the artist can pause or resume from Help. Skipping does not opt into automatic program updates.
5. Keep all five validated data1 volumes on the dedicated immutable prerelease [reference-data1](https://github.com/cuffuuguu/Irism/releases/tag/reference-data1). Never attach them to an app release or mark the data release as latest. Validate 26 pages and 516 chunks against windows/src/updates/atlas-data1.json, and test a range crossing volume boundaries before shipping a desktop build. Android accepts these files via local import.
6. The stable ZIP finish, verification, and GitHub bundle steps require `tools/native_check.py`. Keep each version's original synthetic .irsp files unchanged and add new fixtures when the encoding evolves. A missing, skipped or failing test blocks packaging.
7. The shared workspace is `%LOCALAPPDATA%/Irism/Workspace`. Irism 0.0.2 leaves Workspace-M3 in place. Verify open, recovery, separate profiles, and behavior when opening a file with a newer, valid IRSP header.

## After separate approval to publish

Use the generated five-language Markdown as the draft body. Attach all assets, run the mandatory draft check above, and enable immutable releases before publishing. Name the stable tag `vMAJOR.MINOR.PATCH`, mark it latest and attach the exact asset `Irism-MAJOR.MINOR.PATCH-win-x64-data1.exe`. Repeat the body check on the public release. Confirm that the public API exposes the expected author, tag, immutable flag, canonical download URL, size and SHA-256 digest. The ZIP is for new installs. The executable updates existing data1 installations only.

The updater downloads a verified program cache in the background after consent. At normal exit after successful document flushing, a short-lived copy of the running program checks release metadata again, then validates the cached x64 machine type, digest and version. A connection is required for this final metadata check. Only Irism.exe is replaced. Preserve the sibling Irism-OLDVERSION.backup.exe for manual rollback. If the app is relaunched during an update, the folder is read-only or a backup conflicts, the worker can fail. Check Help on next launch. For a rollback, quit Irism, keep the newer executable separately and restore the matching backup to Irism.exe. Disable automatic updates before trying a previous build.

Reference: [GitHub release immutability](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases), [GitHub release API](https://docs.github.com/en/rest/releases/releases#get-the-latest-release), [Windows file replacement](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew).
