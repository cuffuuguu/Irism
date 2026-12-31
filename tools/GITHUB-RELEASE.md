# 每次發行必附五語安裝說明

每一版 GitHub Release 都要在**正文最上方**放該版 ZIP 下載連結，接著依序列出繁體中文、日文、簡體中文、韓文、英文的首次安裝步驟，最後才寫更新內容。即使安裝方式沒有改變，也要完整保留五語說明。README 或附件不能取代 Release 正文。

1. 維護 [五語安裝範本](RELEASE-INSTALL.md)。安裝包名稱、平台、首次啟動流程或選用資料庫改變時，一併更新五語內容和檢查。每種語言都須說明下載 ZIP、完整解壓、啟動 `Irism.exe`、可略過的設定與選用下載。區分首次安裝包、自動更新檔及校驗碼。
2. `python tools/github_release.py --notes-only` 會用 `windows/VERSION` 產生 `dist/github-vMAJOR.MINOR.PATCH.md`。將本版更新內容接在安裝說明下方，與上一段之間留一個空行。工具保留已有的更新內容。若既有範本過期，先備份更新內容，再重新產生。
3. 建立 GitHub 草稿時，將這份 Markdown 寫入 `body`。上傳該版 ZIP 後，讀回 GitHub 草稿 JSON，執行 `python tools/github_release.py --check-release draft.json`。自動化發行工具可直接呼叫 `tools.github_release.check_release(draft)`。**檢查失敗就停止發布**，修正並重新讀回。手動發布或重新發布也適用。
4. 發布後，從未登入的 GitHub Releases API 讀回正式版 JSON，重跑同一項檢查，再從公開頁面確認五語說明完整可見、下載連結可用。這項檢查與附件雜湊、標籤及自動更新驗證都要通過。
