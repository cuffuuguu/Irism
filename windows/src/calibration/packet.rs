//! Native sample decoding for the scratch pad. PenEvent positions are filled
//! only at the boundary of the pad, after routing and coordinate checks.
use super::*;

fn ink_data(info: &POINTER_PEN_INFO, begin: bool) -> (Source, PenEvent) {
    let mask = info.penMask;
    let (src, p) = pen::ink_sample(
        mask & PEN_MASK_PRESSURE != 0 && info.pressure <= 1024,
        info.pressure,
    );
    let axis = |bit: u32, v: i32| (mask & bit != 0 && (-90..=90).contains(&v)).then_some(v as f32);
    (
        src,
        PenEvent {
            source: PenSource::Ink,
            ms: info.pointerInfo.dwTime,
            phase: if begin {
                PenPhase::Down
            } else {
                PenPhase::Move
            },
            eraser: info.penFlags & (PEN_FLAG_INVERTED | PEN_FLAG_ERASER) != 0,
            buttons: u16::from(info.penFlags & PEN_FLAG_BARREL != 0),
            pressure: src.pressure_capable().then_some(p),
            tilt_x: axis(PEN_MASK_TILT_X, info.tiltX),
            tilt_y: axis(PEN_MASK_TILT_Y, info.tiltY),
            roll: pen::ink_twist(mask, info.rotation),
            ..Default::default()
        },
    )
}

