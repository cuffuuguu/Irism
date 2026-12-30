# Irism 構圖系統索引

要解決「讀錯句子」，從 [文字入口](../core/src/reference/parser.rs) 開始。要解決「字都懂，畫面仍不對」，先看 [場面調度](../core/src/reference/parser/staging.rs)、[鏡頭](../core/src/reference/parser/framing.rs) 和 [可讀性](../core/src/reference/parser/views/readability.rs)。兩條路徑最後都產生原生可編輯的 `Scene`。

## 0.0.1 的姿勢推論路徑

[畫布描述欄](../windows/src/flow/guide/narrative.rs) 和 [F2 構圖](../windows/src/reference_window/view_history.rs) 共用 [V5 推論入口](../windows/src/pose_bridge/v5.rs)。單獨呼叫核心的 interpret_scene 只取得規則基準。測試編輯器時請帶完整 pose 資料夾。

1. 先從文字辨認人數、站位、形體、衣著和拍攝條件。必要時 [拆分主詞](../windows/src/pose_bridge/v5/cast.rs)，再由[人物描述](../core/src/reference/actor_prompts.rs)產生每人一段文字。沒有畫面或檔案傳入推論服務。
2. [本機 CPU 服務](../tools/pose_lab/predict.py) 同批處理一至六人，為每人提出四組 20 關節座標。V5 預測軀幹與手臂控制量，既有動作網路解出骨架。服務閒置一分鐘後退出。
3. [候選約束與重定向](../core/src/reference/learned.rs) 依已指定的姿勢、手勢和接觸篩選，再依人偶骨長修正關節。規則仍負責位置、角度和照明。無效骨架或模型不可用時，相關人物保留規則基準。未辨識的多人描述仍可能在推論前漏人。
4. 鏡頭、衣物、位置與光源調整使用既有骨架。修改手臂動作時只重估指定對象，保留下肢。未指定的關節仍可能因姿勢約束而連動。人物編號固定，左右以目前鏡頭投影為準。
5. [比較構圖](../windows/src/flow/guide/contact.rs) 保留目前姿勢、資產和燈光，提供原機位與至多五個替代機位。F2 的探索構思可以改變未指定的條件。

[外部資產載入](../windows/src/reference_window/assets.rs) · [基本衣著交換](CLOTHING.md)

## 文字輸入與語意

| 要改什麼 | 主要入口 | 從這裡查 |
| --- | --- | --- |
| 解析順序、保留原句 | [parser.rs](../core/src/reference/parser.rs) | `interpret_scene` 產生可重現的標準組。F2 預設再呼叫 `explore_scene` 依種子探索。 |
| 基本用詞、角色人數與片語範圍 | [vocabulary.rs](../core/src/reference/parser/vocabulary.rs)、[words.rs](../core/src/reference/parser/words.rs) | 每個詞記錄消耗的位元組。最後才列未識別的部分。 |
| 五語對照 | [languages.rs](../core/src/reference/parser/languages.rs)、[攝影詞表](../core/resources/camera-rules.tsv)、[姿勢詞表](../core/resources/pose-rules.tsv) | 先用完整短語處理歧義，避免一個短字套用到無關詞。 |
| 同一動作的不同意圖 | [meaning.rs](../core/src/reference/parser/meaning.rs)、[語意表](../core/resources/motion-senses.tsv) | 保留原文、意圖及共用的動作鍵。例如發問、道別和攔車可以共用抬手骨架。 |
| 近義說法與氣氛 | [embedding.rs](../core/src/reference/parser/embedding.rs)、[語料](../core/resources/scene-phrases.tsv)、[semantic.rs](../core/src/reference/parser/semantic.rs) | 稀疏詞片段向量、同義片段與餘弦相似度。低信心、否定或衝突時保留原文。沒有神經網路權重或外部服務。 |
| 限定與矛盾 | [decode.rs](../core/src/reference/parser/decode.rs)、[constraints.rs](../core/src/reference/parser/constraints.rs) | 先解析否定，再綁角色，最後產出候選。互斥動作須請繪師決定。 |
| 多人分工 | [actors.rs](../core/src/reference/parser/actors.rs)、[physique.rs](../core/src/reference/parser/physique.rs)、[appearance.rs](../core/src/reference/parser/appearance.rs)、[dress.rs](../core/src/reference/parser/dress.rs) | 依左右、前後或序號綁定各自的姿勢、體型與衣著。 |
| 判讀說明與回報 | [outcome.rs](../core/src/reference/parser/outcome.rs) | 顯示未採用片語、預設、推測和哪些條件仍可探索。 |

## 從語意到參考場景

