//! Literal settings import. Nothing from a source file is executed, treated as
//! a local path, or forwarded as an Irism command identifier.
use super::*;
use quick_xml::{XmlVersion, events::Event, reader::Reader};
use std::{collections::BTreeMap, io::Read};

const LIMIT: usize = 2 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;
const MAX_KEYS: usize = 256;

#[derive(Clone, Copy)]
enum Format {
    Csp,
    Photoshop,
    Krita,
    Gimp2,
    Gimp3,
    Display,
}

fn format(path: &std::path::Path) -> Option<Format> {
    let ext = path
        .extension()
        .or_else(|| path.file_name())?
        .to_str()?
        .to_ascii_lowercase();
    Some(match ext.as_str() {
        "khc" => Format::Csp,
        "kys" => Format::Photoshop,
        "shortcuts" => Format::Krita,
        "menurc" => Format::Gimp2,
        "shortcutsrc" => Format::Gimp3,
        "gimprc" => Format::Display,
        _ => return None,
    })
}

fn read(path: &std::path::Path, source: Format) -> Option<Parsed> {
    let file = std::fs::File::open(path).ok()?;
    let info = file.metadata().ok()?;
    if !info.is_file() || info.len() > LIMIT as u64 {
        return None;
    }
    let mut data = Vec::new();
    file.take((LIMIT + 1) as u64).read_to_end(&mut data).ok()?;
    if data.len() > LIMIT {
        return None;
    }
    if matches!(source, Format::Csp) {
        return parse_khc(&data);
    }
    let text = if data.starts_with(&[0xff, 0xfe]) || data.starts_with(&[0xfe, 0xff]) {
        let little = data[0] == 0xff;
        let (words, tail) = data[2..].as_chunks::<2>();
        if !tail.is_empty() {
            return None;
        }
        char::decode_utf16(words.iter().map(|&w| {
            if little {
                u16::from_le_bytes(w)
            } else {
                u16::from_be_bytes(w)
            }
        }))
        .collect::<Result<String, _>>()
        .ok()?
    } else {
        String::from_utf8(data).ok()?
    };
    if text.contains('\0') {
        return None;
    }
    parse(text.trim_start_matches('\u{feff}'), source)
}

// Win32 builds chords in precisely this modifier order. Do not cast a
// multi-key sequence, an unsupported modifier or a numpad key to a single key.
fn chord(raw: &str) -> Option<String> {
    if raw.len() > 80 {
        return None;
    }
    let text = raw.trim().to_ascii_uppercase();
    let mut rest = text.as_str();
    let mut flags = [false; 3];
    while rest.starts_with('<') || rest != "+" && rest.contains('+') {
        let (modifier, next) = if let Some(t) = rest.strip_prefix('<') {
            t.split_once('>')?
        } else {
            rest.split_once('+')?
        };
        let n = match modifier.trim() {
            "CTRL" | "CONTROL" | "CMD" | "COMMAND" | "PRIMARY" => 0,
            "SHIFT" => 1,
            "ALT" | "OPT" | "OPTION" => 2,
            _ => return None,
        };
        if flags[n] {
            return None;
        }
        flags[n] = true;
        rest = next.trim();
    }
    let key = match rest {
        "DEL" | "DELETE" => "DELETE",
        "BACKSPACE" | "BACK_SPACE" => "BACKSPACE",
        "TAB" => "TAB",
        "BRACKETLEFT" => "[",
        "BRACKETRIGHT" => "]",
        "GRAVE" => "`",
        "PLUS" => "+",
        "MINUS" => "-",
        "KP_ADD" if flags[0] => "NUM+",
        "KP_SUBTRACT" if flags[0] => "NUM-",
        "F1" | "F2" | "F3" | "F4" | "F5" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12" => rest,
        k if k.len() == 1 && (k.as_bytes()[0].is_ascii_alphanumeric() || "[]`+-".contains(k)) => k,
        _ => return None,
    };
    let mut result = String::new();
    for (on, prefix) in flags.into_iter().zip(["CTRL+", "SHIFT+", "ALT+"]) {
        if on {
            result.push_str(prefix);
        }
    }
    result.push_str(key);
    match result.as_str() {
        "C" | "ALT+F4" | "ALT+TAB" | "SHIFT+ALT+TAB" | "CTRL+ALT+DELETE" => None,
        _ => Some(result),
    }
}

