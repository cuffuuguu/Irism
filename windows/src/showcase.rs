//! Non-destructive export. The dialog operates entirely on a snapshot.
//! The file picker and the reserved-name check use the same path as public PNG.
use super::*;
use irism_core::grain::{GrainOptions, GrainStyle};
use publishing::{Form, Panel, caption, enable, value};
use std::io::Read;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT};
mod form;
mod preview;
#[cfg(test)]
mod tests;

const PREVIEW: i32 = 2001;
const MODE: i32 = 2002;
const TEXT: i32 = 2003;
const IMPORT: i32 = 2004;
const INK: i32 = 2005;
const POSITION: i32 = 2006;
const ANGLE: i32 = 2007;
const WIDTH: i32 = 2008;
const OPACITY: i32 = 2009;
const ALPHA: i32 = 2010;
const GRAIN: i32 = 2011;
const STRENGTH: i32 = 2012;
const SCALE: i32 = 2013;
const EDGE: i32 = 2014;
const AUTHOR: i32 = 2015;
const TRACE: i32 = 2016;
const NOTICE: i32 = 2017;
const ORIGINAL: i32 = 2018;
const DETAIL: i32 = 2019;
const SIZE_HINT: i32 = 2020;
const STATUS: i32 = 2021;

unsafe fn index(h: HWND, id: i32) -> usize {
    SendDlgItemMessageW(h, id, CB_GETCURSEL, 0, 0).max(0) as usize
}
unsafe fn checked(h: HWND, id: i32) -> bool {
    SendDlgItemMessageW(h, id, BM_GETCHECK, 0, 0) == 1
}
fn dimensions(doc: &Snapshot, edge: Option<usize>) -> [usize; 2] {
    let size = [doc.width(), doc.height()];
    let longest = size[0].max(size[1]);
    let k = edge.unwrap_or(longest).min(longest) as f64 / longest as f64;
    size.map(|v| (v as f64 * k).round().max(1.) as usize)
}

struct Setup {
    l: Lang,
    doc: Snapshot,
    base: ShowcaseCopy,
    display: Option<DisplayTransform>,
    logo: Option<(String, ShowcaseStamp)>,
    signature: Option<(String, usize, ShowcaseStamp)>,
    frame: Option<preview::Frame>,
    focus: [f32; 2],
    result: Option<(PathBuf, ShowcaseCopy)>,
}

impl Setup {
    fn new(doc: Snapshot, l: Lang) -> Result<Self, String> {
        let display = doc.display_transform(false).map_err(|e| e.to_string())?;
        let base = doc
            .showcase(&ShowcaseOptions {
                max_edge: Some(960),
                ..Default::default()
            })
            .map_err(|e| protection::explain(l, e))?;
        Ok(Self {
            l,
            doc,
            base,
            display,
            logo: None,
            signature: None,
            frame: None,
            focus: [0.5; 2],
            result: None,
        })
    }

