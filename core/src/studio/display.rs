use super::*;
use crate::profiles::GamutCheck;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Preview {
    #[default]
    Normal,
    Proof,
    Greyscale,
    Two,
    Three,
    Temperature,
    Saturation,
    Contrast,
    Mask,
}
pub(super) struct Pipeline {
    rgb: Arc<Vec<u8>>,
    proof: Arc<Vec<u8>>,
    intent: Intent,
    mode: Preview,
    pipe: Option<DisplayTransform>,
    gamut: Option<GamutCheck>,
    helpers: bool,
    flat_overlay: Option<(u32, bool, bool)>,
    mask_overlay: Option<(u32, u8)>,
    checkers: bool,
    contrast: Vec<u8>,
}
impl Pipeline {
    fn matches(&self, s: &Studio) -> bool {
        let d = s.doc();
        self.mode == s.preview
            && self.gamut.is_some() == s.gamut_warning_visible()
            && self.intent == d.settings.intent
            && self.helpers == s.helpers
            && self.flat_overlay == s.flat_overlay()
            && self.mask_overlay == s.visible_mask_overlay()
            && self.checkers == s.checkers
            && (self.mode != Preview::Contrast || self.contrast.len() == d.w * d.h)
            && Arc::ptr_eq(&self.rgb, &d.rgb_profile)
            && Arc::ptr_eq(&self.proof, &d.proof_profile)
    }
    fn build(s: &Studio) -> io::Result<Self> {
        let d = s.doc();
        Ok(Self {
            rgb: d.rgb_profile.clone(),
            proof: d.proof_profile.clone(),
            intent: d.settings.intent,
            mode: s.preview,
            pipe: d.display_transform(s.preview == Preview::Proof)?,
            gamut: s
                .gamut_warning_visible()
                .then(|| GamutCheck::build(d))
                .transpose()?,
            helpers: s.helpers,
            flat_overlay: s.flat_overlay(),
            mask_overlay: s.visible_mask_overlay(),
            checkers: s.checkers,
            contrast: if s.preview == Preview::Contrast {
                vec![0; d.w * d.h]
            } else {
                vec![]
            },
        })
    }
}
impl Preview {
    pub const ALL: [Self; 9] = [
        Self::Normal,
        Self::Proof,
        Self::Greyscale,
        Self::Two,
        Self::Three,
        Self::Temperature,
        Self::Saturation,
        Self::Contrast,
        Self::Mask,
    ];
    pub fn code(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Proof => "proof",
            Self::Greyscale => "grey",
            Self::Two => "two",
            Self::Three => "three",
            Self::Temperature => "temp",
            Self::Saturation => "sat",
            Self::Contrast => "contrast",
            Self::Mask => "mask",
        }
    }
    pub fn title(self, l: Lang) -> &'static str {
        match self {
            Self::Normal => l.text("原色", "カラー", "Colour"),
            Self::Proof => match l {
                Lang::ZhHans => "CMYK 软打样",
                Lang::Ko => "CMYK 소프트 프루프",
                _ => l.text("CMYK 軟打樣", "CMYK ソフトプルーフ", "CMYK soft proof"),
            },
            Self::Greyscale => l.text("明度", "明度", "Greyscale"),
            Self::Two => l.text("二階明暗", "白黒 2 階調", "Two values"),
            Self::Three => l.text("三階明暗", "3 階調", "Three values"),
            Self::Temperature => l.text("冷暖", "暖色と寒色", "Temperature"),
            Self::Saturation => l.text("飽和度", "彩度", "Saturation"),
            Self::Contrast => l.text("局部對比", "局所コントラスト", "Local contrast"),
            Self::Mask => l.text("圖層遮罩", "レイヤーマスク", "Layer mask"),
        }
    }
}
impl Studio {
    pub fn gamut_warning_visible(&self) -> bool {
        self.gamut_warning && matches!(self.preview, Preview::Normal | Preview::Proof)
    }
    pub fn gamut_basis(&self) -> Option<GamutBasis> {
        self.display
            .as_ref()
            .filter(|cache| cache.matches(self))?
            .gamut
            .as_ref()
            .map(GamutCheck::basis)
    }
    pub fn gamut_title(&self) -> &'static str {
        match self.lang() {
            Lang::Zh => "印刷色域警示（估計）",
            Lang::ZhHans => "印刷色域警告（估算）",
            Lang::Ja => "印刷色域の警告（目安）",
            Lang::En => "Print gamut warning (estimate)",
            Lang::Ko => "인쇄 색역 경고 (추정)",
        }
    }
    pub fn set_gamut_warning(&mut self, enabled: bool) -> io::Result<()> {
        let before = self.gamut_warning;
        self.gamut_warning = enabled;
        if let Err(error) = self.preview_mode(self.preview) {
            self.gamut_warning = before;
            return Err(error);
        }
        Ok(())
    }
    fn visible_mask_overlay(&self) -> Option<(u32, u8)> {
        let key = self.mask_overlay?;
        let d = self.doc();
        (self.preview != Preview::Mask
            && !self.e.quick_mask()
            && d.current().mask
            && key == (d.id(), d.page_index(), d.current().id))
            .then_some((d.current().id, d.current().mask_default))
    }
    pub fn mask_area_visible(&self) -> bool {
        self.visible_mask_overlay().is_some()
    }
    pub fn preview_mode(&mut self, mode: Preview) -> io::Result<()> {
        let old = self.preview;
        self.preview = mode;
        match Pipeline::build(self) {
            Ok(cache) => {
                self.display = Some(cache);
                self.e.invalidate();
                Ok(())
            }
            Err(e) => {
                self.preview = old;
                Err(e)
            }
        }
    }
    pub fn render(&mut self, pixels: &mut [u8], bgra: bool) -> io::Result<usize> {
        if pixels.len() != self.doc().w * self.doc().h * 4 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if !self.display.as_ref().is_some_and(|p| p.matches(self)) {
            self.display = Some(Pipeline::build(self)?);
            self.e.invalidate()
        }
        let display = self.display.as_mut().unwrap();
        if display.pipe.is_none()
            && display.gamut.is_none()
            && display.flat_overlay.is_none()
            && display.mask_overlay.is_none()
            && self.preview == Preview::Normal
            && self.helpers
            && !self.checkers
        {
            return Ok(self.e.render(pixels, bgra));
        }
        if self.e.dirty.is_empty() {
            return Ok(0);
        }
        self.e.include_border_tiles();
        let mut tmp = [0u8; BYTES];
        let doc = &self.e.state;
        let mode = self.preview;
        // Ordinary artwork and the proof already contain delivery pixels.
        // Recompose only if a visible helper or checkerboard could differ.
        let extra_composite = display.gamut.is_some()
            && mode != Preview::Proof
            && (self.checkers
                || self.helpers && doc.layers.iter().any(|layer| {
                    !layer.hidden && (layer.role != Role::Artwork || layer.kind == Kind::Scene)
                }));
        let bands = match mode {
            Preview::Two => Some(crate::reference::ValueBlocks::new(2)),
            Preview::Three => Some(crate::reference::ValueBlocks::new(3)),
            _ => None,
        };
        if mode == Preview::Contrast && self.e.dirty.len() != doc.span() {
            // Contrast samples six pixels to either side. Recompute the
            // neighboring tile as well, but never scan unaffected pages.
            let cols = doc.cols() as u32;
            for k in self.e.dirty.iter().copied().collect::<Vec<_>>() {
                if k % cols != 0 {
                    self.e.dirty.insert(k - 1);
                }
                if k % cols + 1 < cols {
                    self.e.dirty.insert(k + 1);
                }
                if k >= cols {
                    self.e.dirty.insert(k - cols);
                }
                if ((k + cols) as usize) < doc.span() {
                    self.e.dirty.insert(k + cols);
                }
            }
        }
        let overlay = self.e.quick_overlay_keys(false);
        let updates = std::mem::take(&mut self.e.dirty);
        let n = updates.len();
        for &k in &updates {
            let view = View {
                helpers: self.helpers && !matches!(mode, Preview::Proof | Preview::Contrast),
                top: usize::MAX,
            };
            doc.compose(
                k,
                &mut tmp,
                (!self.checkers || matches!(mode, Preview::Proof | Preview::Contrast))
                    .then_some(doc.settings.paper),
                view,
            );
            // Analyse delivery pixels only. Never include checkers, reference
            // sheets, selections or UI tints in the gamut estimate.
            let flags = if let Some(check) = display.gamut.as_ref() {
                let mut delivery;
                let source = if extra_composite {
                    delivery = [0u8; BYTES];
                    doc.compose(k, &mut delivery, Some(doc.settings.paper), View::EXPORT);
                    &delivery
                } else {
                    &tmp
                };
                match check.flags(source) {
                    Ok(result) => Some(result),
                    Err(error) => {
                        self.e.dirty.extend(updates.iter().copied());
                        return Err(error);
                    }
                }
            } else {
                None
            };
            if let Some(op) = &display.pipe {
                if let Err(error) = op.paint(&mut tmp) {
                    self.e.dirty.extend(updates.iter().copied());
                    return Err(error);
                }
            }
            let layer = &doc.layers[doc.active];
            for (i, c) in tmp.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = i % SIDE;
                let y = i / SIDE;
                if c[3] != 255 {
                    let paper = if ((x / 8 + y / 8) & 1) == 0 { 236 } else { 207 };
                    for j in 0..3 {
                        c[j] = mix(paper, c[j], c[3])
                    }
                    c[3] = 255;
                }
                let rgb = [c[0], c[1], c[2]];
                let out = match mode {
                    Preview::Normal | Preview::Proof => continue,
                    Preview::Greyscale => [grey(rgb); 3],
                    Preview::Two | Preview::Three => {
                        let map = bands.as_ref().unwrap();
                        map.colours[map.index_of_grey(grey(rgb))]
                    }
                    Preview::Saturation => [(255. * rgb_hsv(rgb)[1]).round() as u8; 3],
                    Preview::Temperature => {
                        let t = ((rgb[0] as f32 - rgb[2] as f32) * 0.65
                            + (rgb[1] as f32 - rgb[2] as f32) * 0.2)
                            .clamp(-127., 127.) as i16;
                        [(128 + t) as u8, (132 - t.abs() / 3) as u8, (128 - t) as u8]
                    }
                    Preview::Mask => {
                        [layer.mask.get(&k).map_or(layer.info.mask_default, |m| m[i]); 3]
                    }
                    Preview::Contrast => {
                        let px = (k as usize % doc.cols()) * SIDE + x;
                        let py = (k as usize / doc.cols()) * SIDE + y;
                        if px < doc.w && py < doc.h {
                            display.contrast[py * doc.w + px] = grey(rgb)
                        }
                        continue;
                    }
                };
                c[..3].copy_from_slice(&out)
            }
            if mode != Preview::Contrast {
                if let Some((_, dividers, protection)) = display.flat_overlay {
                    Self::tint_flats(layer, k, &mut tmp, dividers, protection);
                }
                if display.mask_overlay.is_some() {
                    let mask = layer.mask.get(&k);
                    for (i, c) in tmp.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let alpha = mask.map_or(layer.mask_default, |tile| tile[i]);
                        tint_mask_area(c, alpha);
                    }
                }
                if let Some(flags) = flags {
                    for (i, flagged) in flags.into_iter().enumerate() {
                        if flagged {
                            let stripe = ((i % SIDE + i / SIDE) / 4) % 2 == 0;
                            let ink = if stripe { [255, 49, 194] } else { [43, 13, 57] };
                            let px = &mut tmp[4 * i..4 * i + 3];
                            for (v, tint) in px.iter_mut().zip(ink) {
                                *v = mix(*v, tint, 186);
                            }
                        }
                    }
                }
                doc.copy_tile(k, pixels, &tmp, bgra)
            }
        }
        if mode == Preview::Contrast {
            let lum = &display.contrast;
            let (w, h) = (doc.w, doc.h);
            for k in updates {
                let left = (k as usize % doc.cols()) * SIDE;
                let top = (k as usize / doc.cols()) * SIDE;
                for y in top..(top + SIDE).min(h) {
                    for x in left..(left + SIDE).min(w) {
                        let j = y * w + x;
                        let contrast = [
                            y * w + x.saturating_sub(6),
                            y * w + (x + 6).min(w - 1),
                            y.saturating_sub(6) * w + x,
                            (y + 6).min(h - 1) * w + x,
                        ]
                        .into_iter()
                        .map(|i| lum[i].abs_diff(lum[j]))
                        .max()
                        .unwrap();
                        let c = contrast.saturating_mul(3);
                        let mut out = [c, c, c, 255];
                        if display.mask_overlay.is_some() {
                            let layer = &doc.layers[doc.active];
                            let alpha = layer.mask.read(doc.cols(), x, y, layer.mask_default)[0];
                            tint_mask_area(&mut out, alpha);
                            if bgra {
                                out.swap(0, 2);
                            }
                        }
                        pixels[j * 4..j * 4 + 4].copy_from_slice(&out);
                    }
                }
            }
        }
        self.e.draw_quick_overlay(pixels, bgra, overlay);
        Ok(n)
    }
}

fn tint_mask_area(c: &mut Rgba, alpha: u8) {
    for (channel, tint) in c.iter_mut().zip([146, 76, 234]) {
        *channel = mix(*channel, tint, (255 - alpha) / 2);
    }
}
