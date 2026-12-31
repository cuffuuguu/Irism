//! Ribbon mode is meaningful only for a resolved bitmap tip. Some CSP
//! databases keep the flag set on plain round brushes and mixer presets.
use super::*;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct RibbonSettings {
    // A tall, unrotated strip runs top to bottom. An explicit brush angle
    // selects its own orientation rather than rotating a second time.
    axis: u8,
}
impl RibbonSettings {
    pub(super) fn valid(&self) -> bool {
        self.axis < 4
    }
}

impl ImportedBrush {
    pub(super) fn load_ribbon(&mut self, row: &rusqlite::Row<'_>) {
        self.mapping.ribbon = None;
        if !row
            .get::<_, f64>("BrushRibbon")
            .is_ok_and(|v| v.is_finite() && v != 0.)
        {
            return;
        }
        let Some([w, h]) = self.tip_size() else {
            return;
        };
        let axis = if h > w && self.preset.dynamics.angle.abs() < 0.001 {
            3
        } else {
            0
        };
        self.mapping.ribbon = Some(RibbonSettings { axis });
    }
    pub(crate) fn is_ribbon(&self) -> bool {
        !self.shapes.is_empty() && self.mapping.ribbon.is_some()
    }
    /// Return orientation and bitmap extents in the same units as
    /// CustomDab::shape. It handles flips, mipmaps and the secondary tip.
    pub(crate) fn ribbon_frame(&self, serial: u32, angle: f32) -> (u8, f32, f32) {
        let axis = self.mapping.ribbon.as_ref().map_or_else(
            || if self.tip_size().is_some_and(|[w, h]| h > w) { 3 } else { 0 },
            |r| r.axis,
        );
        let turn = (i32::from(axis) + (angle / 90.).round() as i32).rem_euclid(4) as u8;
        let [w, h] = self.shapes[self.tip_slot(serial)].size();
        let scale = w.max(h) as f32;
        let (x, y) = (w as f32 / scale, h as f32 / scale);
        if turn % 2 == 0 {
            (turn, x, y)
        } else {
            (turn, y, x)
        }
    }
}
