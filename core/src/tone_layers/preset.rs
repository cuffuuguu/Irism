//! Portable, bounded sets of colour parameters only. No pixels, masks,
//! source metadata, IDs or document paths go into a preset.
use super::*;
use std::{
    io::{self, Read},
    path::Path,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TonePreset {
    version: u8,
    pub adjustment: ToneAdjustment,
    pub opacity: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curves: Option<RgbCurves>,
}

impl TonePreset {
    const MAX_BYTES: u64 = 16384;
    pub fn supported(op: ToneAdjustment) -> bool {
        !matches!(
            op,
            ToneAdjustment::ClipGradientMap
                | ToneAdjustment::ClipCurves(..)
                | ToneAdjustment::ClipLevels(..)
        )
    }
    pub fn new(adjustment: ToneAdjustment, opacity: u8, curves: Option<RgbCurves>) -> Option<Self> {
        let result = Self {
            version: 1,
            adjustment,
            opacity,
            curves,
        };
        result.valid().then_some(result)
    }
    pub fn valid(&self) -> bool {
        self.version == 1
            && self.adjustment.valid()
            && Self::supported(self.adjustment)
            && (self.adjustment == ToneAdjustment::RgbCurves) == self.curves.is_some()
            && self.curves.as_ref().is_none_or(RgbCurves::valid)
    }
    pub fn matches(&self, op: ToneAdjustment) -> bool {
        self.valid() && std::mem::discriminant(&self.adjustment) == std::mem::discriminant(&op)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if !self.valid()
            || !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("iristone"))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let bytes = serde_json::to_vec(self).map_err(io::Error::other)?;
        if bytes.len() as u64 > Self::MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        crate::storage::atomic(path, &bytes, false)
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(Self::MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > Self::MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let data: Self = serde_json::from_slice(&bytes).map_err(|_| io::ErrorKind::InvalidData)?;
        if !data.valid() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(data)
    }
}
