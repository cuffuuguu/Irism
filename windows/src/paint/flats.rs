//! Window-only tablet path previews. Hints are never composited into the
//! screen pixel cache, sampled by the eyedropper or sent to an exporter.
use super::*;

pub(super) unsafe fn guides(a: &App, dc: HDC) {
    let s = &a.work;
    let p = s.doc();
    let Some(data) = p.flat_data(p.active()) else {
        return;
    };
    if !p.visible(p.active()) || s.preview != Preview::Normal || s.e.quick_mask() {
        return;
    }
    let proj = a.projection();
    let draw = |path: &[[f32; 2]], color: Option<Rgb>, close: bool| {
        if path.is_empty() {
            return;
        }
        let mut pts = Vec::with_capacity(path.len() + 1);
        for &point in path {
            let (x, y) = proj.project(point);
            let (x, y) = (
                x.clamp(-1_000_000, 1_000_000),
                y.clamp(-1_000_000, 1_000_000),
            );
            if pts.last().is_none_or(|p: &POINT| p.x != x || p.y != y) {
                pts.push(POINT { x, y });
            }
        }
        if close && pts.len() > 2 {
            pts.push(pts[0]);
        }
        let tint = color.map_or(0x34d8ee, hex);
        let (x, y) = (pts[0].x, pts[0].y);
        if pts.len() > 1 {
            for (width, c) in [(6, 0x292632), (4, WHITE), (3, tint)] {
                let pen = CreatePen(PS_SOLID, width, cr(c));
                let old = SelectObject(dc, pen);
                Polyline(dc, pts.as_ptr(), pts.len() as i32);
                SelectObject(dc, old);
                DeleteObject(pen);
            }
        }
        ring(dc, rect(x - 5, y - 5, 11, 11), 0x292632, 2);
        ring(dc, rect(x - 4, y - 4, 9, 9), WHITE, 1);
        if color.is_some() {
            boxy(dc, rect(x - 3, y - 3, 7, 7), tint, 7)
        } else {
            line(dc, x - 4, y + 4, x + 4, y - 4, 0x1f4c72, 2)
        }
    };
    if s.helpers && s.flats.hints {
        for h in &data.hints {
            let [r, g, b, a] = h.color;
            draw(&h.path, (a != 0).then_some([r, g, b]), false);
        }
    }
    if let Some((Tool::Bucket, _, _, path)) = s.gesture()
        && s.smart_flats()
    {
        draw(
            path,
            (s.flats.mode != FlatMode::ClearHint).then_some(s.brush.rgb),
            s.flats.mode == FlatMode::Enclose,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_flat_hints_render_offscreen_in_all_three_locales() {
        let mut a =
            App::init(std::env::temp_dir().join(format!("irism-flats-{}", blank().doc().id())));
        a.work.install(Engine::new(80, 80, 1).unwrap());
        for locale in [Lang::Zh, Lang::Ja, Lang::En] {
            a.work.prefs.lang = locale;
            let menus = a.all_menus();
            let layer = menus.iter().find(|m| m.key == "layer").unwrap();
            assert!(layer.items.iter().any(|it| it.key == "menu.flats"));
            let flats = menus.iter().find(|m| m.key == "flats").unwrap();
            for name in [
                "flat.add",
                "flat.fill",
                "flat.draw",
                "flat.enclose",
                "flat.hint",
                "flat.transparent",
                "flat.apply",
            ] {
                assert!(
                    flats
                        .items
                        .iter()
                        .any(|i| i.key == name && !i.title.is_empty())
                );
            }
        }
        assert!(a.work.action("flat.add", "").unwrap());
        assert!(a.work.action("flat.hint", "").unwrap());
        a.work.color([230, 33, 11]);
        assert!(a.work.begin(Sample::new(40., 40., 1.), false, None));
        a.work.update(Sample::new(52., 40., 1.));
        assert!(a.work.finish());
        let saved = a.work.doc().encode();
        let (x, y) = a.project([40., 40.]);
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let bmp = CreateBitmap(a.w, a.h, 1, 32, null_mut());
            assert!(!bmp.is_null());
            let before = SelectObject(dc, bmp);
            let area = rect(0, 0, a.w, a.h);
            fill(dc, area, WHITE);
            guides(&a, dc);
            assert_eq!(GetPixel(dc, x, y), cr(0xe6210b));
            a.work.flats.hints = false;
            fill(dc, area, WHITE);
            guides(&a, dc);
            assert_eq!(GetPixel(dc, x, y), WHITE);
            SelectObject(dc, before);
            DeleteObject(bmp);
            DeleteDC(dc);
        }
        assert_eq!(a.work.doc().encode(), saved);
    }
}
