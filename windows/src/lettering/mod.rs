//! Windows comic tools reuse Studio gestures for mouse, Windows Ink and WinTab.
use super::*;
mod editor;
pub(crate) mod fonts;
mod handles;
mod story;

#[derive(Clone)]
pub(super) struct Defaults {
    text: TextBlock,
    balloon: Balloon,
    frame: ComicFrame,
    focus: MotionLines,
    speed: MotionLines,
}
impl Defaults {
    pub(super) fn new(lang: Lang) -> Self {
        let text = TextBlock {
            family: lang
                .text("Microsoft JhengHei", "Yu Gothic", "Segoe UI")
                .into(),
            ..TextBlock::default()
        };
        let balloon = Balloon {
            a: [0.; 2],
            b: [240., 180.],
            shape: BalloonShape::Ellipse,
            tail: None,
            tail_width: 36.,
            color: [0; 3],
            fill: Some([255; 3]),
            weight: 4.,
        };
        let frame = ComicFrame::new([0.; 2], [1200., 1600.], [0; 3], 6., 24.);
        let focus = MotionLines {
            from: [0.; 2],
            to: [90., 90.],
            focus: true,
            color: [0; 3],
            weight: 4.,
            count: 180,
            span: 400.,
        };
        let speed = MotionLines {
            focus: false,
            count: 48,
            ..focus.clone()
        };
        Self {
            text,
            balloon,
            frame,
            focus,
            speed,
        }
    }
    fn remember(&mut self, object: &ComicObject) {
        match object {
            ComicObject::Text(t) => {
                self.text = t.clone();
                self.text.content.clear();
                self.text.at = [0.; 2];
            }
            ComicObject::Balloon(b) => {
                self.balloon.shape = b.shape;
                self.balloon.weight = b.weight;
                self.balloon.fill = b.fill;
                self.balloon.tail_width = b.tail_width;
            }
            ComicObject::Frame(f) => {
                self.frame.weight = f.weight;
                self.frame.gutter = f.gutter;
            }
            ComicObject::Lines(m) => {
                let v = if m.focus {
                    &mut self.focus
                } else {
                    &mut self.speed
                };
                v.weight = m.weight;
                v.count = m.count;
                v.span = m.span;
            }
        }
    }
    fn sample(&self, tool: Tool, ink: Rgb, lang: Lang) -> ComicObject {
        let mut obj = match tool {
            Tool::Balloon | Tool::Tail => ComicObject::Balloon(self.balloon.clone()),
            Tool::Frame | Tool::Split | Tool::PanelMask => ComicObject::Frame(self.frame.clone()),
            Tool::SpeedLines => ComicObject::Lines(self.speed.clone()),
            Tool::FocusLines => ComicObject::Lines(self.focus.clone()),
            _ => ComicObject::Text(TextBlock {
                content: lang.text("文字預覽", "文字見本", "Type sample").into(),
                ..self.text.clone()
            }),
        };
        *colour(&mut obj) = ink;
        obj
    }
}
fn colour(obj: &mut ComicObject) -> &mut Rgb {
    match obj {
        ComicObject::Balloon(b) => &mut b.color,
        ComicObject::Frame(f) => &mut f.color,
        ComicObject::Lines(m) => &mut m.color,
        ComicObject::Text(t) => &mut t.color,
    }
}
fn associated(tool: Tool, obj: &ComicObject) -> bool {
    match obj {
        ComicObject::Text(_) => tool == Tool::Text,
        ComicObject::Balloon(_) => matches!(tool, Tool::Balloon | Tool::Tail),
        ComicObject::Frame(_) => matches!(tool, Tool::Frame | Tool::Split | Tool::PanelMask),
        ComicObject::Lines(m) => {
            tool == if m.focus {
                Tool::FocusLines
            } else {
                Tool::SpeedLines
            }
        }
    }
}
impl App {
    pub(super) fn balloon_preview(&self, a: [f32; 2], b: [f32; 2]) -> Vec<[f32; 2]> {
        Balloon {
            a,
            b,
            ..self.comics.balloon.clone()
        }
        .contour()
    }
    fn template_comic(&self) -> ComicObject {
        self.comics
            .sample(self.work.tool, self.work.brush.rgb, self.work.lang())
    }
    fn active_comic(&self) -> Option<&ComicObject> {
        let d = self.work.doc();
        Some(d.lettering(d.active())?.object())
    }
    fn relevant_comic(&self) -> Option<&ComicObject> {
        self.active_comic()
            .filter(|obj| associated(self.work.tool, obj))
    }
    fn save_object(&mut self, mut obj: ComicObject, create: bool) -> Result<(), String> {
        let lang = self.work.lang();
        let id = (!create).then(|| self.work.doc().current().id);
        let mut name = self.work.tool.title(lang).to_owned();
        let glyphs = if let ComicObject::Text(t) = &obj {
            if !fonts::installed(&t.family) {
                return Err(lang.text(
                    "這台電腦沒有原字型，請編輯物件並改用已安裝的字型。原圖仍會保留。",
                    "元のフォントがありません。編集でインストール済みのフォントを選択してください。元の表示は維持されます。",
                    "The original font is unavailable. Edit the object and choose an installed font. The saved image is unchanged.").into());
            }
            let title: String = t
                .content
                .lines()
                .find(|v| !v.trim().is_empty())
                .unwrap_or_default()
                .trim()
                .chars()
                .take(28)
                .collect();
            name = format!("{}  ·  {title}", Tool::Text.title(lang));
            Some(fonts::mask(t).ok_or_else(||lang.text(
                "文字範圍過大或字型無法使用，請縮小字級或分成數個文字圖層。",
                "フォントまたは文字範囲を確認し、文字サイズを小さくするか分割してください。",
                "Check the font or reduce the size of this block. Long passages can use multiple text layers.").to_owned())?)
        } else {
            None
        };
        if !self
            .work
            .e
            .put_lettering(id, &name, obj.clone(), glyphs.as_ref())
        {
            if !create && self.partial_caption() {
                return Err(lang.text(
                    "這層只有目前選取的文字框可改字或換色。請保留原格式，使用等長或更短的單行文字，字形不得超出原框。其他文字未變更。",
                    "選択した枠の本文と文字色のみ編集できます。書式はそのまま、元の文字数以内で枠に収まる1行にしてください。ほかの文字は変更されていません。",
                    "Only the selected block can be edited. Keep the original style and use one line that fits the frame and character count. Other blocks are unchanged.").into());
            }
            return Err(self.object_error());
        }
        self.comics.remember(&obj);
        if create && let ComicObject::Text(_) = &obj {
            self.work.color(*colour(&mut obj));
            self.sync_color();
        }
        Ok(())
    }
    fn object_error(&self) -> String {
        self.work.lang().text(
            "請確認圖層可編輯、物件在畫布內，並檢查線寬與格間距。",
            "レイヤーのロック、キャンバスの範囲、線幅とコマ間隔を確認してください。",
            "Check that the layer is editable and the object fits on the canvas. Check line width and gutter.").into()
    }
    fn partial_caption(&self) -> bool {
        let doc = self.work.doc();
        doc.lettering(doc.active())
            .is_some_and(|o| o.partial_text_frame().is_some())
    }

