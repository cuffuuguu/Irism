use super::*;

/// Positions use tenths of a percent. The two end stops still live in the
/// original SpatialFill record so that two-colour documents are unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FillStop {
    pub pos: u16,
    pub rgba: Rgba,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SpatialStops(Vec<FillStop>);

impl SpatialStops {
    pub const LIMIT: usize = 30;
    pub fn valid(&self) -> bool {
        self.0.len() <= Self::LIMIT
            && self.0.iter().all(|s| (1..1000).contains(&s.pos))
            && self.0.windows(2).all(|s| s[0].pos < s[1].pos)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn points(&self) -> &[FillStop] {
        &self.0
    }
    pub fn insert(&mut self, stop: FillStop) -> Option<usize> {
        if !(1..1000).contains(&stop.pos) || self.0.len() >= Self::LIMIT {
            return None;
        }
        let index = self.0.binary_search_by_key(&stop.pos, |s| s.pos).err()?;
        self.0.insert(index, stop);
        Some(index)
    }
    /// Moving through another stop reorders the pair. An exact collision is
    /// rejected and leaves both original colours unchanged.
    pub fn replace(&mut self, index: usize, stop: FillStop) -> Option<usize> {
        let mut next = self.clone();
        next.remove(index)?;
        let i = next.insert(stop)?;
        *self = next;
        Some(i)
    }
    pub fn remove(&mut self, index: usize) -> Option<FillStop> {
        (index < self.0.len()).then(|| self.0.remove(index))
    }
    pub fn reverse(&mut self) {
        self.0.reverse();
        for s in &mut self.0 {
            s.pos = 1000u16.saturating_sub(s.pos);
        }
    }
    pub fn sample(&self, ends: [Rgba; 2], t: f64) -> Rgba {
        let mut a = ends[0];
        let mut b = ends[1];
        let mut t = t.clamp(0., 1.);
        if !self.0.is_empty() {
            let at = t * 1000.;
            let next = self.0.partition_point(|s| f64::from(s.pos) <= at);
            let mut start = 0.;
            let mut end = 1000.;
            if next > 0 {
                a = self.0[next - 1].rgba;
                start = self.0[next - 1].pos as f64;
            }
            if let Some(p) = self.0.get(next) {
                b = p.rgba;
                end = p.pos as f64;
            }
            t = (at - start) / (end - start);
        }
        std::array::from_fn(|i| (a[i] as f64 + (b[i] as f64 - a[i] as f64) * t).round() as u8)
    }
}

impl Layer {
    /// Convert the recipe and regenerate a clean preview once. Never replace
    /// touched raster data: it follows normal per-pixel ICC conversion.
    pub(crate) fn convert_fill(&mut self, op: &Convert, w: usize, h: usize) -> Option<bool> {
        if let Some(style) = Arc::make_mut(&mut self.extra).layer_style.as_mut() {
            style.convert(op)?;
        }
        let Some(mut spec) = self.extra.spatial_fill else {
            return Some(false);
        };
        let regenerate = self.outside.tiles.is_empty()
            && Ramp::new(spec, &self.extra.spatial_stops).matches(w, h, &self.tiles);
        let extra = Arc::make_mut(&mut self.extra);
        for c in spec
            .colors
            .iter_mut()
            .chain(extra.spatial_stops.0.iter_mut().map(|s| &mut s.rgba))
        {
            let rgb = op.rgb([c[0], c[1], c[2]])?;
            c[..3].copy_from_slice(&rgb);
        }
        extra.spatial_fill = Some(spec);
        if regenerate {
            self.tiles = Ramp::new(spec, &extra.spatial_stops).draw(w, h);
        }
        Some(regenerate)
    }
}
