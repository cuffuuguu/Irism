use super::*;
mod blocks;
pub use blocks::ValueBlocks;

/// Display-referred Rec. 709 luma. Integer weights sum to 10,000 so already
/// neutral samples remain unchanged, including at a value-band boundary.
fn luma(pixel: &[u8; 4]) -> u32 {
    (2126 * u32::from(pixel[0]) + 7152 * u32::from(pixel[1]) + 722 * u32::from(pixel[2]) + 5000)
        / 10000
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

    /// Convert a cached color image without rebuilding geometry. Bands cover
    /// equal intervals of 8-bit luma. Preserve alpha and incomplete pixels.
    pub fn apply(self, rgba: &mut [u8]) {
        let count = match self {
            Self::Color => return,
            Self::Gray => 256,
            Self::Two => 2,
            Self::Three => 3,
            Self::Five => 5,
        };
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let index = luma(pixel) * count / 256;
            let gray = (index * 255 + (count - 1) / 2) / (count - 1);
            pixel[..3].fill(gray as u8);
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
        let mut bins = [0u64; 3];
        let mut weighted = 0u64;
        for pixel in rgba.as_chunks::<4>().0 {
            let y = luma(pixel);
            let weight = u64::from(pixel[3]);
            bins[(y * 3 / 256) as usize] += weight;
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
