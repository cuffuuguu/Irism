use super::*;

pub(super) const STRIP: i32 = 410;
pub(super) const ADD: i32 = 411;
pub(super) const REMOVE: i32 = 412;
pub(super) const SWATCH: i32 = 413;
pub(super) const POS: i32 = 414;
pub(super) const HEX: i32 = 415;
pub(super) const OPACITY: i32 = 416;

pub(super) fn fields(f: &mut Form, l: Lang) {
    f.control(0x82, STRIP, WS_DISABLED | 0x000d, [9, 179, 351, 25], "");
    f.button(
        ADD,
        [9, 210, 48, 17],
        tr(
            l,
            ["＋ 色標", "＋ 色标", "＋ 分岐点", "+ Stop", "＋ 색상점"],
        ),
    );
    f.button(
        REMOVE,
        [60, 210, 43, 17],
        tr(l, ["刪除", "删除", "削除", "Delete", "삭제"]),
    );
    f.label(
        2060,
        [110, 213, 47, 14],
        tr(l, ["位置 %", "位置 %", "位置 %", "Position %", "위치 %"]),
    );
    f.edit(POS, [159, 210, 36, 16], "");
    f.control(
        0x80,
        SWATCH,
        WS_TABSTOP | BS_OWNERDRAW as u32,
        [201, 210, 18, 16],
        "",
    );
    f.edit(HEX, [222, 210, 51, 16], "");
    f.label(
        2061,
        [279, 213, 40, 14],
        tr(
            l,
            ["不透明 %", "不透明 %", "不透明 %", "Alpha %", "불투명 %"],
        ),
    );
    f.edit(OPACITY, [320, 210, 40, 16], "");
    f.label(
        2062,
        [9, 235, 206, 26],
        tr(
            l,
            [
                "點色帶新增色標，拖曳移動。色碼以文件 RGB 為準。",
                "点击色带添加色标，拖动调整。色值使用文档 RGB。",
                "バーをクリックして分岐点を追加、ドラッグで移動。色の数値は原稿の RGB です。",
                "Click to add stops and drag to move. HEX values use document RGB.",
                "색 띠를 눌러 색상점을 추가하고 끌어 옮깁니다. 문서 RGB 기준입니다.",
            ],
        ),
    );
}

#[derive(Default)]
pub(super) struct Bar {
    pub stops: SpatialStops,
    pub selected: Option<usize>,
    pub drag_x: Option<i32>,
}

impl Editor {
    fn stop(&self) -> Option<FillStop> {
        self.bar.stops.points().get(self.bar.selected?).copied()
    }
    pub(super) unsafe fn stop_fields(&self, h: HWND) {
        if let Some(point) = self.stop() {
            caption(h, POS, &format!("{:.1}", point.pos as f64 / 10.));
            caption(h, HEX, &hex_color(rgb(point.rgba)));
            caption(
                h,
                OPACITY,
                &format!("{:.1}", point.rgba[3] as f64 * 100. / 255.),
            );
        } else {
            for id in [POS, HEX, OPACITY] {
                caption(h, id, "");
            }
        }
    }
    pub(super) unsafe fn read_stop(&mut self, h: HWND, active: bool) -> Option<()> {
        let index = self.bar.selected;
        for id in [POS, HEX, OPACITY, SWATCH, REMOVE] {
            enable(h, id, active && index.is_some());
        }
        enable(
            h,
            ADD,
            active && self.bar.stops.points().len() < SpatialStops::LIMIT,
        );
        if active && let Some(i) = index {
            let pos = value(h, POS).parse::<f64>().ok()?;
            let alpha = value(h, OPACITY).parse::<f64>().ok()?;
            if !(0.1..=99.9).contains(&pos) || !(0.0..=100.).contains(&alpha) {
                return None;
            }
            let [r, g, b] = rgb_hex(&value(h, HEX))?;
            let point = FillStop {
                pos: (pos * 10.).round() as u16,
                rgba: [r, g, b, (alpha * 255. / 100.).round() as u8],
            };
            if self.stop() != Some(point) {
                self.bar.selected = Some(self.bar.stops.replace(i, point)?);
            }
        }
        Some(())
    }
    fn add_stop(&mut self, pos: u16) -> bool {
        let rgba = self.bar.stops.sample(self.spec.colors, pos as f64 / 1000.);
        if let Some(i) = self.bar.stops.insert(FillStop { pos, rgba }) {
            self.bar.selected = Some(i);
            true
        } else {
            false
        }
    }
    pub(super) unsafe fn stop_command(&mut self, h: HWND, id: i32) {
        match id {
            ADD => {
                let mut best = (0, 0);
                let mut start = 0;
                for end in self.bar.stops.points().iter().map(|s| s.pos).chain([1000]) {
                    if end - start > best.1 {
                        best = (start, end - start);
                    }
                    start = end;
                }
                self.add_stop(best.0 + best.1 / 2);
            }
            REMOVE => {
                if let Some(i) = self.bar.selected {
                    self.bar.stops.remove(i);
                    self.bar.selected = self
                        .bar
                        .stops
                        .points()
                        .len()
                        .checked_sub(1)
                        .map(|last| i.min(last));
                }
            }
            SWATCH => {
                if let Some(p) = self.stop()
                    && let Some(c) = pick_rgb(h, rgb(p.rgba), &self.space, &mut self.presets)
                {
                    caption(h, HEX, &hex_color(c));
                }
                self.refresh(h);
                return;
            }
            _ => return,
        }
        self.stop_fields(h);
        self.refresh(h);
    }

