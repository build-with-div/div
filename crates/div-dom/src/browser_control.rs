//! What a form control draws under the browser's own style
//! (`StylePreset::BROWSER`), kept beside the control's node for layout and
//! paint.

/// The live state and text of a control the browser draws.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowserControl {
    pub hovered: bool,
    pub active: bool,
    /// Whether its used `color-scheme` is dark.
    pub dark: bool,
    /// Text the control shows that is not its content in the document: a
    /// button's `value`, a drop-down's chosen option, a file field's name.
    pub label: Option<String>,
    /// The texts `label` can become, for a control as wide as the widest.
    pub choices: Vec<String>,
    /// The parts a date or time field shows.
    pub parts: Vec<ControlPart>,
    /// The button at the end of such a field.
    pub picker: Option<ControlPicker>,
    /// The half of a number field's spin button that is pressed: `true` for
    /// the upper one.
    pub spinning: Option<bool>,
    /// The half that the mouse is on. Only macOS shows it.
    pub spin_hovered: Option<bool>,
    /// How many milliseconds ago the moving bar of a progress element without
    /// a value left its start, counted within one round.
    pub moving: Option<u32>,
}

/// How long the bar of a progress element without a value takes to the far
/// end and back, in milliseconds (progress-motion-v1).
pub const PROGRESS_ROUND: u32 = 2500;
/// The bar moves in steps of this many milliseconds.
pub const PROGRESS_STEP: u32 = 125;

/// Where that bar starts, in whole pixels of the `distance` it has to go.
pub fn moving_bar_start(moving: u32, distance: f32) -> f32 {
    let moving = moving % PROGRESS_ROUND;
    let gone = moving.min(PROGRESS_ROUND - moving);
    (gone as f32 * distance / (PROGRESS_ROUND / 2) as f32).floor()
}

/// A part of a date or time field: a number or a name, or the text between.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ControlPart {
    pub text: String,
    /// Whether it can be edited, which gives it a pixel on either side.
    pub editable: bool,
    /// Whether the keyboard edits it now.
    pub current: bool,
}

/// What a date or time field's button shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlPicker {
    Calendar,
    Clock,
}