fn photoshop(label: &str, tool: bool) -> Option<&'static str> {
    let label = label
        .trim()
        .trim_end_matches(['.', '…'])
        .trim_end()
        .to_ascii_lowercase();
    let name = label.as_str();
    if tool {
        return Some(match name {
            "move tool" => "tool.move",
            "rectangular marquee tool" => "tool.rect",
            "elliptical marquee tool" => "tool.ellipse",
            "lasso tool" => "tool.lasso",
            "magic wand tool" => "tool.wand",
            "eyedropper tool" => "tool.pick",
            "brush tool" => "tool.ink",
            "pencil tool" => "tool.pencil",
            "eraser tool" => "tool.erase",
            "paint bucket tool" => "tool.bucket",
            "gradient tool" => "tool.gradient",
            "blur tool" => "tool.blur",
            "smudge tool" => "tool.smudge",
            "horizontal type tool" => "tool.text",
            "rectangle tool" => "tool.box",
            "ellipse tool" => "tool.oval",
            "line tool" => "tool.line",
            "hand tool" => "tool.pan",
            "rotate view tool" => "tool.rotate",
            "switch foreground and background colors" => "color.swap",
            "default foreground and background colors" => "color.reset",
            "decrease brush size" => "brush.less",
            "increase brush size" => "brush.more",
            _ => return None,
        });
    }
    Some(match name {
        "open" | "開啟" | "打开" | "開く" | "열기" => "file.open",
        "save" | "儲存" | "保存" | "저장" => "file.save",
        "save as" | "另存新檔" | "另存为" | "別名で保存" | "다른 이름으로 저장" => {
            "file.saveas"
        }
        "print" => "file.print",
        "undo" | "step backward" | "復原" | "撤销" | "取り消し" | "실행 취소" => "undo",
        "redo" | "step forward" | "重做" | "やり直し" | "다시 실행" => "redo",
        "cut" => "cut",
        "copy" | "拷貝" | "复制" | "コピー" | "복사" => "copy",
        "copy merged" => "copy.merged",
        "paste" | "貼上" | "粘贴" | "ペースト" | "붙여넣기" => "paste",
        "free transform" => "transform.free",
        "new layer" | "新增圖層" | "新建图层" | "新規レイヤー" | "새 레이어" => {
            "layer.add"
        }
        "duplicate layer" => "layer.duplicate",
        "group layers" => "layer.group",
        "ungroup layers" => "layer.ungroup",
        "merge down" => "layer.merge",
        "merge visible" => "layer.merge_visible",
        "bring to front" => "layer.front",
        "bring forward" => "layer.up",
        "send backward" => "layer.down",
        "send to back" => "layer.back",
        "deselect" => "sel.none",
        "select all" => "sel.all",
        "reselect" => "sel.reselect",
        "inverse" => "sel.invert",
        "feather" => "sel.feather",
        "color range" => "sel.range",
        "levels" => "levels",
        "hue/saturation" => "hsv",
        "color balance" => "balance",
        "threshold" => "threshold",
        "gaussian blur" | "高斯模糊" | "ぼかし (ガウス)" | "가우시안 흐림 효과" => {
            "blur"
        }
        "motion blur" => "fx.motion",
        "surface blur" => "fx.surface",
        "unsharp mask" => "fx.unsharp",
        "mosaic" => "fx.mosaic",
        "zoom in" => "view.in",
        "zoom out" => "view.out",
        "fit on screen" => "view.fit",
        "actual pixels" | "100%" => "view.actual",
        "rulers" => "view.rulers",
        "grid" => "view.grid",
        "guides" => "view.guides",
        "proof colors" => "view.proof",
        "flip horizontal view" => "view.flip",
        _ => return None,
    })
}

fn krita(id: &str) -> Option<&'static str> {
    Some(match id {
        "edit_undo" => "undo",
        "edit_redo" => "redo",
        "edit_cut" => "cut",
        "edit_copy" => "copy",
        "copy_merged" => "copy.merged",
        "edit_paste" => "paste",
        "edit_select_all" | "select_all" => "sel.all",
        "edit_deselect_all" | "deselect" => "sel.none",
        "reselect" => "sel.reselect",
        "invert" => "sel.invert",
        "select_opaque" | "selectopaque" => "sel.alpha",
        "growselection" => "sel.grow",
        "shrinkselection" => "sel.shrink",
        "featherselection" => "sel.feather",
        "fill_selection_background_color" => "fill.bg",
        "fill_selection_foreground_color" => "fill",
        "file_new" => "file.new",
        "file_open" => "file.open",
        "file_save" => "file.save",
        "file_save_as" => "file.saveas",
        "file_print" => "file.print",
        "add_new_paint_layer" => "layer.add",
        "add_new_group_layer" => "layer.folder",
        "duplicatelayer" => "layer.duplicate",
        "RenameCurrentLayer" => "layer.name",
        "layer_properties" => "layer.properties",
        "merge_layer" => "layer.merge",
        "move_layer_down" => "layer.down",
        "move_layer_up" => "layer.up",
        "increase_brush_size" => "brush.more",
        "decrease_brush_size" => "brush.less",
        "toggle_fg_bg" => "color.swap",
        "reset_fg_bg" => "color.reset",
        "mirror_canvas" => "view.flip",
        "view_ruler" => "view.rulers",
        "view_show_guides" => "view.guides",
        "view_snap_to_grid" => "view.snap_grid",
        "view_grid" => "view.grid",
        "view_show_canvas_only" => "view.focus",
        "toggle_display_selection" => "view.border",
        "KisToolSelectContiguous" => "tool.wand",
        "KisToolSelectElliptical" => "tool.ellipse",
        "KisToolSelectOutline" => "tool.lasso",
        "KisToolSelectRectangular" => "tool.rect",
        "KisToolTransform" => "transform",
        "KritaFill/KisToolFill" => "tool.bucket",
        "KritaFill/KisToolGradient" => "tool.gradient",
        "KritaSelected/KisToolColorSampler" => "tool.pick",
        "KritaShape/KisToolBrush" => "tool.ink",
        "KritaShape/KisToolEllipse" => "tool.oval",
        "KritaShape/KisToolLine" => "tool.line",
        "KritaShape/KisToolRectangle" => "tool.box",
        "KritaShape/KisToolText" => "tool.text",
        "KritaTransform/KisToolMove" => "tool.move",
        _ => return None,
    })
}