    fn protected_caption_at(&self, at: [f32; 2]) -> bool {
        let d = self.work.doc();
        for i in (0..d.layer_count()).rev() {
            if let Some(o) = d.lettering(i)
                && d.visible(i)
                && associated(Tool::Text, o.object())
            {
                if o.protected_text_hit(at) {
                    return true;
                }
                if o.hit(at) {
                    return false;
                }
            }
        }
        false
    }

    fn clip_rotation_hint(&self) -> bool {
        if self.work.e.source_format() != Some("CLIP") {
            return false;
        }
        let doc = self.work.doc();
        let Some(layer) = doc.lettering(doc.active()) else {
            return false;
        };
        let ComicObject::Text(t) = layer.object() else {
            return false;
        };
        let [x, y] = t.at;
        matches!((layer.page_point([x,y]), layer.page_point([x+50.,y])),
            (Some(a), Some(b)) if b[0] < a[0] || (b[1]-a[1]).abs() > 0.001)
    }

    fn object_at(&self, tool: Tool, at: [f32; 2]) -> Option<usize> {
        let d = self.work.doc();
        (0..d.layer_count()).rev().find(|&i| {
            d.lettering(i)
                .is_some_and(|o| associated(tool, o.object()) && d.visible(i) && o.hit(at))
        })
    }
    /// The click or drag reaches this point after pressure capture and cancellation
    /// handling. End capture before entering a modal dialog to avoid duplicate edits.
    pub(super) fn end_comic(&mut self) {
        let Some((tool, a, b, _)) = self.work.gesture() else {
            return;
        };
        self.work.cancel();
        self.drag = Drag::Idle;
        self.pointer = None;
        self.tablet_down = false;
        unsafe {
            if !self.hwnd.is_null() && GetCapture() == self.hwnd {
                ReleaseCapture();
            }
            if let Err(e) = self.comic_gesture(tool, a, b) {
                self.status = e.to_owned();
                if !self.hwnd.is_null() && tool == Tool::Text {
                    msg(self.hwnd, &e, MB_ICONWARNING);
                }
            }
        }
    }
    unsafe fn comic_gesture(&mut self, tool: Tool, a: [f32; 2], b: [f32; 2]) -> Result<(), String> {
        let l = self.work.lang();
        let delta = [(b[0] - a[0]).abs(), (b[1] - a[1]).abs()];
        let tap = delta[0].hypot(delta[1]) * self.scale() < 4.;
        if !tap && let Some(changed) = self.drag_handle(a, b) {
            return self.save_object(changed.ok_or_else(|| self.object_error())?, false);
        }
        if matches!(tool, Tool::PanelMask | Tool::Tail | Tool::Split) {
            let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
            let target = self
                .object_at(tool, a)
                .or_else(|| {
                    (tool == Tool::Split)
                        .then(|| self.object_at(tool, mid))
                        .flatten()
                })
                .or_else(|| {
                    (tool == Tool::Split && self.relevant_comic().is_some())
                        .then(|| self.work.doc().active())
                });
            let Some(i) = target else {
                return Err(tool.comic_hint(l).into());
            };
            if !self.work.choose_layer(i) {
                return Err(self.object_error());
            }
            if tool == Tool::PanelMask {
                if self.work.e.panel_folder(
                    a,
                    l.text("畫格", "コマ", "Panel"),
                    l.text("畫稿", "作画", "Artwork"),
                ) {
                    self.work.choose(Tool::Ink);
                    return Ok(());
                }
                return Err(self.object_error());
            }
            let layer = self
                .work
                .doc()
                .lettering(i)
                .ok_or_else(|| self.object_error())?;
            let mut obj = layer.object().clone();
            let p = layer.local(a).ok_or_else(|| self.object_error())?;
            let q = layer.local(b).ok_or_else(|| self.object_error())?;
            let ok = match &mut obj {
                ComicObject::Balloon(b) => b.set_tail(p, q),
                ComicObject::Frame(f) => f.split(p, q),
                _ => false,
            };
            if !ok {
                return Err(tool.comic_hint(l).into());
            }
            return self.save_object(obj, false);
        }
        if tap && tool == Tool::Text && self.protected_caption_at(a) {
            return Err(l.text("這是保留的文字框。此圖層只開放通過檢查的單一文字框。",
            "このテキスト枠は保護されています。このレイヤーは対応する1つの枠のみ編集できます。",
            "This block is protected. Only one compatible text block on this layer can be edited.").into());
        }
        if tap && let Some(i) = self.object_at(tool, a) {
            self.work.choose_layer(i);
            self.show_active();
            return self.comic_command(self.hwnd, "comic.edit");
        }
        let mut obj = self.template_comic();
        match &mut obj {
            ComicObject::Text(t) => {
                t.at = a;
                t.content.clear();
                if !fonts::installed(&t.family) {
                    t.family = "Segoe UI".into();
                }
                if !tap {
                    t.at = [a[0].min(b[0]), a[1].min(b[1])];
                    t.wrap = delta[usize::from(t.vertical)]
                        .round()
                        .clamp(t.size as f32, 32000.) as u16;
                }
                let Some(result) = editor::show(self.hwnd, l, obj, false, false, false) else {
                    return Ok(());
                };
                obj = result;
            }
            _ if tap => return Err(tool.comic_hint(l).into()),
            ComicObject::Balloon(v) => {
                v.a = a;
                v.b = b;
            }
            ComicObject::Frame(v) => {
                v.a = a;
                v.b = b;
            }
            ComicObject::Lines(v) => {
                v.from = a;
                v.to = b;
            }
        }
        self.save_object(obj, true)
    }

