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
    #[serde(rename = "irism-clothes-v2")]
    V2 {
        #[serde(
            default,
            deserialize_with = "object",
            skip_serializing_if = "Option::is_none"
        )]
        top: Option<Upper>,
        #[serde(
            default,
            deserialize_with = "object",
            skip_serializing_if = "Option::is_none"
        )]
        bottom: Option<Lower>,
        #[serde(
            default,
            deserialize_with = "object",
            skip_serializing_if = "Option::is_none"
        )]
        fabric: Option<Fabric>,
        #[serde(
            default,
            deserialize_with = "object",
            skip_serializing_if = "Option::is_none"
        )]
        fit: Option<Fit>,
    },
}

// Missing is meaningful. Explicit null, array-shaped objects and duplicate
// fields are errors; do not materialize a Value that loses duplicate keys.
fn object<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Map<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Map<T> {
        type Value = Option<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a clothing parameter object")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, a: A) -> Result<Self::Value, A::Error> {
            T::deserialize(serde::de::value::MapAccessDeserializer::new(a)).map(Some)
        }
    }
    d.deserialize_map(Map(std::marker::PhantomData))
}
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}
macro_rules! patch {
    ($name:ident { $($(#[$attr:meta])* $k:ident: $t:ty),+ }) => {
        #[derive(Default, Serialize, Deserialize, PartialEq)]
        #[serde(deny_unknown_fields)]
        struct $name {
            $($(#[$attr])* #[serde(default, deserialize_with="present", skip_serializing_if="Option::is_none")]
            $k: Option<$t>,)+
        }
    };
}
patch!(Upper {
    kind: GarmentKind,
    #[serde(rename = "sailor")]
    legacy_collar: bool,
    neckline: f64,
    shoulder: f64,
    sleeve_length: f64,
    sleeve_width: f64,
    cuff: f64,
    top_length: f64,
    hem: f64
});
patch!(Lower {
    kind: Bottom,
    pleats: u8,
    lower_length: f64,
    flare: f64,
    leg_width: f64
});
patch!(Fit {
    looseness: f64,
    length: f64,
    waist: f64
});
patch!(Fabric {
    thickness: f64,
    stiffness: f64,
    wind: f64
});

fn invalid(reason: &'static str) -> serde_json::Error {
    serde::de::Error::custom(reason)
}
fn number(field: &mut f32, value: Option<f64>, low: f64) -> Result<(), serde_json::Error> {
    if let Some(n) = value {
        if !(low..=1.).contains(&n) {
            return Err(invalid("clothing measurement out of range"));
        }
        *field = n as f32;
    }
    Ok(())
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
        let Preset::V1 { garment } = serde_json::from_str(json.trim_start_matches('\u{feff}'))?
        else {
            return Err(invalid("use wear_json for partial clothing presets"));
        };
        if !garment.valid() {
            return Err(serde::de::Error::custom("invalid clothes"));
        }
        Ok(garment)
    }

    /// Apply a v1 replacement or a v2 patch to a copy of this actor's outfit.
    pub fn wear_json(&self, json: &str) -> Result<Self, serde_json::Error> {
        use GarmentKind::*;
        if json.len() > 64 * 1024 {
            return Err(invalid("clothes preset too large"));
        }
        let preset: Preset = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
        let Preset::V2 {
            top,
            bottom,
            fabric,
            fit,
        } = preset
        else {
            let Preset::V1 { garment } = preset else {
                unreachable!()
            };
            return garment
                .valid()
                .then_some(garment)
                .ok_or_else(|| invalid("invalid clothes"));
        };
        if top.is_none() && bottom.is_none() && fabric.is_none() && fit.is_none()
            || top.as_ref() == Some(&Upper::default())
            || bottom.as_ref() == Some(&Lower::default())
            || fabric.as_ref() == Some(&Fabric::default())
            || fit.as_ref() == Some(&Fit::default())
        {
            return Err(invalid("empty clothing patch"));
        }
        let t = top.unwrap_or_default();
        let b = bottom.unwrap_or_default();
        let f = fabric.unwrap_or_default();
        let fit = fit.unwrap_or_default();
        let mut g = *self;
        let (upper, lower, cape) = g.pieces();
        // A v2 patch could contain only the former collar switch. Keep
        // interpreting that legacy form as a regular long-sleeved shirt.
        if t.legacy_collar == Some(true) && t.kind.is_some_and(|k| k != LongSleeve) {
            return Err(invalid("clothing detail incompatible with garment"));
        }
        let top_kind = t
            .kind
            .or((t.legacy_collar == Some(true)).then_some(LongSleeve));
        let mut upper = top_kind.unwrap_or(if cape { Cape } else { upper });
        let mut lower = b.kind.unwrap_or(lower);
        if matches!(upper, Skirt | Trousers) {
            return Err(invalid("invalid top kind"));
        }
        if matches!(upper, ShortDress | LongDress | Cape) && lower != Bottom::Off {
            match (top_kind, b.kind) {
                (Some(_), Some(_)) => return Err(invalid("a one-piece cannot have a bottom")),
                (Some(_), None) => lower = Bottom::Off,
                _ => upper = Off,
            }
        }
        // The UI's with_clothes supplies a default hem when switching cuts.
        // A patch must preserve the artist's exact measurements instead.
        let length = g.cut.lower_length;
        g = g.with_clothes(upper, lower, false);
        g.cut.lower_length = length;
        g.pleats = b
            .pleats
            .unwrap_or(if lower == Bottom::Skirt { g.pleats } else { 0 });
        if g.pleats != 0 && lower != Bottom::Skirt {
            return Err(invalid("clothing detail incompatible with garment"));
        }
        number(&mut g.cut.neckline, t.neckline, -1.)?;
        number(&mut g.cut.shoulder, t.shoulder, -1.)?;
        number(&mut g.cut.sleeve_length, t.sleeve_length, -1.)?;
        number(&mut g.cut.sleeve_width, t.sleeve_width, -1.)?;
        number(&mut g.cut.cuff, t.cuff, -1.)?;
        number(&mut g.cut.top_length, t.top_length, -1.)?;
        number(&mut g.cut.hem, t.hem, -1.)?;
        number(&mut g.cut.lower_length, b.lower_length, -1.)?;
        number(&mut g.cut.flare, b.flare, -1.)?;
        number(&mut g.cut.leg_width, b.leg_width, -1.)?;
        number(&mut g.cut.waist, fit.waist, -1.)?;
        number(&mut g.looseness, fit.looseness, 0.)?;
        number(&mut g.length, fit.length, 0.)?;
        number(&mut g.stiffness, f.stiffness, 0.)?;
        number(&mut g.thickness, f.thickness, 0.)?;
        number(&mut g.wind, f.wind, -1.)?;
        g.valid()
            .then_some(g)
            .ok_or_else(|| invalid("invalid clothes"))
    }

    /// Export only the requested controls. Shared sizing travels with outfits.
    pub fn export_json(&self, slot: &str) -> Result<String, serde_json::Error> {
        if !self.valid() || !matches!(slot, "outfit" | "top" | "bottom" | "fabric") {
            return Err(invalid("invalid clothing or slot"));
        }
        let (upper, lower, cape) = self.pieces();
        let all = slot == "outfit";
        let c = self.cut;
        serde_json::to_string_pretty(&Preset::V2 {
            top: (all || slot == "top").then_some(Upper {
                kind: Some(if cape { GarmentKind::Cape } else { upper }),
                legacy_collar: None,
                neckline: Some(c.neckline.into()),
                shoulder: Some(c.shoulder.into()),
                sleeve_length: Some(c.sleeve_length.into()),
                sleeve_width: Some(c.sleeve_width.into()),
                cuff: Some(c.cuff.into()),
                top_length: Some(c.top_length.into()),
                hem: Some(c.hem.into()),
            }),
            bottom: (all || slot == "bottom").then_some(Lower {
                kind: Some(lower),
                pleats: Some(if lower == Bottom::Skirt {
                    self.pleats
                } else {
                    0
                }),
                lower_length: Some(c.lower_length.into()),
                flare: Some(c.flare.into()),
                leg_width: Some(c.leg_width.into()),
            }),
            fabric: (all || slot == "fabric").then_some(Fabric {
                thickness: Some(self.thickness.into()),
                stiffness: Some(self.stiffness.into()),
                wind: Some(self.wind.into()),
            }),
            fit: all.then_some(Fit {
                waist: Some(c.waist.into()),
                looseness: Some(self.looseness.into()),
                length: Some(self.length.into()),
            }),
        })
    }
}
