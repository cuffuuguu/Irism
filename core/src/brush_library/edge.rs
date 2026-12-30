//! CSP watercolour borders are independent of brush colour mixing. Keep
//! physical units until the stroke is applied to a document with a known DPI.
use super::*;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct EdgeSettings {
    radius: f32,
    radius_mm: bool,
    opacity: f32,
    darkness: f32,
    blur: f32,
    blur_mm: bool,
    after_drag: bool,
}

impl EdgeSettings {
    pub(super) fn valid(&self) -> bool {
        (0.0..=4096.).contains(&self.radius)
            && (0.0..=4096.).contains(&self.blur)
            && (0.0..=1.).contains(&self.opacity)
            && (0.0..=1.).contains(&self.darkness)
    }
}

impl ImportedBrush {
    pub(super) fn load_edge(&mut self, row: &rusqlite::Row<'_>) {
        self.mapping.edge = None;
        let number = |name: &str, default: f32| {
            row.get::<_, f32>(name)
                .ok()
                .filter(|n| n.is_finite())
                .unwrap_or(default)
        };
        if number("BrushUseWaterEdge", 0.) != 1. {
            return;
        }
        let radius_unit = number("BrushWaterEdgeRadiusUnit", 0.);
        let blur_unit = number("BrushWaterEdgeBlurUnit", 0.);
        let edge = EdgeSettings {
            radius: number("BrushWaterEdgeRadius", 1.),
            radius_mm: radius_unit == 2.,
            opacity: number("BrushWaterEdgeAlphaPower", 10.) / 100.,
            darkness: number("BrushWaterEdgeValuePower", 0.) / 100.,
            blur: number("BrushWaterEdgeBlur", 0.),
            blur_mm: blur_unit == 2.,
            after_drag: number("BrushWaterEdgeAfterDrag", 1.) != 0.,
        };
        if !edge.valid() {
            self.partial = true;
            return;
        }
        // A live border is approximated by the same effect at pen-up.
        self.partial |=
            !edge.after_drag || !matches!(radius_unit, 0. | 2.) || !matches!(blur_unit, 0. | 2.);
        if edge.radius > 0. && (edge.opacity > 0. || edge.darkness > 0.) {
            self.mapping.edge = Some(edge);
        }
    }

    pub(crate) fn has_water_edge(&self) -> bool {
        self.mapping.edge.is_some()
    }

    /// Width and diffusion in pixels, followed by independent pigment
    /// opacity and value controls. Bound the halo, even at unusual DPIs.
    pub(crate) fn water_edge_at(&self, dpi: u16) -> Option<[f32; 4]> {
        let e = self.mapping.edge.as_ref()?;
        let pixels = |length: f32, mm: bool| {
            if mm {
                length * f32::from(dpi) / 25.4
            } else {
                length
            }
        };
        Some([
            pixels(e.radius, e.radius_mm).min(32.),
            pixels(e.blur, e.blur_mm).min(24.),
            e.opacity,
            e.darkness,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn load(select: &str) -> ImportedBrush {
        let db = Connection::open_in_memory().unwrap();
        let mut brush = ImportedBrush::new("Edge", BrushFormat::Sut);
        db.query_row(select, [], |row| {
            brush.load_edge(row);
            Ok(())
        })
        .unwrap();
        brush
    }
    #[test]
    fn units_survive_mapping_roundtrip_and_dormant_values_stay_off() {
        for sql in [
            "SELECT 2 AS BrushWaterEdgeRadius",
            "SELECT 0 AS BrushUseWaterEdge, 4 AS BrushWaterEdgeRadius",
            "SELECT 1 AS BrushUseWaterEdge, 0 AS BrushWaterEdgeAlphaPower, 0 AS BrushWaterEdgeValuePower",
            "SELECT 1 AS BrushUseWaterEdge, -1 AS BrushWaterEdgeRadius",
        ] {
            assert!(!load(sql).has_water_edge());
        }
        let mut brush = load(
            "SELECT 1 AS BrushUseWaterEdge, 0.1 AS BrushWaterEdgeRadius, 2 AS BrushWaterEdgeRadiusUnit, 5 AS BrushWaterEdgeBlur, 0 AS BrushWaterEdgeBlurUnit, 10 AS BrushWaterEdgeAlphaPower, 20 AS BrushWaterEdgeValuePower, 0 AS BrushWaterEdgeAfterDrag",
        );
        assert!(brush.partial && brush.has_water_edge());
        brush.mapping =
            serde_json::from_slice(&serde_json::to_vec(&brush.mapping).unwrap()).unwrap();
        assert!(brush.mapping.valid());
        let [width, blur, opacity, darkness] = brush.water_edge_at(254).unwrap();
        assert!((width - 1.).abs() < 1e-5);
        assert_eq!((blur, opacity, darkness), (5., 0.1, 0.2));
        assert!((brush.water_edge_at(508).unwrap()[0] - 2.).abs() < 1e-5);
        brush.mapping.edge.as_mut().unwrap().blur = f32::NAN;
        assert!(!brush.mapping.edge.as_ref().unwrap().valid());
    }
}