fn gimp(id: &str) -> Option<&'static str> {
    Some(match id {
        "edit-undo" => "undo",
        "edit-redo" => "redo",
        "edit-cut" => "cut",
        "edit-copy" => "copy",
        "edit-copy-visible" => "copy.merged",
        "edit-paste" => "paste",
        "edit-fill-fg" => "fill",
        "edit-fill-bg" => "fill.bg",
        "file-open" => "file.open",
        "file-save" => "file.save",
        "file-save-as" => "file.saveas",
        "image-new" => "file.new",
        "layers-new" => "layer.add",
        "layers-duplicate" => "layer.duplicate",
        "layers-new-group" => "layer.folder",
        "layers-merge-down" => "layer.merge",
        "layers-edit-attributes" => "layer.properties",
        "select-all" => "sel.all",
        "select-none" => "sel.none",
        "select-invert" => "sel.invert",
        "select-grow" => "sel.grow",
        "select-shrink" => "sel.shrink",
        "select-feather" => "sel.feather",
        "view-show-rulers" => "view.rulers",
        "view-show-scrollbars" => "view.scrollbars",
        "view-show-selection" => "view.border",
        "view-show-grid" => "view.grid",
        "view-show-guides" => "view.guides",
        "view-zoom-in" => "view.in",
        "view-zoom-out" => "view.out",
        "view-zoom-1-1" => "view.actual",
        "view-zoom-fit-in" => "view.fit",
        "tools-paintbrush" => "tool.ink",
        "tools-pencil" => "tool.pencil",
        "tools-eraser" => "tool.erase",
        "tools-color-picker" => "tool.pick",
        "tools-bucket-fill" => "tool.bucket",
        "tools-gradient" => "tool.gradient",
        "tools-move" => "tool.move",
        "tools-smudge" => "tool.smudge",
        "tools-airbrush" => "tool.air",
        "tools-text" => "tool.text",
        "tools-rect-select" => "tool.rect",
        "tools-ellipse-select" => "tool.ellipse",
        "tools-free-select" => "tool.lasso",
        "tools-fuzzy-select" => "tool.wand",
        "context-colors-default" => "color.reset",
        "context-colors-swap" => "color.swap",
        _ => return None,
    })
}

#[derive(Default)]
struct Parsed {
    keys: Vec<(&'static str, String)>,
    skipped: usize,
    rulers: Option<bool>,
    scrollbars: Option<bool>,
    border: Option<bool>,
    dpi: Option<f32>,
}

impl Parsed {
    fn add(&mut self, id: Option<&'static str>, raw: &str) -> Option<()> {
        if self.keys.len() + self.skipped >= MAX_ENTRIES {
            return None;
        }
        if let Some((id, key)) = id.zip(chord(raw)) {
            self.keys.push((id, key));
        } else {
            self.skipped += 1;
        }
        Some(())
    }
}

// Parse only command/shortcut pairs and tool text. Ignore numeric plugin IDs,
// do not follow references, and reject the entire file if it is truncated.
fn parse_kys(input: &str) -> Option<Parsed> {
    let mut parsed = Parsed::default();
    let mut reader = Reader::from_str(input);
    reader.config_mut().expand_empty_elements = true;
    let mut depth = 0usize;
    let mut root = false;
    let mut command = None;
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) => {
                depth += 1;
                if depth > 32 {
                    return None;
                }
                let kind = tag.name().0;
                if depth == 1 {
                    if root || kind != "photoshop-keyboard-shortcuts" {
                        return None;
                    }
                    root = true;
                }
                let mut name = String::new();
                for attr in tag.attributes() {
                    let attr = attr.ok()?;
                    if attr.key.0 == "name" {
                        name = attr
                            .normalized_value(XmlVersion::Implicit1_0)
                            .ok()?
                            .into_owned();
                    }
                }
                match kind {
                    "command" => {
                        if command.is_some() {
                            return None;
                        }
                        command = Some((depth, photoshop(&name, false)));
                    }
                    "tool" | "shortcut" => {
                        let id = if kind == "tool" {
                            photoshop(&name, true)
                        } else {
                            command
                                .filter(|(d, _)| *d + 1 == depth)
                                .and_then(|(_, id)| id)
                        };
                        let raw = reader.read_text(tag.name()).ok()?.into_inner();
                        if !raw.trim().is_empty() {
                            let key = quick_xml::escape::unescape(&raw).ok()?;
                            parsed.add(id, &key)?;
                        }
                        depth -= 1;
                    }
                    _ => {}
                }
            }
            Event::End(tag) => {
                if tag.name().0 == "command" {
                    command = None;
                }
                depth = depth.checked_sub(1)?;
            }
            Event::Eof => return (root && depth == 0).then_some(parsed),
            Event::DocType(_) | Event::GeneralRef(_) => return None,
            Event::Text(t) if depth == 0 && !t.xml10_content().trim().is_empty() => return None,
            _ => {}
        }
    }
}

