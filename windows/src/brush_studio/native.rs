//! The modal owns its test pad and pen context. The document's App is
//! deliberately absent from callbacks while Windows runs the nested loop.
use super::*;
use std::cell::Cell;

struct Dialog {
    panel: RefCell<Panel>,
    favourite: RefCell<Option<String>>,
    has_room: bool,
    wintab: bool,
    mode: Mode,
    tablet: RefCell<Option<tablet::Tablet>>,
    down: Cell<bool>,
    last_pen: Cell<Option<Instant>>,
    plot_timer: pen::PlotTimer,
}
impl Dialog {
    fn new(panel: Panel, has_room: bool, wintab: bool, mode: Mode) -> Self {
        Self {
            panel: RefCell::new(panel),
            favourite: RefCell::default(),
            has_room,
            wintab,
            mode,
            tablet: RefCell::default(),
            down: Cell::default(),
            last_pen: Cell::default(),
            plot_timer: Default::default(),
        }
    }
    fn template(&self) -> Vec<u32> {
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME as u32 | DS_CENTER as u32;
        let mut words = vec![
            style as u16,
            (style >> 16) as u16,
            0,
            0,
            0,
            0,
            0,
            400,
            270,
            0,
            0,
        ];
        let l = self.panel.borrow().lang;
        words.extend(wide(&format!(
            "Irism   ·   {}",
            crate::brush_palette::editor_title(l).trim_end_matches('…')
        )));
        words
            .chunks(2)
            .map(|v| v[0] as u32 | ((v.get(1).copied().unwrap_or_default() as u32) << 16))
            .collect()
    }
    unsafe fn run(&self, h: HWND) -> Result<bool, String> {
        let data = self.template();
        let result = DialogBoxIndirectParamW(
            GetModuleHandleW(null_mut()),
            data.as_ptr().cast(),
            h,
            Some(proc),
            self as *const Self as _,
        );
        if result < 0 {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(result == IDOK as isize)
        }
    }
    unsafe fn finish(&self, h: HWND, c: Control) {
        let l = self.panel.borrow().lang;
        match c {
            CopyInput => {
                let stats = self.panel.borrow().report.statistics();
                let tablet=self.tablet.borrow().as_ref().map(|t|(t.low,t.max,t.tilt_range.is_some()));
                match issue::show(h,l,self.mode,tablet,"Brush Editor (live only)",stats){
                    Ok(copied)=>self.panel.borrow_mut().report.copied=copied,
                    Err(error)=>{msg(h,&error,MB_ICONERROR);}
                }
                InvalidateRect(h, null_mut(), 0);
            }
            Apply => {
                EndDialog(h, IDOK as isize);
            }
            Cancel => {
                EndDialog(h, IDCANCEL as isize);
            }
            Save => {
                if !self.has_room {
                    msg(
                        h,
                        l.text(
                            "已收藏 64 支筆刷。請先移除一支。",
                            "お気に入りは 64 本までです。先に 1 本削除してください。",
                            "The 64 favourite slots are full. Remove a favourite first.",
                        ),
                        MB_ICONINFORMATION,
                    );
                    return;
                }
                let initial = self.panel.borrow().s.title().to_owned();
                if let Some(name) = dialogs::prompt(
                    h,
                    l,
                    l.text("常用筆刷名稱", "お気に入りの名前", "Favourite name"),
                    &initial,
                ) {
                    let name = name.trim();
                    if name.is_empty() || name.len() > 180 || name.chars().any(char::is_control) {
                        msg(
                            h,
                            l.text(
                                "請輸入較短的筆刷名稱。",
                                "短いブラシ名を入力してください。",
                                "Enter a short brush name.",
                            ),
                            MB_ICONWARNING,
                        );
                        return;
                    }
                    *self.favourite.borrow_mut() = Some(name.to_owned());
                    EndDialog(h, IDOK as isize);
                }
            }
            Value(k) => {
                let [lo, hi] = k.limits();
                let label = format!(
                    "{}  ·  {} – {}{}",
                    k.title(l),
                    value(k, lo),
                    value(k, hi),
                    k.unit()
                );
                let initial = value(k, self.panel.borrow().s.value(k));
                if let Some(v) = dialogs::prompt(h, l, &label, &initial)
                    && !v
                        .trim()
                        .replace(',', ".")
                        .parse::<f32>()
                        .is_ok_and(|n| self.panel.borrow_mut().s.set(k, n))
                {
                    msg(
                        h,
                        &format!(
                            "{}\n{label}",
                            l.text(
                                "請確認輸入範圍。",
                                "入力範囲を確認してください。",
                                "Check the allowed range."
                            )
                        ),
                        MB_ICONWARNING,
                    );
                }
            }
            _ => {}
        }
    }
    unsafe fn interrupt(&self, input: Option<Device>) {
        if let Ok(mut panel) = self.panel.try_borrow_mut()
            && let Some((_, current)) = panel.drag
            && input.is_none_or(|s| s == current)
        {
            panel.interrupt_pad(current);
        }
    }
    unsafe fn pointer(&self, h: HWND, m: u32, w: WPARAM) -> Option<Control> {
        let id = (w & 65535) as u32;
        let mut packet = POINTER_PEN_INFO::default();
        let dev = Device::Ink(id);
        if GetPointerPenInfo(id, &mut packet) == 0 {
            if let Ok(mut panel) = self.panel.try_borrow_mut()
                && panel.drag == Some((Pad, dev))
            {
                panel.report.read_error(dev);
            }
            if m == WM_POINTERUP {
                self.interrupt(Some(dev));
            }
            return None;
        }
        let has_win = self.tablet.borrow().is_some();
        let info = packet.pointerInfo;
        let p = ink_point(h, &packet);
        let mut panel = self.panel.borrow_mut();
        if self.down.get()
            || (has_win && self.mode == Mode::WinTab)
            || panel.drag.is_some_and(|(_, owner)| owner != dev)
        {
            return None;
        }
        self.last_pen.set(Some(Instant::now()));
        if info.pointerFlags & POINTER_FLAG_CANCELED != 0 {
            panel.interrupt_pad(dev);
            return None;
        }
        if m == WM_POINTERDOWN {
            if !panel.streams.ink_down(
                self.mode,
                has_win,
                false,
                GetMessageTime() as u32,
                (p.x, p.y),
            ) {
                return None;
            }
            let inverted = packet.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0;
            let reported = ink_pressure(&packet);
            if panel.drag.is_none() {
                panel.begin_reported(dev, p, inverted, reported);
                panel.observe_ink(id, info.dwTime, packet.penMask, packet.tiltX, packet.tiltY);
            }
        } else if panel.drag.is_some_and(|d| d.1 == dev) {
            let mut n = info.historyCount.clamp(1, 4096);
            let mut packets = if n > 1 {
                vec![packet; n as usize]
            } else {
                Vec::new()
            };
            let mut batch = std::slice::from_ref(&packet);
            if n > 1 {
                if GetPointerPenInfoHistory(id, &mut n, packets.as_mut_ptr()) == 0 || n == 0 {
                    if panel.drag == Some((Pad, dev)) {
                        panel.report.history_issue(false);
                    }
                } else {
                    if n as usize > packets.len() && panel.drag == Some((Pad, dev)) {
                        panel.report.history_issue(true);
                    }
                    batch = &packets[..(n as usize).min(packets.len())];
                }
            }
            for previous in batch.iter().rev() {
                let flags = previous.pointerInfo.pointerFlags;
                if previous.pointerInfo.pointerId == id
                    && flags & (POINTER_FLAG_INCONTACT | POINTER_FLAG_CANCELED)
                        == POINTER_FLAG_INCONTACT
                {
                    let reported = ink_pressure(previous);
                    let mut sample = ink_point(h, previous);
                    if reported.is_none() && panel.drag == Some((Pad, dev)) {
                        sample.pressure = if panel.waiting_pressure.is_some() {
                            0.
                        } else {
                            panel.pressure
                        };
                    }
                    panel.motion_reported(dev, sample, reported);
                    panel.observe_ink(
                        id,
                        previous.pointerInfo.dwTime,
                        previous.penMask,
                        previous.tiltX,
                        previous.tiltY,
                    );
                }
            }
            if m == WM_POINTERUP || info.pointerFlags & POINTER_FLAG_INCONTACT == 0 {
                panel
                    .streams
                    .lifted(Source::Ink, GetMessageTime() as u32, (p.x, p.y));
                return panel.end(dev, p.x as i32, p.y as i32, false);
            }
        } else {
            panel.motion(dev, p)
        }
        None
    }
    unsafe fn tablet_input(&self, h: HWND, w: WPARAM, l: LPARAM) -> Option<Control> {
        let (reading, has_orientation) = {
            let context = self.tablet.borrow();
            let tab = context.as_ref()?;
            if !tab.matches(l as usize) {
                return None;
            }
            let Some(reading) = tab.read_status(w, l) else {
                if let Ok(mut panel) = self.panel.try_borrow_mut()
                    && panel.drag == Some((Pad, Device::WinTab))
                {
                    panel.report.read_error(Device::WinTab);
                }
                return None;
            };
            (reading, tab.tilt_range.is_some())
        };
        let (pt, pressure, erase, tilt) = reading.data;
        let (x, y) = screen_point(h, pt);
        let p = Sample::new(x, y, pressure)
            .pen(tilt.0, tilt.1, 0)
            .with_twist(reading.twist);
        let mut panel = self.panel.borrow_mut();
        let time = GetMessageTime() as u32;
        let ink = matches!(panel.drag, Some((_, Device::Ink(_))));
        if !panel
            .streams
            .wintab(ink, self.down.get(), pressure, time, (x, y))
        {
            return None;
        }
        let down = pressure > 0.;
        let was = self.down.replace(down);
        if was && !down {
            panel.streams.lifted(Source::WinTab, time, (x, y));
        }
        if down || was {
            self.last_pen.set(Some(Instant::now()))
        }
        if reading.overflow && panel.drag == Some((Pad, Device::WinTab)) {
            panel.report.overflow();
            panel.interrupt_pad(Device::WinTab);
            return None;
        }
        if reading.out_of_range {
            panel.interrupt_pad(Device::WinTab);
            return None;
        }
        match (was, down) {
            (false, true) => {
                panel.begin(Device::WinTab, p, erase);
                if reading.overflow && panel.drag == Some((Pad, Device::WinTab)) {
                    panel.report.overflow();
                }
            }
            (true, false) => return panel.end(Device::WinTab, x as i32, y as i32, false),
            _ => panel.motion(Device::WinTab, p),
        }
        if down {
            panel.observe_wintab(time, has_orientation.then_some(tilt));
        }
        None
    }
    unsafe fn key(&self, code: u16) -> Option<Control> {
        let mut p = self.panel.borrow_mut();
        if p.drag.is_some() {
            if code == VK_ESCAPE
                && let Some((_, dev)) = p.drag
            {
                p.end(dev, -1, -1, true);
            }
            return None;
        }
        let current = p.focus.unwrap_or(Apply);
        match code {
            VK_ESCAPE => return Some(Cancel),
            VK_TAB => p.cycle(pressed(VK_SHIFT)),
            VK_RETURN if pressed(VK_CONTROL) => return Some(Save),
            VK_RETURN | VK_SPACE => return p.activate(current),
            VK_LEFT | VK_DOWN | VK_UP | VK_RIGHT => {
                let step = if matches!(code, VK_LEFT | VK_DOWN) {
                    -1.
                } else {
                    1.
                };
                p.adjust(current, step * if pressed(VK_SHIFT) { 10. } else { 1. });
            }
            0x5a if pressed(VK_CONTROL) => {
                p.s.undo_trial();
            }
            _ => {}
        }
        None
    }
}
unsafe fn logical(h: HWND, x: i32, y: i32) -> (f32, f32) {
    let mut client = RECT::default();
    GetClientRect(h, &mut client);
    (
        x as f32 * WIDTH as f32 / client.right.max(1) as f32,
        y as f32 * HEIGHT as f32 / client.bottom.max(1) as f32,
    )
}
unsafe fn screen_point(h: HWND, mut pt: POINT) -> (f32, f32) {
    ScreenToClient(h, &mut pt);
    logical(h, pt.x, pt.y)
}
unsafe fn ink_point(h: HWND, packet: &POINTER_PEN_INFO) -> Sample {
    let (x, y) = screen_point(h, packet.pointerInfo.ptPixelLocation);
    let (_, pressure) = pen::ink_sample(packet.penMask & PEN_MASK_PRESSURE != 0, packet.pressure);
    let (tx, ty) = pen::ink_tilt(packet.penMask, packet.tiltX, packet.tiltY);
    Sample::new(x, y, pressure)
        .pen(tx, ty, packet.pointerInfo.dwTime)
        .with_twist(pen::ink_twist(packet.penMask, packet.rotation))
}
fn ink_pressure(packet: &POINTER_PEN_INFO) -> Option<f32> {
    (packet.penMask & PEN_MASK_PRESSURE != 0).then_some(packet.pressure as f32 / 1024.)
}

