//! Optional one-shot size adjustment. This samples sparse artwork directly,
//! without a full composite, display conversion or allocating an eyedropper tile.
use super::*;

impl Studio {
    /// Base diameter in document pixels, before pressure and tilt. While the
    /// stylus is down the stored diameter wins, including over newly drawn ink.
    pub fn effective_diameter(&self, point: [f32; 2], eraser: bool) -> f32 {
        let size = self.brush.diameter;
        if let Some(g) = &self.gesture {
            return if g.tool.paints() { g.diameter } else { size };
        }
        if !self.prefs.adaptive_diameter
            || !self.prefs.assists
            || eraser
            || !matches!(
                self.tool,
                Tool::Ink
                    | Tool::Pencil
                    | Tool::Flat
                    | Tool::Airbrush
                    | Tool::Water
                    | Tool::Chalk
                    | Tool::Marker
                    | Tool::Spray
            )
            || self.brush.tip == Tip::Eraser
            || self.imported.is_some()
            || matches!(self.dynamics.nib, Nib::Smudge | Nib::Blur | Nib::Glaze)
            || !(2.0..=2048.).contains(&size)
            || self.e.target() != Target::Pixels
            || self.e.quick_mask()
            || self.line_repair().is_some()
        {
            return size;
        }
        let doc = self.doc();
        let layer = doc.current();
        let [x, y] = point;
        if layer.kind != Kind::Paint
            || layer.role != Role::Artwork
            || layer.hidden
            || layer.locked
            || layer.clip
            || layer.opacity == 0
            || doc.cleanup_index(doc.active()).is_some()
            || doc.layers[doc.active()].extra.selection_layer
            || !(0.0..doc.width() as f32).contains(&x)
            || !(0.0..doc.height() as f32).contains(&y)
        {
            return size;
        }
        let amount = detail(doc, self.e.selection(), x as i32, y as i32, size);
        size * (1. - 0.25 * amount)
    }
}

// Sample the current layer and up to three nearby siblings in either
// direction, ignoring guides and effects. A fresh transparent drawing layer
// can thus respond to visible lines below it. This is a local estimate, not
// an attempt to reproduce arbitrary nested groups and adjustment stacks.
fn detail(doc: &Snapshot, selection: Option<&Selection>, x: i32, y: i32, diameter: f32) -> f32 {
    let first = doc.active().saturating_sub(3);
    let end = (doc.active() + 4).min(doc.layer_count());
    let mut stack = [0; 7];
    let mut count = 0;
    for i in first..end {
        let layer = &doc.layers[i];
        if !layer.hidden
            && layer.opacity > 0
            && !layer.clip
            && layer.role == Role::Artwork
            && layer.parent == doc.current().parent
            && layer.kind == Kind::Paint
            && !layer.extra.selection_layer
        {
            stack[count] = i;
            count += 1;
        }
    }

    // Include the immediate neighbours even for large brushes. Clamping to
    // real image coordinates prevents the canvas edge from becoming a line.
    let far = (diameter * 0.5).round().clamp(3., 24.) as i32;
    let mid = (far + 1) / 2;
    let offsets = [-far, -mid, -1, 0, 1, mid, far];
    let [r, g, b] = doc.settings().paper;
    let mut prior = [[0u8; 4]; 7];
    let mut score = 0.;
    for (row, dy) in offsets.into_iter().enumerate() {
        let v = (y + dy).clamp(0, doc.height() as i32 - 1) as usize;
        let mut left = [0; 4];
        for (col, dx) in offsets.into_iter().enumerate() {
            let u = (x + dx).clamp(0, doc.width() as i32 - 1) as usize;
            let mut p = [r, g, b, 255];
            for &i in &stack[..count] {
                let src = doc.visible_ink(i).read(doc.cols(), u, v, 0);
                if src[3] != 0 {
                    let layer = &doc.layers[i];
                    let alpha = mul(mul(src[3], layer.opacity), doc.mask_at(i, u, v));
                    composite_pixel(&mut p, &src, alpha, layer.blend, false);
                }
            }
            p[3] = selection.map_or(255, |s| s.sample(u, v));
            if col > 0 {
                score += contrast(left, p);
            }
            if row > 0 {
                score += contrast(prior[col], p);
            }
            left = p;
            prior[col] = p;
        }
    }
    // A single strong boundary contributes about 8% reduction. Multiple
    // crossing edges saturate the response at a quarter of the preset.
    (score / 22.).min(1.)
}

fn contrast(a: [u8; 4], b: [u8; 4]) -> f32 {
    let difference = (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap();
    (difference.saturating_sub(16) as f32 / 96.).min(1.)
}
