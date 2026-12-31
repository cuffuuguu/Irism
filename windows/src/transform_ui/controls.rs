//! All hit testing uses the same projected point as the painted pivot.
use super::*;
use geometry::length;
use migration::tr;
pub(super) const FILTERS: [&str; 4] = [
    "transform.filter.nearest",
    "transform.filter.linear",
    "transform.filter.cubic",
    "transform.filter.area",
];
fn filters(m: &mut Menu, selected: TransformFilter, l: Lang) {
    for (n, (id, filter)) in FILTERS.into_iter().zip(TransformFilter::ALL).enumerate() {
        m.mark(id, filter.label(l), filter == selected);
        if n == 0 {
            m.items.last_mut().unwrap().divider = true;
        }
    }
}
pub(super) fn add_menu(s: &TransformUi, l: Lang, m: &mut Menu) {
    if s.mesh.is_none() && s.pivot.is_some() {
        let item = m.add(
            "transform.pivot.reset",
            tr(
                l,
                [
                    "旋轉中心復位",
                    "重置旋转中心",
                    "回転中心をリセット",
                    "Reset rotation center",
                    "회전 중심 초기화",
                ],
            ),
        );
        item.enabled = s.pivot.is_some();
        item.divider = true;
    } else if let Some(mesh) = &s.mesh {
        m.mark("transform.mesh.marquee", marquee(l), mesh.box_mode);
        m.add(
            "transform.mesh.all",
            tr(
                l,
                [
                    "全選格點",
                    "全选网格点",
                    "格子点をすべて選択",
                    "Select all mesh points",
                    "격자점 모두 선택",
                ],
            ),
        )
        .shortcut = "Ctrl+A".into();
        m.add(
            "transform.mesh.none",
            tr(
                l,
                [
                    "取消選點",
                    "取消选点",
                    "格子点の選択を解除",
                    "Deselect mesh points",
                    "격자점 선택 해제",
                ],
            ),
        )
        .shortcut = "Ctrl+D".into();
    }
    m.add(
        "transform.filters",
        &format!(
            "{}　{}…",
            tr(
                l,
                [
                    "插值方式",
                    "插值方法",
                    "補間方法",
                    "Interpolation",
                    "보간 방법"
                ]
            ),
            s.filter.label(l)
        ),
    )
    .divider = true;
}
pub(super) fn marquee(l: Lang) -> &'static str {
    tr(l, ["框選", "框选", "範囲選択", "Marquee", "영역 선택"])
}
pub(super) fn filter_title(l: Lang, f: TransformFilter) -> &'static str {
    match f {
        TransformFilter::Nearest => tr(l, ["最鄰近", "最近邻", "ニアレスト", "Nearest", "최근접"]),
        TransformFilter::Area => tr(
            l,
            [
                "高品質縮小",
                "高质量缩小",
                "高品質縮小",
                "Area",
                "고품질 축소",
            ],
        ),
        _ => f.label(l),
    }
}
impl App {
    pub(super) fn pivot_screen(&self, s: &TransformUi) -> P {
        let p = s.pivot.unwrap_or_else(|| center(s.quad));
        let (x, y) = self.project([p[0] as f32, p[1] as f32]);
        [x as f64, y as f64]
    }
    pub(super) fn transform_hit(&self, s: &TransformUi, q: Quad, point: P) -> Option<Handle> {
        let normal = geometry::hit_handle(q, point, s.mode);
        if s.mode.rotates()
            && length(sub(point, self.pivot_screen(s))) <= 7.
            && (s.pivot.is_some() || length(sub(q[1], q[0])).min(length(sub(q[3], q[0]))) >= 28.)
        {
            return Some(Handle::Pivot);
        }
        normal
    }
    pub(super) unsafe fn transform_filter_menu(&mut self, h: HWND) {
        let Some(s) = self.transform_ui.as_ref() else {
            return;
        };
        let l = self.work.lang();
        let mut m = Menu::new(
            "interpolation",
            tr(
                l,
                [
                    "插值方式",
                    "插值方法",
                    "補間方法",
                    "Interpolation",
                    "보간 방법",
                ],
            ),
        );
        filters(&mut m, s.filter, l);
        if let Some(item) = dialogs::popup(h, &m, None) {
            self.invoke(h, &item.key);
        }
    }
}
