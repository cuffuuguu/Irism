use crate::{Convert, Intent, Rgb, Snapshot};
use std::{
    cell::RefCell,
    io,
    sync::{Arc, Weak},
};

struct Transforms {
    display: Convert,
    working: Convert,
}

#[derive(Clone, Default)]
enum Codec {
    #[default]
    Srgb,
    Profile(Arc<Transforms>),
    Unavailable,
}

/// Bridge between a document's RGB profile and the unproofed sRGB wheel.
/// The CMYK proof and the current preview mode never alter the paint colour.
#[derive(Clone, Default)]
pub struct ColourSpace {
    profile: Weak<Vec<u8>>,
    intent: Intent,
    codec: Codec,
}

impl ColourSpace {
    /// Avoid rebuilding an ICC transform for every pen event. Only immutable
    /// profile identity and intent matter here, not the document revision.
    pub fn new(doc: &Snapshot) -> Self {
        let intent = doc.settings.intent;
        if doc.rgb_profile.is_empty() {
            return Self {
                intent,
                ..Self::default()
            };
        }
        thread_local! {
            static LAST: RefCell<ColourSpace> = RefCell::new(ColourSpace::default());
        }
        LAST.with(|cached| {
            if cached.borrow().matches(doc) {
                return cached.borrow().clone();
            }
            let data = doc.rgb_profile.as_slice();
            let make = || -> io::Result<Transforms> {
                Ok(Transforms {
                    display: Convert::new(data, false, &[], false, intent)?,
                    working: Convert::new(&[], false, data, false, intent)?,
                })
            };
            let codec = match make() {
                Ok(pair) => Codec::Profile(Arc::new(pair)),
                Err(_) => Codec::Unavailable,
            };
            let space = Self {
                profile: Arc::downgrade(&doc.rgb_profile),
                intent,
                codec,
            };
            cached.replace(space.clone());
            space
        })
    }

    pub fn matches(&self, doc: &Snapshot) -> bool {
        self.intent == doc.settings.intent
            && if doc.rgb_profile.is_empty() {
                self.is_srgb()
            } else {
                Weak::ptr_eq(&self.profile, &Arc::downgrade(&doc.rgb_profile))
            }
    }

    /// False if either ICC direction could not be constructed. In that case
    /// callers should disable display-space picking, keeping the source intact.
    pub fn is_supported(&self) -> bool {
        !matches!(self.codec, Codec::Unavailable)
    }

    /// True for the implicit sRGB space, where both directions are identities.
    pub fn is_srgb(&self) -> bool {
        matches!(self.codec, Codec::Srgb)
    }

    pub fn try_to_display(&self, rgb: Rgb) -> Option<Rgb> {
        match &self.codec {
            Codec::Srgb => Some(rgb),
            Codec::Profile(op) => op.display.rgb(rgb),
            Codec::Unavailable => None,
        }
    }

    pub fn try_to_working(&self, rgb: Rgb) -> Option<Rgb> {
        match &self.codec {
            Codec::Srgb => Some(rgb),
            Codec::Profile(op) => op.working.rgb(rgb),
            Codec::Unavailable => None,
        }
    }

    /// Returns the original channels on failure. For a fallible conversion
    /// check try_to_display when constructing the UI.
    pub fn to_display(&self, rgb: Rgb) -> Rgb {
        self.try_to_display(rgb).unwrap_or(rgb)
    }

    /// Input here is a selection from the sRGB preview, so colours outside
    /// the preview gamut cannot round trip via this path.
    pub fn to_working(&self, rgb: Rgb) -> Rgb {
        self.try_to_working(rgb).unwrap_or(rgb)
    }

    /// Batch conversion for an RGBA analysis grid. Alpha is preserved.
    pub fn paint_display(&self, pixels: &mut [u8]) -> io::Result<()> {
        if !pixels.len().is_multiple_of(4) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected RGBA pixels",
            ));
        }
        match &self.codec {
            Codec::Srgb => Ok(()),
            Codec::Profile(op) => op.display.rgba(pixels),
            Codec::Unavailable => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Cannot convert between the document profile and the sRGB wheel",
            )),
        }
    }
}
