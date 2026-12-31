//! Photoshop 6+ type tool setting (8BIM TySh). The regular pixel channels
//! remain the source of the displayed appearance until the user edits text.
//! See https://www.adobe.com/devnet-apps/photoshop/fileformatashtml/
use super::*;
use rust_motion_psd::{
    Descriptor, TaggedBlock, VersionedDescriptor,
    descriptor::{Id, UnicodeString, Value},
};

fn type_transform(item: &Lettering) -> Option<[f64; 6]> {
    // A single TySh would erase the other blocks on the next native edit.
    item.partial_text_frame().is_none().then_some(())?;
    let ComicObject::Text(t) = item.object() else {
        return None;
    };
    let m = item.transform();
    // TySh holds an affine basis followed by the transformed text baseline.
    if t.stroke != 0 || m.x_axis.z != 0. || m.y_axis.z != 0. || m.z_axis.z != 1. {
        return None;
    }
    let [dx, dy] = anchor(t, item.text_bounds()?);
    let origin = m * glam::DVec3::new(
        f64::from(t.at[0]) + f64::from(dx),
        f64::from(t.at[1]) + f64::from(dy),
        1.,
    );
    let values = [
        m.x_axis.x, m.x_axis.y, m.y_axis.x, m.y_axis.y, origin.x, origin.y,
    ];
    valid_transform(values).then_some(values)
}

fn valid_transform([a, b, c, d, x, y]: [f64; 6]) -> bool {
    [a, b, c, d].into_iter().all(|v| v.abs() <= 1024.)
        && (a * d - b * c).abs() > 1e-8
        && x.abs() <= 1e6
        && y.abs() <= 1e6
}

pub(super) fn supported(item: &Lettering, kind: Photoshop) -> bool {
    matches!(kind, Photoshop::Psd | Photoshop::Psb) && type_transform(item).is_some()
}

// Only update settings that can be reconstructed in full. In particular,
// imported third-party styles, warp data and descriptor extensions survive
// in the untouched source-copy path, never replaced by our basic template.
pub(super) fn replace_original(
    block: &TaggedBlock,
    prior: &Lettering,
    edited: &Lettering,
) -> Option<TaggedBlock> {
    if &block.key != b"TySh"
        || !supported(prior, Photoshop::Psd)
        || !supported(edited, Photoshop::Psd)
    {
        return None;
    }
    let (desc, _) = VersionedDescriptor::parse_prefix(block.data.get(52..)?).ok()?;
    let Value::Integer(index) = desc.descriptor.get("TextIndex")? else {
        return None;
    };
    if *index < 0 || encode(prior, *index).data != block.data {
        return None;
    }
    Some(encode(edited, *index))
}

fn enum_value(key: &str, value: &str) -> Value {
    Value::Enumerated {
        type_id: Id::new(key),
        value: Id::new(value),
    }
}

fn descriptor(class: &str) -> Descriptor {
    let mut d = Descriptor::new(class);
    d.name = UnicodeString::new_nul("");
    d
}

