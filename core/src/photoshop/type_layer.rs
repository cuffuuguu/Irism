//! Photoshop 6+ type tool setting (8BIM TySh). The regular pixel channels
//! remain the source of the displayed appearance until the user edits text.
//! See https://www.adobe.com/devnet-apps/photoshop/fileformatashtml/
use super::*;
use rust_motion_psd::{
    Descriptor, TaggedBlock, VersionedDescriptor,
    descriptor::{Id, UnicodeString, Value},
};

pub(super) fn supported(item: &Lettering, kind: Photoshop) -> bool {
    matches!(kind, Photoshop::Psd | Photoshop::Psb)
        && matches!(item.object(), ComicObject::Text(t) if t.stroke == 0)
        && item.transform().x_axis == glam::DVec3::X
        && item.transform().y_axis == glam::DVec3::Y
        && item.transform().z_axis.z == 1.
        && item.transform().z_axis.abs().max_element() < 1e6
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

fn postscript(family: &str) -> &str {
    match family {
        "Arial" => "ArialMT",
        "Times New Roman" => "TimesNewRomanPSMT",
        "Microsoft JhengHei" | "微軟正黑體" => "MicrosoftJhengHeiRegular",
        "Microsoft YaHei" | "微软雅黑" => "MicrosoftYaHei",
        "Segoe UI" => "SegoeUI",
        _ => family,
    }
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
    let [dx, dy] = anchor(t, bounds);
    let offset = item.transform().z_axis;
    let transform = [
        1.,
        0.,
        0.,
        1.,
        f64::from(t.at[0]) + f64::from(dx) + offset.x,
        f64::from(t.at[1]) + f64::from(dy) + offset.y,
    ];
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

// Read only the scalar fields supported by the one-style text editor.
// Work on byte slices: EngineData is not UTF-8, and quoted strings may
// contain arbitrary bytes, including slashes and escaped parentheses.
fn after<'a>(bytes: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let pos = bytes.windows(key.len()).position(|w| w == key)?;
    Some(bytes[pos + key.len()..].trim_ascii_start())
}
fn words<'a>(data: &'a [u8], key: &[u8]) -> Option<impl Iterator<Item = &'a str>> {
    let tail = after(data, key)?;
    let tail = tail.strip_prefix(b"[").unwrap_or(tail);
    let end = tail.iter().position(|&b| matches!(b, b'/' | b'>' | b']'))?;
    Some(
        std::str::from_utf8(&tail[..end])
            .ok()?
            .split_ascii_whitespace(),
    )
}
fn number(data: &[u8], key: &[u8]) -> Option<f32> {
    let v = words(data, key)?.next()?.parse::<f32>().ok()?;
    v.is_finite().then_some(v)
}
fn quoted(bytes: &[u8]) -> Option<(String, &[u8])> {
    let data = bytes.strip_prefix(b"(\xfe\xff")?;
    let mut units = Vec::new();
    let mut escaped = false;
    for (i, &b) in data.iter().enumerate() {
        if !escaped && b == b')' {
            let (chunks, rem) = units.as_chunks::<2>();
            if !rem.is_empty() {
                return None;
            }
            let chars = chunks
                .iter()
                .copied()
                .map(u16::from_be_bytes)
                .collect::<Vec<_>>();
            return Some((String::from_utf16(&chars).ok()?, &data[i + 1..]));
        }
        if !escaped && b == b'\\' {
            escaped = true;
            continue;
        }
        escaped = false;
        units.push(b);
        if units.len() > 2 * (TEXT_UNITS + 1) {
            return None;
        }
    }
    None
}

fn style(t: &mut TextBlock, data: &[u8]) -> Option<()> {
    let (typed, body) = quoted(after(after(data, b"/Editor")?, b"/Text")?)?;
    if typed
        .strip_suffix('\r')
        .unwrap_or(&typed)
        .replace('\r', "\n")
        != t.content
    {
        return None;
    }
    let runs = after(after(body, b"/StyleRun")?, b"/RunArray")?;
    // The following resource dictionary holds default styles, not
    // overrides for the visible run. Never pick up values from there.
    let run = &runs[..runs.windows(15).position(|s| s == b"/RunLengthArray")?];
    let size = number(run, b"/FontSize")?;
    t.size = size.round() as u16;
    let index = number(run, b"/Font ").unwrap_or(0.) as usize;
    if index > 255 {
        return None;
    }
    let mut fonts = after(body, b"/FontSet")?;
    for _ in 0..=index {
        let (name, tail) = quoted(after(fonts, b"/Name")?)?;
        fonts = tail;
        t.family = match name.as_str() {
            "ArialMT" => "Arial".into(),
            "TimesNewRomanPSMT" => "Times New Roman".into(),
            "MicrosoftJhengHeiRegular" => "Microsoft JhengHei".into(),
            "MicrosoftYaHei" => "Microsoft YaHei".into(),
            "SegoeUI" => "Segoe UI".into(),
            _ => name,
        };
    }
    let flag = |key: &[u8]| after(run, key).is_some_and(|v| v.starts_with(b"true"));
    t.bold = flag(b"/FauxBold");
    t.italic = flag(b"/FauxItalic");
    if flag(b"/StrokeFlag") {
        return None;
    }
    if !flag(b"/AutoLeading")
        && let Some(lead) = number(run, b"/Leading")
        && lead > 0.
    {
        t.leading = (100. * lead / size).round() as u16;
    }
    if let Some(fill) = after(run, b"/FillColor")
        && number(fill, b"/Type") == Some(1.)
    {
        let mut values = words(fill, b"/Values")?.skip(1);
        for c in &mut t.color {
            let v = values.next()?.parse::<f32>().ok()?;
            if !(0. ..=1.).contains(&v) {
                return None;
            }
            *c = (255. * v).round() as u8;
        }
    }
    t.align = match number(body, b"/Justification").unwrap_or(0.) as i32 {
        1 => TextAlign::End,
        2 => TextAlign::Center,
        _ => TextAlign::Start,
    };
    if let Some(mut vals) = words(body, b"/BoxBounds") {
        let mut next = || vals.next()?.parse::<f32>().ok();
        let [l, top, r, b] = [next()?, next()?, next()?, next()?];
        t.wrap = if t.vertical { b - top } else { r - l }.round() as u16;
        if t.wrap == 0 {
            return None;
        }
    }
    Some(())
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
    if transform[..4] != [1., 0., 0., 1.] {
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
    style(&mut t, bytes)?;
    let bounds = [
        rect.left as f32,
        rect.top as f32,
        rect.right as f32,
        rect.bottom as f32,
    ];
    let [dx, dy] = anchor(&t, bounds);
    t.at = [
        (transform[4] - f64::from(dx)) as f32,
        (transform[5] - f64::from(dy)) as f32,
    ];
    Lettering::from_psd_text(t, dims, bounds)
}