unsafe fn position(h: HWND, dpi: u32, suggested: Option<RECT>) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let monitor = if let Some(r) = suggested {
        MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST)
    } else {
        MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)
    };
    if GetMonitorInfoW(monitor, &mut info) == 0 {
        return;
    }
    let bounds = info.rcWork;
    let mut outer = RECT::default();
    AdjustWindowRectExForDpi(
        &mut outer,
        GetWindowLongW(h, GWL_STYLE) as u32,
        0,
        GetWindowLongW(h, GWL_EXSTYLE) as u32,
        dpi,
    );
    let (border_w, border_h) = (outer.right - outer.left, outer.bottom - outer.top);
    let scale = (dpi as f32 / 96.)
        .min((bounds.right - bounds.left - border_w - 12) as f32 / WIDTH as f32)
        .min((bounds.bottom - bounds.top - border_h - 12) as f32 / HEIGHT as f32)
        .max(0.1);
    let w = (scale * WIDTH as f32).round() as i32 + border_w;
    let height = (scale * HEIGHT as f32).round() as i32 + border_h;
    let x = suggested
        .map_or((bounds.left + bounds.right - w) / 2, |r| r.left)
        .clamp(bounds.left, (bounds.right - w).max(bounds.left));
    let y = suggested
        .map_or((bounds.top + bounds.bottom - height) / 2, |r| r.top)
        .clamp(bounds.top, (bounds.bottom - height).max(bounds.top));
    SetWindowPos(
        h,
        null_mut(),
        x,
        y,
        w,
        height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
    if m == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l);
    }
    let Some(d) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Dialog).as_ref() else {
        return 0;
    };
    let mut event = None;
    match m {
        WM_INITDIALOG => {
            let dark = d.panel.borrow().dark;
            apply_frame_theme(h, dark);
            position(h, GetDpiForWindow(h).max(96), None);
            let mut r = RECT::default();
            if GetClientRect(h, &mut r) != 0 {
                d.panel.borrow_mut().set_client_width(r.right);
            }
            if d.wintab {
                let tablet = tablet::Tablet::new(h).filter(|t| t.active(true));
                *d.tablet.borrow_mut() = tablet;
            }
            SetFocus(h);
            return 0;
        }
        WM_ACTIVATE => {
            let active = w as u16 as u32 != WA_INACTIVE;
            if let Ok(t) = d.tablet.try_borrow()
                && let Some(t) = t.as_ref()
            {
                t.active(active);
            }
            if !active {
                d.plot_timer.sync(h, None);
                d.interrupt(None);
                d.down.set(false);
                if let Ok(mut p) = d.panel.try_borrow_mut() {
                    p.streams = Default::default()
                }
                InvalidateRect(h, null_mut(), 0);
            }
            return 0;
        }
        WM_GETDLGCODE => {
            SetWindowLongPtrW(
                h,
                DWLP_MSGRESULT as i32,
                (DLGC_WANTALLKEYS | DLGC_WANTTAB) as _,
            );
            return 1;
        }
        WM_ERASEBKGND => return 1,
        WM_TIMER if w == pen::PLOT_TIMER => {
            if IsWindowEnabled(h) == 0 || GetForegroundWindow() != h {
                d.plot_timer.sync(h, None);
                return 1;
            }
            let Ok(mut panel) = d.panel.try_borrow_mut() else {
                return 1;
            };
            let ms = panel.clock.elapsed().as_millis() as u32;
            if !panel.drag.is_some_and(|(c, _)| c == Pad) || !panel.s.hold_trial(ms) {
                d.plot_timer.sync(h, panel.s.trial_hold_interval_ms());
                return 1;
            }
        }
        WM_PAINT => {
            if let Ok(mut p) = d.panel.try_borrow_mut() {
                p.paint(h)
            } else {
                return 0;
            }
            return 1;
        }
        WM_SIZE => {
            if let Ok(mut panel) = d.panel.try_borrow_mut() {
                panel.set_client_width(l as u16 as i32);
            }
            return 0;
        }
        WM_DPICHANGED => position(h, (w & 65535) as u32, (l as *const RECT).as_ref().copied()),
        WM_CLOSE => event = Some(Cancel),
        WM_DESTROY => {
            d.plot_timer.sync(h, None);
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            d.tablet.borrow_mut().take();
            return 0;
        }
        WM_KEYDOWN => event = d.key(w as u16),
        WM_COMMAND if w as u16 == IDOK as u16 => event = Some(Apply),
        WM_COMMAND if w as u16 == IDCANCEL as u16 => event = Some(Cancel),
        WM_CAPTURECHANGED => d.interrupt(Some(Device::Mouse)),
        WM_CANCELMODE => {
            d.interrupt(None);
            d.down.set(false);
        }
        WM_POINTERCAPTURECHANGED => d.interrupt(Some(Device::Ink((w & 65535) as u32))),
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => {
            if IsWindowEnabled(h) == 0 {
                return 0;
            }
            event = d.pointer(h, m, w);
        }
        tablet::PACKET => {
            if IsWindowEnabled(h) == 0 {
                return 0;
            }
            event = d.tablet_input(h, w, l)
        }
        tablet::PROXIMITY if l & 65535 == 0 => {
            if !d.tablet.borrow().as_ref().is_some_and(|t| t.matches(w)) {
                return 0;
            }
            if let Some(t) = d.tablet.borrow().as_ref() {
                t.reset_cursor();
            }
            d.down.set(false);
            d.panel.borrow_mut().streams.wintab_left();
            d.interrupt(Some(Device::WinTab));
        }
        WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => {
            if pen::promoted_mouse(GetMessageExtraInfo() as usize)
                || d.down.get()
                || (d
                    .last_pen
                    .get()
                    .is_some_and(|t| t.elapsed().as_millis() < 90)
                    && !d.panel.borrow().drag.is_some_and(|t| t.1 == Device::Mouse))
            {
                return 1;
            }
            let (x, y) = logical(h, l as i16 as i32, (l >> 16) as i16 as i32);
            let point = Sample::new(x, y, 1.);
            if m == WM_LBUTTONDOWN {
                d.panel.borrow_mut().begin(Device::Mouse, point, false);
                if d.panel.borrow().drag.is_some() {
                    SetCapture(h);
                }
            } else if m == WM_MOUSEMOVE {
                let mut p = d.panel.borrow_mut();
                let old = p.hover;
                p.motion(Device::Mouse, point);
                if p.drag.is_none() && old == p.hover {
                    return 1;
                }
            } else {
                event = d
                    .panel
                    .borrow_mut()
                    .end(Device::Mouse, x as i32, y as i32, false);
                if GetCapture() == h {
                    ReleaseCapture();
                }
            }
        }
        WM_MOUSEWHEEL => {
            let (x, y) = screen_point(
                h,
                POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                },
            );
            let mut p = d.panel.borrow_mut();
            if let Some(c) = p.locate(x as i32, y as i32) {
                if p.drag.is_none() {
                    p.adjust(c, ((w >> 16) as i16).signum() as f32)
                }
            }
        }
        _ => return 0,
    }
    if let Ok(panel) = d.panel.try_borrow() {
        let interval = if panel.drag.is_some_and(|(c, _)| c == Pad) {
            panel.s.trial_hold_interval_ms()
        } else {
            None
        };
        d.plot_timer.sync(h, interval);
    }
    InvalidateRect(h, null_mut(), 0);
    if let Some(c) = event {
        d.finish(h, c)
    }
    1
}