// EngineData strings contain UTF-16BE bytes, including a BOM. Escaping
// acts on bytes, even when a delimiter is only half of a CJK code unit.
fn string(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(b"(\xfe\xff");
    for b in s.encode_utf16().flat_map(u16::to_be_bytes) {
        if matches!(b, b'(' | b')' | b'\\') {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.push(b')');
}

// Windows family name, PostScript name, localized family name.
const FONT_NAMES: &[(&str, &str, &str)] = &[
    ("Arial", "ArialMT", "Arial"),
    ("Times New Roman", "TimesNewRomanPSMT", "Times New Roman"),
    (
        "Microsoft JhengHei",
        "MicrosoftJhengHeiRegular",
        "微軟正黑體",
    ),
    ("Microsoft YaHei", "MicrosoftYaHei", "微软雅黑"),
    ("Segoe UI", "SegoeUI", "Segoe UI"),
    ("MS Mincho", "MS-Mincho", "ＭＳ 明朝"),
    ("MS PMincho", "MS-PMincho", "ＭＳ Ｐ明朝"),
    ("MS Gothic", "MS-Gothic", "ＭＳ ゴシック"),
    ("MS PGothic", "MS-PGothic", "ＭＳ Ｐゴシック"),
    ("MS UI Gothic", "MS-UIGothic", "MS UI Gothic"),
    ("Meiryo", "Meiryo", "メイリオ"),
    ("Meiryo UI", "MeiryoUI", "Meiryo UI"),
    ("Yu Gothic", "YuGothic-Regular", "游ゴシック"),
    ("Yu Gothic Medium", "YuGothic-Medium", "游ゴシック Medium"),
    ("Yu Gothic UI", "YuGothicUI-Regular", "Yu Gothic UI"),
    ("Yu Mincho", "YuMincho-Regular", "游明朝"),
    ("BIZ UDGothic", "BIZ-UDGothic", "BIZ UDゴシック"),
    ("BIZ UDPGothic", "BIZ-UDPGothic", "BIZ UDPゴシック"),
    (
        "BIZ UDMincho Medium",
        "BIZ-UDMincho-Medium",
        "BIZ UD明朝 Medium",
    ),
    (
        "BIZ UDPMincho Medium",
        "BIZ-UDPMincho-Medium",
        "BIZ UDP明朝 Medium",
    ),
];

fn postscript(family: &str) -> &str {
    FONT_NAMES
        .iter()
        .find(|&&(en, _, local)| family == en || family == local)
        .map_or(family, |x| x.1)
}
fn windows_family(ps: &str) -> &str {
    FONT_NAMES
        .iter()
        .find(|&&(_, name, _)| ps == name)
        .map_or(ps, |x| x.0)
}

fn engine(t: &TextBlock, content: &str, bounds: [f32; 4]) -> Vec<u8> {
    let mut out = b"\n\n<< /EngineDict << /Editor << /Text ".to_vec();
    string(&mut out, &format!("{content}\r"));
    let justification = match t.align {
        TextAlign::Start => 0,
        TextAlign::End => 1,
        TextAlign::Center => 2,
    };
    let props = format!(
        "<< /Justification {justification} /AutoHyphenate false /AutoLeading 1.2 /LeadingType 0 /EveryLineComposer false >>"
    );
    let para = format!(
        "<< /ParagraphSheet << /DefaultStyleSheet 0 /Properties {props} >> /Adjustments << /Axis [ 1.0 0.0 1.0 ] /XY [ 0.0 0.0 ] >> >> "
    );
    out.extend_from_slice(b" >> /ParagraphRun << /DefaultRunData << /ParagraphSheet << /DefaultStyleSheet 0 /Properties << >> >> >> /RunArray [ ");
    let mut lengths = String::new();
    for line in content.split('\r') {
        out.extend_from_slice(para.as_bytes());
        lengths.push_str(&format!("{} ", line.encode_utf16().count() + 1));
    }
    let size = t.size;
    let leading = f32::from(size) * f32::from(t.leading) / 100.;
    let bold = t.bold;
    let italic = t.italic;
    let [r, g, b] = t.color.map(|v| f32::from(v) / 255.);
    let style = format!(
        "<< /Font 0 /FontSize {size}.0 /FauxBold {bold} /FauxItalic {italic} /AutoLeading false /Leading {leading:.4} /HorizontalScale 1.0 /VerticalScale 1.0 /Tracking 0 /AutoKerning true /Kerning 0 /BaselineShift 0.0 /Ligatures true /BaselineDirection 2 /StyleRunAlignment 2 /Language 0 /FillFlag true /StrokeFlag false /FillColor << /Type 1 /Values [ 1.0 {r:.6} {g:.6} {b:.6} ] >> >>"
    );
    let n = content.encode_utf16().count() + 1;
    let (writing, procession) = if t.vertical { (2, 1) } else { (0, 0) };
    let shape = u8::from(t.wrap != 0);
    let layout = if t.wrap == 0 {
        "/PointBase [ 0.0 0.0 ]".to_owned()
    } else {
        let [x, y, r, b] = bounds;
        let cross = if t.vertical { r - x } else { b - y };
        let space = cross + f32::from(size);
        let (w, h) = if t.vertical {
            (space, f32::from(t.wrap))
        } else {
            (f32::from(t.wrap), space)
        };
        format!("/BoxBounds [ 0.0 0.0 {w:.3} {h:.3} ]")
    };
    out.extend_from_slice(format!("] /RunLengthArray [ {lengths}] /IsJoinable 1 >>
/StyleRun << /DefaultRunData << /StyleSheet << /StyleSheetData << >> >> >> /RunArray [ << /StyleSheet << /StyleSheetData {style} >> >> ] /RunLengthArray [ {n} ] /IsJoinable 2 >>
/AntiAlias 3 /UseFractionalGlyphWidths true
/Rendered << /Version 1 /Shapes << /WritingDirection {writing} /Children [ << /ShapeType {shape} /Procession {procession} /Lines << /WritingDirection {writing} /Children [ ] >> /Cookie << /Photoshop << /ShapeType {shape} {layout} /Base << /ShapeType {shape} /TransformPoint0 [ 1.0 0.0 ] /TransformPoint1 [ 0.0 1.0 ] /TransformPoint2 [ 0.0 0.0 ] >> >> >> >> ] >> >> >> ").as_bytes());
    let mut resources =
        b"<< /TheNormalStyleSheet 0 /TheNormalParagraphSheet 0 /ParagraphSheetSet [ << /Name "
            .to_vec();
    string(&mut resources, "Normal RGB");
    resources.extend_from_slice(
        format!(" /DefaultStyleSheet 0 /Properties {props} >> ] /StyleSheetSet [ << /Name ")
            .as_bytes(),
    );
    string(&mut resources, "Normal RGB");
    resources.extend_from_slice(
        format!(" /StyleSheetData {style} >> ] /FontSet [ << /Name ").as_bytes(),
    );
    string(&mut resources, postscript(&t.family));
    resources.extend_from_slice(b" /Script 0 /FontType 1 /Synthetic 0 >> << /Name ");
    string(&mut resources, "AdobeInvisFont");
    resources.extend_from_slice(b" /Script 0 /FontType 0 /Synthetic 0 >> ] /SuperscriptSize .583 /SuperscriptPosition .333 /SubscriptSize .583 /SubscriptPosition .333 /SmallCapSize .7 >> ");
    out.extend_from_slice(b"/ResourceDict ");
    out.extend_from_slice(&resources);
    out.extend_from_slice(b"/DocumentResources ");
    out.extend_from_slice(&resources);
    out.extend_from_slice(b">>");
    out
}

// Point text starts at a baseline. Irism stores the upper-left corner
// of the whole block, including all right-to-left vertical columns.
fn anchor(t: &TextBlock, bounds: [f32; 4]) -> [f32; 2] {
    if t.wrap != 0 {
        return [0., 0.];
    }
    let [l, top, r, b] = bounds;
    let align = match t.align {
        TextAlign::Start => 0.,
        TextAlign::Center => 0.5,
        TextAlign::End => 1.,
    };
    let em = f32::from(t.size);
    if t.vertical {
        let lines = t
            .content
            .replace("\r\n", "\n")
            .matches(['\r', '\n'])
            .count();
        let step = (em * f32::from(t.leading) / 100.).round();
        [em * 0.5 + lines as f32 * step, align * (b - top)]
    } else {
        [align * (r - l), em * 0.85]
    }
}

pub(super) fn encode(item: &Lettering, index: i32) -> TaggedBlock {
    let ComicObject::Text(t) = item.object() else {
        unreachable!()
    };
    let bounds = item.text_bounds().unwrap();
    let transform = type_transform(item).expect("preflight checked affine text");
    let content = t.content.replace("\r\n", "\r").replace('\n', "\r");
    let text = descriptor("TxLr")
        .with("Txt ", Value::Text(UnicodeString::new_nul(&content)))
        .with("textGridding", enum_value("textGridding", "None"))
        .with(
            "Ornt",
            enum_value("Ornt", if t.vertical { "Vrtc" } else { "Hrzn" }),
        )
        .with("AntA", enum_value("Annt", "AnSm"))
        .with("TextIndex", Value::Integer(index))
        .with("EngineData", Value::RawData(engine(t, &content, bounds)));
    let warp = descriptor("warp")
        .with("warpStyle", enum_value("warpStyle", "warpNone"))
        .with("warpValue", Value::Double(0.))
        .with("warpPerspective", Value::Double(0.))
        .with("warpPerspectiveOther", Value::Double(0.))
        .with("warpRotate", enum_value("Ornt", "Hrzn"));
    let mut data = 1u16.to_be_bytes().to_vec();
    data.extend(transform.into_iter().flat_map(f64::to_be_bytes));
    data.extend(50u16.to_be_bytes());
    data.extend(VersionedDescriptor::new(text).to_bytes());
    data.extend(1u16.to_be_bytes());
    data.extend(VersionedDescriptor::new(warp).to_bytes());
    data.extend([0; 16]);
    data.resize(data.len().next_multiple_of(4), 0);
    TaggedBlock::new(*b"TySh", data)
}

// EngineData is a nested, byte-oriented dictionary. Look up exact keys inside
// their parent object: "/Font" is not "/FontSize", and strings may contain
// bytes that look like keys, brackets or closing dictionaries.
#[derive(PartialEq)]
enum Field<'a> {
    Dict(std::collections::BTreeMap<&'a str, Field<'a>>),
    List(Vec<Field<'a>>),
    Word(&'a str),
    String(&'a [u8]),
}

fn word<'a>(s: &mut &'a [u8]) -> Option<&'a str> {
    let n = s
        .iter()
        .position(|b| b.is_ascii_whitespace() || b"/()<>[]".contains(b))
        .unwrap_or(s.len());
    if n == 0 {
        return None;
    }
    let (value, tail) = s.split_at(n);
    *s = tail;
    std::str::from_utf8(value).ok()
}

impl<'a> Field<'a> {
    fn parse(s: &mut &'a [u8], depth: usize, budget: &mut usize) -> Option<Self> {
        if depth > 32 || *budget == 0 {
            return None;
        }
        *budget -= 1;
        *s = s.trim_ascii_start();
        if let Some(tail) = s.strip_prefix(b"<<") {
            *s = tail;
            let mut fields = std::collections::BTreeMap::new();
            loop {
                *s = s.trim_ascii_start();
                if let Some(tail) = s.strip_prefix(b">>") {
                    *s = tail;
                    return Some(Self::Dict(fields));
                }
                *s = s.strip_prefix(b"/")?;
                let key = word(s)?;
                if fields
                    .insert(key, Self::parse(s, depth + 1, budget)?)
                    .is_some()
                {
                    return None;
                }
            }
        }
        if let Some(tail) = s.strip_prefix(b"[") {
            *s = tail;
            let mut fields = vec![];
            loop {
                *s = s.trim_ascii_start();
                if let Some(tail) = s.strip_prefix(b"]") {
                    *s = tail;
                    return Some(Self::List(fields));
                }
                fields.push(Self::parse(s, depth + 1, budget)?);
            }
        }
        if let Some(tail) = s.strip_prefix(b"(") {
            let mut escape = false;
            for (n, &b) in tail.iter().enumerate() {
                if !escape && b == b')' {
                    *s = &tail[n + 1..];
                    return Some(Self::String(&tail[..n]));
                }
                escape = !escape && b == b'\\';
            }
            return None;
        }
        Some(Self::Word(word(s)?))
    }
    fn get(&self, key: &str) -> Option<&Self> {
        let Self::Dict(dict) = self else { return None };
        dict.get(key)
    }
    fn list(&self) -> Option<&[Self]> {
        let Self::List(items) = self else { return None };
        Some(items)
    }
    fn number(&self) -> Option<f32> {
        let Self::Word(s) = self else { return None };
        let n = s.parse::<f32>().ok()?;
        n.is_finite().then_some(n)
    }
    fn number_or(&self, key: &str, default: f32) -> Option<f32> {
        self.get(key).map_or(Some(default), Self::number)
    }
    fn index(&self) -> Option<usize> {
        let Self::Word(s) = self else { return None };
        s.parse().ok()
    }
    fn flag(&self, key: &str, default: bool) -> Option<bool> {
        match self.get(key) {
            Some(Self::Word("true")) => Some(true),
            Some(Self::Word("false")) => Some(false),
            None => Some(default),
            _ => None,
        }
    }
    fn text(&self) -> Option<String> {
        let Self::String(data) = self else {
            return None;
        };
        let mut bytes = Vec::new();
        let mut src = data.strip_prefix(b"\xfe\xff")?.iter().copied();
        while let Some(c) = src.next() {
            bytes.push(if c == b'\\' { src.next()? } else { c });
            if bytes.len() > 2 * (TEXT_UNITS + 2) {
                return None;
            }
        }
        let (pairs, tail) = bytes.as_chunks::<2>();
        if !tail.is_empty() {
            return None;
        }
        String::from_utf16(
            &pairs
                .iter()
                .copied()
                .map(u16::from_be_bytes)
                .collect::<Vec<_>>(),
        )
        .ok()
    }
    fn runs(&self, key: &str, n: usize) -> Option<&[Self]> {
        let source = self.get(key)?;
        let runs = source.get("RunArray")?.list()?;
        let lengths = source.get("RunLengthArray")?.list()?;
        if runs.is_empty() || runs.len() != lengths.len() {
            return None;
        }
        let mut remaining = n;
        for v in lengths {
            let length = v.index()?;
            if length == 0 {
                return None;
            }
            remaining = remaining.checked_sub(length)?;
        }
        (remaining == 0).then_some(runs)
    }
}

fn style(t: &mut TextBlock, mut data: &[u8]) -> Option<[f32; 2]> {
    let mut budget = 300_000;
    let root = Field::parse(&mut data, 0, &mut budget)?;
    if !data.iter().all(|&c| c == 0 || c.is_ascii_whitespace()) {
        return None;
    }
    let e = root.get("EngineDict")?;
    let typed = e.get("Editor")?.get("Text")?.text()?;
    let n = typed.encode_utf16().count();
    let normalized = typed.replace("\r\n", "\r").replace('\r', "\n");
    if normalized.strip_suffix('\n').unwrap_or(&normalized) != t.content {
        return None;
    }
    let styles = e.runs("StyleRun", n)?;
    // The editor supports one style. Do not apply the first style over an
    // entire mixed-font layer on the next edit. Identical split runs are safe.
    if !styles.iter().all(|v| v == &styles[0]) {
        return None;
    }
    let run = styles[0].get("StyleSheet")?.get("StyleSheetData")?;
    let size = run.get("FontSize")?.number()?;
    if !(4.0..=1024.0).contains(&size) {
        return None;
    }
    t.size = size.round() as u16;
    let index = run.get("Font").map_or(Some(0), Field::index)?;
    let fonts = root
        .get("ResourceDict")
        .or_else(|| root.get("DocumentResources"))?
        .get("FontSet")?
        .list()?;
    let family = fonts.get(index)?.get("Name")?.text()?;
    if family == "AdobeInvisFont" {
        return None;
    }
    t.family = windows_family(&family).to_owned();
    t.bold = run.flag("FauxBold", false)?;
    t.italic = run.flag("FauxItalic", false)?;
    if !run.flag("FillFlag", true)?
        || run.flag("StrokeFlag", false)?
        || run.flag("Underline", false)?
        || run.flag("Strikethrough", false)?
    {
        return None;
    }
    for key in [
        "Tracking",
        "Kerning",
        "BaselineShift",
        "FontCaps",
        "FontBaseline",
        "Tsume",
    ] {
        if run.number_or(key, 0.)? != 0. {
            return None;
        }
    }
    for key in ["HorizontalScale", "VerticalScale"] {
        if run.number_or(key, 1.)? != 1. {
            return None;
        }
    }
    let paragraphs = e.runs("ParagraphRun", n)?;
    let props = paragraphs[0].get("ParagraphSheet")?.get("Properties")?;
    for para in &paragraphs[1..] {
        if para.get("ParagraphSheet")?.get("Properties")? != props {
            return None;
        }
    }
    for key in [
        "FirstLineIndent",
        "StartIndent",
        "EndIndent",
        "SpaceBefore",
        "SpaceAfter",
    ] {
        if props.number_or(key, 0.)? != 0. {
            return None;
        }
    }
    t.align = match props.number_or("Justification", 0.)? {
        0. => TextAlign::Start,
        1. => TextAlign::End,
        2. => TextAlign::Center,
        _ => return None,
    };
    if run.flag("AutoLeading", false)? {
        t.leading = (props.number_or("AutoLeading", 1.2)? * 100.).round() as u16;
    } else if let Some(lead) = run.get("Leading") {
        t.leading = (100. * lead.number()? / size).round() as u16;
    }
    if let Some(fill) = run.get("FillColor") {
        let channel = |field: &Field<'_>| {
            let v = field.number()?;
            (0.0..=1.).contains(&v).then(|| (255. * v).round() as u8)
        };
        let values = fill.get("Values")?.list()?;
        if values.first()?.number()? != 1. {
            return None;
        }
        t.color = match (fill.get("Type")?.index()?, values) {
            (1, [_, r, g, b]) => [channel(r)?, channel(g)?, channel(b)?],
            (0, [_, gray]) => [channel(gray)?; 3],
            _ => return None,
        };
    }
    let Some(shapes) = e.get("Rendered").and_then(|r| r.get("Shapes")) else {
        return Some([0., 0.]);
    };
    if let Some(dir) = shapes.get("WritingDirection") {
        if dir.index()? != if t.vertical { 2 } else { 0 } {
            return None;
        }
    }
    let [shape] = shapes.get("Children")?.list()? else {
        return None;
    };
    let style = shape.get("Cookie")?.get("Photoshop")?;
    match style.get("ShapeType")?.index()? {
        0 => {
            let Some(base) = style.get("PointBase") else {
                return Some([0., 0.]);
            };
            let [x, y] = base.list()? else { return None };
            Some([x.number()?, y.number()?])
        }
        1 => {
            let [l, top, r, b] = style.get("BoxBounds")?.list()? else {
                return None;
            };
            let [l, top, r, b] = [l.number()?, top.number()?, r.number()?, b.number()?];
            if l >= r || top >= b {
                return None;
            }
            t.wrap = if t.vertical { b - top } else { r - l }.round() as u16;
            (t.wrap != 0).then_some([l, top])
        }
        _ => None,
    }
}

pub(super) fn decode(block: &TaggedBlock, dims: [usize; 2], rect: Rect) -> Option<Lettering> {
    let data = &block.data;
    if &block.key != b"TySh"
        || data.len() > 4 * 1024 * 1024
        || data.get(..2)? != [0, 1]
        || data.get(50..52)? != [0, 50]
    {
        return None;
    }
    let mut transform = [0.; 6];
    for (dst, chunk) in transform.iter_mut().zip(data[2..50].as_chunks::<8>().0) {
        *dst = f64::from_be_bytes(*chunk);
    }
    if !valid_transform(transform) {
        return None;
    }
    let (text, n) = VersionedDescriptor::parse_prefix(&data[52..]).ok()?;
    let text = text.descriptor;
    if !text.class_id.is("TxLr") || data.get(52 + n..54 + n)? != [0, 1] {
        return None;
    }
    let (warp, k) = VersionedDescriptor::parse_prefix(&data[54 + n..]).ok()?;
    if data.len() < 54 + n + k + 16
        || !matches!(warp.descriptor.get("warpStyle"),Some(Value::Enumerated{value,..}) if value.is("warpNone"))
    {
        return None;
    }
    let Value::Text(s) = text.get("Txt ")? else {
        return None;
    };
    let units = s.0.strip_suffix(&[0]).unwrap_or(&s.0);
    if units.len() > TEXT_UNITS {
        return None;
    }
    let Value::Enumerated { type_id, value } = text.get("Ornt")? else {
        return None;
    };
    if !type_id.is("Ornt") || !(value.is("Vrtc") || value.is("Hrzn")) {
        return None;
    }
    let mut t = TextBlock {
        content: String::from_utf16(units)
            .ok()?
            .replace("\r\n", "\n")
            .replace('\r', "\n"),
        vertical: value.is("Vrtc"),
        ..TextBlock::default()
    };
    let Value::RawData(bytes) = text.get("EngineData")? else {
        return None;
    };

    let [offset_x, offset_y] = style(&mut t, bytes)?;
    let [a, b, c, d, x, y] = transform;
    let linear = glam::DMat2::from_cols_array(&[a, b, c, d]);
    let anchor_page =
        glam::DVec2::new(x, y) + linear * glam::DVec2::new(offset_x.into(), offset_y.into());
    // The editor needs an untransformed canvas for later glyph replacement.
    // Invert the cached pixel rectangle relative to the text baseline. Offset
    // the working frame if the inverse rectangle would be outside the page.
    let mut lo = glam::DVec2::splat(f64::INFINITY);
    let mut hi = glam::DVec2::splat(f64::NEG_INFINITY);
    let inverse = linear.inverse();
    for x in [rect.left, rect.right] {
        for y in [rect.top, rect.bottom] {
            let point = inverse * (glam::DVec2::new(x.into(), y.into()) - anchor_page);
            lo = lo.min(point);
            hi = hi.max(point);
        }
    }
    let mut pivot = anchor_page;
    let mut source = dims;
    if linear != glam::DMat2::IDENTITY {
        let extent = (hi - lo).ceil();
        source = [
            dims[0].max(extent.x as usize),
            dims[1].max(extent.y as usize),
        ];
        if !shape_ok(source[0], source[1]) {
            return None;
        }
        pivot = pivot
            .max(-lo)
            .min(glam::DVec2::new(source[0] as f64, source[1] as f64) - hi);
    }
    let bounds = [
        (lo.x + pivot.x) as f32,
        (lo.y + pivot.y) as f32,
        (hi.x + pivot.x) as f32,
        (hi.y + pivot.y) as f32,
    ];
    let [dx, dy] = anchor(&t, bounds);
    t.at = [
        (pivot.x - f64::from(dx)) as f32,
        (pivot.y - f64::from(dy)) as f32,
    ];
    let mut item = Lettering::from_psd_text(t, source, bounds)?;
    let translate = anchor_page - linear * pivot;
    item.apply_transform(glam::DMat3::from_cols(
        linear.x_axis.extend(0.),
        linear.y_axis.extend(0.),
        translate.extend(1.),
    ));
    item.valid().then_some(item)
}
