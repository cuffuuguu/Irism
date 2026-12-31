//! Window-only tablet path previews. Hints are never composited into the
//! screen pixel cache, sampled by the eyedropper or sent to an exporter.
use super::*;

pub(super) unsafe fn guides(a: &App, dc: HDC) {
    let s = &a.work;
    let p = s.doc();
    if !p.visible(p.active()) || s.preview != Preview::Normal || s.e.quick_mask() {
        return;
    }
    let data = p.flat_data(p.active());
    if data.is_none() && s.tool != Tool::Bucket {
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
    if let Some(data) = data
        && s.helpers
        && s.flats.hints
    {
        for h in &data.hints {
            let [r, g, b, a] = h.color;
            draw(&h.path, (a != 0).then_some([r, g, b]), false);
        }
    }
    if let Some((Tool::Bucket, _, last, path)) = s.gesture() {
        if s.smart_flats() {
            draw(
                path,
                (s.flats.mode != FlatMode::ClearHint).then_some(s.brush.rgb),
                s.flats.mode == FlatMode::Enclose,
            );
        } else if s.bucket_mode() == BucketMode::Enclose {
            draw(path, Some(s.brush.rgb), true);
        } else if s.painting_leftovers() {
            draw(path, Some(s.brush.rgb), false);
            let (x, y) = proj.project(last);
            let d = (s.prefs.bucket_diameter * proj.scale)
                .round()
                .clamp(2., 100000.) as i32;
            let (x, y) = (
                x.clamp(-1_000_000, 1_000_000) - d / 2,
                y.clamp(-1_000_000, 1_000_000) - d / 2,
            );
            ring(dc, rect(x, y, d, d), 0x252934, 3);
            ring(dc, rect(x, y, d, d), WHITE, 1);
        } else if path.len() > 1 {
            draw(path, Some(s.brush.rgb), false);
        }
    }
}
