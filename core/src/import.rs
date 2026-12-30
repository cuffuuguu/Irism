//! Limits and conversion notices shared by the foreign document readers.
use crate::*;
use std::{io, sync::Arc};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Warning {
    Composite,
    Thumbnail,
    SpecialLayers,
    PsdText,
    RasterText,
    Blend,
    Precision,
    Cropped,
    Mask,
    Profile,
    Pages,
    Unsupported,
    Parts,
    DataLoss,
    ToneBaked,
    ToneOmitted,
    PrintMerge,
}
impl Warning {
    pub fn text(self, l: Lang) -> &'static str {
        match self{
   Self::ToneBaked=>l.text("色調調整會合成在最上層，未調整的原圖層將隱藏保留。","色調補正を最上部の統合画像に反映し、元のレイヤーは非表示で残します。","The top layer contains the adjusted composite. Original layers are kept hidden."),
   Self::ToneOmitted=>l.text("角色分件副本略過色調調整層，請在交稿前檢查各部件的顏色。","パーツ分けでは色調補正レイヤーを省略します。各パーツの色をご確認ください。","Parts export omits adjustment layers. Check each part’s colour before delivery."),
   Self::PrintMerge=>l.text("印刷副本將合併為 CMYK 影像，放在白紙上成像。","印刷用に白背景の CMYK 画像へ統合します。","Print export composites onto white and converts to CMYK."),
   Self::Composite=>l.text("此檔僅以合成影像開啟，沒有可分開編輯的圖層。","このファイルは統合画像として開きました。","Opened as a composite. Layers cannot be edited separately."),
   Self::Thumbnail=>l.text("只能讀取縮圖，解析度和圖層已受限。","サムネイルのみです。元の解像度とレイヤーは保持されません。","Thumbnail only. Original resolution and layers are unavailable."),
   Self::PsdText=>l.text("基本文字保留內容和橫直排方向。字型替代、換行及樣式可能在重新排版時改變，請保留原稿。","基本テキストは内容と縦書き・横書きを保持します。再編集でフォント、改行、書式が変わる場合があります。原稿を保管してください。","Basic text retains its content and writing direction. Fonts, line breaks and styling may change on reflow. Keep the original."),
   Self::RasterText=>l.text("部分或全部文字只保留點陣外觀，不能逐字編輯。描邊、變形文字、分件及印刷副本有此限制。","一部またはすべての文字は画像となり再編集できません。縁取り、変形、パーツ分け、印刷用の出力が対象です。","Some or all text is pixels only and cannot be edited as type. This includes outlined or transformed text, parts and print copies."),
   Self::SpecialLayers=>l.text("部分特殊圖層以現有像素表示，專用參數無法交換。","一部の特殊レイヤーは画像として保持され、専用設定は引き継がれません。","Some special layers retain only their raster appearance. Their parameters do not transfer."),
   Self::Blend=>l.text("部分混色或進階合成以近似方式處理，請比對外觀。","一部の合成モードは近似です。見た目をご確認ください。","Some blending is approximate. Check the appearance."),
   Self::Precision=>l.text("此檔已轉為 RGB 每色版 8 位元。","RGB 8 ビットに変換されました。","Converted to 8 bits per RGB channel."),
   Self::Cropped=>l.text("超出畫布的圖層內容已裁切。","キャンバス外の画素は切り取られました。","Layer pixels outside the canvas were cropped."),
   Self::Mask=>l.text("特殊遮罩已轉換，可能有差異。","特殊なマスクの変換により差異が生じることがあります。","Some special masks may differ after conversion."),
   Self::Profile=>l.text("原色彩空間無法保留，已轉換或採用 sRGB。","元の色空間を維持できないため sRGB で開きます。","Original profile unavailable or converted. Using sRGB."),
   Self::Pages=>l.text("此格式只交換當前頁。","現在のページのみです。","Only the current page is exchanged."),
   Self::Unsupported=>l.text("部分專用物件無法讀入。保留原檔並比對畫面。","一部のオブジェクトを読み込めません。元のファイルと比較してください。","Some objects could not be read. Keep the original and compare."),
   Self::Parts=>l.text("分件副本會移除隱藏與輔助層，將遮罩及剪裁合入部件並轉成 sRGB。","非表示と参照を除外し、マスクとクリッピングをパーツに統合して sRGB に変換します。","Parts copy omits hidden and helper layers, bakes masks and clipping, and converts to sRGB."),
   Self::DataLoss=>l.text("有未解析的資料。請勿覆蓋原始檔。","未対応データがあります。元のファイルを残してください。","Unrecognized data. Preserve the original file.")
  }
    }
}
#[derive(Clone, Debug, Default)]
pub struct ImportReport {
    pub format: &'static str,
    pub warnings: Vec<Warning>,
}
impl ImportReport {
    pub fn note(&mut self, v: Warning) {
        if !self.warnings.contains(&v) {
            self.warnings.push(v)
        }
    }
    pub fn message(&self, l: Lang) -> String {
        self.warnings
            .iter()
            .map(|w| format!("• {}", w.text(l)))
            .collect::<Vec<_>>()
            .join("\n")
    }
}
pub(crate) fn imported_name(name: &str, index: u32) -> String {
    let mut s = name
        .replace(['\0', '\n', '\r'], " ")
        .trim()
        .chars()
        .take(248)
        .collect::<String>();
    if s.is_empty() {
        s = format!("Layer {index}")
    }
    s
}
pub(crate) fn paste_plane<const N: usize>(
    base: [usize; 2],
    pos: [i32; 2],
    size: [usize; 2],
    bytes: &[u8],
    default: u8,
) -> io::Result<Plane<N>> {
    let [w, h] = base;
    let [left, top] = pos;
    let [sw, sh] = size;
    if sw == 0 || sh == 0 {
        return Ok(Plane::default());
    }
    if !shape_ok(sw, sh) || bytes.len() != sw * sh * N {
        return Err(invalid_art());
    }
    if left == 0 && top == 0 && sw == w && sh == h {
        return Ok(Plane::from_bytes(w, h, bytes, default));
    }
    let l = left.max(0) as usize;
    let t = top.max(0) as usize;
    let r = (left as i64 + sw as i64).clamp(0, w as i64) as usize;
    let b = (top as i64 + sh as i64).clamp(0, h as i64) as usize;
    let mut result = Plane::default();
    if l >= r || t >= b {
        return Ok(result);
    }
    let cols = w.div_ceil(SIDE);
    for y in t..b {
        let mut x = l;
        while x < r {
            let n = (SIDE - x % SIDE).min(r - x);
            let (k, j) = at(cols, x, y);
            let src =
                ((y as i64 - top as i64) as usize * sw + (x as i64 - left as i64) as usize) * N;
            let bytes = &bytes[src..src + n * N];
            if bytes.iter().any(|&v| v != default) {
                result.edit(k, default)[j * N..(j + n) * N].copy_from_slice(bytes)
            }
            x += n
        }
    }
    Ok(result)
}
pub(crate) fn import_rgb(d: &mut Snapshot, bytes: &[u8], report: &mut ImportReport) {
    if bytes.is_empty() {
        return;
    }
    if check_icc(bytes, false).is_ok()
        && Convert::new(bytes, false, &[], false, Intent::Relative).is_ok()
    {
        d.settings.profile_name = if bytes == RgbSpace::Srgb.icc().unwrap_or_default() {
            "sRGB".into()
        } else {
            "Embedded RGB".into()
        };
        d.rgb_profile = Arc::new(bytes.to_vec());
    } else {
        report.note(Warning::Profile)
    }
}
pub(crate) fn finish_import(mut state: Snapshot, report: ImportReport) -> io::Result<Engine> {
    if state.layers.is_empty() {
        return Err(invalid_art());
    }
    if state.total_tiles() > MAX_TILES {
        return Err(too_large());
    }
    state.active = (0..state.layer_count())
        .rev()
        .find(|&i| state.layers[i].kind == Kind::Paint && state.editable(i))
        .unwrap_or(0);
    if !state.valid() {
        return Err(invalid_art());
    }
    let mut engine = Engine::from_snapshot(state);
    engine.import = report;
    Ok(engine)
}