impl App {
    pub(crate) unsafe fn edit_brush(&mut self, h: HWND) -> Result<(), String> {
        self.edit_selected_brush(h, None).map(|_| ())
    }
    pub(crate) unsafe fn edit_selected_brush(
        &mut self,
        h: HWND,
        target: Option<ImportedBrush>,
    ) -> Result<bool, String> {
        let l = self.work.lang();
        let mut trial;
        let source = if let Some(brush) = target.as_ref() {
            trial = Studio::new(Engine::new(16, 16, 1).unwrap());
            trial.prefs.gamma = self.work.prefs.gamma;
            trial.prefs.lang = l;
            trial.brush.rgb = self.work.brush.rgb;
            trial
                .select_brush(brush.clone())
                .map_err(|e| e.message(l).to_string())?;
            &trial
        } else {
            &self.work
        };
        let panel = Panel::new(source, self.transparent && target.is_none(), self.painter())
            .ok_or_else(|| {
                l.text(
                    "請先選取筆刷。",
                    "ブラシを選択してください。",
                    "Select a brush first.",
                )
                .to_owned()
            })?;
        let dialog = Dialog::new(
            panel,
            self.work.prefs.favorites.len() < 64,
            self.tablet.is_some(),
            self.input_mode,
        );
        if let Some(t) = self.tablet.as_ref() {
            t.active(false);
        }
        let accepted = dialog.run(h);
        if let Some(t) = self.tablet.as_ref() {
            t.active(true);
        }
        self.tablet_down = false;
        self.pointer = None;
        self.mouse_start = None;
        self.last_pen = Some(Instant::now());
        if accepted? {
            if let Some(brush) = target {
                self.work
                    .select_brush(brush)
                    .map_err(|e| e.message(l).to_string())?;
                self.transparent = false;
            }
            let name = dialog.favourite.into_inner();
            dialog
                .panel
                .into_inner()
                .s
                .apply(&mut self.work, name.as_deref())?;
            self.status = if let Some(name) = name {
                format!(
                    "{}  ·  {name}",
                    l.text("已收藏筆刷", "お気に入りに保存", "Favourite saved")
                )
            } else {
                format!(
                    "{}  ·  {:.2} px",
                    self.work.brush_title(),
                    self.work.brush.diameter
                )
            };
            self.remember();
            return Ok(true);
        }
        Ok(false)
    }
}
