use super::*;
mod blocks;
pub use blocks::ValueBlocks;

/// Input is display sRGB, including the output of the scene renderer.
/// Match the canvas greyscale preview before choosing any band.
fn luma(pixel: &[u8; 4]) -> u8 {
    crate::grey([pixel[0], pixel[1], pixel[2]])
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValueMode {
    #[default]
    Color,
    Gray,
    Two,
    Three,
    Five,
}

impl ValueMode {
    pub const ALL: [Self; 5] = [Self::Color, Self::Gray, Self::Two, Self::Three, Self::Five];

    pub fn name(self, l: Lang) -> &'static str {
        match self {
            Self::Color => l.text("色彩", "カラー", "Color"),
            Self::Gray => l.text("灰階", "グレースケール", "Grayscale"),
            Self::Two => l.text("二分", "2階調", "2 values"),
            Self::Three => l.text("三階", "3階調", "3 values"),
            Self::Five => l.text("五階", "5階調", "5 values"),
        }
    }

    /// Convert a cached sRGB image without rebuilding geometry. Keep the
    /// default partitions and palette identical to the value studies.
    pub fn apply(self, rgba: &mut [u8]) {
        match self {
            Self::Color => (),
            Self::Gray => {
                for pixel in rgba.as_chunks_mut::<4>().0 {
                    if pixel[3] != 0 {
                        let y = luma(pixel);
                        pixel[..3].fill(y);
                    }
                }
            }
            Self::Two => ValueBlocks::new(2).apply(rgba),
            Self::Three => ValueBlocks::new(3).apply(rgba),
            Self::Five => ValueBlocks::new(5).apply(rgba),
        }
    }
}

/// Alpha-weighted area fractions and mean luma, all in [0, 1]. Compute on
/// the original color image so changing the number of bands keeps the reading.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ValueStats {
    pub dark: f32,
    pub mid: f32,
    pub light: f32,
    pub mean: f32,
}
impl ValueStats {
    pub fn from_rgba(rgba: &[u8]) -> Self {
        let map = ValueBlocks::new(3);
        let mut bins = [0u64; 3];
        let mut weighted = 0u64;
        for pixel in rgba.as_chunks::<4>().0 {
            let y = luma(pixel);
            let weight = u64::from(pixel[3]);
            bins[map.index_of_grey(y)] += weight;
            weighted += u64::from(y) * weight;
        }
        let weight = bins.iter().sum::<u64>().max(1) as f64;
        let [dark, mid, light] = bins.map(|w| (w as f64 / weight) as f32);
        Self {
            dark,
            mid,
            light,
            mean: (weighted as f64 / (weight * 255.)) as f32,
        }
    }
}
