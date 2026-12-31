//! Multi-contact selection state lives on the host. It never enters the
//! document, undo stack, clipboard or the persistent brush settings.
use super::*;
use crate::migration::tr;
mod preview;
pub(crate) mod controls;

type Owner = (u128, u64, usize, u32);

#[derive(Default)]
pub(super) struct Polygon {
    owner: Option<Owner>,
    points: Vec<[f32; 2]>,
    combine: Combine,
    last_tap: Option<Instant>,
}

pub(super) fn mode(id: &str) -> Option<LassoMode> {
    LassoMode::ALL.into_iter().find(|m| m.command() == id)
}

pub(super) fn buttons(r: RECT, out: &mut Vec<Element>) {
    let width = r.right - r.left;
    if width < 57 || r.bottom - r.top < 16 {
        return;
    }
    for (i, mode) in LassoMode::ALL.into_iter().enumerate() {
        let left = width * i as i32 / 3;
        let right = width * (i as i32 + 1) / 3;
        out.push((
            rect(r.left + left, r.top, right - left - 1, r.bottom - r.top),
            Click::Cmd(mode.command()),
        ));
    }
}

pub(super) fn edge_hint(edge: SelectionEdge, l: Lang) -> &'static str {
    tr(
        l,
        match edge {
            SelectionEdge::Grow => [
                "向外擴大選區。",
                "向外扩大选区。",
                "選択範囲を外側に広げます。",
                "Expand the selection outwards.",
                "선택 영역을 바깥쪽으로 늘립니다.",
            ],
            SelectionEdge::Shrink => [
                "向內縮小選區。",
                "向内缩小选区。",
                "選択範囲を内側に縮めます。",
                "Shrink the selection inwards.",
                "선택 영역을 안쪽으로 줄입니다.",
            ],
            SelectionEdge::Feather => [
                "柔化選區邊緣。",
                "柔化选区边缘。",
                "境界をぼかしてなじませます。",
                "Soften the selection edge.",
                "선택 영역 경계를 흐리게 합니다.",
            ],
            SelectionEdge::Smooth => [
                "修平選區邊緣的細小凹凸。",
                "平滑选区边缘的细小凹凸。",
                "選択範囲の細かな凹凸をならします。",
                "Round small bumps and corners.",
                "경계의 작은 요철을 다듬습니다.",
            ],
            SelectionEdge::Border => [
                "只選取邊界內外等寬的區域。",
                "只选择边界内外等宽的区域。",
                "境界線の内外を同じ幅で選択します。",
                "Select an equal width on both sides of the edge.",
                "안팎으로 같은 폭의 경계만 선택합니다.",
            ],
        },
    )
}

impl App {
    pub(crate) fn sync_polygon_mode(&mut self) {
        if self.polygon_active() {
            self.polygon.combine = self.work.combine;
        }
    }
    fn polygon_owner(&self) -> Owner {
        let d = self.work.doc();
        (d.id(), d.version(), d.page_index(), d.current().id)
    }

