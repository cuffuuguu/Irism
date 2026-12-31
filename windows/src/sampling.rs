//! A single source strip shared by the dock, floating Tool Properties and
//! compact toolbar. The sampling flag is independent of export roles.
use super::*;
use migration::tr;

// Keep the complete command in the menu and tooltip. A narrow column
// receives a shorter Japanese label only when its actual font won't fit.
fn compact_ja(full: &str) -> &str {
    match full {
        "隣接ピクセルをたどる" => "隣接ピクセル",
        "ベクターの中心線で停止" => "中心線で停止",
        "ブラシサイズ" => "ブラシ径",
        "線画を参照レイヤーに設定" => "線画を参照に設定",
        "フォルダー内のレイヤー" => "同じフォルダー",
        "表示中の全レイヤー  ·  詳細" => "全表示  ·  詳細",
        "フォルダー内のレイヤー  ·  詳細" => "同じフォルダー  ·  詳細",
        "選択中のレイヤー  ·  詳細" => "選択中  ·  詳細",
        "参照レイヤー  ·  詳細" => "参照  ·  詳細",
        "編集レイヤーのみ  ·  詳細" => "編集のみ  ·  詳細",
        _ => full,
    }
}
unsafe fn fit_japanese<'a>(
    dc: HDC,
    area: RECT,
    text: &'a str,
    size: i32,
    bold: bool,
) -> (HFONT, &'a str, bool) {
    let width = area.right - area.left;
    let short = compact_ja(text);
    for font_size in (10..=size.max(10)).rev() {
        let font = paint::label_font("Yu Gothic UI", font_size, bold);
        let old = SelectObject(dc, font);
        let fits = |candidate: &str| {
            let mut extent = SIZE::default();
            let chars = wide(candidate);
            GetTextExtentPoint32W(dc, chars.as_ptr(), chars.len() as i32 - 1, &mut extent) != 0
                && extent.cx + 1 <= width
        };
        let shown = if fits(text) {
            Some(text)
        } else if text != short && fits(short) {
            Some(short)
        } else {
            None
        };
        SelectObject(dc, old);
        if let Some(label) = shown {
            return (font, label, true);
        }
        if font_size == 10 {
            return (font, short, false);
        }
        DeleteObject(font);
    }
    unreachable!()
}
#[allow(clippy::too_many_arguments)]
unsafe fn tool_label(
    l: Lang,
    dc: HDC,
    area: RECT,
    text: &str,
    color: u32,
    size: i32,
    bold: bool,
    center: bool,
) {
    if l != Lang::Ja || text.is_ascii() || matches!(text, "☑" | "☐" | "…") {
        paint::label(dc, area, text, color, size, bold, center);
        return;
    }
    let (font, shown, _) = fit_japanese(dc, area, text, size, bold);
    paint::draw_label(dc, area, shown, color, font, center);
}

const OPTIONS: [SampleSource; 3] = [
    SampleSource::Current,
    SampleSource::Reference,
    SampleSource::Visible,
];

pub(crate) fn marked(a: &App, index: usize) -> bool {
    a.work.e.is_sample_reference(index)
}

pub(crate) fn is_control(click: Click) -> bool {
    matches!(click,Click::Cmd(id) if id.starts_with("sampling.") || matches!(id,"tolerance"|"flat.regular"|"flat.fill"|"bucket.target"))
        || matches!(click, Click::Menu("sampling"))
}
pub(crate) fn active(a: &App) -> bool {
    matches!(a.work.tool, Tool::Bucket | Tool::Wand | Tool::Pick)
}
pub(crate) fn invert_source(tool: Tool, ctrl: bool, shift: bool, alt: bool) -> bool {
    !alt && matches!(
        (tool, ctrl, shift),
        (Tool::Bucket, false, true) | (Tool::Wand, true, false)
    )
}

pub(crate) fn light_area(a: &App) -> RECT {
    let start = a.control_area(Slider::Diameter);
    let stop = a.control_area(Slider::Steady);
    rect(
        start.left,
        start.top,
        stop.right - start.left,
        stop.bottom - start.top,
    )
}

