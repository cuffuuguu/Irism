# Irism 衣物交換格式

只交換版型、衣物尺寸和布料參數。套用時依照目標人物的身形、姿勢和所在位置重新計算布面。檔案不含網格、貼圖、人物、鏡頭或路徑。

- `garment.wear_json(text)` 可套用 v1 或 v2，成功回傳新的 Garment。失敗時保留原衣物。
- `garment.export_json(slot)` 輸出 v2。slot 可傳入 outfit、top、bottom、fabric，其中 outfit 包含所有區塊。slot 是函式參數，無需寫入檔案。
- `Garment::from_json(text)` 和 `garment.to_json()` 沿用 v1 整套替換。舊檔未指定褶數時採用 0。

舊版 .irsp 專案和 v1、v2 預設中的 `sailor` 布林欄位僅供讀取相容。舊款上衣會以一般襯衫顯示，保留原有尺寸、布料和下身。重新儲存時會省略此欄位。

## 套裝

```json
{
  "format": "irism-clothes-v2",
  "top": {
    "kind": "LongSleeve",
    "neckline": 0, "shoulder": 0, "sleeve_length": 0.5,
    "sleeve_width": 0, "cuff": 0.25, "top_length": 0, "hem": 0
  },
  "bottom": {
    "kind": "Skirt", "pleats": 16, "lower_length": -0.86,
    "flare": 0.2, "leg_width": 0
  },
  "fit": {"waist": 0, "looseness": 0.45, "length": 0.55},
  "fabric": {"thickness": 0.18, "stiffness": 0.45, "wind": -0.3}
}
```

## 局部套用

v2 可省略任一組或組內任一欄，保留目標人物原本的值。每行都是獨立的一份預設，可分開儲存。

```jsonl
{"format":"irism-clothes-v2","top":{"kind":"ShortSleeve"}}
{"format":"irism-clothes-v2","bottom":{"kind":"Skirt","pleats":12}}
{"format":"irism-clothes-v2","fabric":{"stiffness":0.23}}
{"format":"irism-clothes-v2","top":{"cuff":-0.1},"fit":{"waist":0.3}}
```

| 區塊 | 欄位與合法值 |
| --- | --- |
| top | kind 可用 Off、ShortSleeve、LongSleeve、ShortDress、LongDress、Cape。LongSleeve 表示一般襯衫。neckline、shoulder、sleeve_length、sleeve_width、cuff、top_length、hem 均為 −1 至 1。 |
| bottom | kind 可用 Off、Skirt、Trousers。pleats 為 0 或 8 至 24 的整數，非 0 需搭配 Skirt。lower_length、flare、leg_width 均為 −1 至 1。lower_length 小於 −0.45 代表短款。 |
| fit | waist 為 −1 至 1。looseness、length 為 0 至 1。 |
| fabric | thickness 和 stiffness 為 0 至 1。wind 為 −1 至 1，正值朝向人物自己的右方。 |

數字包含上下界。換掉裙子會清除褶數。洋裝及披風佔用整套，套用這些款式時會卸下原下身。套入裙子或褲子會卸下原洋裝或披風。若同一份預設明確指定衝突的款式或裝飾，整份拒絕。

輸入採 UTF-8，最多 65,536 位元組，可帶 BOM。至少提供一個有內容的區塊。未知欄位、重複鍵、null、越界數值與錯誤型別均會拒絕。欄位名稱和款式代號區分大小寫。