    pub(super) unsafe fn bar_pointer(&mut self, h: HWND, m: u32, l: LPARAM) -> bool {
        if m != WM_LBUTTONDOWN && self.bar.drag_x.is_none() {
            return false;
        }
        let x = l as i16 as i32;
        let y = (l >> 16) as i16 as i32;
        let mut r = RECT::default();
        GetWindowRect(GetDlgItem(h, STRIP), &mut r);
        MapWindowPoints(null_mut(), h, (&raw mut r).cast::<POINT>(), 2);
        let span = (r.right - r.left - 1).max(1);
        let pos = (((x - r.left).clamp(0, span) * 1000 + span / 2) / span).clamp(1, 999) as u16;
        if m == WM_LBUTTONDOWN {
            if self.spec.shape == FillShape::Solid || !hit(r, x, y) {
                return false;
            }
            let nearest = self
                .bar
                .stops
                .points()
                .iter()
                .enumerate()
                .min_by_key(|(_, p)| p.pos.abs_diff(pos));
            if let Some((i, _)) = nearest.filter(|(_, p)| p.pos.abs_diff(pos) as i32 * span <= 6000)
            {
                self.bar.selected = Some(i);
            } else if !self.add_stop(pos) {
                return true;
            }
            self.bar.drag_x = Some(x);
            SetCapture(h);
        } else if self.bar.drag_x != Some(x)
            && let Some(i) = self.bar.selected
            && let Some(mut s) = self.stop()
        {
            self.bar.drag_x = Some(x);
            s.pos = pos;
            if let Some(j) = self.bar.stops.replace(i, s) {
                self.bar.selected = Some(j);
            }
        }
        self.stop_fields(h);
        self.refresh(h);
        if m == WM_LBUTTONUP {
            self.bar.drag_x = None;
            if GetCapture() == h {
                ReleaseCapture();
            }
        }
        true
    }
    pub(super) unsafe fn draw_strip(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let dc = d.hDC;
        let w = (r.right - r.left).max(2);
        paint::fill(dc, r, 0x242629);
        let mut data = Vec::with_capacity(w as usize * 4);
        for i in 0..w {
            let c = if self.spec.shape == FillShape::Solid {
                self.spec.colors[0]
            } else {
                self.bar
                    .stops
                    .sample(self.spec.colors, i as f64 / (w - 1) as f64)
            };
            data.extend_from_slice(&c);
        }
        if self.space.paint_display(&mut data).is_err() {
            return;
        }
        let mut band = Vec::with_capacity(w as usize * 2);
        for row in 0..2 {
            for (i, c) in data.as_chunks::<4>().0.iter().copied().enumerate() {
                band.push(checker(c, i as i32, row * 8));
            }
        }
        let strip_h = (r.bottom - r.top - 10).max(2);
        paint::dib(
            dc,
            rect(r.left, r.top, w, strip_h),
            w,
            2,
            band.as_ptr().cast(),
            false,
        );
        if self.spec.shape == FillShape::Solid {
            return;
        }
        for (i, s) in self.bar.stops.points().iter().enumerate() {
            let x = r.left + (s.pos as i32 * (w - 1) + 500) / 1000;
            let y = r.top + strip_h;
            let ink = if self.bar.selected == Some(i) {
                0x8edce5
            } else {
                0xf4f4f4
            };
            paint::fill(dc, rect(x - 4, y - 3, 9, 12), ink);
            paint::fill(dc, rect(x - 3, y - 2, 7, 10), 0x181818);
            paint::fill(
                dc,
                rect(x - 2, y - 1, 5, 8),
                paint::hex(self.space.to_display(rgb(s.rgba))),
            );
        }
    }
}
