//! Limits and conversion notices shared by the foreign document readers.
use crate::*;
use std::{io, sync::Arc};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Warning {
    Composite,
    Thumbnail,
    SpecialLayers,
    PsdText,
    PsdChannels,
    PsdLayerLimit,
    RasterText,
    VectorAppearance,
    GradientAppearance,
    ClipEffectAppearance,
    Blend,
    Precision,
    Cropped,
    CanvasOnly,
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
   Self::ToneBaked=>l.text("色調調整會合成在最上層，未調整的原圖層將隱藏保留。","補正後の画像を統合して一番上に置きます。元のレイヤーは非表示で残します。","The top layer contains the adjusted composite. Original layers are kept hidden."),
   Self::ToneOmitted=>l.text("角色分件副本略過色調調整層，請在交稿前檢查各部件的顏色。","パーツ分けでは色調補正レイヤーを書き出しません。納品前に各パーツの色を確認してください。","Parts export omits adjustment layers. Check each part’s colour before delivery."),
   Self::PrintMerge=>l.text("印刷副本將合併為 CMYK 影像，放在白紙上成像。","書き出すレイヤーを白地に統合し、印刷用の CMYK 画像に変換します。","Print export composites onto white and converts to CMYK."),
   Self::Composite=>l.text("此檔僅以合成影像開啟，沒有可分開編輯的圖層。","統合された画像のみ読み込みました。レイヤーごとの編集はできません。","Opened as a composite. Layers cannot be edited separately."),
   Self::Thumbnail=>l.text("只能讀取縮圖，解析度和圖層已受限。","サムネイルのみ読み込みました。元の解像度やレイヤーは復元できません。","Thumbnail only. Original resolution and layers are unavailable."),
   Self::PsdLayerLimit=>match l {
       Lang::Ja=>"レイヤー数、画像サイズ、または使用可能なメモリの上限を超えています。レイヤーを編集するには、元のアプリで原稿を分割したコピーを保存してください。",
       Lang::Zh=>"圖層數、影像尺寸或可用記憶體超出限制。如需分層編輯，請回原軟體將原稿分成較小的副本。",
       Lang::ZhHans=>"图层数、图像尺寸或可用内存超出限制。如需分层编辑，请在原软件中将原稿拆分为较小的副本。",
       Lang::En=>"The layers exceed the layer count, image size or memory limit. To edit layers, save smaller copies in the original app.",
       Lang::Ko=>"레이어 수, 이미지 크기 또는 사용 가능한 메모리 한도를 초과했습니다. 레이어를 편집하려면 원래 앱에서 원고를 나누어 사본으로 저장하세요.",
   },
   Self::PsdChannels=>match l {
       Lang::Zh=>"額外色版不會顯示，一般匯出也會捨棄這些色版。請選「保留來源圖層結構」，再用原軟體檢查副本。",
       Lang::ZhHans=>"额外通道不会显示，普通导出也会丢弃这些通道。请选择保留源图层结构，再用原软件检查副本。",
       Lang::Ja=>"追加チャンネルは表示されず、通常の書き出しでは失われます。残すには［複製を保存］→［元のレイヤー構造を保持］を選び、作成元のソフトで確認してください。",
       Lang::En=>"Extra channels are hidden and will be lost on regular export. Save a copy preserving the source layers and check it in the original app.",
       Lang::Ko=>"추가 채널은 표시되지 않으며 일반 내보내기에서는 사라집니다. 원본 레이어 구조를 유지해 사본을 저장하고 원래 앱에서 확인하세요.",
   },
   Self::PsdText=>l.text("基本文字保留內容和橫直排方向。字型替代、換行及樣式可能在重新排版時改變，請保留原稿。","文字と縦書き・横書きの設定は引き継がれます。編集するとフォントや改行、書式が変わる場合があるため、原稿を残してください。","Basic text retains its content and writing direction. Fonts, line breaks and styling may change on reflow. Keep the original."),
   Self::GradientAppearance=>l.text("漸層以來源色標繪製，感知混色為近似值。一般匯出會點陣化。","グラデーションの色の変化が原稿と異なる場合があります。通常の書き出しではラスタライズされます。","Gradient stops imported. Perceptual mixing is approximate. Regular export rasterizes gradients."),
   Self::ClipEffectAppearance=>l.text("CLIP 描邊以點陣顯示，邊緣深淺可能不同。若要保留原始效果另存副本，請在新圖層補畫，不要直接改動描邊圖層。","CLIP のフチはラスタライズして表示するため、濃さが変わる場合があります。フチの設定を残すには、別のレイヤーに加筆し、［元のレイヤー構造を保持］で保存してください。","CLIP borders are shown as pixels and may differ in opacity. To save a copy with the original effects intact, paint on a new layer and leave the bordered layer unchanged."),
   Self::VectorAppearance=>l.text("已讀入向量路徑。筆尖和線寬可能與原稿不同，請在 CSP 確認。","ベクター線のブラシ先端や線幅が原稿と異なる場合があります。CLIP STUDIO PAINT でも確認してください。","Vector paths imported. Check the brush tip and line width in CSP."),
   Self::RasterText=>l.text("部分或全部文字只保留點陣外觀，不能逐字編輯。描邊、透視或扭曲文字、混合樣式、分件及印刷副本有此限制。","フチ付きの文字、変形した文字、書式が混在する文字などはラスタライズされ、テキストとして編集できません。パーツ分け・印刷用の書き出しも同様です。","Some or all text is pixels only and cannot be edited as type. This includes outlines, perspective, warps, mixed styles, parts and print copies."),
   Self::SpecialLayers=>l.text("部分特殊圖層以現有像素表示，專用參數無法交換。","一部の特殊レイヤーはラスタライズされ、固有の設定は引き継がれません。","Some special layers retain only their raster appearance. Their parameters do not transfer."),
   Self::Blend=>l.text("部分混色或進階合成以近似方式處理，請比對外觀。","一部の合成モードで色や明るさが変わる場合があります。原稿と見比べてください。","Some blending is approximate. Check the appearance."),
   Self::Precision=>l.text("此檔已轉為 RGB 每色版 8 位元。","RGB 各チャンネルを 8 ビットに変換しました。","Converted to 8 bits per RGB channel."),
   Self::Cropped=>match l {
       Lang::Zh=>"部分畫布外的圖層或蒙版內容未能讀入。請保留原稿。",
       Lang::ZhHans=>"部分画布外的图层或蒙版内容未能读入。请保留原稿。",
       Lang::Ja=>"キャンバスの外にある描画やマスクの一部を読み込めませんでした。元のファイルを残してください。",
       Lang::En=>"Some layer or mask pixels outside the canvas could not be imported. Keep the original file.",
       Lang::Ko=>"캔버스 밖의 레이어 또는 마스크 일부를 가져오지 못했습니다. 원본을 보관하세요.",
   },
   Self::CanvasOnly=>match l {
       Lang::Zh=>"這份副本只輸出畫布內的內容。若要保留畫布外的像素，請另存分層 PSD 或 PSB。",
       Lang::ZhHans=>"这份副本只导出画布内的内容。若要保留画布外的像素，请另存分层 PSD 或 PSB。",
       Lang::Ja=>"書き出すのはキャンバス内だけです。外側の描画も残すには、レイヤー付きの PSD または PSB で保存してください。",
       Lang::En=>"This copy includes only the canvas area. Save a layered PSD or PSB to keep pixels outside the canvas.",
       Lang::Ko=>"이 사본에는 캔버스 안의 내용만 포함됩니다. 캔버스 밖의 픽셀을 유지하려면 레이어가 있는 PSD 또는 PSB로 저장하세요.",
   },
   Self::Mask=>l.text("特殊遮罩已轉換，可能有差異。","変換したマスクの一部が原稿と異なる場合があります。","Some special masks may differ after conversion."),
   Self::Profile=>l.text("原色彩空間無法保留，已轉換或採用 sRGB。","元のカラープロファイルを引き継げないため、sRGB で開きます。","Original profile unavailable or converted. Using sRGB."),
   Self::Pages=>l.text("此格式只交換當前頁。","現在のページだけを書き出します。","Only the current page is exchanged."),
   Self::Unsupported=>l.text("部分專用物件無法讀入。保留原檔並比對畫面。","一部のオブジェクトを読み込めませんでした。元のファイルを残し、表示を見比べてください。","Some objects could not be read. Keep the original and compare."),
   Self::Parts=>l.text("分件副本會移除隱藏與輔助層，將遮罩及剪裁合入部件並轉成 sRGB。","非表示・補助レイヤーを除き、マスクとクリッピングを各パーツに適用して sRGB に変換します。","Parts copy omits hidden and helper layers, bakes masks and clipping, and converts to sRGB."),
   Self::DataLoss=>l.text("有未解析的資料。請勿覆蓋原始檔。","読み込めないデータがあります。元のファイルは上書きしないでください。","Unrecognized data. Preserve the original file.")
  }
    }
}
#[derive(Clone, Debug, Default)]
pub struct ImportReport {
    pub format: &'static str,
    pub warnings: Vec<Warning>,
    /// Original names, including repeated names, ordered by import traversal.
    pub affected: Vec<(String, Warning)>,
}
impl ImportReport {
    pub fn note(&mut self, v: Warning) {
        if !self.warnings.contains(&v) {
            self.warnings.push(v)
        }
    }
    pub(crate) fn layer_note(&mut self, name: &str, warning: Warning) {
        self.note(warning);
        if self.affected.len() < MAX_LAYERS * 6 {
            self.affected.push((name.to_owned(), warning));
        }
    }
    pub fn message(&self, l: Lang) -> String {
        self.warnings
            .iter()
            .map(|w| {
                let mut line = format!("• {}", w.text(l));
                let mut names = self
                    .affected
                    .iter()
                    .filter(|(_, issue)| issue == w)
                    .map(|(name, _)| name);
                let mut first = true;
                for name in names.by_ref().take(3) {
                    line.push_str(if first { "\n    " } else { "  /  " });
                    first = false;
                    line.extend(name.chars().filter(|c| !c.is_control()).take(24));
                    if name.chars().count() > 24 {
                        line.push('…');
                    }
                }
                let more = names.count();
                if more > 0 {
                    line.push_str(&format!("  +{more}"));
                }
                line
            })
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
        // moxcms stamps the ICC header at creation. Only ignore its date
        // for display-name detection, never for storage or export validation.
        d.settings.profile_name = if RgbSpace::Srgb.icc().is_ok_and(|s| {
            bytes.len() >= 36
                && bytes.len() == s.len()
                && bytes[..24] == s[..24]
                && bytes[36..] == s[36..]
        }) {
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
    if state.total_tiles() > memory::tile_limit() {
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