    pub(super) fn polygon_active(&self) -> bool {
        self.work.tool == Tool::Lasso
            && self.work.lasso_mode() == LassoMode::Polygon
            && self.polygon.owner == Some(self.polygon_owner())
            && !self.polygon.points.is_empty()
            && !self.work.e.quick_mask()
            && self.transform_ui.is_none()
            && self.liquify.is_none()
    }
    pub(super) fn cancel_polygon(&mut self) {
        if self.polygon.owner.take().is_some() {
            self.polygon.points.clear();
            self.polygon.last_tap = None;
            self.status.clear();
        }
    }
    fn close_polygon(&mut self) {
        if self.polygon.points.len() < 3 {
            return;
        }
        let ok = self
            .work
            .e
            .select_lasso_aa(&self.polygon.points, self.polygon.combine);
        self.cancel_polygon();
        if !ok {
            self.status = tr(
                self.work.lang(),
                [
                    "無法建立選區。",
                    "无法创建选区。",
                    "選択範囲を作成できません。",
                    "Could not create a selection.",
                    "선택 영역을 만들 수 없습니다.",
                ],
            )
            .into();
        }
    }
    pub(super) fn polygon_tap(&mut self, sample: Sample, combine: Option<Combine>) -> bool {
        if self.work.tool != Tool::Lasso
            || self.work.lasso_mode() != LassoMode::Polygon
            || self.work.busy()
            || self.work.e.quick_mask()
        {
            return false;
        }
        if !self.polygon_active() {
            self.polygon = Polygon {
                owner: Some(self.polygon_owner()),
                combine: combine.unwrap_or(self.work.combine),
                ..Default::default()
            };
        }
        let p = [sample.x, sample.y];
        let scale = self.scale();
        let distance = |q: [f32; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) * scale;
        let repeated = self.polygon.last_tap.is_some_and(|then| {
            then.elapsed().as_millis() <= unsafe { GetDoubleClickTime() } as u128
        }) && self
            .polygon
            .points
            .last()
            .is_some_and(|&q| distance(q) < 4.);
        if self.polygon.points.len() >= 3 && (distance(self.polygon.points[0]) <= 6. || repeated) {
            self.close_polygon();
        } else if !repeated && self.polygon.points.len() < 65536 {
            self.polygon.points.push(p);
            self.polygon.last_tap = Some(Instant::now());
            self.status = LassoMode::Polygon.hint(self.work.lang()).into();
        }
        self.drag = Drag::Consumed;
        true
    }
    pub(super) fn polygon_key(&mut self, k: u16) -> bool {
        if self.drag != Drag::Idle
            || !self.polygon_active()
            || pressed(VK_CONTROL)
            || pressed(VK_MENU)
        {
            return false;
        }
        match k {
            VK_ESCAPE => self.cancel_polygon(),
            VK_RETURN => self.close_polygon(),
            VK_BACK => {
                self.polygon.points.pop();
                self.polygon.last_tap = None;
                if self.polygon.points.is_empty() {
                    self.cancel_polygon()
                }
            }
            _ => return false,
        }
        true
    }
    pub(super) unsafe fn polygon_overlay(&self, dc: HDC) {
        if !self.polygon_active() {
            return;
        }
        let projection = self.projection();
        let project = |p| {
            let (x, y) = projection.project(p);
            POINT { x, y }
        };
        let mut path: Vec<_> = self.polygon.points.iter().copied().map(project).collect();
        if let Some((x, y)) = self.hover.filter(|&(x, y)| self.in_view(x, y)) {
            let point = self.snap_position(projection.unproject(x as f32, y as f32));
            path.push(project(point));
        }
        for (color, weight) in [(0x182631, 3), (0x95f2fc, 1)] {
            let pen = CreatePen(PS_SOLID, weight, paint::cr(color));
            let old = SelectObject(dc, pen);
            if path.len() > 1 {
                Polyline(dc, path.as_ptr(), path.len() as i32);
            }
            SelectObject(dc, old);
            DeleteObject(pen);
        }
        if let Some(last) = path.last()
            && path.len() > 2
        {
            let pen = CreatePen(PS_DOT, 1, paint::cr(0xffffff));
            let old = SelectObject(dc, pen);
            MoveToEx(dc, last.x, last.y, null_mut());
            LineTo(dc, path[0].x, path[0].y);
            SelectObject(dc, old);
            DeleteObject(pen);
        }
        for (i, p) in path.iter().take(self.polygon.points.len()).enumerate() {
            let r = if i == 0 { 5 } else { 3 };
            paint::fill(dc, rect(p.x - r, p.y - r, 2 * r + 1, 2 * r + 1), 0x182631);
            paint::fill(
                dc,
                rect(p.x - r + 1, p.y - r + 1, 2 * r - 1, 2 * r - 1),
                if i == 0 { 0x95f2fc } else { 0xffffff },
            );
        }
    }
}