pub(crate) fn source_buttons(a: &App, r: RECT, v: &mut Vec<Element>) {
    if !active(a) {
        return;
    }
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    if w < 36 || h < 14 {
        return;
    }
    if w < 116 {
        v.push((r, Click::Menu("sampling")));
        return;
    }
    let more = (w / 6).clamp(24, 38);
    let available = w - more;
    for (i, source) in OPTIONS.into_iter().enumerate() {
        let start = available * i as i32 / 3;
        let end = available * (i + 1) as i32 / 3;
        v.push((
            rect(r.left + start, r.top, end - start - 2, h),
            Click::Cmd(source.command()),
        ));
    }
    v.push((
        rect(r.right - more, r.top, more, h),
        Click::Menu("sampling"),
    ));
}
fn smart(a: &App) -> bool {
    a.work.tool == Tool::Bucket && a.work.smart_flats()
}
fn short(l: Lang, source: SampleSource) -> &'static str {
    tr(
        l,
        match source {
            SampleSource::Current => ["目前", "当前", "編集", "Edit", "현재"],
            SampleSource::Reference => ["參考", "参考", "参照", "Ref.", "참조"],
            SampleSource::Visible => ["可見", "可见", "表示", "All", "표시"],
            SampleSource::Selected => ["選取", "选中", "選択", "Sel.", "선택"],
            SampleSource::Folder => ["同組", "同组", "同階層", "Group", "그룹"],
        },
    )
}
pub(crate) unsafe fn paint_source(dc: HDC, a: &App, r: RECT) -> bool {
    if !active(a) {
        return false;
    }
    let mut items = Vec::with_capacity(4);
    source_buttons(a, r, &mut items);
    if items.is_empty() {
        return false;
    }
    let dark = a.painter();
    let l = a.work.lang();
    let current = a.work.active_sampling().source;
    let single = items.len() == 1;
    for (area, click) in items {
        let width = area.right - area.left;
        let (selected, label) = match click {
            Click::Cmd(id) => {
                let Some(source) = OPTIONS.into_iter().find(|source| source.command() == id) else {
                    continue;
                };
                let full = width
                    >= if matches!(l, Lang::En | Lang::Ja) {
                        113
                    } else {
                        92
                    };
                (
                    source == current && !smart(a),
                    if full {
                        source.title(l)
                    } else {
                        short(l, source)
                    },
                )
            }
            _ if single => (true, short(l, current)),
            _ if (!OPTIONS.contains(&current) || a.work.sampling_customized()) && !smart(a) => {
                (true, "…")
            }
            _ => (false, "…"),
        };
        let hover = a.hover.is_some_and(|(x, y)| hit(area, x, y));
        let (bg, fg) = match (dark, selected, hover) {
            (true, true, _) => (0x5c4931, 0xffdc91),
            (true, false, true) => (0x4a4e53, 0xffffff),
            (true, false, false) => (0x25272a, 0xe1e3e6),
            (false, true, _) => (0xf6e9c8, 0x794b06),
            (false, false, true) => (0xdadced, 0x22283a),
            (false, false, false) => (0xe5e7ef, 0x323847),
        };
        paint::boxy(dc, area, bg, 6);
        let compact;
        let text = if single {
            compact = format!("{label}  ▾");
            compact.as_str()
        } else {
            label
        };
        tool_label(
            l,
            dc,
            area,
            text,
            fg,
            if width < 44 { 11 } else { 12 },
            selected,
            true,
        );
        if selected {
            paint::fill(dc, rect(area.left + 5, area.bottom - 3, width - 10, 2), fg);
        }
    }
    true
}

