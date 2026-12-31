use super::*;

impl Stroke {
    /// One interpolation, pressure curve and serial number feed every arm.
    /// A round dab directly on a mirror line must not darken twice.
    pub(super) fn repeats(&self, p: Sample, arm: usize, aspect: f32) -> bool {
        if arm == 0
            || aspect != 1.
            || self.imported.is_some()
            || self.material_tip == Tip::Pencil
            || matches!(self.dynamics.nib, Nib::Chalk | Nib::Spray | Nib::Smudge)
        {
            return false;
        }
        let point = [p.x, p.y];
        let mapped = self.copies[arm - 1].point(point);
        let same =
            |q: [f32; 2]| (mapped[0] - q[0]).abs() < 0.0001 && (mapped[1] - q[1]).abs() < 0.0001;
        same(point) || self.copies[..arm - 1].iter().any(|m| same(m.point(point)))
    }

    pub(super) fn record_traces(&mut self, extra: &mut Extra) {
        debug_assert_eq!(self.ruler.count() as usize, self.copies.len() + 1);
        let name = self
            .imported
            .as_ref()
            .map(|brush| brush.preset.name.clone());
        let mut add = |dynamics, path| {
            if extra.traces.len() >= MAX_TRACES {
                extra.traces.remove(0);
            }
            extra.traces.push(Arc::new(Trace {
                brush: self.brush,
                dynamics,
                path,
                imported_brush: name.clone(),
            }));
        };
        let path = std::mem::take(&mut self.path);
        // A locked or entirely clipped arm must not leave a phantom editable trace.
        let others = self
            .copies
            .iter()
            .enumerate()
            .filter(|(i, _)| self.touched & (2 << i) != 0)
            .map(|(_, &copy)| {
                (
                    copy.dynamics(self.dynamics),
                    path.iter().map(|&p| copy.sample(p)).collect(),
                )
            })
            .collect::<Vec<_>>();
        if self.touched & 1 != 0 {
            add(self.dynamics, path);
        }
        for (dynamics, points) in others {
            add(dynamics, points);
        }
    }
}
