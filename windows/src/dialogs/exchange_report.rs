//! File-format notices refer to the actual document, including source-only layers.
use irism_core::{Engine, Kind, Lang};

fn names<'a>(items: impl Iterator<Item = &'a str>) -> String {
    let items = items.collect::<Vec<_>>();
    let mut out = items
        .iter()
        .take(3)
        .map(|s| {
            let mut safe = s
                .chars()
                .filter(|c| !c.is_control())
                .take(28)
                .collect::<String>();
            if s.chars().count() > 28 {
                safe.push('…');
            }
            safe
        })
        .collect::<Vec<_>>()
        .join(" / ");
    if items.len() > 3 {
        out.push_str(&format!("  +{}", items.len() - 3));
    }
    out
}

fn layer_metadata(e: &Engine, l: Lang) -> String {
    if !e.doc().has_layer_management_metadata() {
        return String::new();
    }
    crate::migration::tr(l, [
        "\n\n位置鎖、蒙版連動或圖層色標可能無法保留。請另存 .irsp。",
        "\n\n位置锁、蒙版链接或图层色标可能无法保留。请另存 .irsp。",
        "\n\n位置ロック、マスクのリンク、パレットカラーが保持されない場合があります。編集用に .irsp も保存してください。",
        "\n\nPosition locks, mask links or palette colours may be lost. Keep an editable .irsp copy.",
        "\n\n위치 잠금, 마스크 연결 또는 팔레트 컬러가 유지되지 않을 수 있습니다. 편집용 .irsp 사본을 저장하세요.",
    ]).into()
}

pub(super) fn source(e: &Engine, l: Lang) -> String {
    let d = e.doc();
    let mut info = layer_metadata(e, l);
    if (0..d.layer_count()).any(|i| d.vector(i).is_some_and(|v| v.has_custom_tips())) {
        info.push_str(crate::migration::tr(l, [
            "\n\n來源格式無法保留 Irism 向量筆尖。請存為 .irsp，或匯出點陣副本。",
            "\n\n源格式无法保留 Irism 矢量笔尖。请保存为 .irsp 或导出栅格副本。",
            "\n\nIrism のベクター線のブラシ形状は元の形式で保持できません。編集用には .irsp で保存してください。書き出しでは線がラスタライズされます。",
            "\n\nThe source format cannot retain Irism vector brush tips. Save as .irsp for editing or export a rasterized copy.",
            "\n\n원본 형식은 Irism 벡터 브러시 모양을 유지할 수 없습니다. 편집용 .irsp를 저장하거나 래스터 사본을 내보내세요.",
        ]));
    }
    if (0..d.layer_count()).any(|i| d.spatial_fill(i).is_some()) {
        info.push_str(crate::migration::tr(l, [
            "\n\n來源格式無法保留可編輯的填色與漸層。請存為 .irsp。",
            "\n\n源格式无法保留可编辑的填充和渐变。请保存为 .irsp。",
            "\n\n塗りつぶしやグラデーションの設定は、元の形式では保存できません。再編集には Irism 形式（.irsp）での保存が必要です。",
            "\n\nThe source format cannot preserve editable fills or gradients. Save as .irsp.",
            "\n\n원본 형식은 편집 가능한 채우기와 그라데이션을 유지하지 못합니다. .irsp로 저장하세요.",
        ]));
    }
    if (0..d.layer_count()).any(|i|d.layer_style(i).is_some()) {
        info.push_str(crate::migration::tr(l,[
            "\n\n來源格式無法保留圖層顏色或外框設定。請存為 .irsp。",
            "\n\n源格式无法保留图层颜色或描边设置。请保存为 .irsp。",
            "\n\nレイヤーカラーとフチの設定は元の形式で保持できません。.irsp で保存してください。",
            "\n\nThe source format cannot retain layer colours and borders. Keep the .irsp.",
            "\n\n원본 형식은 레이어 색상과 테두리 설정을 유지하지 못합니다. .irsp로 저장하세요."
        ]));
    }
    let hidden = names(
        (0..d.layer_count())
            .filter_map(|i| d.info(i))
            .filter(|a| a.hidden)
            .map(|a| a.name.as_str()),
    );
    if !hidden.is_empty() {
        info.push_str(&format!(
            "\n\n{}  ·  {hidden}",
            l.text(
                "隱藏圖層也會保留",
                "複製に含まれる非表示レイヤー",
                "Hidden layers included"
            )
        ));
    }
    if !e.import.warnings.is_empty() {
        info.push_str(&format!(
            "\n\n{}\n{}",
            l.text("開檔時偵測到的差異", "読み込み時の注意点", "Import notes"),
            e.import.message(l)
        ));
    }
    info
}

