use super::*;

impl App {
    pub(crate) fn drawing_lasso(&self) -> bool {
        self.drag == Drag::Draw
            && self.coach.is_none()
            && self
                .work
                .gesture()
                .is_some_and(|(tool, ..)| tool == Tool::Lasso)
    }
}

// A geometric GDI pen makes a separate wide path for every two-point segment
// of the mask. Offset cosmetic strokes keep the contour cost linear.
pub(super) unsafe fn stroke(dc: HDC, points: &[POINT], segments: bool) {
    if points.len() < 2 {
        return;
    }
    const PAIRS: [u32; 4096] = [2; 4096];
    let mut origin = POINT::default();
    GetViewportOrgEx(dc, &mut origin);
    let mut scale = SIZE::default();
    GetViewportExtEx(dc, &mut scale);
    let offset = ((scale.cx + 48) / 96).clamp(1, 4);
    let pen = SelectObject(dc, GetStockObject(DC_PEN));
    let old = SetDCPenColor(dc, cr(0x272c3d));
    for (x, y) in [(-offset, 0), (offset, 0), (0, -offset), (0, offset), (0, 0)] {
        if x == 0 && y == 0 {
            SetDCPenColor(dc, cr(WHITE));
        }
        SetViewportOrgEx(dc, origin.x + x, origin.y + y, null_mut());
        if segments {
            for part in points.chunks(PAIRS.len() * 2) {
                PolyPolyline(dc, part.as_ptr(), PAIRS.as_ptr(), (part.len() / 2) as u32);
            }
        } else {
            Polyline(dc, points.as_ptr(), points.len() as i32);
        }
    }
    SetDCPenColor(dc, old);
    SelectObject(dc, pen);
}

pub(super) unsafe fn path(a: &App, dc: HDC) {
    let Some((Tool::Lasso, first, last, pts)) = a.work.gesture() else {
        return;
    };
    let proj = a.projection();
    let mut line = Vec::with_capacity(pts.len() + 2);
    for &pt in pts.iter().chain([&last, &first]) {
        let (x, y) = proj.project(pt);
        if !line.last().is_some_and(|p: &POINT| p.x == x && p.y == y) {
            line.push(POINT { x, y });
        }
    }
    stroke(dc, &line, false);
}

// Save the clean viewport once per gesture. Restore into the double buffer
// before each preview, so only the finished frame ever reaches the screen.
pub(super) unsafe fn save(a: &mut App, dc: HDC, screen: HDC, view: RECT) {
    let (w, h) = (view.right - view.left, view.bottom - view.top);
    if dc != screen
        && w > 0
        && h > 0
        && let Some(frame) = pointer_preview::Frame::allocate(screen, w, h)
        && BitBlt(frame.dc, 0, 0, w, h, dc, view.left, view.top, SRCCOPY) != 0
    {
        a.navigation.lasso = Some(frame);
    }
}

pub(super) unsafe fn preview(a: &mut App, dc: HDC, screen: HDC, view: RECT, restore: bool) -> bool {
    let (w, h) = (view.right - view.left, view.bottom - view.top);
    if restore
        && a.navigation.lasso.as_ref().is_none_or(|f| {
            f.w != w || f.h != h || BitBlt(dc, view.left, view.top, w, h, f.dc, 0, 0, SRCCOPY) == 0
        })
    {
        return false;
    }
    let saved = SaveDC(dc);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 96, 96, null_mut());
    SetViewportExtEx(dc, a.dpi, a.dpi, null_mut());
    let r = a.projection().area;
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    path(a, dc);
    RestoreDC(dc, saved);
    if restore {
        BitBlt(
            screen, view.left, view.top, w, h, dc, view.left, view.top, SRCCOPY,
        );
        a.present_tip(screen);
    }
    true
}