fn parse_krita(input: &str) -> Option<Parsed> {
    let mut result = Parsed::default();
    let mut seen = false;
    let mut active = false;
    for line in input.lines().map(str::trim) {
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if line.starts_with('[') {
            active = line == "[Shortcuts]";
            seen |= active;
        } else if active {
            let (id, keys) = line.split_once('=')?;
            // Qt separates alternative shortcuts with semicolons; a comma
            // means a multi-step sequence which Irism cannot represent.
            for key in keys.split(';').map(str::trim) {
                if !key.is_empty() && !key.eq_ignore_ascii_case("none") && key != r"\s" {
                    result.add(krita(id.trim()), key)?;
                }
            }
        }
    }
    seen.then_some(result)
}

// Read just the literal forms used by GIMP's rc files. Quotes, escapes and
// comments never introduce new forms. No evaluation or nested action lookup.
fn parse_gimp(input: &str, source: Format) -> Option<Parsed> {
    let mut out = Parsed::default();
    let mut forms: Vec<Vec<&str>> = vec![];
    let mut rest = input;
    let mut seen = false;
    let (mut x, mut y, mut auto) = (None, None, None);
    while !rest.is_empty() {
        rest = rest.trim_start();
        let Some(first) = rest.as_bytes().first() else {
            break;
        };
        match first {
            b'#' | b';' => {
                rest = rest.split_once('\n').map_or("", |(_, s)| s);
            }
            b'(' => {
                if forms.len() >= 24 {
                    return None;
                }
                forms.push(Vec::new());
                rest = &rest[1..];
            }
            b')' => {
                let row = forms.pop()?;
                let outer = forms.is_empty();
                match (source, row.as_slice()) {
                    (Format::Gimp2, ["gtk_accel_path", path, key]) if outer => {
                        seen = true;
                        let id = path
                            .strip_prefix("<Actions>/")
                            .and_then(|p| p.split_once('/'))
                            .filter(|(group, id)| {
                                id.split_once('-')
                                    .is_some_and(|(prefix, _)| prefix == *group)
                            })
                            .and_then(|(_, id)| gimp(id));
                        if !key.is_empty() {
                            out.add(id, key)?;
                        }
                    }
                    (Format::Gimp3, ["action", id, keys @ ..]) if outer => {
                        seen = true;
                        for key in keys {
                            if !key.is_empty() {
                                out.add(gimp(id), key)?;
                            }
                        }
                    }
                    (Format::Display, [id, value])
                        if forms.len() == 1 && forms[0] == ["default-view"] =>
                    {
                        let state = match *value {
                            "yes" => Some(true),
                            "no" => Some(false),
                            _ => None,
                        };
                        match *id {
                            "show-rulers" => out.rulers = state,
                            "show-scrollbars" => out.scrollbars = state,
                            "show-selection" => out.border = state,
                            _ => {}
                        }
                        seen = true;
                    }
                    (Format::Display, ["monitor-xresolution", v]) if outer => {
                        x = v.parse::<f32>().ok();
                        seen = true;
                    }
                    (Format::Display, ["monitor-yresolution", v]) if outer => {
                        y = v.parse::<f32>().ok();
                        seen = true;
                    }
                    (Format::Display, ["monitor-resolution-from-windowing-system", v]) if outer => {
                        auto = Some(*v != "no");
                    }
                    _ => {}
                }
                rest = &rest[1..];
            }
            _ => {
                let current = forms.last_mut()?;
                let token = if *first == b'"' {
                    let mut escaped = false;
                    let end = rest[1..].find(|c: char| {
                        if escaped {
                            escaped = false;
                            return false;
                        }
                        escaped = c == '\\';
                        c == '"'
                    })? + 1;
                    let value = &rest[1..end];
                    rest = &rest[end + 1..];
                    value
                } else {
                    let end = rest.find(|c: char| c.is_whitespace() || "()#;\"".contains(c))?;
                    let value = &rest[..end];
                    rest = &rest[end..];
                    value
                };
                if current.len() < 64 {
                    current.push(token);
                } else if matches!(source, Format::Gimp2 | Format::Gimp3) {
                    return None;
                }
            }
        }
    }
    // Irism stores one scalar DPI. Anisotropic or OS-controlled settings
    // cannot be translated faithfully.
    if auto == Some(false) && x == y {
        out.dpi = x.filter(|v| (36.0..=1200.0).contains(v));
    }
    (seen && forms.is_empty()).then_some(out)
}

