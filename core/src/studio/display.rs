use super::*;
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
    helpers: bool,
    flat_overlay: Option<(u32, bool, bool)>,
    checkers: bool,
    contrast: Vec<u8>,
}
impl Pipeline {
    fn matches(&self, s: &Studio) -> bool {
        let d = s.doc();
        self.mode == s.preview
            && self.intent == d.settings.intent
            && self.helpers == s.helpers
            && self.flat_overlay == s.flat_overlay()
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
            helpers: s.helpers,
            flat_overlay: s.flat_overlay(),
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
            Self::Proof => l.text("CMYK 校樣", "CMYK プルーフ", "CMYK proof"),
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
            && display.flat_overlay.is_none()
            && self.preview == Preview::Normal
            && self.helpers
            && !self.checkers
        {
            return Ok(self.e.render(pixels, bgra));
        }
        if self.e.dirty.is_empty() {
            return Ok(0);
        }
        let mut tmp = [0u8; BYTES];
        let doc = &self.e.state;
        let mode = self.preview;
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
            if let Some(op) = &display.pipe {
                op.paint(&mut tmp)?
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
                    Preview::Two => [if grey(rgb) > 133 { 242 } else { 25 }; 3],
                    Preview::Three => {
                        [match grey(rgb) {
                            0..=85 => 33,
                            86..=169 => 125,
                            _ => 232,
                        }; 3]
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
                        pixels[j * 4..j * 4 + 4].copy_from_slice(&[c, c, c, 255]);
                    }
                }
            }
        }
        self.e.draw_quick_overlay(pixels, bgra, overlay);
        Ok(n)
    }
}
