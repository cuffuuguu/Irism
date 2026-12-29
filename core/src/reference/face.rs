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

#[cfg(test)]
mod tests {
    use super::*;

    fn sculpted() -> FaceShape {
        let mut result = FaceShape::default();
        for i in 0..FaceShape::LEN {
            result[i] = (i as f32 - 8.) / 8.;
        }
        result.brow = 1.;
        result
    }

    #[test]
    fn every_slider_roundtrips_and_invalid_presets_are_rejected() {
        let f = sculpted();
        assert_eq!(FaceShape::LEN, 16);
        assert_eq!(f.width, -1.);
        assert_eq!(f.eye_open, 0.);
        assert_eq!(f.brow, 1.);
        let text = f.to_json().unwrap();
        assert_eq!(FaceShape::from_json(&text).unwrap(), f);
        let mut data = serde_json::from_str::<serde_json::Value>(&text).unwrap();
        assert_eq!(data["face"].as_object().unwrap().len(), 16);
        assert!(FaceShape::from_json(&text.replace("irism-face-v1", "irism-face-v2")).is_err());
        data["face"]["eye_open"] = 1.01.into();
        assert!(FaceShape::from_json(&data.to_string()).is_err());
        data["face"].as_object_mut().unwrap().remove("eye_open");
        assert!(FaceShape::from_json(&data.to_string()).is_err());
        for i in 0..FaceShape::LEN {
            for bad in [f32::NAN, f32::NEG_INFINITY, -1.01, 1.01] {
                let mut invalid = f;
                invalid[i] = bad;
                assert!(!invalid.valid());
                assert!(invalid.to_json().is_err());
                let mut scene = Scene::default();
                assert!(!scene.apply(SceneEdit::Face(0, invalid)));
                assert_eq!(scene.figures[0].face, FaceShape::default());
            }
        }
    }

    #[test]
    fn edit_respects_locks_and_survives_pose_body_style_clothing_and_light() {
        let mut scene = Scene::default();
        assert!(scene.apply(SceneEdit::AddFigure));
        let first = scene.figures[0].clone();
        let face = sculpted();
        scene.locks.pose = true;
        assert!(!scene.apply(SceneEdit::Face(1, face)));
        scene.locks.pose = false;
        assert!(!scene.apply(SceneEdit::Face(2, face)));
        assert!(scene.apply(SceneEdit::Face(1, face)));
        assert!(!scene.apply(SceneEdit::Face(1, face)));
        for edit in [
            SceneEdit::Pose(1, Pose::Sit),
            SceneEdit::Arms(1, Gesture3::Read),
            SceneEdit::Body(1, BodyShape::MALE),
            SceneEdit::Style(1, ModelStyle::Anime),
            SceneEdit::SimpleFace(1, true),
            SceneEdit::Garment(
                1,
                Garment {
                    kind: GarmentKind::LongSleeve,
                    ..Default::default()
                },
            ),
            SceneEdit::Light(Light {
                power: 2.,
                ..Default::default()
            }),
            SceneEdit::SimpleFace(1, false),
        ] {
            assert!(scene.apply(edit), "{edit:?}");
            assert_eq!(scene.figures[1].face, face);
            assert_eq!(scene.figures[0], first);
        }
        let text = serde_json::to_string(&scene).unwrap();
        assert_eq!(serde_json::from_str::<Scene>(&text).unwrap(), scene);
        let mut old = serde_json::to_value(&scene.figures[1]).unwrap();
        old.as_object_mut().unwrap().remove("face");
        let restored: Figure = serde_json::from_value(old).unwrap();
        assert_eq!(restored.face, FaceShape::default());
        assert!(scene.apply(SceneEdit::Face(1, FaceShape::default())));
        assert_eq!(scene.figures[1], restored);
    }
}
