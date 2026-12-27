//! Which way round a gradient turns between two hues (CSS Color 4,
//! section 12.4).

/// A colour space with a hue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum PolarColorSpace {
    Hsl,
    Hwb,
    Lch,
    Oklch,
}

/// The ways other than the shorter one, which every polar space takes unless
/// told otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum HueDirection {
    Longer,
    Increasing,
    Decreasing,
}

impl PolarColorSpace {
    pub(crate) fn of(space: crate::GradientColorSpace) -> Option<Self> {
        use crate::GradientColorSpace as Space;
        match space {
            Space::Hsl => Some(Self::Hsl),
            Space::Hwb => Some(Self::Hwb),
            Space::Lch => Some(Self::Lch),
            Space::Oklch => Some(Self::Oklch),
            _ => None,
        }
    }
}
