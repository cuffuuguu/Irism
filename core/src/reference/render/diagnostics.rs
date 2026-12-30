//! Independent rendered diagnostics for release acceptance. Camera selection
//! cannot call this module. The scores are measurements, not aesthetic labels.
use super::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameAudit {
    /// Smallest visible fraction of a projected head, including crops.
    pub worst_head: f32,
    /// Share of pixels attributable to visible figure geometry.
    pub cast_area: f32,
    /// Mean absolute 8-bit luma difference across the silhouette.
    pub edge_delta: f32,
    /// Standard deviation of displayed luma inside visible silhouettes.
    pub figure_contrast: f32,
}
impl Scene {
    pub fn audit_screen(&self, rgb: &[u8], w: usize, h: usize) -> Option<FrameAudit> {
        if w == 0
            || h == 0
            || w.saturating_mul(h) > 512 * 512
            || rgb.len() != w * h * 4
            || !self.valid()
        {
            return None;
        }
        let frame = Frame::new(self.camera, w, h);
        let mut group = self.clone();
        group.props.clear();
        let people = Pass::draw(frame, &geometry_at(&group, Quality::Drag), false);
        let all = Pass::draw(frame, &geometry_at(self, Quality::Drag), false);
        let mut wide = frame;
        wide.center += vec2(w as f32, h as f32);
        wide.w = w * 3;
        wide.h = h * 3;
        let mut worst_head = 1_f32;
        for f in &self.figures {
            let head = Pass::draw(wide, &mesh::head_probe(f), false);
            let mut visible = 0u32;
            let mut count = 0u32;
            for (i, &val) in head.q.iter().enumerate() {
                if val == 0. {
                    continue;
                }
                count += 1;
                let (x, y) = (i % wide.w, i / wide.w);
                if (w..2 * w).contains(&x) && (h..2 * h).contains(&y) {
                    let p = all.q[(y - h) * w + x - w];
                    if val >= p * 0.9997 {
                        visible += 1;
                    }
                }
            }
            worst_head = worst_head.min(visible as f32 / count.max(1) as f32);
        }
        let mut delta = 0.;
        let mut edges = 0usize;
        let mut tot = 0.;
        let mut squares = 0.;
        let mut num = 0usize;
        let luma = |i: usize| {
            0.2126 * rgb[4 * i] as f32
                + 0.7152 * rgb[4 * i + 1] as f32
                + 0.0722 * rgb[4 * i + 2] as f32
        };
        let shown = |i: usize| people.q[i] > 0. && people.q[i] >= all.q[i] * 0.9997;
        for i in 0..w * h {
            if !shown(i) {
                continue;
            }
            let y = luma(i);
            num += 1;
            tot += y;
            squares += y * y;
            let x = i % w;
            for j in [
                if x > 0 { i - 1 } else { i },
                if x + 1 < w { i + 1 } else { i },
                i.checked_sub(w).unwrap_or(i),
                if i + w < w * h { i + w } else { i },
            ] {
                if !shown(j) {
                    delta += (y - luma(j)).abs();
                    edges += 1;
                }
            }
        }
        let divisor = num.max(1) as f32;
        Some(FrameAudit {
            worst_head,
            cast_area: num as f32 / (w * h) as f32,
            edge_delta: delta / edges.max(1) as f32,
            figure_contrast: (squares / divisor - (tot / divisor).powi(2)).max(0.).sqrt(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn audit(scene: &Scene) -> FrameAudit {
        let image = scene.render(scene.camera, 224, 160, Quality::Drag);
        scene.audit_screen(&image, 224, 160).unwrap()
    }
    #[test]
    fn independent_head_test_detects_foreground_obstruction() {
        let mut s = Scene::default();
        let f = &s.figures[0];
        let head = f.world(f[Joint::Head]);
        s.camera.focus = head;
        let a = audit(&s);
        assert!(a.worst_head > 0.91 && a.cast_area > 0.);
        s.props.push(Prop::new(
            PropKind::Box,
            head.lerp(s.camera.eye(), 0.3) - Vec3::Y * 0.3,
        ));
        assert!(audit(&s).worst_head < 0.1);
    }
}
