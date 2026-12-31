use super::*;
pub fn numbers<const N: usize>(arg: &str) -> Option<[f32; N]> {
    let mut a = [0.; N];
    let mut n = 0;
    for s in arg
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、' | '×' | 'x' | '%'))
        .filter(|v| !v.is_empty())
    {
        let v = s.parse::<f32>().ok()?;
        if !v.is_finite() || n >= N {
            return None;
        }
        a[n] = v;
        n += 1;
    }
    (n == N).then_some(a)
}
pub fn new_canvas(arg: &str) -> Option<Engine> {
    let [w, h, dpi] = numbers::<3>(arg)?;
    if !(1.0..=9600.).contains(&dpi) || [w, h, dpi].iter().any(|v| v.fract() != 0.) {
        return None;
    }
    let mut e = Engine::new(w as usize, h as usize, 1)?;
    e.state.settings.dpi = dpi as u16;
    Some(e)
}
pub fn output_kind(cmd: &str) -> Option<(Raster, bool)> {
    Some(match cmd {
        "out.png" => (Raster::Png, false),
        "out.white" => (Raster::Png, true),
        "out.jpg" => (Raster::Jpeg, true),
        "out.tif" => (Raster::Tiff, false),
        "out.webp" => (Raster::WebP, false),
        "out.print.tif" => (Raster::CmykTiff, true),
        "out.print.jpg" => (Raster::CmykJpeg, true),
        _ => return None,
    })
}
impl Studio {
    pub fn prompt_value(&self, id: &str) -> String {
        if id == "warp" {
            let [l, t, r, b] = self.active_bounds();
            return format!("{l} {t}   {r} {t}   {r} {b}   {l} {b}");
        }
        self.menus()
            .into_iter()
            .flat_map(|m| m.items)
            .find(|i| i.key == id)
            .and_then(|i| i.value)
            .unwrap_or_default()
    }
    pub fn action(&mut self, id: &str, arg: &str) -> Result<bool, String> {
        if self.busy() || self.blocked_in_quick_mask(id) {
            return Ok(false);
        }
        let lang = self.lang();
        let arg = arg.trim();
        let bad = || {
            lang.text(
                "數值或範圍不正確，請確認輸入。",
                "値と範囲を確認してください。",
                "Check the values and their range.",
            )
            .to_owned()
        };
        let number = |min: f32, max: f32| -> Result<f32, String> {
            let [v] = numbers::<1>(arg).ok_or_else(bad)?;
            (min..=max).contains(&v).then_some(v).ok_or_else(bad)
        };
        let percent = || number(0., 100.).map(|v| v / 100.);
        let ix = || {
            id.rsplit('.')
                .next()
                .and_then(|v| v.parse::<usize>().ok())
                .ok_or_else(bad)
        };
        if id.starts_with("sampling.") && self.sampling_action(id) {
            return Ok(true);
        }
        if id.starts_with("bucket.") && self.bucket_tool(id) {
            return Ok(true);
        }
        let mut ok = true;
        let e = &mut self.e;
        match id {
            key if key.starts_with("cleanup.") => return self.cleanup_action(key, arg),
            key if key.starts_with("flat.") => ok = self.flat_action(id, arg)?,
            "undo" => ok = e.undo(),
            "redo" => ok = e.redo(),
            "copy" | "copy.merged" | "cut" => {
                let c = e.copy(id == "copy.merged");
                ok = c.is_some();
                if ok {
                    self.clip = c;
                    if id == "cut" {
                        ok = e.clear_layer()
                    }
                }
            }
            "paste" => ok = self.clip.as_ref().is_some_and(|c| e.paste(c)),
            "clear" => ok = e.clear_layer(),
            "fill" | "fill.bg" => {
                let c = if id == "fill" {
                    self.fg()
                } else {
                    self.background()
                };
                ok = self.e.fill(c)
            }
            "flip.x" | "flip.y" | "transform" | "transform.values" => {
                let [x, y, sx, sy, deg] = match id {
                    "flip.x" => [0., 0., -100., 100., 0.],
                    "flip.y" => [0., 0., 100., -100., 0.],
                    _ => numbers::<5>(arg).ok_or_else(bad)?,
                };
                if sx.abs() < 0.1
                    || sy.abs() < 0.1
                    || sx.abs() > 10000.
                    || sy.abs() > 10000.
                    || x.abs() > 300000.
                    || y.abs() > 300000.
                {
                    return Err(bad());
                }
                let [l, t, r, b] = self.active_bounds();
                let center = [(l + r) as f64 * 0.5, (t + b) as f64 * 0.5];
                ok = self.e.transform(
                    Transform::around(
                        center,
                        [x as f64, y as f64],
                        [sx as f64 / 100., sy as f64 / 100.],
                        deg as f64,
                    ),
                    false,
                )
            }
            "warp" => {
                let v = numbers::<8>(arg).ok_or_else(bad)?;
                let handles = std::array::from_fn(|i| [v[i * 2] as f64, v[i * 2 + 1] as f64]);
                let t = Transform::quad(self.active_bounds(), handles).ok_or_else(bad)?;
                ok = self.e.transform(t, false)
            }
            "canvas.size" => {
                let [w, h, x, y] = numbers::<4>(arg).ok_or_else(bad)?;
                ok = e.resize_canvas(w as usize, h as usize, x as i32, y as i32)
            }
            "canvas.scale" => {
                if let Some([w,h,method,dpi])=numbers::<4>(arg) {
                    if !matches!(method,0.0|1.0|2.0|3.0) || !(1.0..=9600.0).contains(&dpi) {return Err(bad());}
                    let filter = TransformFilter::from_id(method as u8).ok_or_else(bad)?;
                    ok=e.resample_filtered(w as usize,h as usize,filter,Some(dpi as u16))
                } else {
                    let [w, h] = numbers::<2>(arg).ok_or_else(bad)?;
                    ok = e.resample(w as usize, h as usize, false)
                }
            }
            "crop" => ok = e.crop_selection(),
            "dpi" => ok = e.dpi(number(1., 9600.)? as u16),
            "space.srgb" | "space.p3" | "space.adobe" => {
                let space = if id == "space.p3" {
                    RgbSpace::P3
                } else if id == "space.adobe" {
                    RgbSpace::Adobe
                } else {
                    RgbSpace::Srgb
                };
                ok = e
                    .working_space(space, true)
                    .map_err(|err| err.to_string())?
            }
            "proof.default" => ok = e.set_proof("", &[]).map_err(|err| err.to_string())?,
            s if s.starts_with("intent.") => {
                ok = e.set_intent(
                    *[
                        Intent::Relative,
                        Intent::Perceptual,
                        Intent::Absolute,
                        Intent::Saturation,
                    ]
                    .get(ix()?)
                    .ok_or_else(bad)?,
                )
            }
            "layer.add" => {
                ok = e.add_layer(&format!(
                    "{} {}",
                    lang.text("圖層", "レイヤー", "Layer"),
                    e.doc().page.next
                ))
            }
            "glaze.add" => {
                ok = e.add_glaze(
                    lang.text("藏色", "明度連動", "Value glaze"),
                    e.doc().current().id,
                )
            }
            "glaze.bake" => ok = e.bake_glaze(),
            "glaze.tune" | "glaze.reset" => {
                let tuning = if id == "glaze.reset" {
                    GlazeTuning::default()
                } else {
                    let v = numbers::<3>(arg).ok_or_else(bad)?;
                    if v.iter().any(|v| v.fract() != 0.) {
                        return Err(bad());
                    }
                    GlazeTuning::from_values(&v.map(|n| n as i32)).ok_or_else(bad)?
                };
                ok = e.apply_glaze_settings(tuning, e.doc().current().opacity);
            }
            s if s.starts_with("glaze.source.") => {
                ok = e.set_glaze_source(u32::try_from(ix()?).map_err(|_| bad())?)
            }
            "layer.opacity" => {
                ok = e.set_layer_flag(LayerFlag::Opacity((255. * percent()?).round() as u8))
            }
            s if s.starts_with("layer.to.") => ok = e.move_into(ix()? as u32),
            "blend.through" => {
                if let Some(reason) = e.pass_through_issue() {
                    return Err(reason.title(lang).into());
                }
                ok = e.enable_pass_through();
            }
            s if s.starts_with("blend.") => {
                ok = e.set_layer_flag(LayerFlag::Blend(*Blend::ALL.get(ix()?).ok_or_else(bad)?))
            }
            s if s.starts_with("layer.") || s.starts_with("mask.") || s.starts_with("tone.") => {
                ok = self.layer_action(id, arg)?;
            }
            s if s.starts_with("blend.") => ok = e.blend(*Blend::ALL.get(ix()?).ok_or_else(bad)?),
            s if s.starts_with("sel.")
                || matches!(
                    s,
                    "clear.outside" | "fill.outside" | "line.foreground" | "luma.opacity"
                ) =>
            {
                ok = self.selection_action(s, arg)?
            }
            s if s.starts_with("combine.") => {
                self.combine = *[
                    Combine::Replace,
                    Combine::Add,
                    Combine::Subtract,
                    Combine::Intersect,
                ]
                .get(ix()?)
                .ok_or_else(bad)?
            }
            "tolerance" => {
                self.tolerance = number(0., 255.)? as u8;
                self.prefs.sample_tolerance = self.tolerance;
            }
            "sampling.gap" => {
                self.prefs.sample_gap = arg.parse::<u8>().ok().filter(|v| *v <= 32).ok_or_else(bad)?;
            }
            "sampling.expand" => {
                self.prefs.sample_expand = arg.parse::<i8>().ok().filter(|v| (-32..=32).contains(v)).ok_or_else(bad)?;
            }
            "sampling.contiguous" => self.prefs.wand_contiguous = !self.prefs.wand_contiguous,
            "sampling.diameter" => self.prefs.bucket_diameter = number(1., 2048.)?,
            "sampling.opacity" => self.prefs.bucket_opacity = number(0., 100.)?.round() as u8,
            "sampling.fill_contiguous" => self.prefs.sampling.fill_disconnected = !self.prefs.sampling.fill_disconnected,
            "sampling.antialias" => self.prefs.sampling.anti_alias = !self.prefs.sampling.anti_alias,
            "sampling.skip_rgb" => self.prefs.sampling.skip_color = Some(rgb_hex(arg).ok_or_else(bad)?),
            "merged" => {
                self.use_sampling(if self.merged { SampleSource::Current } else { SampleSource::Visible });
                return Ok(true);
            }
            "hsv" => {
                let [h, s, v] = numbers::<3>(arg).ok_or_else(bad)?;
                ok = e.adjust(Adjustment::Hsv {
                    hue: h,
                    saturation: s * 0.01,
                    brightness: v * 0.01,
                })
            }
            "levels" => {
                let [black, white, gamma] = numbers::<3>(arg).ok_or_else(bad)?;
                ok = e.adjust(Adjustment::Levels {
                    black: black as u8,
                    white: white as u8,
                    gamma,
                })
            }
            "balance" => {
                ok = e.adjust(Adjustment::Balance(
                    numbers::<3>(arg).ok_or_else(bad)?.map(|v| v as i16),
                ))
            }
            "invert" => ok = e.adjust(Adjustment::Invert),
            "grey" => ok = e.adjust(Adjustment::Greyscale),
            "threshold" => ok = e.adjust(Adjustment::Threshold(number(0., 255.)? as u8)),
            "tone" => {
                let [pitch, degrees] = numbers::<2>(arg).ok_or_else(bad)?;
                ok = e.adjust(Adjustment::ScreenTone {
                    pitch: pitch as u16,
                    degrees,
                })
            }
            "blur" => ok = e.adjust(Adjustment::Blur(number(1., 96.)? as u8)),
            s if s.starts_with("fx.") => {
                ok = self
                    .filter_job(id, arg)?
                    .and_then(FilterJob::run)
                    .is_some_and(|r| r.commit(&mut self.e));
            }
            "view.flip" => self.mirror_x = !self.mirror_x,
            "view.gamut" => {
                if !matches!(self.preview,Preview::Normal|Preview::Proof) {return Ok(false);}
                self.set_gamut_warning(!self.gamut_warning_visible()).map_err(|err|err.to_string())?;
            }
            "view.angle" => self.angle = number(-3600., 3600.)? % 360.,
            "view.reset" => {
                self.angle = 0.;
                self.mirror_x = false;
                self.view.mirror_y = false
            }
            "view.helpers" => {
                self.helpers = !self.helpers;
                e.invalidate()
            }
            "view.checkers" => {
                self.checkers = !self.checkers;
                e.invalidate()
            }
            s if s.starts_with("view.") => {
                if let Some(&mode) = Preview::ALL.iter().find(|m| m.code() == &s[5..]) {
                    self.preview_mode(if self.preview == mode {
                        Preview::Normal
                    } else {
                        mode
                    })
                    .map_err(|e| e.to_string())?;
                } else {
                    self.view_action(s, arg).ok_or_else(bad)?;
                }
            }
            "page.add" | "page.copy" => ok = e.add_page(id == "page.copy"),
            "page.before" => ok = e.insert_blank_before(),
            "page.long" => {
                let [w, h] = numbers::<2>(arg).ok_or_else(bad)?;
                if w.fract() != 0.0 || h.fract() != 0.0 || !shape_ok(w as usize, h as usize) {
                    return Err(bad());
                }
                ok = e.add_sized_page(w as usize, h as usize);
            }
            "page.delete" => ok = e.remove_page(),
            "page.name" => ok = e.rename_page(arg),
            "page.move" => {
                let to = arg.parse::<usize>().map_err(|_| bad())?;
                if !(1..=e.doc().page_count()).contains(&to) {
                    return Err(bad());
                }
                ok = e.move_page(to - 1);
            }
            s if s.starts_with("page.go.") => ok = e.switch_page(ix()?),
            "lang.zh" => self.prefs.lang = Lang::Zh,
            "lang.hans" => self.prefs.lang = Lang::ZhHans,
            "lang.ko" => self.prefs.lang = Lang::Ko,
            "lang.ja" => self.prefs.lang = Lang::Ja,
            "lang.en" => self.prefs.lang = Lang::En,
            "keys.csp" | "keys.ps" => self.prefs.ps = id == "keys.ps",
            "keys.reset" => self.prefs.keys.clear(),
            s if s.starts_with("key.") => {
                let cmd = &s[4..];
                let chord = arg.to_ascii_uppercase().replace(' ', "");
                if chord.len() > 48
                    || chord.is_empty()
                    || !chord
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "+-[]`".contains(c))
                {
                    return Err(bad());
                }
                let key = if chord.ends_with("NUM+") {
                    "NUM+"
                } else if chord.ends_with('+') {
                    "+"
                } else {
                    chord.rsplit('+').next().unwrap()
                };
                if !(key.len() == 1
                    && key
                        .chars()
                        .all(|v| v.is_ascii_alphanumeric() || "[]-+`".contains(v))
                    || matches!(
                        key,
                        "NUM+"
                            | "NUM-"
                            | "TAB"
                            | "DELETE"
                            | "BACKSPACE"
                            | "F1"
                            | "F2"
                            | "F3"
                            | "F4"
                            | "F5"
                            | "F7"
                            | "F8"
                            | "F9"
                            | "F10"
                            | "F11"
                            | "F12"
                    ))
                {
                    return Err(bad());
                }
                self.prefs.keys.retain(|_, v| v != cmd);
                self.prefs.keys.insert(chord, cmd.into());
            }
            "pressure" => self.prefs.gamma = number(0.25, 4.)?,
            "assist" => self.prefs.assists = !self.prefs.assists,
            "brush.overflow" => self.prefs.brush_overflow = !self.prefs.brush_overflow,
            "brush.overflow_tolerance" => self.prefs.brush_tolerance = arg.parse::<u8>().ok().filter(|v| *v<255).ok_or_else(bad)?,
            "brush.overflow_expand" => self.prefs.brush_expand = arg.parse::<i8>().ok().filter(|v| v.unsigned_abs()<=16).ok_or_else(bad)?,
            "brush.adaptive" => {
                if !self.prefs.assists {
                    return Ok(false);
                }
                self.prefs.adaptive_diameter = !self.prefs.adaptive_diameter;
            }
            s if s.starts_with("tool.") => {
                let t = Tool::ALL
                    .into_iter()
                    .find(|t| t.code() == &s[5..])
                    .ok_or_else(bad)?;
                self.choose(t)
            }
            "brush.less" if self.painting_leftovers() => self.prefs.bucket_diameter = (self.prefs.bucket_diameter * 0.85).floor().max(1.),
            "brush.more" if self.painting_leftovers() => self.prefs.bucket_diameter = (self.prefs.bucket_diameter * 1.15).ceil().min(2048.),
            "brush.less" => self.brush.diameter = (self.brush.diameter * 0.85).floor().max(1.),
            "brush.more" => self.brush.diameter = (self.brush.diameter * 1.15).ceil().min(2048.),
            "brush.size" => self.brush.diameter = number(0.25, 2048.)?,
            "brush.alpha" => self.brush.opacity = (255. * percent()?).round().max(1.) as u8,
            "brush.stabilize" => self.dynamics.stabilizer = percent()?,
            "brush.flow" => self.dynamics.flow = percent()?.max(0.01),
            "brush.hard" => self.dynamics.hardness = percent()?,
            "brush.space" => self.dynamics.spacing = percent()?.max(0.01),
            "brush.min" => self.dynamics.min_size = percent()?,
            "brush.pressure" => self.dynamics.opacity_pressure = percent()?,
            "brush.aspect" => {
                let [amount, angle] = numbers::<2>(arg).ok_or_else(bad)?;
                if !(5.0..=100.).contains(&amount) {
                    return Err(bad());
                }
                self.dynamics.aspect = amount / 100.;
                self.dynamics.angle = angle % 360.
            }
            "brush.tilt" => self.dynamics.tilt = !self.dynamics.tilt,
            "brush.build" => self.dynamics.build_up = !self.dynamics.build_up,
            "brush.follow" | "brush.mirror_x" | "brush.mirror_y" | "brush.grain"
            | "brush.grain_invert" | "brush.random" | "brush.dual" => {
                let b = self.imported.as_mut().ok_or_else(bad)?;
                let mut controls = b.controls();
                match id {
                    "brush.dual" if b.has_secondary() => {
                        let [depth, scale, angle] = numbers::<3>(arg).ok_or_else(bad)?;
                        controls.dual_depth = depth / 100.;
                        controls.dual_scale = scale / 100.;
                        controls.dual_angle = angle % 360.;
                    }
                    "brush.dual" => return Err(bad()),
                    "brush.follow" => controls.follow = !controls.follow,
                    "brush.mirror_x" => controls.reverse_x = !controls.reverse_x,
                    "brush.mirror_y" => controls.reverse_y = !controls.reverse_y,
                    "brush.random" => controls.random_tips = !controls.random_tips,
                    "brush.grain_invert" => controls.invert_grain = !controls.invert_grain,
                    _ => {
                        let [depth, scale, angle] = numbers::<3>(arg).ok_or_else(bad)?;
                        controls.grain_depth = depth / 100.;
                        controls.grain_scale = scale / 100.;
                        controls.grain_angle = angle % 360.;
                    }
                }
                if !controls.valid() {
                    return Err(bad());
                }
                Arc::make_mut(b).preset.tip_controls = Some(controls);
            }
            "brush.reset" => {
                if let Some(brush) = self.imported.as_mut() {
                    Arc::make_mut(brush).preset.tip_controls = None;
                    self.dynamics = brush.preset.dynamics;
                    self.brush.diameter = brush.preset.size;
                    self.brush.opacity = brush.preset.opacity;
                } else {
                    let tool = self.tool;
                    self.prefs.brushes.remove(tool.code());
                    self.tool = Tool::Pan;
                    self.choose(tool)
                }
            }
            "favorite.add" => {
                if arg.is_empty()
                    || arg.len() > 180
                    || self.prefs.favorites.len() >= 64
                    || !self.tool.paints()
                {
                    return Err(bad());
                }
                self.prefs.favorites.push(self.current_brush(arg.into()))
            }
            s if s.starts_with("favorite.remove.") => {
                let index = ix()?;
                if index >= self.prefs.favorites.len() {
                    return Err(bad());
                }
                self.prefs.favorites.remove(index);
            }
            s if s.starts_with("favorite.") => {
                let b = self.prefs.favorites.get(ix()?).ok_or_else(bad)?.clone();
                self.apply_brush(&b)
                    .map_err(|_| self.missing_custom().to_owned())?
            }
            "color.fg" => self.color(rgb_hex(arg).ok_or_else(bad)?),
            "color.bg" => self.bg = rgb_hex(arg).ok_or_else(bad)?,
            "color.lock" => {
                self.lightness_lock = None;
                self.wheel_locks = Default::default();
                self.value_lock = self.value_lock.is_none().then_some(self.brush.rgb);
            }
            "color.swap" => {
                let fg = self.bg;
                self.bg = self.brush.rgb;
                self.brush.rgb = self.resolve_foreground(fg);
            }
            "color.reset" => {
                self.lightness_lock = None;
                self.wheel_locks = Default::default();
                self.value_lock = None;
                self.brush.rgb = [0; 3];
                self.bg = [255; 3]
            }
            "color.save" => {
                if self.prefs.swatches.len() >= MAX_SWATCHES {
                    return Err(bad());
                }
                self.prefs.swatches.push(self.brush.rgb)
            }
            s if s.starts_with("swatch.") => {
                self.color(*self.prefs.swatches.get(ix()?).ok_or_else(bad)?)
            }
            _ => {
                return Err(lang
                    .text(
                        "此指令無法執行。",
                        "この操作は利用できません。",
                        "Command unavailable.",
                    )
                    .into());
            }
        }
        if (0..self.doc().layer_count()).any(|i| self.doc().glaze_missing(i)) {
            self.status = self.glaze_warning().into()
        } else if ok {
            self.status.clear()
        } else {
            self.status = lang
                .text(
                    "未變更。請檢查圖層、選區或設定。",
                    "変更なし。レイヤーや選択範囲をご確認ください。",
                    "No change. Check the layer, selection or setting.",
                )
                .into()
        }
        Ok(ok)
    }
}
