//! Styled tags, props and state for use alongside `div::prelude::*`.
//!
//! ```
//! use div::prelude::*;
//! use div_components::prelude::*;
//!
//! fn profile() -> ViewNode {
//!     let state = DialogState::new(DialogOptions::default());
//!     view! {
//!         <Dialog state={state}>
//!             <DialogTrigger>"Open"</DialogTrigger>
//!             <DialogContent><DialogTitle>"Profile"</DialogTitle></DialogContent>
//!         </Dialog>
//!     }
//! }
//! ```

// Keep primitive helpers such as keys::Key out of the framework's namespace.
pub use crate::primitives::{
    AccordionItemState, AccordionOptions, AccordionState, AccordionType, ActivationMode,
    CheckboxOptions, CheckboxState, CheckedState, CollapsibleOptions, CollapsibleState,
    ComboboxOptions, ComboboxState, CommandOptions, CommandState, DialogOptions, DialogState,
    HoverCardOptions, HoverCardState, MenuOptions, MenuState, MenubarState, PopoverOptions,
    PopoverState, ProgressOptions, ProgressState, ProgressStatus, RadioGroupOptions,
    RadioGroupState, SelectOptions, SelectState, SliderOptions, SliderState, SwitchOptions,
    SwitchState, TabsOptions, TabsState, ToggleGroupOptions, ToggleGroupState, ToggleOptions,
    ToggleState, TooltipOptions, TooltipState,
};
pub use crate::*;