fn detail_ids(a: &App) -> &'static [&'static str] {
    match a.work.tool {
        Tool::Bucket if smart(a) => &["flat.regular"],
        Tool::Bucket if a.work.painting_leftovers() => &[
            "sampling.diameter",
            "bucket.target",
            "sampling.gap",
            "tolerance",
            "sampling.expand",
            "sampling.vector_path",
            "sampling.opacity",
            "sampling.antialias",
        ],
        Tool::Bucket if a.work.bucket_mode() == BucketMode::Enclose => &[
            "bucket.target",
            "sampling.gap",
            "tolerance",
            "sampling.expand",
            "sampling.vector_path",
            "sampling.opacity",
            "sampling.antialias",
        ],
        Tool::Bucket => &[
            "sampling.fill_contiguous",
            "sampling.gap",
            "tolerance",
            "sampling.expand",
            "sampling.vector_path",
            "sampling.opacity",
            "sampling.antialias",
        ],
        Tool::Wand => &[
            "tolerance",
            "sampling.gap",
            "sampling.expand",
            "sampling.contiguous",
            "sampling.vector_path",
            "sampling.antialias",
        ],
        _ => &[],
    }
}
pub(crate) fn scroll(a: &mut App, r: RECT, x: i32, y: i32, up: i32) {
    if up == 0 || a.work.busy() {
        return;
    }
    let mut rows = Vec::with_capacity(4);
    details(a, r, &mut rows);
    let Some((_, Click::Cmd(id))) = rows.into_iter().find(|(row, _)| hit(*row, x, y)) else {
        return;
    };
    let next = match id {
        "tolerance" => (a.work.tolerance as i32 + up).clamp(0, 255),
        "sampling.gap" => (a.work.prefs.sample_gap as i32 + up).clamp(0, 32),
        "sampling.expand" => (a.work.prefs.sample_expand as i32 + up).clamp(-32, 32),
        "sampling.opacity" => (a.work.prefs.bucket_opacity as i32 + up).clamp(0, 100),
        "sampling.diameter" => (a.work.prefs.bucket_diameter as i32 + up).clamp(1, 2048),
        _ => return,
    };
    if a.work.action(id, &next.to_string()) == Ok(true) {
        a.save_due = true;
    }
}
fn linked(a: &App) -> bool {
    a.work.tool == Tool::Bucket
        && !smart(a)
        && a.work.doc().flat_data(a.work.doc().active()).is_some()
}
fn rows_start(a: &App, r: RECT) -> i32 {
    let n = detail_ids(a).len() as i32 + i32::from(linked(a));
    if r.bottom - r.top >= 89 + 19 * n {
        85
    } else {
        60
    }
}
pub(crate) fn details(a: &App, r: RECT, v: &mut Vec<Element>) {
    let ids = detail_ids(a);
    if ids.is_empty() {
        return;
    }
    let start = rows_start(a, r);
    let n = ids.len() as i32 + i32::from(linked(a));
    let h = ((r.bottom - r.top - start - 4) / n).clamp(17, 31);
    for (i, key) in ids
        .iter()
        .copied()
        .chain(linked(a).then_some("flat.fill"))
        .enumerate()
    {
        let top = r.top + start + i as i32 * h;
        if top + h > r.bottom - 4 {
            break;
        }
        v.push((
            rect(r.left + 8, top, r.right - r.left - 16, h - 2),
            Click::Cmd(key),
        ));
    }
}
pub(crate) fn row_name(l: Lang, id: &str) -> &'static str {
    tr(
        l,
        match id {
            "bucket.target" => ["目標色","目标色","対象色","Target","대상색"],
            "tolerance" => ["顏色誤差", "颜色误差", "色の誤差", "Tolerance", "색 오차"],
            "sampling.gap" => ["封閉間隙", "封闭间隙", "隙間閉じ", "Close gap", "틈 닫기"],
            "sampling.opacity" => ["不透明度", "不透明度", "不透明度", "Opacity", "불투명도"],
            "sampling.diameter" => [
                "筆刷尺寸",
                "画笔大小",
                "ブラシサイズ",
                "Brush size",
                "브러시 크기",
            ],
            "sampling.antialias" => [
                "消除鋸齒",
                "抗锯齿",
                "アンチエイリアス",
                "Anti-aliasing",
                "안티에일리어싱",
            ],
            "sampling.vector_path" => [
                "在向量中心線停止",
                "在矢量中心线停止",
                "ベクターの中心線で停止",
                "Stop at vector path",
                "벡터 중심선에서 멈춤",
            ],
            "sampling.fill_contiguous" => [
                "追尋鄰接圖元",
                "追踪相邻像素",
                "隣接ピクセルをたどる",
                "Contiguous only",
                "인접 픽셀만",
            ],
            "sampling.expand" => [
                "縮放區域",
                "区域缩放",
                "領域拡縮",
                "Expand area",
                "영역 확대·축소",
            ],
            "sampling.contiguous" => [
                "只選相鄰區域",
                "只选相邻区域",
                "隣接ピクセルをたどる",
                "Contiguous only",
                "인접 픽셀만",
            ],
            "flat.regular" => [
                "改用一般油漆桶",
                "改用普通油漆桶",
                "通常の塗りつぶし",
                "Use regular fill",
                "일반 채우기",
            ],
            "flat.fill" => [
                "改用智慧鋪色",
                "改用智能铺色",
                "スマート下塗り",
                "Use smart flats",
                "스마트 밑색",
            ],
            _ => ["取樣來源", "取样来源", "参照先", "Sample from", "참조 대상"],
        },
    )
}
pub(crate) unsafe fn paint_details(dc: HDC, a: &App, r: RECT) {
    let l = a.work.lang();
    let source = a.work.active_sampling().source;
    let title = if smart(a) {
        tr(
            l,
            [
                "智慧鋪色 · 指定線稿",
                "智能铺色 · 指定线稿",
                "スマート下塗り",
                "Smart flats · linked ink",
                "스마트 밑색 · 연결된 선화",
            ],
        )
    } else {
        source.title(l)
    };
    let inner = r.right - r.left - 16;
    let header = rect(r.left + 8, r.top + 58, inner, 23);
    if rows_start(a, r) == 85 {
        if a.work.sampling_customized() && !smart(a) {
            let text = format!(
                "{}  ·  {}",
                title,
                tr(l, ["進階", "高级", "詳細", "Adv.", "고급"])
            );
            tool_label(l, dc, header, &text, 0xffdc91, 12, false, true);
        } else {
            tool_label(l, dc, header, title, 0xd6d8dc, 12, false, true);
        }
    }
    let mut rows = Vec::with_capacity(8);
    details(a, r, &mut rows);
    let mut top = r.top + rows_start(a, r);
    for (row, click) in rows {
        let Click::Cmd(id) = click else {
            continue;
        };
        let hot = a.hover.is_some_and(|(x, y)| hit(row, x, y));
        let label = row_name(l, id);
        let toggle = match id {
            "sampling.contiguous" => Some(a.work.prefs.wand_contiguous),
            "sampling.fill_contiguous" => Some(!a.work.prefs.sampling.fill_disconnected),
            "sampling.antialias" => Some(a.work.prefs.sampling.anti_alias),
            "sampling.vector_path" => Some(a.work.prefs.sampling.vector_path),
            _ => None,
        };
        let value = match id {
            "bucket.target" => match a.work.active_sampling().closed_target {
                irism_core::ClosedTarget::Color([r,g,b]) => format!("#{r:02X}{g:02X}{b:02X}"),
                target => target.title(l).into(),
            },
            "tolerance" => a.work.tolerance.to_string(),
            "sampling.gap" => format!("{} px", a.work.prefs.sample_gap),
            "sampling.expand" => format!("{} px", a.work.prefs.sample_expand),
            "sampling.opacity" => format!("{}%", a.work.prefs.bucket_opacity),
            "sampling.diameter" => format!("{:.0} px", a.work.prefs.bucket_diameter),
            _ if toggle == Some(true) => "☑".into(),
            _ if toggle == Some(false) => "☐".into(),
            _ => String::new(),
        };
        let h = row.bottom - row.top;
        paint::boxy(dc, row, if hot { 0x484b51 } else { 0x3c3f43 }, 5);
        if value.is_empty() {
            tool_label(l, dc, row, label, 0xf7cf85, 12, false, true);
        } else {
            let box_width = if toggle.is_some() {
                21
            } else if matches!(id, "sampling.diameter"|"bucket.target") {
                55
            } else {
                45
            };
            let cell = rect(row.right - box_width - 2, row.top + 2, box_width, h - 4);
            paint::boxy(dc, cell, 0x26282b, 4);
            tool_label(
                l,
                dc,
                rect(row.left + 5, row.top, (cell.left - row.left - 6).max(1), h),
                label,
                0xdfe1e4,
                12,
                false,
                false,
            );
            tool_label(
                l,
                dc,
                cell,
                &value,
                if toggle == Some(true) {
                    0xffdc91
                } else {
                    0xffffff
                },
                12,
                false,
                true,
            );
        }
        top = row.bottom + 5;
    }
    // Keep this draw path lightweight. Do not construct a compositing view
    // of the document on each mouse hover just to render a hint.
    if !smart(a) && source == SampleSource::Reference && top + 18 <= r.bottom - 4 {
        let any = (0..a.work.doc().layer_count()).any(|i| marked(a, i) && a.work.doc().visible(i));
        if !any {
            tool_label(
                l,
                dc,
                rect(r.left + 8, top, inner, 18),
                tr(
                    l,
                    [
                        "請標記可見線稿",
                        "请标记可见线稿",
                        "線画を参照レイヤーに設定",
                        "Mark visible ink",
                        "표시된 선화 지정",
                    ],
                ),
                0xffcf7e,
                12,
                true,
                true,
            );
            top += 22;
        }
    }
    if a.work.tool == Tool::Pick && top + 28 <= r.bottom - 4 {
        let c = a.work.brush.rgb;
        paint::boxy(dc, rect(r.left + 12, top + 2, 32, 22), paint::hex(c), 5);
        tool_label(
            l,
            dc,
            rect(r.left + 54, top, inner - 50, 26),
            &hex_color(c),
            0xffffff,
            13,
            false,
            false,
        );
    }
}

