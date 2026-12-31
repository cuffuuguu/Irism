//! Non-destructive layer colours and outer borders. Styles live in the
//! document RGB space. Original paint, editable vectors and masks stay intact.
use crate::*;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::BTreeSet, io, sync::Arc};
mod border;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerStyle {
    pub tint: bool,
    pub dark: Rgb,
    pub light: Rgb,
    pub border: bool,
    pub width: u8,
    pub edge: Rgb,
}

impl Default for LayerStyle {
    fn default() -> Self {
        Self {
            tint: false,
            dark: [52, 123, 250],
            light: [255; 3],
            border: false,
            width: 3,
            edge: [255; 3],
        }
    }
}
impl LayerStyle {
    pub const MAX_WIDTH: u8 = 32;
    pub fn valid(self) -> bool {
        (1..=Self::MAX_WIDTH).contains(&self.width)
    }
    pub fn enabled(self) -> bool {
        self.tint || self.border
    }
    pub(crate) fn convert(&mut self, op: &Convert) -> Option<()> {
        self.dark = op.rgb(self.dark)?;
        self.light = op.rgb(self.light)?;
        self.edge = op.rgb(self.edge)?;
        Some(())
    }
    /// A blue-pencil preset specified in sRGB, converted once when selected.
    pub fn blue(doc: &Snapshot) -> Option<Self> {
        let mut s = Self {
            tint: true,
            ..Default::default()
        };
        let space = spectrum::ColourSpace::new(doc);
        s.dark = space.try_to_working(s.dark)?;
        s.light = space.try_to_working(s.light)?;
        s.edge = s.light;
        Some(s)
    }
    fn colour(self, p: &mut [u8; 4]) {
        if !self.tint || p[3] == 0 {
            return;
        }
        let y = ((30 * p[0] as u16 + 59 * p[1] as u16 + 11 * p[2] as u16 + 50) / 100) as u8;
        for (i, v) in p[..3].iter_mut().enumerate() {
            *v = mix(self.dark[i], self.light[i], y);
        }
    }
}

impl Page {
    pub fn layer_style(&self, i: usize) -> Option<LayerStyle> {
        self.layers.get(i)?.extra.layer_style
    }
    pub fn can_style(&self, i: usize) -> bool {
        self.layers.get(i).is_some_and(|l| {
            matches!(
                l.kind,
                Kind::Paint | Kind::Vector | Kind::Lettering | Kind::Flats
            )
        }) && self.editable(i)
    }
    pub fn has_layer_styles(&self) -> bool {
        self.layers
            .iter()
            .any(|l| l.extra.layer_style.is_some_and(LayerStyle::enabled))
    }
    pub(crate) fn has_borders(&self) -> bool {
        self.layers
            .iter()
            .any(|l| l.extra.layer_style.is_some_and(|s| s.border))
    }
    pub(crate) fn style_tile(&self, index: usize, key: u32) -> Option<Cow<'_, [u8]>> {
        let ink = self.visible_ink(index);
        let Some(style) = self.layer_style(index).filter(|s| s.enabled()) else {
            return ink.get(&key).map(|t| Cow::Borrowed(t.as_slice()));
        };
        if ink.is_empty() {
            return None;
        }
        if style.border
            && !ink
                .get(&key)
                .is_some_and(|t| t.as_chunks::<4>().0.iter().all(|p| p[3] == 255))
        {
            return self.border_tile(ink, key, style).map(Cow::Owned);
        }
        if !style.tint {
            return ink.get(&key).map(|t| Cow::Borrowed(t.as_slice()));
        }
        let mut tile = ink.get(&key)?.as_slice().to_vec();
        for p in tile.as_chunks_mut::<4>().0 {
            style.colour(p);
        }
        Some(Cow::Owned(tile))
    }
    pub(crate) fn grow_border_keys(&self, keys: &mut BTreeSet<u32>) {
        if keys.is_empty() || keys.len() == self.span() {
            return;
        }
        let cols = self.cols();
        let rows = self.h.div_ceil(SIDE);
        for k in keys.iter().copied().collect::<Vec<_>>() {
            let (x, y) = (k as usize % cols, k as usize / cols);
            for v in y.saturating_sub(1)..=(y + 1).min(rows - 1) {
                for u in x.saturating_sub(1)..=(x + 1).min(cols - 1) {
                    keys.insert((u + v * cols) as u32);
                }
            }
        }
    }
    /// Preview an actual detail of this layer in isolation. Choose a sample
    /// around a painted pixel and keep sampling local even on very large pages.
    pub fn style_preview(
        &self,
        i: usize,
        style: LayerStyle,
        w: usize,
        h: usize,
    ) -> Option<Vec<u8>> {
        if !style.valid() || w == 0 || h == 0 || w > 512 || h > 512 {
            return None;
        }
        let mut page = self.clone();
        Arc::make_mut(&mut page.layers.get_mut(i)?.extra).layer_style = Some(style);
        let ink = self.visible_ink(i);
        let cols = self.cols();
        let mut focus = None;
        let mut best = usize::MAX;
        for (&key, tile) in ink.iter() {
            let x = (key as usize % cols) * SIDE;
            let y = (key as usize / cols) * SIDE;
            let dist = (x + SIDE / 2).abs_diff(self.w / 2) + (y + SIDE / 2).abs_diff(self.h / 2);
            if dist >= best {
                continue;
            }
            if let Some(j) = tile.as_chunks::<4>().0.iter().position(|p| p[3] != 0) {
                focus = Some((x + j % SIDE, y + j / SIDE));
                best = dist;
            }
        }
        let (x, y) = focus.unwrap_or((self.w / 2, self.h / 2));
        let x = x.saturating_sub(w / 2).min(self.w.saturating_sub(w));
        let y = y.saturating_sub(h / 2).min(self.h.saturating_sub(h));
        let (x1, y1) = ((x + w).min(self.w), (y + h).min(self.h));
        let (pad_x, pad_y) = (w.saturating_sub(self.w) / 2, h.saturating_sub(self.h) / 2);
        let mut out = vec![0; 4 * w * h];
        for r in y / SIDE..y1.div_ceil(SIDE) {
            for c in x / SIDE..x1.div_ceil(SIDE) {
                let Some(tile) = page.style_tile(i, (r * cols + c) as u32) else {
                    continue;
                };
                for v in y.max(r * SIDE)..y1.min((r + 1) * SIDE) {
                    for u in x.max(c * SIDE)..x1.min((c + 1) * SIDE) {
                        let start = 4 * (u - x + pad_x + (v - y + pad_y) * w);
                        let offset = (u % SIDE + v % SIDE * SIDE) * 4;
                        out[start..start + 4].copy_from_slice(&tile[offset..offset + 4]);
                        out[start + 3] = mul(
                            mul(out[start + 3], self.layers[i].opacity),
                            self.mask_at(i, u, v),
                        );
                    }
                }
            }
        }
        Some(out)
    }
}

