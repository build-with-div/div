//! Types of everyday properties without a renderer type of their own:
//! individual transforms, compositing, and the user-interface properties.

use div_geometry::Length;

/// An enum with one CSS keyword per variant. The first variant is the initial
/// value.
macro_rules! keywords {
    ($(#[$doc:meta])* $name:ident { $($(#[$variant_doc:meta])* $variant:ident $css:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[cfg_attr(
            feature = "constructor-tokens",
            derive(crate::constructor_tokens::ConstructorTokens)
        )]
        pub enum $name {
            $($(#[$variant_doc])* $variant),+
        }

        impl $name {
            /// Every value.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The value of a CSS keyword, in any case.
            pub fn from_css(text: &str) -> Option<Self> {
                $(if text.eq_ignore_ascii_case($css) {
                    return Some(Self::$variant);
                })+
                None
            }

            /// The value's CSS keyword.
            pub fn css_name(self) -> &'static str {
                match self {
                    $(Self::$variant => $css),+
                }
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::ALL[0]
            }
        }
    };
}

/// The computed value of `translate`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct Translate {
    /// To the right; a percentage is of the border box's width.
    pub x: Length,
    /// Down; a percentage is of the border box's height.
    pub y: Length,
    /// Towards the viewer, in pixels.
    pub z: f32,
}

/// The computed value of `rotate`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct Rotate {
    /// The axis; `[0, 0, 1]` turns in the page's plane.
    pub axis: [f32; 3],
    /// Clockwise.
    pub degrees: f32,
}

/// The computed value of `scale`: a factor for each axis.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct Scale(pub [f32; 3]);

keywords! {
    /// `mix-blend-mode` (Compositing and Blending 1).
    BlendMode {
        /// The element covers its backdrop.
        Normal "normal",
        /// `multiply`
        Multiply "multiply",
        /// `screen`
        Screen "screen",
        /// `overlay`
        Overlay "overlay",
        /// `darken`
        Darken "darken",
        /// `lighten`
        Lighten "lighten",
        /// `color-dodge`
        ColorDodge "color-dodge",
        /// `color-burn`
        ColorBurn "color-burn",
        /// `hard-light`
        HardLight "hard-light",
        /// `soft-light`
        SoftLight "soft-light",
        /// `difference`
        Difference "difference",
        /// `exclusion`
        Exclusion "exclusion",
        /// `hue`
        Hue "hue",
        /// `saturation`
        Saturation "saturation",
        /// `color`
        Color "color",
        /// `luminosity`
        Luminosity "luminosity",
        /// `plus-lighter`
        PlusLighter "plus-lighter",
    }
}

keywords! {
    /// `isolation`.
    Isolation {
        /// No stacking context of its own.
        Auto "auto",
        /// The element is a stacking context.
        Isolate "isolate",
    }
}

keywords! {
    /// `user-select`.
    UserSelect {
        /// As the parent, or selectable.
        Auto "auto",
        /// The text cannot be selected.
        None "none",
        /// The text can be selected.
        Text "text",
        /// The whole element is selected at once.
        All "all",
    }
}

keywords! {
    /// `image-rendering`.
    ImageRendering {
        /// Smooth scaling.
        Auto "auto",
        /// Nearest-neighbour scaling.
        Pixelated "pixelated",
        /// Contrast and edges stay.
        OptimizeContrast "-webkit-optimize-contrast",
    }
}

keywords! {
    /// `scroll-behavior`.
    ScrollBehavior {
        /// Scrolls jump.
        Auto "auto",
        /// Scrolls that code starts are animated.
        Smooth "smooth",
    }
}

keywords! {
    /// `overscroll-behavior-x` and `-y`.
    OverscrollBehavior {
        /// A scroll goes on in the parent.
        Auto "auto",
        /// A scroll stays in the element.
        Contain "contain",
        /// As `contain`, without an overscroll effect.
        None "none",
    }
}

keywords! {
    /// `appearance`. Every value but `none` leaves a control as it is.
    Appearance {
        /// No native look for other elements.
        None "none",
        /// The control's own look.
        Auto "auto",
        /// As `auto`.
        Button "button",
        /// As `auto`.
        Checkbox "checkbox",
        /// As `auto`.
        Listbox "listbox",
        /// As `auto`.
        Menulist "menulist",
        /// As `auto`.
        MenulistButton "menulist-button",
        /// As `auto`.
        Meter "meter",
        /// As `auto`.
        ProgressBar "progress-bar",
        /// As `auto`.
        Radio "radio",
        /// As `auto`.
        Searchfield "searchfield",
        /// As `auto`.
        Textarea "textarea",
        /// As `auto`.
        Textfield "textfield",
    }
}

/// `touch-action`: what a finger on the element may do by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct TouchAction {
    /// Scrolling along the x axis: to the left, to the right.
    pub pan_x: (bool, bool),
    /// Scrolling along the y axis: up, down.
    pub pan_y: (bool, bool),
    /// Zooming with two fingers.
    pub pinch_zoom: bool,
    /// Zooming with a double tap.
    pub double_tap_zoom: bool,
}

