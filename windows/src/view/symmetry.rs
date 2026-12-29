//! Ruler handles require Ctrl. Ordinary pen contact, including a stroke
//! starting exactly at the symmetry centre, always reaches the brush.
use super::*;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Grip {
    Center,
    Angle,
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct AxisDrag {
    before: Symmetry,
    grip: Grip,
    start: [f32; 2],
}

impl App {
    pub(super) fn symmetry_hint(&mut self) {
        let l = self.work.lang();
        let s = self.work.view.symmetry;
        self.status = if !s.enabled {
            l.text(
                "已關閉對稱繪製",
                "対称描画をオフにしました",
                "Symmetry drawing off",
            )
            .into()
        } else {
            let name = match s.mode {
                SymmetryMode::Mirror => l.text("鏡射", "線対称", "Mirror"),
                SymmetryMode::Radial => l.text("放射", "回転対称", "Radial"),
                SymmetryMode::Kaleidoscope => {
                    l.text("交替鏡射", "交互に反転", "Alternating mirrors")
                }
            };
            let action = if s.show_axes {
                l.text(
                    "Ctrl 拖曳圓心移動，拖曳菱形旋轉",
                    "Ctrl＋ドラッグで中心を移動、ひし形で回転",
                    "Ctrl-drag the centre to move or the diamond to rotate",
                )
            } else {
                l.text("對稱軸已隱藏", "対称軸を非表示", "Axes hidden")
            };
            format!("{name} ×{}  ·  {action}", s.count())
        }
    }
    pub(crate) fn symmetry_handles(&self, proj: &Projection) -> [(i32, i32); 2] {
        let s = self.work.view.symmetry;
        let origin = s.origin(proj.size);
        let (sin, cos) = s.angle.to_radians().sin_cos();
        let extent = 56. / proj.scale;
        let at =
            |n: f32| proj.project([origin[0] + cos * extent * n, origin[1] + sin * extent * n]);
        let mut knob = at(1.);
        if s.count().is_multiple_of(2) && !hit(proj.area, knob.0, knob.1) {
            knob = at(-1.);
        }
        [proj.project(origin), knob]
    }
    pub(super) fn symmetry_hit(&self, x: i32, y: i32) -> Option<Grip> {
        let s = self.work.view.symmetry;
        if !s.enabled || !s.show_axes || self.transform_ui.is_some() {
            return None;
        }
        let proj = self.projection();
        if !hit(proj.area, x, y) {
            return None;
        }
        let [c, r] = self.symmetry_handles(&proj);
        let close = |(u, v): (i32, i32)| ((x - u) as f32).hypot((y - v) as f32) <= 10.;
        if close(c) {
            Some(Grip::Center)
        } else if close(r) {
            Some(Grip::Angle)
        } else {
            None
        }
    }
    pub(super) fn start_axis_drag(&mut self, grip: Grip, x: i32, y: i32) {
        self.drag = Drag::Axis(AxisDrag {
            grip,
            before: self.work.view.symmetry,
            start: self.projection().unproject(x as f32, y as f32),
        });
    }
    pub(crate) fn move_axis(&mut self, drag: AxisDrag, x: f32, y: f32, shift: bool) {
        let proj = self.projection();
        let p = proj.unproject(x, y);
        if p == drag.start {
            self.work.view.symmetry = drag.before;
            return;
        }
        let center = drag.before.origin(proj.size);
        match drag.grip {
            Grip::Center => {
                let point = std::array::from_fn(|i| {
                    (center[i] + p[i] - drag.start[i]).clamp(0., proj.size[i])
                });
                self.work.view.symmetry.center = Some(self.snap_position(point));
            }
            Grip::Angle => {
                let relative = |[x, y]: [f32; 2]| (y - center[1]).atan2(x - center[0]);
                let r = (p[0] - center[0]).hypot(p[1] - center[1]) * proj.scale;
                if r < 5. {
                    return;
                }
                let angle = drag.before.angle + (relative(p) - relative(drag.start)).to_degrees();
                let angle = if shift {
                    (angle / 15.).round() * 15.
                } else {
                    angle
                };
                self.work.view.symmetry.angle = (angle + 180.).rem_euclid(360.) - 180.;
            }
        }
    }
    pub(crate) fn finish_axis(&mut self, drag: AxisDrag, cancel: bool) {
        if cancel {
            self.work.view.symmetry = drag.before;
        }
        self.symmetry_hint();
    }
}
