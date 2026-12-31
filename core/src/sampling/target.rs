use super::*;

/// Which closed cells the two hole-filling tools may change. Never infer
/// the artist's wish to replace white paint from an RGB tolerance value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClosedTarget {
    #[default]
    Transparent,
    White,
    TransparentOrWhite,
    Color(Rgb),
}

impl ClosedTarget {
    pub(super) fn matches(self, [r, g, b, a]: Rgba, tolerance: u8) -> bool {
        match self {
            Self::Transparent => a == 0,
            Self::TransparentOrWhite => a == 0 || Self::White.matches([r, g, b, a], tolerance),
            Self::White => a == 255 && r.min(g).min(b) >= 255 - tolerance.min(32),
            Self::Color(rgb) => {
                a == 255
                    && ([r, g, b] != [255; 3] || rgb == [255; 3])
                    && [r, g, b]
                        .into_iter()
                        .zip(rgb)
                        .all(|(a, b)| a.abs_diff(b) <= tolerance)
            }
        }
    }

    pub(super) fn writable(self, c: Rgba, tolerance: u8) -> bool {
        c[3] == 0 || self.matches(c, tolerance)
    }

    pub fn title(self, l: Lang) -> &'static str {
        let words = match self {
            Self::Transparent => ["僅透明", "仅透明", "透明のみ", "Clear", "투명만"],
            Self::White => ["僅白色", "仅白色", "白のみ", "White", "흰색만"],
            Self::TransparentOrWhite => ["透明與白", "透明和白", "透明と白", "Both", "둘 다"],
            Self::Color(_) => ["指定色", "指定色", "指定色", "Color", "지정색"],
        };
        words[match l {
            Lang::Zh => 0,
            Lang::ZhHans => 1,
            Lang::Ja => 2,
            Lang::En => 3,
            Lang::Ko => 4,
        }]
    }
}