impl Engine {
    pub fn set_layer_style(&mut self, style: Option<LayerStyle>) -> bool {
        if style.is_some_and(|s| !s.valid()) || self.selected_layers().len() != 1 {
            return false;
        }
        self.edit(|doc| {
            let i = doc.active();
            if !doc.can_style(i) || doc.layer_style(i) == style {
                return false;
            }
            Arc::make_mut(&mut doc.layers[i].extra).layer_style = style;
            true
        })
    }
    pub(crate) fn include_border_tiles(&mut self) {
        if self.state.has_borders() {
            self.state.grow_border_keys(&mut self.dirty);
        }
    }
}

impl Snapshot {
    pub(crate) fn layer_style_export(&self) -> io::Result<Option<Self>> {
        if !self.has_layer_styles() {
            return Ok(None);
        }
        let mut out = self.clone();
        let mut count = self.total_tiles();
        for (i, layer) in self.layers.iter().enumerate() {
            let Some(style) = self.layer_style(i).filter(|s| s.enabled()) else {
                continue;
            };
            if layer.role != Role::Artwork {
                continue;
            }
            if !layer.outside.tiles.is_empty() || layer.vector_outside {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Layer effects with off-canvas artwork need an IRSP original.",
                ));
            }
            let mut keys = self.visible_ink(i).keys().copied().collect();
            if style.border {
                self.grow_border_keys(&mut keys);
            }
            let mut rendered = Ink::default();
            count -= layer.tiles.len();
            for key in keys {
                if let Some(tile) = self.style_tile(i, key) {
                    count += 1;
                    if count > MAX_TILES {
                        return Err(io::Error::other("Layer effects exceed tile budget."));
                    }
                    rendered.insert(key, Arc::new(tile.into_owned()));
                }
            }
            let l = &mut out.layers[i];
            l.tiles = rendered;
            l.info.kind = Kind::Paint;
            l.extra = Arc::default();
        }
        // A helper-only style is excluded from the delivered layers. Clear
        // its descriptor too so recursive export cannot run a second time.
        for l in &mut out.layers {
            if l.extra.layer_style.is_some() {
                Arc::make_mut(&mut l.extra).layer_style = None;
            }
        }
        Ok(Some(out))
    }
}