impl Pad {
    unsafe fn ink_point(&mut self, h: HWND, packet: &POINTER_PEN_INFO, begin: bool) {
        let mut pos = packet.pointerInfo.ptPixelLocation;
        if ScreenToClient(h, &mut pos) == 0 {
            self.lift(h, PenPhase::Cancel, packet.pointerInfo.dwTime);
            return;
        }
        let (src, mut event) = ink_data(packet, begin);
        event.ms = self
            .streams
            .ink_ms(packet.pointerInfo.dwTime, GetMessageTime() as u32, begin);
        if begin {
            self.note(
                h,
                format!(
                    "{}  ·  {}",
                    src.name_for(self.lang),
                    pen_keys::tip_name(self.lang, event.eraser)
                ),
            );
        }
        if matches!(self.active, Some(Source::Ink | Source::InkUnreported)) {
            self.active = Some(src);
        }
        self.contact(h, src, pos, event);
    }
    pub(super) unsafe fn ink(&mut self, h: HWND, m: u32, w: usize) -> isize {
        let id = w as u32 & 65535;
        if self.tape.playing()
            || self.mode == Mode::WinTab && self.tablet.is_some()
            || self.pointer.is_some_and(|p| p != id)
        {
            return 0;
        }
        let mut info = POINTER_PEN_INFO::default();
        if GetPointerPenInfo(id, &mut info) == 0 {
            if self.pointer == Some(id) {
                self.live.read_error(true);
                self.pointer = None;
                self.lift(h, PenPhase::Cancel, GetMessageTime() as u32);
            }
            return 0;
        }
        let flags = info.pointerInfo.pointerFlags;
        let mut pos = info.pointerInfo.ptPixelLocation;
        if ScreenToClient(h, &mut pos) == 0 {
            if self.pointer == Some(id) {
                self.pointer = None;
                self.lift(h, PenPhase::Cancel, GetMessageTime() as u32);
            }
            return 0;
        }
        if self.pointer.is_none() && !hit(self.area(h), pos.x, pos.y) {
            return 0;
        }
        let location = (pos.x as f32, pos.y as f32);
        let ms = GetMessageTime() as u32;
        self.trace.observe(Source::Ink,location.0,location.1,info.penFlags & (PEN_FLAG_ERASER|PEN_FLAG_INVERTED)!=0);
        if info.penFlags & PEN_FLAG_BARREL != 0 {
            if hit(self.area(h),pos.x,pos.y){self.live.pen_buttons(true,1);}
            if let Some(note)=self.trace.side_note(&self.bindings,self.lang,Source::Ink,0){self.note(h,note);}
        }
        if flags & POINTER_FLAG_CANCELED != 0 {
            if self.pointer == Some(id) {
                self.pointer = None;
                self.lift(h, PenPhase::Cancel, info.pointerInfo.dwTime);
            }
        } else if m == WM_POINTERDOWN {
            if self.active.is_some()
                || !self.streams.ink_down(
                    self.mode,
                    self.tablet.is_some(),
                    self.wintab_down,
                    ms,
                    location,
                )
            {
                return 1;
            }
            self.pointer = Some(id);
            self.ink_point(h, &info, true);
        } else if self.pointer == Some(id) {
            // Win32 returns history newest first. Ignore hover and other
            // contacts, and fall back to the current packet if unavailable.
            let mut n = info.pointerInfo.historyCount.clamp(1, 4096);
            if info.pointerInfo.historyCount>4096{self.live.history_issue(true);}
            let mut history = if n > 1 {
                vec![info; n as usize]
            } else {
                Vec::new()
            };
            let mut batch = std::slice::from_ref(&info);
            if n>1 {
                if GetPointerPenInfoHistory(id,&mut n,history.as_mut_ptr())!=0 && n>0 {
                    batch=&history[..history.len().min(n as usize)];
                }else{self.live.history_issue(false);}
            }
            for previous in batch.iter().rev() {
                if previous.pointerInfo.pointerId != id {
                    continue;
                }
                if previous.pointerInfo.pointerFlags & POINTER_FLAG_CANCELED != 0 {
                    self.pointer = None;
                    self.lift(h, PenPhase::Cancel, previous.pointerInfo.dwTime);
                    return 1;
                }
                if previous.pointerInfo.pointerFlags & POINTER_FLAG_INCONTACT != 0 {
                    self.ink_point(h, previous, false);
                }
            }
            if m == WM_POINTERUP || flags & POINTER_FLAG_INCONTACT == 0 {
                self.pointer = None;
                if hit(self.area(h), pos.x, pos.y) {
                    self.streams.lifted(Source::Ink, ms, location);
                }
                let time = self.streams.ink_ms(info.pointerInfo.dwTime, ms, false);
                self.lift(h, PenPhase::Up, time);
            }
        }
        1
    }
    pub(super) unsafe fn wintab(&mut self, h: HWND, w: usize, l: isize) -> isize {
        let Some(t) = self.tablet.as_ref() else {
            return 0;
        };
        if !t.matches(l as usize) {
            return 0;
        }
        let ms = GetMessageTime() as u32;
        let Some(read) = t.read_status(w, l) else {
            if self.active == Some(Source::WinTab) {
                self.live.read_error(false);
                self.lift(h, PenPhase::Cancel, ms);
            }
            return 0;
        };
        let has_tilt = t.tilt_range.is_some();
        let (mut pos, p, eraser, tilt) = read.data;
        let begin = !self.wintab_down;
        if read.out_of_range || read.overflow || !p.is_finite() || ScreenToClient(h, &mut pos) == 0
        {
            if read.overflow && self.active==Some(Source::WinTab){self.live.overflow();}
            self.wintab_down = false;
            self.trace.left(Source::WinTab);
            self.streams.wintab_left();
            if self.active == Some(Source::WinTab) {
                self.lift(h, PenPhase::Cancel, ms);
            }
            return 1;
        }
        let location = (pos.x as f32, pos.y as f32);
        if self.tape.playing()
            || !self
                .streams
                .wintab(self.pointer.is_some(), self.wintab_down, p, ms, location)
            || self.active.is_some_and(|s| s != Source::WinTab)
        {
            return 1;
        }
        self.wintab_down = p > 0.;
        self.trace.observe(Source::WinTab,location.0,location.1,eraser);
        if self.trace.buttons != read.buttons
            && read.buttons > 1
            && hit(self.area(h), pos.x, pos.y)
        {
            self.live.pen_buttons(false,read.buttons as u16);
            let note=self.trace.side_note(&self.bindings,self.lang,Source::WinTab,read.buttons)
                .unwrap_or_else(||format!("WinTab  ·  {} 0x{:X}", if self.lang==Lang::Ja {"ボタン"} else {"buttons"}, read.buttons));
            self.note(h,note);
        }
        self.trace.buttons = read.buttons;
        if p <= 0. {
            if self.active == Some(Source::WinTab) {
                if hit(self.area(h), pos.x, pos.y) {
                    self.streams.lifted(Source::WinTab, ms, location);
                }
                self.lift(h, PenPhase::Up, ms);
            }
        } else {
            if begin && (eraser || read.buttons & !1 == 0) && hit(self.area(h), pos.x, pos.y) {
                self.note(
                    h,
                    format!(
                        "WinTab  ·  {}  ·  0x{:X}   ({:.0}°, {:.0}°)",
                        pen_keys::tip_name(self.lang, eraser),
                        read.buttons,
                        tilt.0,
                        tilt.1
                    ),
                );
            }
            self.contact(
                h,
                Source::WinTab,
                pos,
                PenEvent {
                    source: PenSource::WinTab,
                    ms,
                    phase: if begin {
                        PenPhase::Down
                    } else {
                        PenPhase::Move
                    },
                    eraser,
                    pressure: Some(p.clamp(0., 1.)),
                    buttons: read.buttons as u16,
                    tilt_x: has_tilt.then_some(tilt.0),
                    tilt_y: has_tilt.then_some(tilt.1),
                    roll: read.twist,
                    ..Default::default()
                },
            );
        }
        1
    }
}
