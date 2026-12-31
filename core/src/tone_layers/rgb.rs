//! Editable native master plus three RGB components. The tiny lookup is
//! derived once per edit, never written into the document.
use super::*;
use std::sync::OnceLock;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RgbCurves {
    channels: [Vec<[u16; 2]>; 4],
    #[serde(skip)]
    table: OnceLock<Box<[Rgb; 256]>>,
}
impl PartialEq for RgbCurves {
    fn eq(&self, other: &Self) -> bool {
        self.channels == other.channels
    }
}
impl Eq for RgbCurves {}
impl Default for RgbCurves {
    fn default() -> Self {
        let mut channels = std::array::from_fn(|_| vec![[0, 0], [65535, 65535]]);
        channels[0] = [0u16, 64, 128, 192, 255].map(|x| [x * 257; 2]).to_vec();
        Self {
            channels,
            table: OnceLock::new(),
        }
    }
}
impl RgbCurves {
    pub const LIMIT: usize = 32;
    pub fn valid(&self) -> bool {
        self.channels.iter().all(|nodes| {
            (2..=Self::LIMIT).contains(&nodes.len())
                && nodes.windows(2).all(|pair| pair[0][0] < pair[1][0])
        })
    }
    /// Channels are master, red, green and blue in order.
    pub fn points(&self, channel: usize) -> Option<&[[u16; 2]]> {
        self.channels.get(channel).map(Vec::as_slice)
    }
    pub fn set(&mut self, channel: usize, nodes: &[[u16; 2]]) -> bool {
        if !(2..=Self::LIMIT).contains(&nodes.len()) || nodes.windows(2).any(|p| p[0][0] >= p[1][0])
        {
            return false;
        }
        let Some(c) = self.channels.get_mut(channel) else {
            return false;
        };
        c.clear();
        c.extend_from_slice(nodes);
        self.table.take();
        true
    }
    pub fn insert(&mut self, channel: usize, point: [u16; 2]) -> Option<usize> {
        let c = self.channels.get_mut(channel)?;
        if c.len() >= Self::LIMIT {
            return None;
        }
        let i = c.binary_search_by_key(&point[0], |p| p[0]).err()?;
        c.insert(i, point);
        self.table.take();
        Some(i)
    }
    pub fn remove(&mut self, channel: usize, index: usize) -> bool {
        let Some(c) = self.channels.get_mut(channel) else {
            return false;
        };
        if c.len() <= 2 || index >= c.len() {
            return false;
        }
        c.remove(index);
        self.table.take();
        true
    }
    pub fn move_point(&mut self, channel: usize, index: usize, point: [u16; 2]) -> bool {
        let Some(c) = self.channels.get_mut(channel) else {
            return false;
        };
        if index >= c.len()
            || index > 0 && c[index - 1][0] >= point[0]
            || c.get(index + 1).is_some_and(|p| p[0] <= point[0])
        {
            return false;
        }
        c[index] = point;
        self.table.take();
        true
    }
    pub fn ramp(&self, channel: usize) -> Option<[u8; 256]> {
        let curve = self.points(channel)?;
        Some(std::array::from_fn(|x| {
            (clip_curve(curve, x as f64 * 257.) / 257.).round() as u8
        }))
    }
    pub fn table(&self) -> &[Rgb; 256] {
        self.table.get_or_init(|| {
            Box::new(std::array::from_fn(|x| {
                std::array::from_fn(|c| {
                    let component = clip_curve(&self.channels[c + 1], x as f64 * 257.);
                    (clip_curve(&self.channels[0], component) / 257.).round() as u8
                })
            }))
        })
    }
}

impl Page {
    pub fn rgb_curves(&self, index: usize) -> Option<&RgbCurves> {
        self.layers.get(index)?.extra.rgb_curves.as_deref()
    }
}

impl Engine {
    pub fn apply_rgb_curves(
        &mut self,
        curves: &RgbCurves,
        lang: Lang,
        opacity: u8,
        edit: bool,
    ) -> bool {
        if !curves.valid()
            || edit && self.doc().current().adjustment != Some(ToneAdjustment::RgbCurves)
        {
            return false;
        }
        self.apply_tone_data(
            ToneAdjustment::RgbCurves,
            lang,
            opacity,
            edit,
            Some(Arc::new(curves.clone())),
        )
    }
}

impl TonePreview {
    pub fn set_rgb_curves(&mut self, curves: &RgbCurves) -> bool {
        if !curves.valid() || self.original_rgb.is_none() {
            return false;
        }
        self.edited_rgb = Some(Arc::new(curves.clone()));
        true
    }
}
