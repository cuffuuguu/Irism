**繁體中文** · [日本語](./CSP-COMPARISON.ja.md) · [简体中文](./CSP-COMPARISON.zh-CN.md) · [한국어](./CSP-COMPARISON.ko.md) · [English](./CSP-COMPARISON.en.md)

# 與 CSP 的規格比較

[Irism](../README.md) · [裝置實測](./PEN-RESULTS.md)

Windows 插畫工作流程。表中的上限還會受記憶體和畫稿內容影響。請保留原稿，轉檔後在交付端重開副本。

| 項目 | Irism 0.1.1 | CLIP STUDIO PAINT PRO / EX |
|---|---|---|
| 平台 | Windows x64 | [Windows、macOS、iPad、Android 等][csp-1] |
| 圖層上限 | 每頁 2,048 層，畫布最多 9,600 萬像素 | [每檔 10,000 層][csp-2] |
| 原稿與交付 | 原稿用 IRSP。可開啟及另存 CLIP、分層 PSD／PSB。特殊圖層可能合併或點陣化 | [原稿用 CLIP。可另存分層 PSD／PSB][csp-3] |
| 自訂筆刷 | 從圖層製作筆尖，匯出自製筆刷與筆刷組。部分 SUT／ABR 匯入效果有差異 | [匯入 SUT、ABR，匯出 SUT、SUTG][csp-4] |
| 向量線稿 | 可捏線、調線寬及局部擦除。尚無 SVG 交換 | [控制點、捏線、調線寬、SVG 交換][csp-5] |
| 填色 | 可參照編輯層、指定參考層或可見圖層，支援圍住塗抹和套索填色 | [編輯層及其他圖層參照、圍住塗抹、塗抹剩餘部分][csp-6] |
| 液化 | 多個可編輯點陣層可一起變形，蒙版可選擇連動 | [多圖層液化，也能對圖層蒙版操作][csp-7] |
| 選色 | HSV、HSL、RGB、OKLCH，依光源與環境色提供五格藏色 | [色環、顏色滑桿、中間色與近似色][csp-8] |
| 完稿 | RGB 分色曲線、漸層對應、ICC 預覽。未經印刷打樣驗證 | [色調曲線、漸層對應、色彩描述檔預覽][csp-9] |
| 雙視窗 | 同一作品可另開唯讀視窗，獨立縮放與旋轉 | [同一畫布可開多個連動視窗][csp-10] |

[csp-1]: https://www.clipstudio.net/en/dl/system/
[csp-2]: https://www.clipstudio.net/en/animation/tools-techniques/
[csp-3]: https://help.clip-studio.com/en-us/manual_en/210_file/Save_file.htm
[csp-4]: https://help.clip-studio.com/en-us/manual_en/150_tools/Importing_and_exporting_tools.htm
[csp-5]: https://help.clip-studio.com/en-us/manual_en/180_layers/Vector_layers.htm
[csp-6]: https://help.clip-studio.com/en-us/manual_en/420_fill/Fill_Tool.htm
[csp-7]: https://www.clipstudio.net/en/dl/release_note/v2/
[csp-8]: https://www.clipstudio.net/en/functional_list/
[csp-9]: https://help.clip-studio.com/en-us/manual_en/210_file/Preview_of_color_profile.htm
[csp-10]: https://help.clip-studio.com/en-us/manual_en/270_canvas/Canvas_window.htm