// Match only verified CSP menu identifiers within their original namespace.
// Tool database key numbers alone do not identify the bound tool.
fn csp_command(kind: &str, name: &str) -> Option<&'static str> {
    if kind == "basiccommand" {
        return Some(match name {
            "undo" => "undo",
            "redo" => "redo",
            "cut" => "cut",
            "copy" => "copy",
            "paste" => "paste",
            "clear" => "clear",
            "selectall" => "sel.all",
            _ => return None,
        });
    }
    if kind != "advancedcommand" {
        return None;
    }
    Some(match name {
        "filenew" => "file.new",
        "fileopen" => "file.open",
        "filesave" => "file.save",
        "filesaveas" => "file.saveas",
        "fileprint" => "file.print",
        "applicationpreference" => "menu.preferences",
        "applicationshortcutsetting" => "keys.custom",
        "applicationchangecurrentcolor" => "color.swap",
        "editpasteatshownposition" => "paste.view",
        "editclearoutofselectarea" => "clear.outside",
        "editpaint" => "fill",
        "editchangelinecolor" => "line.foreground",
        "editbrightnesstoalpha" => "luma.opacity",
        "filterhsv" => "hsv",
        "filterposterize" => "fx.posterize",
        "filterinvert" => "invert",
        "filterlevel" => "levels",
        "filtercolorbalance" => "balance",
        "filterbinarization" => "threshold",
        "transformstretch" => "transform",
        "transformfree" => "transform.free",
        "layernew" | "layerrasternew" => "layer.add",
        "layerpapernew" => "layer.paper",
        "layerfoldernew" => "layer.folder",
        "layerfoldernewandinsert" => "layer.group",
        "layercancelfolder" => "layer.ungroup",
        "layercopy" => "layer.duplicate",
        "layerapplymask" => "mask.apply",
        "layervisiblemask" => "mask.toggle",
        "layerchangereferlayer" => "layer.reference",
        "layerchangedraftlayer" => "layer.draft",
        "layerchangebelowclip" => "layer.clip",
        "layerlocklayer" => "layer.lock",
        "layerlockalpha" => "layer.alpha",
        "layervisiblelayer" => "layer.visible",
        "layerchangename" => "layer.name",
        "layerselectfromlayernew" => "layer.opaque",
        "layerselectfromlayeradd" => "layer.opaque_add",
        "layerselectfromlayersubtract" => "layer.opaque_sub",
        "layerselectfromlayermultiply" => "layer.opaque_intersect",
        "layermergelowerlayer" => "layer.merge",
        "layermergeselectedlayer" => "layer.merge_selected",
        "layermergevisiblelayer" => "layer.merge_visible",
        "layermergevisiblelayercopy" => "layer.stamp",
        "layerordertop" => "layer.front",
        "layerorderup" => "layer.up",
        "layerorderdown" => "layer.down",
        "layerorderbottom" => "layer.back",
        "layerselectupperlayer" => "layer.next",
        "layerselectlowerlayer" => "layer.previous",
        "layeradjustmenthsvnew" => "tone.hsv",
        "layeradjustmentposterizenew" => "tone.posterize",
        "layeradjustmentinvertnew" => "tone.invert",
        "layeradjustmentlevelnew" => "tone.levels",
        "layeradjustmenttonecurvenew" => "tone.curves",
        "layeradjustmentcolorbalancenew" => "tone.balance",
        "layeradjustmentbinarizationnew" => "tone.threshold",
        "selectdeselect" => "sel.none",
        "selectreselect" => "sel.reselect",
        "selectinvert" => "sel.invert",
        "selectexpand" => "sel.grow",
        "selectreduce" => "sel.shrink",
        "selectblur" => "sel.feather",
        "selectcolor" => "sel.range",
        "selectquickmask" => "sel.quick",
        "selecttostock" => "sel.save",
        "selectfromstock" => "sel.restore",
        "selectshow" => "view.border",
        "viewangleandreversereset" => "view.reset",
        "viewreversehorz" => "view.flip",
        "viewreversevert" => "view.flip_y",
        "viewrotateleft" => "view.left",
        "viewrotateright" => "view.right",
        "viewzoomin" => "view.in",
        "viewzoomout" => "view.out",
        "viewpixelsize" => "view.actual",
        "viewwholesize" => "view.fit",
        "viewreset" => "view.center",
        "viewfitting" => "view.optimize",
        "viewprintsize" => "view.print",
        "viewscrollbar" => "view.scrollbars",
        "viewselectlauncher" => "view.launcher",
        "viewgrid" => "view.grid",
        "viewrulerbar" => "view.rulers",
        "viewcropframe" => "view.trim",
        "viewsafeframe" => "view.safety",
        "viewwebtoonframe" => "view.webtoon",
        "viewsnapgrid" => "view.snap_grid",
        "toolsizeprevious" => "brush.less",
        "toolsizenext" => "brush.more",
        _ => return None,
    })
}

fn parse_khc(bytes: &[u8]) -> Option<Parsed> {
    if bytes.len() > LIMIT || !bytes.starts_with(b"SQLite format 3\0") {
        return None;
    }
    let mut db = rusqlite::Connection::open_in_memory().ok()?;
    db.deserialize_read_exact("main", bytes, bytes.len(), true)
        .ok()?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")
        .ok()?;
    // Require an ordinary table, never a view or virtual table. Only these
    // four columns have a defined conversion. Do not open adjacent files.
    db.query_row(
        "SELECT 1 FROM pragma_table_list WHERE schema='main' AND type='table' AND name='shortcutmenu'",
        [], |_| Ok(()),
    ).ok()?;
    let mut stmt = db
        .prepare(
            "SELECT menucommandtype,menucommand,shortcut,modifier FROM main.shortcutmenu LIMIT ?1",
        )
        .ok()?;
    let mut rows = stmt.query([(MAX_ENTRIES + 1) as i64]).ok()?;
    let mut count = 0;
    let mut parsed = Parsed::default();
    while let Some(row) = rows.next().ok()? {
        count += 1;
        if count > MAX_ENTRIES {
            return None;
        }
        let key = match row.get::<_, Option<String>>(2) {
            Ok(None) => continue,
            Ok(Some(key)) if key.is_empty() || key == "NULL" => continue,
            Ok(Some(key)) => key,
            Err(_) => {
                parsed.skipped += 1;
                continue;
            }
        };
        let (Ok(kind), Ok(name), Ok(flags)) = (
            row.get::<_, String>(0),
            row.get::<_, String>(1),
            row.get::<_, i64>(3),
        ) else {
            parsed.skipped += 1;
            continue;
        };
        if !(0..=7).contains(&flags) || key.len() > 12 || key.trim() != key {
            parsed.skipped += 1;
            continue;
        }
        // CSP stores one bare key with a separate Ctrl=4, Shift=2, Alt=1 bitmask.
        let bare = match key.as_str() {
            "NUM+" if flags & 4 != 0 => "KP_ADD",
            "NUM-" if flags & 4 != 0 => "KP_SUBTRACT",
            "+" => "+",
            s if !s.contains(['+', '<', '>']) => s,
            _ => {
                parsed.skipped += 1;
                continue;
            }
        };
        let prefix = [
            "",
            "ALT+",
            "SHIFT+",
            "SHIFT+ALT+",
            "CTRL+",
            "CTRL+ALT+",
            "CTRL+SHIFT+",
            "CTRL+SHIFT+ALT+",
        ][flags as usize];
        parsed.add(csp_command(&kind, &name), &format!("{prefix}{bare}"))?;
    }
    Some(parsed)
}

