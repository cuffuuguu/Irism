//! Dress a rig from independent, dimensionless pattern measurements.
//! Presets contain no pose, measurements of the person, or scene data.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bottom {
    #[default]
    Off,
    Skirt,
    Trousers,
}

macro_rules! offsets {
    ($($i:literal => $name:ident),+ $(,)?) => {
        #[derive(Clone,Copy,Debug,Default,PartialEq,Serialize,Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct GarmentCut {
            $(pub $name:f32,)+
        }
        impl GarmentCut {
            pub const LEN:usize=[$($i),+].len();
            pub fn valid(&self) -> bool {
                (0..Self::LEN).all(|i|(-1.0..=1.0).contains(&self[i]))
            }
        }
        impl std::ops::Index<usize> for GarmentCut {
            type Output=f32;
            fn index(&self,index:usize)->&Self::Output{
                match index { $($i=>&self.$name,)+ _=>panic!("unknown pattern control {index}") }
            }
        }
        impl std::ops::IndexMut<usize> for GarmentCut {
            fn index_mut(&mut self,index:usize)->&mut Self::Output{
                match index { $($i=>&mut self.$name,)+ _=>panic!("unknown pattern control {index}") }
            }
        }
    };
}
offsets! {
    0=>neckline, 1=>shoulder, 2=>sleeve_length, 3=>sleeve_width, 4=>cuff,
    5=>waist, 6=>top_length, 7=>hem, 8=>lower_length, 9=>flare, 10=>leg_width,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "format", deny_unknown_fields)]
enum Preset {
    #[serde(rename = "irism-clothes-v1")]
    V1 { garment: Garment },
}
impl Garment {
    /// The main cut stays in the original field so M3 studies saved before
    /// separates retain their garments. A second pattern is only stored for
    /// a shirt paired with a bottom.
    pub fn pieces(self) -> (GarmentKind, Bottom, bool) {
        use GarmentKind::*;
        match self.kind {
            Off => (Off, Bottom::Off, false),
            ShortSleeve | LongSleeve => (self.kind, self.bottom, false),
            Skirt => (Off, Bottom::Skirt, false),
            Trousers => (Off, Bottom::Trousers, false),
            Cape => (Off, Bottom::Off, true),
            ShortDress | LongDress => (self.kind, Bottom::Off, false),
        }
    }
    pub fn short_bottom(self) -> bool {
        self.pieces().1 != Bottom::Off && self.cut.lower_length < -0.45
    }
    /// Replace either item, preserving all measurements of the unchanged one.
    /// A newly chosen lower silhouette starts at the requested length.
    #[must_use]
    pub fn with_clothes(mut self, top: GarmentKind, bottom: Bottom, short: bool) -> Self {
        use GarmentKind::*;
        let (_, old_bottom, _) = self.pieces();
        if bottom != Bottom::Off && (old_bottom != bottom || self.short_bottom() != short) {
            self.cut.lower_length = if short { -0.86 } else { 0. };
        }
        self.bottom = Bottom::Off;
        self.kind = match top {
            Off => match bottom {
                Bottom::Off => Off,
                Bottom::Skirt => Skirt,
                Bottom::Trousers => Trousers,
            },
            ShortSleeve | LongSleeve => {
                self.bottom = bottom;
                top
            }
            _ => top,
        };
        self
    }
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        if !self.valid() {
            return Err(serde::ser::Error::custom("invalid clothes"));
        }
        serde_json::to_string_pretty(&Preset::V1 { garment: *self })
    }
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        if json.len() > 64 * 1024 {
            return Err(serde::de::Error::custom("clothes preset too large"));
        }
        let Preset::V1 { garment } = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
        if !garment.valid() {
            return Err(serde::de::Error::custom("invalid clothes"));
        }
        Ok(garment)
    }
}
