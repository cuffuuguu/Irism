//! Report properties of the material that was actually stored. Read only
//! the selected preset, never the entire brush library on a selection event.
use super::*;
use crate::migration::tr;

fn tip_line(l: Lang, label: &str, count: usize, first: Option<[usize; 2]>) -> String {
    match first {
        None => format!("{label}   ·   {}", tr(l, ["圓形", "圆形", "円形", "Round", "원형"])),
        Some([w, h]) if count > 1 => format!("{label} × {count}   ·   {} {w} × {h} px",
            tr(l, ["第一張", "第一张", "先頭", "First", "첫 번째"])),
        Some([w, h]) => format!("{label}   ·   {w} × {h} px"),
    }
}

pub(crate) fn describe(l: Lang, brush: &ImportedBrush) -> String {
    let mut rows = vec![
        format!("{}   ·   {}   ·   {:.1} px", brush.preset.name, brush.format.label(), brush.preset.size),
        tip_line(l, tr(l, ["主筆尖", "主笔尖", "ブラシ先端", "Primary tip", "기본 펜촉"]),
            brush.tip_count(), brush.tip_size()),
    ];
    if let Some(group)=brush.collection(){
        rows.push(format!("{}   ·   {group}",tr(l,["筆刷組","画笔组","ブラシセット","Brush set","브러시 세트"])));
    }
    if brush.format==BrushFormat::Sut {
        let level=match brush.preset.dynamics.feel.antialias {
            0=>["關閉","关闭","なし","None","없음"],
            1=>["弱","弱","弱","Weak","약함"],
            3=>["強","强","強","Strong","강함"],
            _=>["中","中","中","Medium","중간"],
        };
        rows.push(format!("{}   ·   {}",tr(l,["主筆尖抗鋸齒","主笔尖抗锯齿","主先端のアンチエイリアス","Primary anti-aliasing","기본 펜촉 안티에일리어싱"]),tr(l,level)));
    }
    if brush.has_secondary() {
        rows.push(tip_line(l, tr(l, ["副筆尖", "副笔尖", "副ブラシ先端", "Secondary tip", "보조 펜촉"]),
            brush.secondary_tip_count(), brush.secondary_tip_size(0)));
    }
    for (image, label) in [
        (brush.grain_size(), ["紙紋", "纸纹", "紙質", "Grain", "종이 질감"]),
        (brush.secondary_grain_size(), ["副筆刷紙紋", "副笔刷纸纹", "副ブラシ紙質", "Secondary grain", "보조 브러시 질감"]),
    ] {
        if let Some([w, h]) = image {
            rows.push(format!("{}   ·   {w} × {h} px", tr(l, label)));
        }
    }
    let (main, second) = brush.continuous_plot();
    if main || second {
        let parts = match (main, second) {
            (true, true) => ["主、副筆尖", "主、副笔尖", "両方", "Both tips", "모두"],
            (true, _) => ["主筆尖", "主笔尖", "ブラシ先端", "Primary tip", "기본 펜촉"],
            _ => ["副筆尖", "副笔尖", "副ブラシ先端", "Secondary tip", "보조 펜촉"],
        };
        rows.push(format!("{}   ·   {}", tr(l, ["停筆連續噴塗", "停笔连续喷涂", "連続吹き付け", "Continuous spray", "연속 분사"]), tr(l, parts)));
    }
    rows.push(String::new());
    if brush.is_local_original() {
        rows.push(tr(l,[
            "本機建立。可另存設定與紙紋，或匯出為 Irism 筆刷。",
            "本机创建。可另存设置与纸纹，或导出为 Irism 画笔。",
            "この端末で作成したブラシです。設定や紙質を別名で保存したり、Irism ブラシとして書き出せます。",
            "Made on this device. Save a variant or export as an Irism brush.",
            "이 기기에서 만든 브러시입니다. 설정과 질감을 별도 저장하거나 Irism 브러시로 내보낼 수 있습니다.",
        ]).into());
    } else if brush.format==BrushFormat::IrismImport {
        rows.push(tr(l,[
            "含匯入素材。可在畫布使用，但無法從這座筆刷庫再次匯出。",
            "含导入素材。可在画布使用，但不能从此画笔库再次导出。",
            "読み込んだ素材を含みます。描画には使用できますが、ここから再配布用に書き出すことはできません。",
            "Contains imported material. Available for painting, excluded from re-export.",
            "가져온 소재를 포함합니다. 그림에는 쓸 수 있지만 다시 내보낼 수 없습니다.",
        ]).into());
    } else if !brush.notices().is_empty() {
        rows.extend(brush.notices().iter().map(|n| format!("• {}", n.label(l))));
    } else if brush.partial {
        rows.push(tr(l, [
            "部分素材或動態已簡化，請試筆確認。",
            "部分素材或动态已简化，请试笔确认。",
            "一部の素材や効果は簡略化されています。試し描きでご確認ください。",
            "Some materials or dynamics are simplified. Try a stroke to check.",
            "일부 소재나 효과를 간소화했습니다. 시험 삼아 그려 보세요.",
        ]).into());
    } else {
        rows.push(tr(l, [
            "未記錄匯入警告。請試筆確認手感。",
            "未记录导入警告。请试笔确认手感。",
            "読み込み時の警告はありません。試し描きで描き味をご確認ください。",
            "No recorded import warnings. Try a stroke to check the feel.",
            "가져오기 경고가 없습니다. 직접 그려 필감을 확인하세요.",
        ]).into());
    }
    rows.join("\n")
}
