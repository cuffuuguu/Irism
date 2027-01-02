use super::*;
use crate::paint::{dark::device, dib, fill, hex, label};
pub(super) unsafe fn ring(dc: HDC, r: RECT, selected: bool, over: bool) {
    if !selected && !over {
        return;
    }
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let n = if selected && w >= 17 { 2 } else { 1 };
    for (inset, thick, ink) in [
        (0, 1, 0x1b1c1e),
        (1, n, if selected { 0xffffff } else { 0xdfdfdf }),
    ] {
        let x = r.left + inset;
        let y = r.top + inset;
        let w = w - 2 * inset;
        let h = h - 2 * inset;
        fill(dc, rect(x, y, w, thick), ink);
        fill(dc, rect(x, y + h - thick, w, thick), ink);
        fill(dc, rect(x, y, thick, h), ink);
        fill(dc, rect(x + w - thick, y, thick, h), ink);
    }
}
fn contrast([r, g, b]: Rgb) -> u32 {
    if r as u32 * 3 + g as u32 * 6 + b as u32 > 1450 {
        0x131519
    } else {
        0xffffff
    }
}
impl App {
    pub(crate) unsafe fn paint_spectrum(&self, dc: HDC, r: RECT, k: Control, over: bool) {
        let l = self.work.lang();
        let opt = self.spaces.colors.spectrum;
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        let lab = opt.lab && ColourSpace::new(self.work.doc()).is_supported();
        let compact = w < 88;
        let lock = self.work.lightness_lock.is_some();
        let grey = self.work.value_lock.is_some();
        let active = match k {
            Mode => true,
            Lock => lock || grey,
            ChromaLock => self.work.wheel_locks.chroma.is_some(),
            HueLock => self.work.wheel_locks.hue.is_some(),
            Harmony => opt.harmony != 0,
            Dots => opt.dots,
            GlazePen => self.work.tool == Tool::Glaze && self.work.imported_id().is_none(),
            Glaze => opt.glaze,
            _ => false,
        };
        let bg = if over {
            0x545b62
        } else if active {
            0x2f4a50
        } else {
            0x35363a
        };
        let fg = if active { 0x8fe3ee } else { 0xe6e6e8 };
        let text = match k {
            Wheel => {
                if let Some(area) = device::bounds(dc, r) {
                    let n = (area.right - area.left)
                        .min(area.bottom - area.top)
                        .min(2048);
                    device::pixels(dc, || {
                        self.spectrum_disc(n).draw([60, 61, 64], |bytes| {
                            dib(dc, area, n, n, bytes.as_ptr().cast(), false)
                        })
                    });
                }
                return;
            }
            Mode => {
                if lab {
                    "OKLCH"
                } else {
                    "HSV"
                }
            }
            Channels => {
                let model = self.spaces.colors.model().title();
                let caption = if w < 48 && model == "OKLCH" {
                    "LCh ▾".to_owned()
                } else {
                    format!("{model} ▾")
                };
                fill(dc, r, bg);
                label(
                    dc,
                    r,
                    &caption,
                    fg,
                    if w < 46 { 11 } else { 12 },
                    true,
                    true,
                );
                return;
            }
            ToneChip(i) => return self.paint_role(dc, r, i, over),
            Reference(key) => return self.paint_reference(dc, r, key, over),
            Readout => {
                let c = self.spectrum_display();
                fill(dc, r, hex(c));
                let value = self.channel_readout();
                if w >= 50 {
                    label(
                        dc,
                        r,
                        &value,
                        contrast(c),
                        if w >= 79 { 12 } else { 10 },
                        true,
                        true,
                    );
                }
                return;
            }
            More => "•••",
            Sliders => tr(
                l,
                ["顏色滑桿", "颜色滑块", "スライダー", "Sliders", "슬라이더"],
            ),
            Settings => tr(
                l,
                ["光色設定", "光色设置", "光の設定", "Lighting", "빛 설정"],
            ),
            Lock | ChromaLock | HueLock => {
                let sym = match k {
                    ChromaLock => "C",
                    HueLock => "H",
                    _ if grey => "G",
                    _ => "L",
                };
                fill(dc, r, bg);
                label(dc, r, sym, fg, 12, true, true);
                if active {
                    fill(dc, rect(r.left + 3, r.bottom - 3, w - 6, 2), fg);
                }
                return;
            }
            Compare => tr(l, ["比較", "比较", "比較", "Compare", "비교"]),
            LightSets => tr(l, ["光色組", "光色组", "セット", "Sets", "세트"]),
            Light => {
                let [level, c, hue] = self.spectrum_lch();
                let mut bar = Vec::with_capacity(w as usize);
                for i in 0..w {
                    bar.push(hex(from_lch(i as f32 / (w - 1).max(1) as f32, c, hue)));
                }
                fill(dc, r, 0x252629);
                dib(
                    dc,
                    rect(r.left, r.top + (h - 14) / 2, w, 14),
                    w,
                    1,
                    bar.as_ptr().cast(),
                    false,
                );
                let pos = r.left + ((w - 1) as f32 * level).round() as i32;
                let pos = pos.clamp(r.left + 2, r.right - 3);
                fill(dc, rect(pos - 2, r.top, 5, h), 0x1c2024);
                fill(
                    dc,
                    rect(pos - 1, r.top + 1, 3, h - 2),
                    if lock || grey { 0x91e0ec } else { 0xffffff },
                );
                return;
            }
            Harmony => harmony(l, opt.harmony),
            Dots => {
                if self.work.e.selection().is_some() {
                    tr(l, ["選區色", "选区色", "選択色", "Selection", "선택색"])
                } else {
                    tr(l, ["畫面色", "画面色", "画面色", "Artwork", "화면색"])
                }
            }
            GlazePen if w < 72 => tr(l, ["藏色筆", "藏色笔", "明度筆", "Glaze", "명도 붓"]),
            GlazePen => tr(
                l,
                [
                    "藏色筆",
                    "藏色笔",
                    "明度固定ブラシ",
                    "Value glaze",
                    "명도 유지 붓",
                ],
            ),
            Glaze => {
                if opt.glaze {
                    "▾"
                } else {
                    "◂"
                }
            }
            Chip(i) => {
                let c = self.resolve_swatch(self.spectrum_chips()[i]);
                fill(dc, r, hex(c));
                ring(dc, r, c == self.spectrum_display(), over);
                return;
            }
        };
        fill(dc, r, bg);
        let size = if compact && (w < 49 || text.chars().count() > 7) {
            11
        } else {
            12
        };
        label(dc, r, text, fg, size, active, true);
    }
}
