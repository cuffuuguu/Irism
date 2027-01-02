//! Shared blank-canvas presets, trim sizes, pixel validation and creation.
use super::workflow::tr;
use crate::{Engine, Lang, MAX_DIM, MAX_LAYERS, MAX_PAGES, Rgb, shape_ok};

pub const MAX_DPI: usize = 9600;
pub const WHITE: Rgb = [255; 3];
pub const UNITS: [&str; 4] = ["px", "mm", "cm", "in"];
pub const RES: [u32; 8] = [72, 96, 144, 150, 300, 350, 600, 1200];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Pixels(u32, u32, u32),
    Paper(&'static str, u32, u32),
}
use Size::*;
pub const SIZES: &[Size] = &[
    Pixels(2048, 2048, 300),
    Pixels(1920, 1080, 96),
    Pixels(1080, 1920, 144),
    Paper("A3", 297, 420),
    Paper("A4", 210, 297),
    Paper("A5", 148, 210),
    Paper("A6", 105, 148),
    // JIS sizes used for Japanese illustration and manga originals.
    Paper("B4", 257, 364),
    Paper("B5", 182, 257),
    Paper("B6", 128, 182),
    Paper("A5 □", 148, 148),
    Paper("B5 □", 182, 182),
    Paper("postcard", 100, 148),
];
impl Size {
    pub fn name(self, l: Lang) -> String {
        match self {
            Pixels(w, h, _) => format!("{w} × {h} px"),
            Paper(code, w, h) => {
                let name = match code {
                    "postcard" => tr(l, ["明信片", "明信片", "はがき", "Postcard", "엽서"]),
                    "A5 □" => tr(
                        l,
                        [
                            "A5 正方形",
                            "A5 正方形",
                            "A5 正方形",
                            "A5 square",
                            "A5 정사각형",
                        ],
                    ),
                    "B5 □" => tr(
                        l,
                        [
                            "B5 正方形",
                            "B5 正方形",
                            "B5 正方形",
                            "B5 square",
                            "B5 정사각형",
                        ],
                    ),
                    _ => code,
                };
                format!("{name}   ·   {w} × {h} mm")
            }
        }
    }
}

pub fn length(text: &str, unit: usize) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    if !text
        .chars()
        .all(|c| c.is_ascii_digit() || (unit != 0 && c == '.'))
    {
        return None;
    }
    text.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}
pub fn scale(unit: usize, dpi: usize) -> f64 {
    match unit {
        1 => dpi as f64 / 25.4,
        2 => dpi as f64 / 2.54,
        3 => dpi as f64,
        _ => 1.,
    }
}
pub fn decimal(n: f64) -> String {
    format!("{n:.6}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
pub fn render_length(px: f64, unit: usize, dpi: usize) -> String {
    if unit == 0 {
        format!("{}", px.round() as usize)
    } else {
        decimal(px / scale(unit, dpi))
    }
}
pub fn short_mm(n: f64) -> String {
    format!("{n:.1}").trim_end_matches(".0").to_string()
}
pub fn measure(text: &str, unit: usize, dpi: usize) -> Option<usize> {
    let px = (length(text, unit)? * scale(unit, dpi)).round() as usize;
    (1..=MAX_DIM).contains(&px).then_some(px)
}

pub fn validate(
    width: &str,
    height: &str,
    unit: usize,
    dpi: usize,
    pages: usize,
) -> Result<[usize; 4], u32> {
    if unit >= UNITS.len() {
        return Err(6);
    }
    if !(1..=MAX_DPI).contains(&dpi) {
        return Err(3);
    }
    let w = measure(width, unit, dpi).ok_or(1u32)?;
    let h = measure(height, unit, dpi).ok_or(2u32)?;
    if !shape_ok(w, h) {
        return Err(5);
    }
    if !(1..=MAX_PAGES).contains(&pages) {
        return Err(4);
    }
    Ok([w, h, dpi, pages])
}
pub fn create([w, h, dpi, pages]: [usize; 4], paper: Rgb, layers: usize) -> Option<Engine> {
    if !(1..=MAX_DPI).contains(&dpi)
        || !(1..=MAX_LAYERS).contains(&layers)
        || !(1..=MAX_PAGES).contains(&pages)
    {
        return None;
    }
    let mut e = Engine::new(w, h, layers)?;
    e.state.settings.dpi = dpi as u16;
    e.state.settings.paper = paper;
    e.init_pages(pages).then_some(e)
}
