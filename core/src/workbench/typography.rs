//! Font-independent page layout. Keep the editable string untouched: tabs
//! and line endings are normalized only in the ephemeral rendering plan.
use crate::{TEXT_PIXELS, TextAlign, TextBlock};

#[derive(Clone, Copy)]
pub struct Metrics {
    pub height: i32,
    pub ascent: i32,
}

#[derive(Clone, Copy)]
pub struct Limits {
    pub edge: i32,
    pub area: usize,
}
impl Limits {
    pub const DESKTOP: Self = Self {
        edge: 32766,
        area: TEXT_PIXELS,
    };
    pub const PORTABLE: Self = Self {
        edge: 8192,
        area: 4 * 1024 * 1024,
    };
}

#[derive(Debug, PartialEq)]
pub struct Run {
    /// A shaped line for horizontal text or one cell for vertical text.
    pub text: String,
    pub x: i32,
    pub baseline: i32,
}

#[derive(Debug, PartialEq)]
pub struct Plan {
    pub width: i32,
    pub height: i32,
    pub margin: i32,
    pub runs: Vec<Run>,
}

pub fn margin(size: u16) -> i32 {
    (i32::from(size) / 2).max(4)
}

// Preserve the original GDI cell policy, including joined emoji and Japanese
// combining marks. Never break a surrogate pair, even with a one-pixel wrap.
fn clusters(s: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let mut joined = false;
    for (i, c) in s.char_indices() {
        let continuation = joined
            || matches!(c,
            '\u{0300}'..='\u{036f}'|'\u{3099}'|'\u{309a}'|'\u{200d}'|'\u{fe00}'..='\u{fe0f}'|
            '\u{1f3fb}'..='\u{1f3ff}'|'\u{e0100}'..='\u{e01ef}');
        if i != 0 && !continuation {
            out.push(&s[start..i]);
            start = i;
        }
        joined = c == '\u{200d}';
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn breaks_after(a: &str, b: &str) -> bool {
    let ca = a.chars().next().unwrap_or(' ');
    let cb = b.chars().next().unwrap_or(' ');
    !("（「『【〈《([“‘".contains(ca)
        || "、。；，：？！）」』】〉》…‥ーぁぃぅぇぉっゃゅょァィゥェォッャュョ,.!?)]”’"
            .contains(cb)
        || ca.is_ascii_alphanumeric() && cb.is_ascii_alphanumeric())
}

/// The font adapter returns the pixel advance of the entire string. If the
/// second argument is present, also fill the cumulative advance after each
/// UTF-16 unit. This keeps shaping and kerning in the host font engine.
pub fn plan(
    t: &TextBlock,
    metrics: Metrics,
    limits: Limits,
    mut measure: impl FnMut(&[u16], Option<&mut [i32]>) -> Option<i32>,
) -> Option<Plan> {
    if !t.valid()
        || !(1..=32766).contains(&metrics.height)
        || !(0..=metrics.height).contains(&metrics.ascent)
    {
        return None;
    }
    let text = t
        .content
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', "    ");
    let em = i32::from(t.size);
    let line_step = ((em * i32::from(t.leading) + 50) / 100).max(1);
    let margin = margin(t.size);
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let chars = clusters(para);
        if t.wrap == 0 || chars.len() <= 1 {
            lines.push(chars);
            continue;
        }
        let cumulative = if t.vertical {
            (0..=chars.len()).map(|i| i as i32 * em).collect::<Vec<_>>()
        } else {
            let units: Vec<u16> = para.encode_utf16().collect();
            let mut advances = vec![0; units.len()];
            measure(&units, Some(&mut advances))?;
            let mut at = 0;
            let mut values = vec![0];
            for c in &chars {
                at += c.encode_utf16().count();
                values.push(advances[at - 1]);
            }
            values
        };
        let mut start = 0;
        while start < chars.len() {
            let mut end = start + 1;
            let mut last_break = None;
            while end < chars.len() {
                if breaks_after(chars[end - 1], chars[end]) {
                    last_break = Some(end);
                }
                if cumulative[end + 1].checked_sub(cumulative[start])? > i32::from(t.wrap) {
                    end = last_break.unwrap_or(end);
                    break;
                }
                end += 1;
            }
            lines.push(chars[start..end].to_vec());
            start = end;
            while start < chars.len() && chars[start] == " " {
                start += 1;
            }
        }
    }
    let cross = ((lines.len() - 1) as i32)
        .checked_mul(line_step)?
        .checked_add(if t.vertical { em } else { metrics.height })?;
    let edge = limits.edge.min(Limits::DESKTOP.edge);
    if cross + 2 * margin > edge {
        return None;
    }
    let mut longest = i32::from(t.wrap);
    let mut widths = Vec::with_capacity(lines.len());
    for line in &lines {
        let width = if t.vertical {
            line.len() as i32 * em
        } else if line.is_empty() {
            0
        } else {
            let units: Vec<_> = line.concat().encode_utf16().collect();
            measure(&units, None)?
        };
        if width < 0 || width > edge - 2 * margin {
            return None;
        }
        longest = longest.max(width);
        widths.push(width);
    }
    let (across, down) = if t.vertical {
        (cross, longest)
    } else {
        (longest, cross)
    };
    let width = across + 2 * margin;
    let height = down + 2 * margin;
    let outline = i32::from(t.stroke) * 2;
    if width > edge
        || height > edge
        || (width + outline) as usize * (height + outline) as usize > limits.area.min(TEXT_PIXELS)
    {
        return None;
    }
    let mut runs = Vec::new();
    for (i, (line, length)) in lines.iter().zip(widths).enumerate() {
        let offset = match t.align {
            TextAlign::Start => 0,
            TextAlign::Center => (longest - length) / 2,
            TextAlign::End => longest - length,
        };
        if t.vertical {
            let x = margin + (lines.len() - 1 - i) as i32 * line_step;
            for (j, cell) in line.iter().enumerate() {
                let top = margin + offset + j as i32 * em + (em - metrics.height) / 2;
                runs.push(Run {
                    text: (*cell).into(),
                    x,
                    baseline: top + metrics.ascent,
                });
            }
        } else if !line.is_empty() {
            runs.push(Run {
                text: line.concat(),
                x: margin + offset,
                baseline: margin + i as i32 * line_step + metrics.ascent,
            });
        }
    }
    Some(Plan {
        width,
        height,
        margin,
        runs,
    })
}