pub(super) fn converted(e: &Engine, l: Lang, format: &str) -> String {
    let mut info = layer_metadata(e, l);
    let d = e.doc();
    let custom_tips = (0..d.layer_count()).any(|i| d.vector(i).is_some_and(|v| v.has_custom_tips()));
    if custom_tips {
        info.push_str(crate::migration::tr(l, [
            "\n\n向量筆尖會轉為像素，無法再調整控制點或筆尖。請保留 .irsp 原稿。",
            "\n\n矢量笔尖将转换为像素，无法再调整控制点或笔尖。请保留 .irsp 原稿。",
            "\n\nベクター線はラスタライズされ、制御点やブラシ形状は変更できなくなります。編集用の .irsp を残してください。",
            "\n\nVector strokes will be rasterized. Keep the .irsp to edit control points and brush tips.",
            "\n\n벡터 선이 래스터화됩니다. 제어점과 브러시 모양을 편집하려면 .irsp 원본을 보관하세요.",
        ]));
    }
    if e.import.warnings.contains(&irism_core::Warning::PsdChannels) {
        info.push_str("\n\n");
        info.push_str(irism_core::Warning::PsdChannels.text(l));
    }
    if (0..d.layer_count()).any(|i| d.spatial_fill(i).is_some()) {
        info.push_str(crate::migration::tr(l, [
            "\n\n填色與漸層會點陣化。請保留 .irsp 以便重編。",
            "\n\n填充和渐变将栅格化。请保留 .irsp 以便再次编辑。",
            "\n\n塗りつぶしやグラデーションはラスタライズされます。設定を残すには、Irism 形式（.irsp）でも保存してください。",
            "\n\nFills and gradients will be rasterized. Keep the .irsp for editing.",
            "\n\n채우기와 그라데이션은 래스터화됩니다. 편집용 .irsp를 보관하세요.",
        ]));
    }
    if d.has_layer_styles(){
        info.push_str(crate::migration::tr(l,[
            "\n\n啟用圖層顏色或外框的圖層會點陣化。若畫稿超出畫布將停止匯出，請保留 .irsp。",
            "\n\n启用图层颜色或描边的图层将栅格化。如画稿超出画布将停止导出，请保留 .irsp。",
            "\n\nレイヤーカラーやフチを使うレイヤーはラスタライズされます。描画がキャンバス外にはみ出す場合は書き出しを中止します。.irsp を残してください。",
            "\n\nLayers with colours or borders will be rasterized. Off-canvas artwork on these layers blocks export. Keep the .irsp.",
            "\n\n레이어 색상 또는 테두리가 적용된 레이어는 래스터화됩니다. 해당 레이어에 캔버스 밖 그림이 있으면 내보내기가 중지됩니다. .irsp를 보관하세요."
        ]));
    }else if !custom_tips && !(0..d.layer_count()).any(|i|d.spatial_fill(i).is_some() || d.layer_style(i).is_some()) && e.source_format()
        .is_some_and(|source| source.eq_ignore_ascii_case(format))
    {
        info.push_str("\n\n");
        info.push_str(crate::migration::tr(l, [
            "如需保留原始物件，請取消並選「保留來源圖層結構」。",
            "如需保留原始对象，请取消并选择保留源图层结构。",
            "元のオブジェクトを残すには、ここでキャンセルし、［複製を保存］→［元のレイヤー構造を保持］を選んでください。",
            "To retain the original objects, cancel and save a copy preserving the source layers.",
            "원래 개체를 유지하려면 취소한 후 원본 레이어 구조를 유지하는 사본으로 저장하세요.",
        ]));
    }
    if format == "CLIP" {
        clip_details(e, l, &mut info);
    }
    info
}

fn clip_details(e: &Engine, l: Lang, info: &mut String) {
    use irism_core::Warning;
    let d = e.doc();
    let included = &d.clip_export_inclusion();
    let layers = |keep: bool| (0..d.layer_count())
        .filter(move |&i| included[i] == keep)
        .filter_map(|i| d.info(i));
    let omitted = names(layers(false).map(|a| a.name.as_str()));
    let hidden = names(layers(true).filter(|a| a.hidden).map(|a| a.name.as_str()));
    let raster = names(layers(true)
        .filter(|a| !matches!(a.kind, Kind::Paint | Kind::Group | Kind::Adjustment))
        .map(|a| a.name.as_str()));
    for (list, labels) in [
        (omitted, [
            "不輸出，含依附於輔助層的剪裁內容",
            "不导出，包括依附于辅助层的剪贴内容",
            "書き出し対象外（補助レイヤーにクリッピングした内容を含む）",
            "Omitted, including layers clipped to helpers",
            "내보내기 제외 항목 및 보조 레이어에 클리핑된 레이어",
        ]),
        (hidden, [
            "副本仍含隱藏圖層", "副本仍包含隐藏图层", "非表示のまま含まれるレイヤー",
            "Hidden layers included in this copy", "사본에 포함되는 숨긴 레이어",
        ]),
        (raster, [
            "轉成像素後無法編輯原物件", "转换为像素后无法编辑原对象", "ラスタライズされるレイヤー",
            "Object editing will be lost", "래스터화 후 원본 개체를 편집할 수 없는 레이어",
        ]),
    ] {
        if !list.is_empty() {
            info.push_str(&format!("\n\n{}  ·  {list}", crate::migration::tr(l, labels)));
        }
    }
    if e.import.warnings.iter().any(|w| matches!(w,
        Warning::SpecialLayers | Warning::GradientAppearance | Warning::ClipEffectAppearance
        | Warning::Unsupported | Warning::Mask | Warning::Cropped | Warning::Blend
        | Warning::Composite | Warning::Thumbnail | Warning::RasterText))
    {
        info.push_str(crate::migration::tr(l, [
            "\n\n開檔時未讀入的內容無法匯出。特殊圖層、遮罩或混色可能與來源不同。請保留來源檔。",
            "\n\n打开时未读入的内容无法导出。特殊图层、蒙版或混合效果可能与源文件不同。请保留源文件。",
            "\n\n読み込めなかった内容は書き出されません。特殊レイヤー、マスク、合成結果が異なる場合があります。元のファイルを残してください。",
            "\n\nContent missing on import cannot be exported. Special layers, masks or blending may differ. Keep the source file.",
            "\n\n불러오지 못한 내용은 내보낼 수 없습니다. 특수 레이어, 마스크 또는 혼합 결과가 달라질 수 있습니다. 원본 파일을 보관하세요.",
        ]));
    }
}