| 要改什麼 | 主要入口 | 注意事項 |
| --- | --- | --- |
| 角色位置與家具 | [staging.rs](../core/src/reference/parser/staging.rs)、[blocking.rs](../core/src/reference/parser/blocking.rs) | 先完成角色位置，再放手持物及座面。站立者會中斷連續長椅。 |
| 牽手、搭肩與交談 | [interaction.rs](../core/src/reference/parser/interaction.rs) | 在世界座標求接觸點。手已被占用或不可達時不可改動原場景。 |
| 場景與外部資產 | [direction.rs](../core/src/reference/parser/direction.rs)、[資產格式](../core/src/reference/asset.rs) | 文字只引導構圖與動作，不建立幾何道具。需要場景時由繪師手動匯入 OBJ 或支援的靜態 GLB。 |
| 姿勢、比例與關節 | [pose.rs](../core/src/reference/pose.rs)、[face.rs](../core/src/reference/face.rs)、[手部](../core/src/reference/mesh/hand.rs) | 改動基本骨架後要重建兩種離線資料。臉和衣著預設不包含作品或攝影機。 |
| 布料、版型與碰撞 | [cloth.rs](../core/src/reference/cloth.rs)、[裁片](../core/src/reference/cloth/tailor.rs)、[解算](../core/src/reference/cloth/xpbd.rs)、[表面](../core/src/reference/cloth/surface.rs) | 姿勢決定起始位置。長度與彎曲來自紙樣，布面依重力、摩擦和接觸找靜態平衡。 |
| 選鏡頭與光線 | [framing.rs](../core/src/reference/parser/framing.rs)、[views.rs](../core/src/reference/parser/views.rs)、[取景](../core/src/reference/parser/views/lenses.rs)、[lighting.rs](../core/src/reference/parser/lighting.rs) | 相機與場景分開。單純換鏡頭保留選定的光源和人物。 |
| 權重與條件分支 | [explore.rs](../core/src/reference/parser/explore.rs)、[先驗表](../core/src/reference/parser/explore/priors.rs) | 先排除禁用項，再抽姿勢，按姿勢抽手勢，再選機位與布光。視覺評分和候選多樣性會改變入選率。 |
| 引導調整 | [modify.rs](../core/src/reference/parser/modify.rs)、[相對調整](../core/src/reference/parser/modify/relative.rs) | 例如增強透視同時調整視角和距離。複合修改先檢查鎖定及保留條件，再作為一次可復原操作。 |
| Windows 入口 | [工作窗](../windows/src/reference_window.rs)、[鏡頭歷史](../windows/src/reference_window/view_history.rs)、[面板](../windows/src/reference_window/panel.rs)、[F7](../windows/src/assistance.rs) | 構思種子重跑原句。鏡頭種子以同一選定場景為前提。換版本或規則包會影響結果。 |

## 離線知識庫

- [人工詞表與自訂索引](../core/src/knowledge.rs) 支援 UTF-8 TSV。自訂詞表另存於本機，使用 [SQLite 查詢](../core/src/knowledge/store.rs)。大量合成詞條只供容量測試，不會出現在安裝包內。
- [骨架目錄](../core/src/reference/atlas/rigs.rs) 將姿勢、手勢和 16 種人體比例組合成可以查詢的索引。這些是手工設定比例和運動學變化，不是動作捕捉。
- [投影量測](../core/src/reference/atlas/projection.rs) 使用簡化立體輪廓和深度緩衝。每個成立的視角記下 20 個關節、可見程度與非空輪廓列。 [編譯器](../core/src/reference/atlas/compile.rs) 丟棄地面以下的機位並排除重複量測。
- [受光取樣](../core/src/reference/atlas/projection/relight.rs) 保留可見表面的深度、法線和周圍八方向的遮光角度。[明暗評分](../core/src/reference/atlas/lighting/meter.rs) 比較候選的暗部、亮部、臉部與手的明暗差。最終圖像仍用當前網格與光源重新繪製。
- [查詢](../core/src/reference/atlas.rs) 初次只載入分區目錄，依人偶形態選擇對應區塊，快取最近十組。每個視角的受光資料可獨立解壓。畫筆事件不觸發案例查詢。
- 規則庫規模、案例量、語意正確率和畫面可用率需分開報告。檔案大小無法說明構圖是否好看。自動化測試只驗證可觀測的條件，仍需繪師核對重心、接觸、輪廓、明暗和情緒。

## 修改後怎麼驗證

| 目的 | 測試位置 |
| --- | --- |
| 解析與多語組合 | [組合測試](../core/tests/composition_matrix.rs)、[語系](../core/tests/scene_languages.rs)、[衣著](../core/tests/wardrobe_language.rs) |
| 語意與統計 | [候選權重](../core/tests/expert_weights.rs)、[相對修改](../core/tests/relative_edits.rs)、[多人](../core/tests/ensemble.rs) |
| 實際操作 | [隱藏原生視窗](../windows/src/reference_window/tests.rs)、[跨功能工作流程](../core/tests/m3_pipeline.rs) |
| 重跑案例 | [提示詞清單](../core/examples/compositions.tsv)、[六句對照](../core/examples/six.tsv)、[離線測試器](../core/examples/composition_survey.rs) |

具體建置、案例庫再生與打包指令見 [工程說明](../DEVELOPMENT.md)。