    /// Commands in the dock operate on a compatible selected object, otherwise
    /// on defaults for the next gesture. "New object settings" always edits defaults.
    pub(super) unsafe fn comic_command(&mut self, h: HWND, id: &str) -> Result<(), String> {
        if id == "comic.story" {
            return self.story_editor(h);
        }
        let lang = self.work.lang();
        if matches!(id, "comic.mask" | "comic.raster") {
            let ok = if id == "comic.raster" {
                self.work.e.rasterize_lettering()
            } else {
                self.work.e.mask_below_frame()
            };
            return if ok {
                Ok(())
            } else {
                Err(lang.text(
                "請選擇可編輯物件，下方圖層需為同層級且尚無遮罩。",
                "編集可能なオブジェクトを選択してください。下のレイヤーは同じ階層で、マスクがないものに限ります。",
                "Select an editable object. The layer below a frame must be a sibling without an existing mask.").into())
            };
        }
        let selected = match id {
            "comic.style" => None,
            "comic.edit" | "comic.colour" | "comic.notail" | "comic.unsplit" => self.active_comic(),
            _ => self.relevant_comic(),
        };
        let new_style = selected.is_none();
        let mut obj = selected.cloned().unwrap_or_else(|| self.template_comic());
        if id == "comic.colour" {
            *colour(&mut obj) = self.work.brush.rgb;
        } else {
            match (id, &mut obj) {
                ("comic.vertical", ComicObject::Text(t)) => t.vertical = !t.vertical,
                ("comic.align", ComicObject::Text(t)) => {
                    t.align = match t.align {
                        TextAlign::Start => TextAlign::Center,
                        TextAlign::Center => TextAlign::End,
                        TextAlign::End => TextAlign::Start,
                    }
                }
                ("comic.bold", ComicObject::Text(t)) => t.bold = !t.bold,
                ("comic.shape", ComicObject::Balloon(b)) => {
                    b.shape = match b.shape {
                        BalloonShape::Ellipse => BalloonShape::Rounded,
                        BalloonShape::Rounded => BalloonShape::Burst,
                        BalloonShape::Burst => BalloonShape::Ellipse,
                    };
                }
                ("comic.fill", ComicObject::Balloon(b)) => {
                    b.fill = if b.fill.is_some() {
                        None
                    } else {
                        Some(self.work.bg)
                    }
                }
                ("comic.notail", ComicObject::Balloon(b)) => b.tail = None,
                ("comic.unsplit", ComicObject::Frame(f)) => {
                    if !f.remove_last_split() {
                        return Err(self.object_error());
                    }
                }
                _ => {
                    let clip_rotated = !new_style && self.clip_rotation_hint();
                    let Some(chosen) = editor::show(
                        h,
                        lang,
                        obj,
                        new_style,
                        clip_rotated,
                        !new_style && self.partial_caption(),
                    ) else {
                        return Ok(());
                    };
                    obj = chosen;
                }
            }
        }
        if new_style {
            self.comics.remember(&obj);
            self.work.color(*colour(&mut obj));
            self.sync_color();
            Ok(())
        } else {
            self.save_object(obj, false)
        }
    }