fn parse(text: &str, source: Format) -> Option<Parsed> {
    match source {
        Format::Csp => None,
        Format::Photoshop => parse_kys(text),
        Format::Krita => parse_krita(text),
        _ => parse_gimp(text, source),
    }
}

// Preferences::shortcut suppresses every built-in alias for a command
// once it has a custom key. Snapshot the effective built-ins before adding
// new bindings so importing one alias cannot remove another.
fn aliases(prefs: &Preferences) -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::<String, Vec<String>>::new();
    let singles = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789[]`+-"
        .chars()
        .map(|c| c.to_string());
    let others = "NUM+ NUM- TAB DELETE BACKSPACE F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12"
        .split_whitespace()
        .map(str::to_string);
    for key in singles.chain(others) {
        for prefix in [
            "",
            "CTRL+",
            "SHIFT+",
            "ALT+",
            "CTRL+SHIFT+",
            "CTRL+ALT+",
            "SHIFT+ALT+",
            "CTRL+SHIFT+ALT+",
        ] {
            let binding = format!("{prefix}{key}");
            if !prefs.keys.contains_key(&binding)
                && let Some(id) = prefs.shortcut(&binding)
            {
                map.entry(id).or_default().push(binding);
            }
        }
    }
    map
}

fn setting<T: Copy + PartialEq>(
    current: &mut T,
    default: T,
    incoming: Option<T>,
    report: &mut Report,
) {
    if let Some(value) = incoming {
        if *current == default && value != default {
            *current = value;
            report.added += 1;
        } else {
            report.skipped += 1;
        }
    }
}

fn merge(
    prefs: &mut Preferences,
    source: Parsed,
    original: &mut BTreeMap<String, Vec<String>>,
    report: &mut Report,
) {
    report.skipped += source.skipped;
    let default = ViewPreferences::default();
    setting(
        &mut prefs.view.rulers,
        default.rulers,
        source.rulers,
        report,
    );
    setting(
        &mut prefs.view.scrollbars,
        default.scrollbars,
        source.scrollbars,
        report,
    );
    setting(
        &mut prefs.view.border,
        default.border,
        source.border,
        report,
    );
    setting(
        &mut prefs.view.screen_dpi,
        default.screen_dpi,
        source.dpi,
        report,
    );
    for (id, key) in source.keys {
        if prefs.keys.contains_key(&key)
            || prefs.shortcut(&key).is_some()
            || prefs.keys.len() + original.get(id).map_or(0, Vec::len) + 1 > MAX_KEYS
        {
            report.skipped += 1;
            continue;
        }
        for alias in original.remove(id).unwrap_or_default() {
            prefs.keys.entry(alias).or_insert_with(|| id.into());
        }
        prefs.keys.insert(key, id.into());
        report.added += 1;
    }
}

pub(super) fn collect(paths: &[PathBuf], prefs: &mut Preferences, lang: Lang) -> Report {
    let mut report = Report::default();
    if paths.is_empty() {
        return report;
    }
    let mut original = aliases(prefs);
    let mut bad = 0;
    for path in paths {
        let Some(source) = format(path) else {
            continue;
        };
        if let Some(entries) = read(path, source) {
            merge(prefs, entries, &mut original, &mut report);
        } else {
            bad += 1;
            report.skipped += 1;
        }
    }
    if bad > 0 {
        let label = match lang {
            Lang::ZhHans => "无法读取或不支持的设置文件（每个最多 2 MiB）",
            Lang::Ko => "읽을 수 없거나 지원되지 않는 설정 파일(파일당 최대 2 MiB)",
            _ => lang.text(
                "無法讀取或不支援的設定檔（每檔最多 2 MiB）",
                "未対応または読めない設定ファイル（各 2 MiB まで）",
                "Unreadable or unsupported settings files (2 MiB each)",
            ),
        };
        report.notes.push(format!("{label} · {bad}"));
    }
    if report.skipped > bad {
        report.notes.push(match lang {
            Lang::ZhHans=>"已保留现有设置。重复、冲突、超出上限或不支持的按键和命令已跳过。",
            Lang::Ko=>"기존 설정을 유지했습니다. 중복, 충돌, 한도 초과 또는 미지원 단축키와 명령은 건너뛰었습니다.",
            _=>lang.text("保留既有設定。重複、衝突、超量或不支援的按鍵與命令已略過。","既存の設定を保持し、重複・競合・上限超過・未対応の項目を省きました。","Kept existing settings. Skipped duplicates, conflicts, unsupported items and entries over the limit."),
        }.into());
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_khc(sql: &str) -> Vec<u8> {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(sql).unwrap();
        db.serialize("main").unwrap().to_vec()
    }

    #[test]
    fn csp_shortcuts_keep_default_and_custom_keys_and_reject_unknown_commands() {
        let db = synthetic_khc(
            "CREATE TABLE shortcutmenu(menucommandtype TEXT,menucommand TEXT,shortcut TEXT,modifier INTEGER);
             INSERT INTO shortcutmenu VALUES
               ('advancedcommand','layerchangebelowclip','G',5),
               ('advancedcommand','layerlockalpha','Q',6),
               ('advancedcommand','selectinvert','F7',2),
               ('advancedcommand','layerselectupperlayer',']',1),
               ('advancedcommand','viewzoomout','NUM-',7),
               ('basiccommand','copy','F8',0),
               ('basiccommand','paste','F9',3),
               ('advancedcommand','filesaveas','S',4),
               ('advancedcommand','unknown','Y',0),
               ('basiccommand','layernew','Q',0),
               ('advancedcommand','layernew','F11',8),
               ('advancedcommand','layernew','CTRL+F10',0),
               ('advancedcommand','layernew','NULL',0),
               ('advancedcommand','layernew',NULL,0);"
        );
        let mut prefs = Preferences::default();
        prefs.keys.insert("F8".into(), "tool.lasso".into());
        let mut original = aliases(&prefs);
        let mut report = Report::default();
        merge(
            &mut prefs,
            parse_khc(&db).unwrap(),
            &mut original,
            &mut report,
        );
        assert_eq!((report.added, report.skipped), (6, 6));
        for (key, cmd) in [
            ("CTRL+ALT+G", "layer.clip"),
            ("CTRL+SHIFT+Q", "layer.alpha"),
            ("SHIFT+F7", "sel.invert"),
            ("CTRL+SHIFT+I", "sel.invert"),
            ("ALT+]", "layer.next"),
            ("CTRL+SHIFT+ALT+NUM-", "view.out"),
            ("SHIFT+ALT+F9", "paste"),
            ("CTRL+V", "paste"),
            ("F8", "tool.lasso"),
            ("CTRL+S", "file.save"),
        ] {
            assert_eq!(prefs.shortcut(key).as_deref(), Some(cmd), "{key}");
        }
        for key in ["Q", "Y", "F11", "CTRL+F10"] {
            assert!(prefs.shortcut(key).is_none());
        }
        assert!(matches!(
            format(std::path::Path::new("Default.KHC")),
            Some(Format::Csp)
        ));
    }

    #[test]
    fn csp_shortcut_file_requires_real_table_and_bounded_data() {
        assert!(parse_khc(b"not a database").is_none());
        let db = synthetic_khc(
            "CREATE VIEW shortcutmenu AS SELECT 'basiccommand' menucommandtype,'copy' menucommand,'Q' shortcut,0 modifier;",
        );
        assert!(parse_khc(&db).is_none());
        let db=synthetic_khc("CREATE TABLE shortcutmenu(menucommandtype TEXT,menucommand TEXT,shortcut TEXT,modifier INTEGER);
            WITH RECURSIVE numbers(n) AS (VALUES(0) UNION ALL SELECT n+1 FROM numbers WHERE n<4096)
            INSERT INTO shortcutmenu SELECT 'basiccommand','copy','F8',0 FROM numbers;");
        assert!(parse_khc(&db).is_none());
        assert!(parse_khc(&db[..80]).is_none());
    }
    fn import(source: Format, data: &str, prefs: &mut Preferences) -> Report {
        let mut report = Report::default();
        let mut original = aliases(prefs);
        merge(
            prefs,
            parse(data, source).unwrap(),
            &mut original,
            &mut report,
        );
        report
    }

    #[test]
    fn photoshop_xml_only_imports_literal_known_actions_and_keeps_aliases() {
        let data = r#"<?xml version="1.0"?>
            <photoshop-keyboard-shortcuts>
              <commands>
                <command kind="static" name="Redo"><shortcut>Alt+Shift+F9</shortcut></command>
                <command name="Save As..."><shortcut>Opt+Cmd+S</shortcut></command>
                <command name="Paste"><shortcut>Ctrl+Z</shortcut></command>
                <command name="file.exit"><shortcut>Ctrl+F9</shortcut></command>
              </commands>
              <tools>
                <tool name="Move Tool" type="1" key="1819113074">Q</tool>
                <tool name="Unknown">Y</tool>
              </tools>
            </photoshop-keyboard-shortcuts>"#;
        let mut prefs = Preferences::default();
        let report = import(Format::Photoshop, data, &mut prefs);
        assert_eq!((report.added, report.skipped), (3, 3));
        for (key, id) in [
            ("SHIFT+ALT+F9", "redo"),
            ("CTRL+Y", "redo"),
            ("CTRL+SHIFT+Z", "redo"),
            ("CTRL+ALT+S", "file.saveas"),
            ("CTRL+SHIFT+S", "file.saveas"),
            ("SHIFT+ALT+S", "file.saveas"),
            ("CTRL+Z", "undo"),
            ("Q", "tool.move"),
            ("K", "tool.move"),
        ] {
            assert_eq!(prefs.shortcut(key).as_deref(), Some(id), "{key}");
        }
        assert!(prefs.shortcut("CTRL+F9").is_none());
        assert_eq!(import(Format::Photoshop, data, &mut prefs).added, 0);
        assert!(parse_kys(data.trim_end_matches("</photoshop-keyboard-shortcuts>")).is_none());
        assert!(parse_kys("<other><tool name=\"Pencil Tool\">Q</tool></other>").is_none());
        assert!(parse_kys("<!DOCTYPE x><photoshop-keyboard-shortcuts/>").is_none());
    }

    #[test]
    fn krita_limits_conflicts_and_sequences() {
        let mut prefs = Preferences::default();
        prefs.keys.insert("Q".into(), "copy".into());
        prefs.keys.insert("SHIFT+G".into(), String::new());
        let report = import(
            Format::Krita,
            "[Shortcuts]\nKritaFill/KisToolFill=Shift+G\nedit_undo=Q\nKisToolSelectElliptical=Shift+M\nKritaShape/KisToolLine=Ctrl+F10; Alt+Shift+F8\nfile_quit=F9\nedit_cut=Ctrl+F8, Ctrl+X\nedit_redo=none\n[other]\nedit_copy=Y",
            &mut prefs,
        );
        assert_eq!((report.added, report.skipped), (3, 4));
        assert_eq!(prefs.shortcut("Q").as_deref(), Some("copy"));
        assert_eq!(prefs.shortcut("SHIFT+M").as_deref(), Some("tool.ellipse"));
        assert_eq!(prefs.shortcut("CTRL+F10").as_deref(), Some("tool.line"));
        assert_eq!(prefs.shortcut("SHIFT+ALT+F8").as_deref(), Some("tool.line"));
        assert!(prefs.shortcut("SHIFT+G").is_none());
        assert!(prefs.shortcut("Y").is_none());
        assert!(Preferences::parse(&serde_json::to_vec(&prefs).unwrap()).is_some());
        let mut full = Preferences::default();
        for i in 0..255 {
            full.keys.insert(format!("custom{i}"), format!("id{i}"));
        }
        assert_eq!(
            import(Format::Krita, "[Shortcuts]\nedit_redo=F9", &mut full).added,
            0
        );
        assert_eq!(full.keys.len(), 255);
        assert_eq!(full.shortcut("CTRL+Y").as_deref(), Some("redo"));
    }

    #[test]
    fn gimp_literal_shortcuts_and_display_only() {
        let mut prefs = Preferences::default();
        prefs.view.screen_dpi = 150.;
        let data = r#"# (action "edit-cut" "Q")
               (action "tools-ellipse-select" "<Primary><Shift>F9" "Q")
               (action "arbitrary-code" "Z")
               (other (action "edit-copy" "Z"))"#;
        assert_eq!(import(Format::Gimp3, data, &mut prefs).added, 2);
        assert_eq!(
            prefs.shortcut("CTRL+SHIFT+F9").as_deref(),
            Some("tool.ellipse")
        );
        assert!(prefs.shortcut("Z").is_none());
        let old = r#"; (gtk_accel_path "<Actions>/edit/edit-copy" "Z")
               (gtk_accel_path "<Actions>/edit/edit-paste" "<Alt>F8")"#;
        assert_eq!(import(Format::Gimp2, old, &mut prefs).added, 1);
        assert_eq!(prefs.shortcut("ALT+F8").as_deref(), Some("paste"));
        let rc = r#"(default-view
            (show-rulers yes) (show-scrollbars no) (show-selection no))
            (default-fullscreen-view (show-rulers no))
            (monitor-xresolution 144) (monitor-yresolution 144)
            (monitor-resolution-from-windowing-system no)
            (theme "ignored (show-rulers no)")"#;
        assert_eq!(import(Format::Display, rc, &mut prefs).added, 3);
        assert!(prefs.view.rulers && !prefs.view.scrollbars && !prefs.view.border);
        assert_eq!(prefs.view.screen_dpi, 150.);
        let mut fresh = Preferences::default();
        assert_eq!(import(Format::Display, rc, &mut fresh).added, 4);
        assert_eq!(fresh.view.screen_dpi, 144.);
        assert!(parse_gimp("(default-view (show-rulers yes)", Format::Display).is_none());
    }

    #[test]
    fn unsupported_keys_never_fall_back_to_a_different_binding() {
        for key in [
            "",
            "Ctrl+Shift",
            "CTRL+CTRL+F8",
            "Control+Cmd+G",
            "Win+Shift+X",
            "Space",
            "F6",
            "F13",
            "Alt+F4",
            "C",
            "Ctrl+Z, X",
            "<Primary><Bad>Q",
            "<Shift>exclam",
        ] {
            assert!(chord(key).is_none(), "{key}");
        }
        assert_eq!(
            chord("Opt+Shift+Cmd+F9").as_deref(),
            Some("CTRL+SHIFT+ALT+F9")
        );
        assert_eq!(chord("Ctrl++").as_deref(), Some("CTRL++"));
        for name in [
            "gimprc",
            "test.gimprc",
            "test.KYS",
            "a.shortcuts",
            "shortcutsrc",
            "menurc",
        ] {
            assert!(format(std::path::Path::new(name)).is_some());
        }
    }
}