pub(crate) fn hint(a: &App, id: &str) -> Option<(&'static str, &'static str)> {
    let l = a.work.lang();
    if id == "layer.sampling" {
        return Some((
            tr(
                l,
                [
                    "設為參考圖層",
                    "设为参考图层",
                    "参照レイヤーに設定",
                    "Set as reference",
                    "참조 레이어로 설정",
                ],
            ),
            tr(
                l,
                [
                    "切換所選圖層的取樣標記。此標記不改變交稿時的可見性。",
                    "切换所选图层的取样标记。此标记不改变导出可见性。",
                    "選択したレイヤーを参照レイヤーに設定します。もう一度押すと解除されます。書き出しには影響しません。",
                    "Toggle sampling for selected layers. This flag does not change export visibility.",
                    "선택한 레이어의 참조 표시를 켜거나 끕니다. 내보내기 표시 상태는 바뀌지 않습니다.",
                ],
            ),
        ));
    }
    if let Some(source) = OPTIONS.into_iter().find(|s| s.command() == id) {
        let body = if smart(a) {
            [
                "選擇來源後改用一般油漆桶，保留原有智慧鋪色設定。",
                "选择来源后改用普通油漆桶，保留原有智能铺色设置。",
                "参照先を選ぶと通常の塗りつぶしに切り替わります。下塗りのリンクは残ります。",
                "Choosing a source switches to regular fill and keeps the smart flats link.",
                "참조 대상을 선택하면 일반 채우기로 바뀝니다. 스마트 밑색 연결은 유지됩니다.",
            ]
        } else {
            match source {
                SampleSource::Current => [
                    "填色、自動選取與滴管只讀取目前圖層。",
                    "填色、自动选择和吸管只读取当前图层。",
                    "塗りつぶし・自動選択・スポイトで編集中のレイヤーのみを参照します。",
                    "Fill, wand and eyedropper read the current layer only.",
                    "채우기, 자동 선택, 스포이트에서 현재 레이어만 참조합니다.",
                ],
                SampleSource::Reference => [
                    "先在圖層面板標記線稿，再到空白圖層填色。自動選取與滴管共用此來源。",
                    "先在图层面板标记线稿，再到空白图层填色。自动选择和吸管共用此来源。",
                    "線画を参照レイヤーに設定すると、別のレイヤーに色を塗れます。自動選択とスポイトも同じ参照先を使います。",
                    "Flag ink in Layers, then fill on a blank layer. Wand and eyedropper share this source.",
                    "선화를 참조로 지정하고 빈 레이어를 채웁니다. 자동 선택과 스포이트도 같은 대상을 사용합니다.",
                ],
                _ => [
                    "填色、自動選取與滴管讀取所有可見圖層，不包含紙張底色。",
                    "填色、自动选择和吸管读取所有可见图层，不包含纸张底色。",
                    "表示中のレイヤーをすべて参照します。用紙の色は含みません。",
                    "Fill, wand and eyedropper read visible layers without paper colour.",
                    "채우기, 자동 선택, 스포이트는 용지색을 제외한 표시 레이어를 참조합니다.",
                ],
            }
        };
        return Some((source.title(l), tr(l, body)));
    }
    let body = match id {
        "bucket.target" => [
            "切換透明、白色、透明與白色或目前前景色。僅透明會保留白色亮部。",
            "切换透明、白色、透明和白色或当前前景色。仅透明会保留白色高光。",
            "透明のみ・白のみ・透明と白・描画色を切り替えます。白いハイライトを残すには「透明のみ」を選びます。",
            "Cycle transparent, white, both or foreground. Transparent only protects highlights.",
            "투명, 흰색, 둘 다 또는 그리기색으로 바꿉니다. 하이라이트를 보호하려면 투명만 선택하세요.",
        ],
        "sampling.diameter" => [
            "調整補色時的筆刷直徑，需完全覆蓋漏色處。",
            "调整补色笔刷直径，需完全覆盖漏色处。",
            "塗り残し全体が収まるようにブラシサイズを調整します。",
            "Cover each unfilled area completely with this brush.",
            "틈 전체를 덮도록 브러시 크기를 설정합니다.",
        ],
        "sampling.opacity" => [
            "設定填充不透明度，保留畫筆原有設定。",
            "设置填充不透明度，保留画笔原有设置。",
            "ブラシとは別に塗りつぶしの不透明度を指定します。",
            "Set fill opacity independently of the drawing brush.",
            "브러시와 별도로 채우기 불투명도를 설정합니다.",
        ],
        "sampling.antialias" => [
            "平滑填充與自動選取的邊緣。",
            "平滑填充和自动选择的边缘。",
            "塗りつぶしと自動選択の境界を滑らかにします。",
            "Smooth fill and wand edges.",
            "채우기와 자동 선택의 경계를 부드럽게 합니다.",
        ],
        "sampling.vector_path" => [
            "使用可編輯的向量中心線判斷邊界。",
            "使用可编辑的矢量中心线判断边界。",
            "編集できるベクター線では、線の中心で塗り止まります。",
            "Use editable vector paths as boundaries.",
            "편집 가능한 벡터 중심선을 경계로 사용합니다.",
        ],
        "sampling.fill_contiguous" => [
            "關閉後也會填滿其他不相連的相近色。",
            "关闭后也会填充不相连的相似色。",
            "オフにすると、離れた場所の同じ色も塗りつぶします。",
            "Turn off to fill disconnected matching colours too.",
            "끄면 떨어진 비슷한 색도 채웁니다.",
        ],
        "tolerance" => [
            "調高數值可包含更多近似顏色。",
            "调高数值可包含更多近似颜色。",
            "値を大きくするほど、対象となる色の幅が広がります。",
            "Raise to include more similar colours.",
            "값을 높여 비슷한 색을 더 많이 포함합니다.",
        ],
        "sampling.gap" => [
            "暫時視線稿小缺口為封閉，保留原始線條。",
            "临时封闭线稿的小缺口，保留原始线条。",
            "元の線画を変えずに、小さな隙間を閉じて塗りつぶします。",
            "Bridge gaps when detecting regions without modifying the ink.",
            "선화를 수정하지 않고 작은 틈을 닫아 영역을 감지합니다.",
        ],
        "sampling.expand" => [
            "正值擴大範圍，負值縮小範圍。",
            "正值扩大范围，负值缩小范围。",
            "正の値で領域を広げ、負の値で縮めます。",
            "Positive values expand the result. Negative values shrink it.",
            "양수는 영역을 넓히고 음수는 줄입니다.",
        ],
        "sampling.contiguous" => [
            "關閉後，自動選取也包含互不相連的近似色。",
            "关闭后，自动选择也包含互不相连的近似色。",
            "オフにすると、離れた場所の近い色も選択します。",
            "Turn off to include matching colours in disconnected areas.",
            "끄면 떨어진 곳의 비슷한 색도 선택합니다.",
        ],
        "flat.regular" => [
            "改用一般填色與上方的取樣來源。",
            "改用普通填色和上方的取样来源。",
            "上の参照先を使う通常の塗りつぶしに切り替えます。",
            "Switch to regular fill using the source above.",
            "위 참조 대상을 이용하는 일반 채우기로 전환합니다.",
        ],
        "flat.fill" => [
            "繼續依指定線稿鋪色。",
            "继续按指定线稿铺色。",
            "指定した線画を使って下塗りします。",
            "Use the linked ink for smart flats.",
            "지정한 선화로 스마트 밑색을 채웁니다.",
        ],
        _ => return None,
    };
    Some((row_name(l, id), tr(l, body)))
}