    pub(super) fn comic_controls(&self) -> &'static [&'static str] {
        match self.work.tool {
            Tool::Text => &[
                "comic.detail",
                "comic.size",
                "comic.vertical",
                "comic.align",
                "comic.bold",
                "comic.stroke",
                "comic.style",
            ],
            Tool::Balloon | Tool::Tail => &[
                "comic.detail",
                "comic.shape",
                "comic.fill",
                "comic.base",
                "comic.style",
            ],
            Tool::Frame | Tool::Split | Tool::PanelMask => {
                &["comic.detail", "comic.gutter", "comic.style"]
            }
            _ => &["comic.detail", "comic.count", "comic.style"],
        }
    }
    pub(super) fn comic_label(&self, key: &str) -> String {
        let l = self.work.lang();
        let fallback = self.template_comic();
        let obj = self.relevant_comic().unwrap_or(&fallback);
        let toggle = |v: bool| if v { "✓  " } else { "    " };
        match (key, obj) {
            ("comic.style", _) => l
                .text("新物件設定…", "新規設定…", "New object settings…")
                .into(),
            ("comic.vertical", ComicObject::Text(t)) => format!(
                "{}{}",
                toggle(t.vertical),
                l.text("直排", "縦書き", "Vertical")
            ),
            ("comic.bold", ComicObject::Text(t)) => {
                format!("{}{}", toggle(t.bold), l.text("粗體", "太字", "Bold"))
            }
            ("comic.align", ComicObject::Text(t)) => match t.align {
                TextAlign::Start => l.text("靠左／上", "左／上", "Left / Top"),
                TextAlign::Center => l.text("置中", "中央", "Center"),
                TextAlign::End => l.text("靠右／下", "右／下", "Right / Bottom"),
            }
            .into(),
            ("comic.size", ComicObject::Text(t)) => {
                format!("{}    {} px", l.text("字級", "サイズ", "Size"), t.size)
            }
            ("comic.stroke", ComicObject::Text(t)) => {
                format!("{}    {} px", l.text("外框", "フチ", "Outline"), t.stroke)
            }
            ("comic.shape", ComicObject::Balloon(b)) => match b.shape {
                BalloonShape::Ellipse => l.text("橢圓", "楕円", "Ellipse"),
                BalloonShape::Rounded => l.text("圓角方框", "角丸", "Rounded"),
                BalloonShape::Burst => l.text("爆炸框", "フラッシュ", "Burst"),
            }
            .into(),
            ("comic.fill", ComicObject::Balloon(b)) => format!(
                "{}{}",
                toggle(b.fill.is_some()),
                l.text("填色", "塗り", "Fill")
            ),
            ("comic.base", ComicObject::Balloon(b)) => format!(
                "{}    {} px",
                l.text("尾巴寬度", "しっぽ幅", "Tail width"),
                b.tail_width
            ),
            ("comic.gutter", ComicObject::Frame(f)) => format!(
                "{}    {} px",
                l.text("格間距", "コマ間隔", "Gutter"),
                f.gutter
            ),
            ("comic.count", ComicObject::Lines(m)) => {
                format!("{}    {}", l.text("線數", "本数", "Lines"), m.count)
            }
            (_, ComicObject::Text(t)) => format!("{}   ▾", t.family),
            (_, ComicObject::Balloon(b)) => format!(
                "{}    {} px",
                l.text("線寬", "線幅", "Line width"),
                b.weight
            ),
            (_, ComicObject::Frame(f)) => format!(
                "{}    {} px",
                l.text("線寬", "線幅", "Line width"),
                f.weight
            ),
            (_, ComicObject::Lines(m)) => format!(
                "{}    {} px",
                l.text("線寬", "線幅", "Line width"),
                m.weight
            ),
        }
    }
}