    unsafe fn load_logo(&mut self, h: HWND) -> Result<(), String> {
        let Some(file) = dialogs::pick_file(h, true, "PNG\0*.png\0", "png", "", false) else {
            return Ok(());
        };
        let mut bytes = Vec::new();
        std::fs::File::open(&file)
            .and_then(|f| f.take(64 * 1024 * 1024 + 1).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        let stamp = ShowcaseStamp::from_png(&bytes).map_err(|_| {
            self.l.text(
            "請選擇有可見內容的靜態 PNG。上限 64 MiB、每邊 8192 px、總計 16 MP。",
            "可視部分がある静止 PNG を選択してください。64 MiB、各辺 8192 px、合計 16 MP まで。",
            "Choose a visible still PNG up to 64 MiB, 8192 px per side and 16 MP.")
        })?;
        self.logo = Some((
            file.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            stamp,
        ));
        SendDlgItemMessageW(h, MODE, CB_SETCURSEL, 1, 0);
        self.update(h);
        Ok(())
    }

    unsafe fn options(&mut self, h: HWND) -> Result<ShowcaseOptions, String> {
        let l = self.l;
        let mode = index(h, MODE);
        let placement = [
            StampPlacement::BottomRight,
            StampPlacement::BottomLeft,
            StampPlacement::TopRight,
            StampPlacement::TopLeft,
            StampPlacement::Center,
            StampPlacement::Tiled,
        ][index(h, POSITION).min(5)];
        let tiled = placement == StampPlacement::Tiled && mode != 2;
        let g = index(h, GRAIN);
        for id in [TEXT, INK] {
            enable(h, id, mode == 0);
        }
        for id in [POSITION, WIDTH, OPACITY, ALPHA] {
            enable(h, id, mode != 2);
        }
        enable(h, ANGLE, tiled);
        for id in [STRENGTH, SCALE] {
            enable(h, id, g != 0);
        }
        let number = |id, min, max, field: &str| {
            value(h, id)
                .parse::<i32>()
                .ok()
                .filter(|n| (min..=max).contains(n))
                .ok_or_else(|| format!("{field}  ·  {min}–{max}"))
        };
        let stamp = match mode {
            0 => {
                let (s, style) = (value(h, TEXT), index(h, INK));
                if !self
                    .signature
                    .as_ref()
                    .is_some_and(|(t, i, _)| t == &s && *i == style)
                {
                    let stamp = preview::signature(l, &s, style).ok_or_else(|| {
                        l.text(
                            "請輸入可見的短簽名。",
                            "短い署名を入力してください。",
                            "Enter a short visible signature.",
                        )
                    })?;
                    self.signature = Some((s, style, stamp));
                }
                self.signature.as_ref().map(|(_, _, v)| v.clone())
            }
            1 => Some(
                self.logo
                    .as_ref()
                    .ok_or_else(|| {
                        l.text(
                            "請先選擇 PNG 圖標。",
                            "PNG ロゴを選択してください。",
                            "Load your PNG logo first.",
                        )
                    })?
                    .1
                    .clone(),
            ),
            _ => None,
        };
        let mut o = ShowcaseOptions {
            stamp,
            placement,
            max_edge: [
                None,
                Some(4096),
                Some(2560),
                Some(2048),
                Some(1600),
                Some(1080),
                Some(800),
            ][index(h, EDGE).min(6)],
            preserve_alpha: checked(h, ALPHA),
            resilient: checked(h, TRACE),
            no_training_notice: checked(h, NOTICE),
            ..Default::default()
        };
        if o.stamp.is_some() {
            o.width_percent = number(
                WIDTH,
                1,
                100,
                l.text("浮水印寬度 %", "透かし幅 %", "Mark width %"),
            )? as u8;
            o.opacity = ((number(
                OPACITY,
                0,
                100,
                l.text("不透明度 %", "不透明度 %", "Opacity %"),
            )? * 255
                + 50)
                / 100) as u8;
            if tiled {
                o.angle_degrees =
                    number(ANGLE, -180, 180, l.text("角度 °", "角度 °", "Tilt °"))? as f32;
            }
        }
        if g != 0 {
            o.grain = GrainOptions {
                style: match g {
                    1 => GrainStyle::Chroma,
                    2 => GrainStyle::Paper,
                    _ => GrainStyle::Screen,
                },
                strength: number(STRENGTH, 0, 100, l.text("強度 %", "強さ %", "Strength %"))? as u8,
                scale: number(
                    SCALE,
                    50,
                    300,
                    l.text("顆粒大小 %", "粒の大きさ %", "Grain size %"),
                )? as u16,
                ..Default::default()
            };
        }
        let id = value(h, AUTHOR);
        if !id.is_empty() || o.resilient {
            if !valid_author_id(&id) {
                return Err(protection::explain(l, PublicPngError::InvalidId));
            }
            o.author_id = Some(id);
        }
        let [w, height] = dimensions(&self.doc, o.max_edge);
        if o.resilient && w.min(height) < 512 {
            return Err(l
                .text(
                    "增強追溯要求輸出寬高均達 512 px。",
                    "追跡強化は出力の両辺が 512 px 以上必要です。",
                    "Extra tracing needs both output dimensions to reach 512 px.",
                )
                .into());
        }
        Ok(o)
    }

    unsafe fn proof(&mut self, h: HWND) -> Result<preview::Frame, String> {
        let mut opts = self.options(h)?;
        let [w, height] = dimensions(&self.doc, opts.max_edge);
        caption(h, SIZE_HINT, &format!("{w} × {height} px"));
        let detail = checked(h, DETAIL);
        if checked(h, ORIGINAL) {
            opts = ShowcaseOptions {
                max_edge: opts.max_edge,
                ..Default::default()
            };
        }
        let copy = if detail {
            self.doc.showcase(&opts)
        } else {
            // Hidden marks need full-size coverage and do not belong in a proxy.
            self.base.preview(&opts)
        }
        .map_err(|e| self.explain(e))?;
        let mut area = RECT::default();
        GetClientRect(GetDlgItem(h, PREVIEW), &mut area);
        preview::Frame::from_copy(
            &copy,
            self.display.as_ref(),
            detail,
            [area.right.max(1) as usize, area.bottom.max(1) as usize],
            self.focus,
        )
    }

    fn explain(&self, e: PublicPngError) -> String {
        match e{
            PublicPngError::Capacity(_)=>self.l.text("不透明區域不足。請增加輸出尺寸、關閉增強追溯或移除 ID。","不透明領域が不足しています。出力を大きくするか追跡強化や ID を外してください。","Not enough opaque area. Increase output size, turn off extra tracing or remove the ID.").into(),
            other=>protection::explain(self.l,other)
        }
    }

    unsafe fn update(&mut self, h: HWND) {
        KillTimer(h, 1);
        match self.proof(h) {
            Ok(f) => {
                self.frame = Some(f);
                let mut notes = vec![self.l.text(
                    "點選預覽任一處檢視原寸，再點一次返回。",
                    "画像をクリックすると等倍になり、再クリックで戻ります。",
                    "Click anywhere in the preview for actual pixels. Click again to return.",
                )];
                if index(h, MODE) == 1
                    && let Some((name, _)) = &self.logo
                {
                    notes.push(name.as_str());
                }
                if checked(h, NOTICE) {
                    notes.push(NO_TRAINING_NOTICE);
                }
                caption(h, STATUS, &notes.join("\n"));
                enable(h, IDOK, true);
            }
            Err(e) => {
                self.frame = None;
                caption(h, STATUS, &e);
                caption(h, SIZE_HINT, "");
                enable(h, IDOK, false);
            }
        }
        InvalidateRect(GetDlgItem(h, PREVIEW), null_mut(), 0);
    }

    unsafe fn accept(&mut self, h: HWND) -> Result<(), String> {
        let settings = self.options(h)?;
        let Some(path) = dialogs::pick_file(h, false, "PNG\0*.png\0", "png", "showcase.png", false)
        else {
            return Ok(());
        };
        if path.try_exists().map_err(|e| e.to_string())? {
            return Err(protection::explain(self.l, PublicPngError::InvalidPath));
        }
        let copy = self.doc.showcase(&settings).map_err(|e| self.explain(e))?;
        self.result = Some((path, copy));
        EndDialog(h, 1);
        Ok(())
    }
}

impl Panel for Setup {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                form::init(h, self.l);
                self.update(h);
            }
            WM_DRAWITEM if w == PREVIEW as usize && p != 0 => {
                let item = &*(p as *const DRAWITEMSTRUCT);
                paint::fill(item.hDC, item.rcItem, 0x303238);
                if let Some(frame) = &self.frame {
                    frame.draw(item);
                }
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_TIMER if w == 1 => self.update(h),
            WM_COMMAND => {
                let notify = (w >> 16) as u32;
                match w as u16 as i32 {
                    IDCANCEL => {
                        EndDialog(h, 0);
                    }
                    id @ (IMPORT | IDOK) => {
                        let result = if id == IMPORT {
                            self.load_logo(h)
                        } else {
                            self.accept(h)
                        };
                        if let Err(e) = result {
                            msg(h, &e, MB_ICONWARNING);
                        }
                    }
                    TRACE | ALPHA | NOTICE | ORIGINAL | DETAIL => self.update(h),
                    PREVIEW if notify == 0 => {
                        let detail = checked(h, DETAIL);
                        if !detail && let Some(frame) = &self.frame {
                            let Some(focus) = frame.hit(GetDlgItem(h, PREVIEW)) else {
                                return 1;
                            };
                            self.focus = focus;
                        }
                        SendDlgItemMessageW(h, DETAIL, BM_SETCHECK, (!detail) as usize, 0);
                        self.update(h);
                    }
                    MODE | POSITION | INK | GRAIN | EDGE if notify == CBN_SELCHANGE => {
                        self.update(h)
                    }
                    TEXT | WIDTH | OPACITY | AUTHOR | STRENGTH | SCALE | ANGLE
                        if notify == EN_CHANGE =>
                    {
                        if SetTimer(h, 1, 160, None) == 0 {
                            self.update(h);
                        }
                    }
                    _ => return 0,
                }
            }
            _ => return 0,
        }
        1
    }
}

impl App {
    pub(super) unsafe fn showcase(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        let mut panel = Setup::new(self.work.doc().clone(), l)?;
        form::template(l).show(h, self.painter(), &mut panel)?;
        if let Some((path, copy)) = panel.result {
            if self.copy_name_reserved(&path) {
                return Err(protection::explain(l, PublicPngError::InvalidPath));
            }
            copy.save_png(&path)
                .map_err(|e| protection::explain(l, e))?;
            self.status = format!(
                "{}  ·  {}",
                l.text(
                    "已匯出展示副本",
                    "公開用コピーを書き出しました",
                    "Exported public copy"
                ),
                path.display()
            );
        }
        Ok(())
    }
}
