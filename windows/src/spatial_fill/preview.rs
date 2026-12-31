use super::*;

fn fit(r: RECT, [w, h]: [i32; 2]) -> RECT {
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    let scale = ((width - 12) as f64 / w as f64).min((height - 12) as f64 / h as f64);
    let [nx, ny] = [w, h].map(|n| (n as f64 * scale).round().max(2.) as i32);
    rect(r.left + (width - nx) / 2, r.top + (height - ny) / 2, nx, ny)
}
fn project(r: RECT, [w, h]: [i32; 2], [x, y]: [i32; 2]) -> [i32; 2] {
    let axis = |i: i32, n: i32, start: i32, end: i32| {
        if n == 1 {
            return (start + end) / 2;
        }
        start
            + (i as f64 * (end - start - 1) as f64 / (n - 1) as f64)
                .round()
                .clamp(-1.0e6, 1.0e6) as i32
    };
    [axis(x, w, r.left, r.right), axis(y, h, r.top, r.bottom)]
}
pub(super) unsafe fn preview_rect(h: HWND, size: [i32; 2]) -> RECT {
    let mut r = RECT::default();
    GetWindowRect(GetDlgItem(h, PREVIEW), &mut r);
    MapWindowPoints(null_mut(), h, (&raw mut r).cast::<POINT>(), 2);
    fit(r, size)
}

impl Editor {
    pub(super) unsafe fn pointer(&mut self, h: HWND, m: u32, l: LPARAM) -> bool {
        if self.spec.shape == FillShape::Solid {
            return false;
        }
        let x = l as i16 as i32;
        let y = (l >> 16) as i16 as i32;
        if m != WM_LBUTTONDOWN && self.dragging.is_none() {
            return false;
        }
        let r = preview_rect(h, self.size);
        if m == WM_LBUTTONDOWN {
            if !hit(
                rect(
                    r.left - 5,
                    r.top - 5,
                    r.right - r.left + 10,
                    r.bottom - r.top + 10,
                ),
                x,
                y,
            ) {
                return false;
            }
            let distance = |pt| {
                let [u, v] = project(r, self.size, pt);
                i64::from(u - x).pow(2) + i64::from(v - y).pow(2)
            };
            self.dragging = Some(usize::from(
                distance(self.spec.start) > distance(self.spec.end),
            ));
            SetCapture(h);
        }
        let axis = |i: i32, n: i32, start: i32, end: i32| {
            ((i - start) as f64 / (end - start - 1) as f64 * (n - 1) as f64)
                .round()
                .clamp(0., (n - 1) as f64) as i32
        };
        let end = [
            axis(x, self.size[0], r.left, r.right),
            axis(y, self.size[1], r.top, r.bottom),
        ];
        if self.dragging == Some(0) && end != self.spec.end {
            self.spec.start = end;
        } else if self.dragging == Some(1) && end != self.spec.start {
            self.spec.end = end;
        }
        self.position(h);
        self.refresh(h);
        if m == WM_LBUTTONUP {
            self.dragging = None;
            if GetCapture() == h {
                ReleaseCapture();
            }
        }
        true
    }

    pub(super) unsafe fn draw(&self, d: &DRAWITEMSTRUCT) -> bool {
        let dc = d.hDC;
        let area = d.rcItem;
        let id = d.CtlID as i32;
        if id == stops::STRIP {
            self.draw_strip(d);
            return true;
        }
        if id == stops::SWATCH {
            let c = self
                .bar
                .selected
                .and_then(|i| self.bar.stops.points().get(i))
                .map_or(0x242629, |s| paint::hex(self.space.to_display(rgb(s.rgba))));
            paint::fill(dc, area, c);
            return true;
        }
        if id == PICK || id == PICK + 1 {
            let swatch = rgb(self.spec.colors[(id - PICK) as usize]);
            paint::fill(dc, area, paint::hex(self.space.to_display(swatch)));
            if d.itemState & 16 != 0 {
                DrawFocusRect(dc, &area);
            }
            return true;
        }
        if id != PREVIEW {
            return false;
        }
        paint::fill(dc, area, 0x242629);
        let r = fit(area, self.size);
        let width = (r.right - r.left).clamp(2, 400);
        let height = (r.bottom - r.top).clamp(2, 400);
        let mut image = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            let v = (self.size[1] - 1) as f64 * y as f64 / (height - 1) as f64;
            for x in 0..width {
                let u = (self.size[0] - 1) as f64 * x as f64 / (width - 1) as f64;
                image.extend_from_slice(&self.spec.sample_stops(&self.bar.stops, u, v));
            }
        }
        if self.space.paint_display(&mut image).is_err() {
            return false;
        }
        for (i, c) in image.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *c = checker(*c, i as i32 % width, i as i32 / width).to_le_bytes();
        }
        paint::dib(dc, r, width, height, image.as_ptr().cast(), false);
        if self.spec.shape != FillShape::Solid {
            let [x, y] = project(r, self.size, self.spec.start);
            let [u, v] = project(r, self.size, self.spec.end);
            for (color, stroke) in [(0x121212, 3), (0xffffff, 1)] {
                paint::line(dc, x, y, u, v, color, stroke);
                paint::line(dc, x - 5, y, x + 6, y, color, stroke);
                paint::line(dc, x, y - 5, x, y + 6, color, stroke);
                paint::ring(dc, rect(u - 5, v - 5, 11, 11), color, stroke);
            }
        }
        true
    }
}
