//! Manual facial proportions. Store by name in documents, and provide a
//! stable slider order for the editor. All offsets are signed, not metres.
use super::*;

mod offset {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &f32, s: S) -> Result<S::Ok, S::Error> {
        if !(-1.0..=1.0).contains(v) {
            return Err(serde::ser::Error::custom("face offset outside [-1,1]"));
        }
        s.serialize_f32(*v)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
        let v = f32::deserialize(d)?;
        if !(-1.0..=1.0).contains(&v) {
            return Err(serde::de::Error::custom("face offset outside [-1,1]"));
        }
        Ok(v)
    }
}

macro_rules! controls {
    ($($index:literal => $name:ident),+ $(,)?) => {
        #[derive(Clone,Copy,Debug,Default,PartialEq,Serialize,Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct FaceShape {
            $(#[serde(with="offset")] pub $name:f32,)+
        }
        impl FaceShape {
            pub const LEN:usize=[$($index),+].len();
        }
        impl std::ops::Index<usize> for FaceShape {
            type Output=f32;
            fn index(&self,index:usize)->&Self::Output{
                match index {
                    $($index=>&self.$name,)+
                    _=>panic!("face control index {index} out of bounds")
                }
            }
        }
        impl std::ops::IndexMut<usize> for FaceShape {
            fn index_mut(&mut self,index:usize)->&mut Self::Output{
                match index {
                    $($index=>&mut self.$name,)+
                    _=>panic!("face control index {index} out of bounds")
                }
            }
        }
    };
}
controls! {
    0=>width, 1=>length, 2=>cheek, 3=>jaw, 4=>chin,
    5=>eye_y, 6=>eye_spacing, 7=>eye_width, 8=>eye_open, 9=>eye_tilt,
    10=>nose_height, 11=>nose_width, 12=>mouth_width, 13=>mouth_y, 14=>nose_y, 15=>brow,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "format", deny_unknown_fields)]
enum Preset {
    #[serde(rename = "irism-face-v1")]
    V1 { face: FaceShape },
}

impl FaceShape {
    pub fn valid(&self) -> bool {
        (0..Self::LEN).all(|i| (-1.0..=1.0).contains(&self[i]))
    }
    /// Export only the facial controls, so loading on a different character
    /// preserves the destination's style, build and pose.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&Preset::V1 { face: *self })
    }
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let Preset::V1 { face } = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
        Ok(face)
    }
}