impl Default for TouchAction {
    fn default() -> Self {
        Self {
            pan_x: (true, true),
            pan_y: (true, true),
            pinch_zoom: true,
            double_tap_zoom: true,
        }
    }
}

impl TouchAction {
    /// `auto | none | manipulation | [ [ pan-x | pan-left | pan-right ] ||
    /// [ pan-y | pan-up | pan-down ] || pinch-zoom ]`
    pub fn from_css(text: &str) -> Option<Self> {
        let none = Self {
            pan_x: (false, false),
            pan_y: (false, false),
            pinch_zoom: false,
            double_tap_zoom: false,
        };
        match text.to_ascii_lowercase().as_str() {
            "auto" => return Some(Self::default()),
            "none" => return Some(none),
            "manipulation" => {
                return Some(Self {
                    double_tap_zoom: false,
                    ..Self::default()
                })
            }
            _ => {}
        }
        let mut result = none;
        for word in text.split_ascii_whitespace() {
            let no_x = result.pan_x == (false, false);
            let no_y = result.pan_y == (false, false);
            match word.to_ascii_lowercase().as_str() {
                "pan-x" if no_x => result.pan_x = (true, true),
                "pan-left" if no_x => result.pan_x = (true, false),
                "pan-right" if no_x => result.pan_x = (false, true),
                "pan-y" if no_y => result.pan_y = (true, true),
                "pan-up" if no_y => result.pan_y = (true, false),
                "pan-down" if no_y => result.pan_y = (false, true),
                "pinch-zoom" if !result.pinch_zoom => result.pinch_zoom = true,
                _ => return None,
            }
        }
        (result != none).then_some(result)
    }
}

/// `color-scheme`: the schemes an element is made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct ColorScheme {
    /// The element has a light look. `normal` names neither.
    pub light: bool,
    /// The element has a dark look.
    pub dark: bool,
    /// The user's settings may not override the scheme.
    pub only: bool,
}

impl ColorScheme {
    /// `normal | [ light | dark | <custom-ident> ]+ && only?`
    pub fn from_css(text: &str) -> Option<Self> {
        if text.eq_ignore_ascii_case("normal") {
            return Some(Self::default());
        }
        let words: Vec<_> = text.split_ascii_whitespace().collect();
        let only = |word: &&str| word.eq_ignore_ascii_case("only");
        let ends = words.first().is_some_and(only) || words.last().is_some_and(only);
        let count = words.iter().filter(|word| only(word)).count();
        if count > 1 || count == 1 && !ends || words.len() == count {
            return None;
        }
        let has = |name: &str| words.iter().any(|word| word.eq_ignore_ascii_case(name));
        let valid = words.iter().all(|word| {
            !word.eq_ignore_ascii_case("normal")
                && word
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii())
        });
        valid.then(|| Self {
            light: has("light"),
            dark: has("dark"),
            only: count == 1,
        })
    }

    /// Whether the element is drawn dark, for a user who prefers dark or not.
    pub fn is_dark(self, prefers_dark: bool) -> bool {
        self.dark && (prefers_dark || !self.light)
    }
}

keywords! {
    /// How a mask layer joins the layers below it (CSS Masking 1, section
    /// 7.8).
    MaskComposite {
        /// Over them.
        Add "add",
        /// Where they are not.
        Subtract "subtract",
        /// Where they are too.
        Intersect "intersect",
        /// Where only one of the two is.
        Exclude "exclude",
    }
}

keywords! {
    /// Whether children of an element share its 3D space.
    TransformStyle {
        /// They are drawn into the element's plane.
        Flat "flat",
        /// They keep their depth.
        Preserve3d "preserve-3d",
    }
}

keywords! {
    /// The box `transform-origin` and percentages of `transform` are of.
    TransformBox {
        /// The nearest SVG viewport, or a CSS box's border box.
        ViewBox "view-box",
        /// The object's bounding box, or a CSS box's content box.
        FillBox "fill-box",
        /// The border box, or an SVG object's stroke bounding box.
        BorderBox "border-box",
        /// The content box, or an SVG object's bounding box.
        ContentBox "content-box",
        /// The stroke bounding box, or a CSS box's border box.
        StrokeBox "stroke-box",
    }
}

keywords! {
    /// Whether an element turned away from the viewer is seen.
    BackfaceVisibility {
        /// It is, from behind.
        Visible "visible",
        /// It is not.
        Hidden "hidden",
    }
}

keywords! {
    /// Whether a text control fits its content.
    FieldSizing {
        /// It has the size its attributes say.
        Fixed "fixed",
        /// It is as large as what it holds.
        Content "content",
    }
}

keywords! {
    /// Whether an element's colours give way to the user's own.
    ForcedColorAdjust {
        /// They do.
        Auto "auto",
        /// They stay.
        None "none",
        /// They stay, and the text colour is the parent's.
        PreserveParentColor "preserve-parent-color",
    }
}

keywords! {
    /// Whether colours may change to save ink.
    PrintColorAdjust {
        /// They may.
        Economy "economy",
        /// They stay.
        Exact "exact",
    }
}
