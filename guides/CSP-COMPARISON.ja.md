[繁體中文](./CSP-COMPARISON.md) · **日本語** · [简体中文](./CSP-COMPARISON.zh-CN.md) · [한국어](./CSP-COMPARISON.ko.md) · [English](./CSP-COMPARISON.en.md)

# CSP との機能比較

[Irism](../README.ja.md) · [ペンタブレットの動作確認](./PEN-RESULTS.ja.md)

Windows でのイラスト制作を想定した比較です。実際に扱えるレイヤー数はメモリや描き込み量によって変わります。元のファイルを残し、納品先のソフトでコピーを開いてご確認ください。

| 項目 | Irism 0.1.1 | CLIP STUDIO PAINT PRO / EX |
|---|---|---|
| 対応環境 | Windows x64 | [Windows、macOS、iPad、Android など][csp-1] |
| レイヤー数の上限 | 1 ページあたり 2,048 枚、キャンバスは最大 9,600 万画素 | [1 ファイルあたり 10,000 枚][csp-2] |
| 保存・受け渡し | 作業用は IRSP。CLIP、レイヤー付き PSD／PSB の読み書きに対応。一部の特殊レイヤーは統合またはラスタライズ | [作業用は CLIP。レイヤー付き PSD／PSB で複製を保存][csp-3] |
| ブラシ | レイヤーから先端を作成。自作ブラシとブラシセットを書き出し可能。SUT／ABR は一部描き味が変化 | [SUT、ABR を読み込み、SUT、SUTG で書き出し][csp-4] |
| ベクター線画 | 線つまみ、線幅修正、部分消去。SVG の入出力は未対応 | [制御点、線つまみ、線幅修正、SVG の入出力][csp-5] |
| 塗りつぶし | 編集レイヤー、参照レイヤー、表示レイヤーを切り替え。囲って塗る、投げなわ塗り | [編集レイヤーや他レイヤーを参照。囲って塗る、塗り残し部分に塗る][csp-6] |
| ゆがみ | 編集可能な複数のラスターレイヤーをまとめて変形。マスクの連動を選択可能 | [複数レイヤーのゆがみ、レイヤーマスクの変形][csp-7] |
| 色選び | HSV、HSL、RGB、OKLCH。光源色と環境色に合わせて 5 色を提案 | [カラーサークル、カラースライダー、中間色、近似色][csp-8] |
| 仕上げ | RGB 各チャンネルのトーンカーブ、グラデーションマップ、ICC プレビュー。印刷物との照合は未実施 | [トーンカーブ、グラデーションマップ、カラープロファイルのプレビュー][csp-9] |
| 複数ウィンドウ | 別ウィンドウは表示専用。拡大・縮小と回転は個別に設定可能 | [同じキャンバスを複数のウィンドウで表示し、変更を反映][csp-10] |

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
