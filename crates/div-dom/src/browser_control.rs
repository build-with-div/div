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
}
