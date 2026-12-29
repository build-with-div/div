//! Radix-like behaviors for the components: state, keyboard, focus and the
//! DOM contract (`role`, `aria-*`, `data-*`, `tabindex`), without visual
//! style. See RFC 0003 (`docs/alpha/rfcs/0003-component-primitives.md`).
//!
//! Accordion, Collapsible, Combobox, Command, Dialog, Menu, Menubar, Popover,
//! Radio Group, Select, Slider, Toggle and Tooltip follow the WAI-ARIA
//! Authoring Practices Guide. Progress and Toast use WAI-ARIA 1.2; Hover Card
//! follows the HTML popover and WCAG guidance. The Radix ports are identified
//! in their module headers. The trace harness (`reference_harness.py trace`)
//! checks covered behaviors against Radix running in Chromium. The primitives
//! use only the public `divui` API; the interims are listed in the RFC.
//!
//! Radix UI is MIT licensed, Copyright (c) 2022 WorkOS; see
//! `crates/div-components/THIRD_PARTY.md`.

pub mod avatar;
pub mod checkbox;
pub mod collection;
pub mod combobox;
pub mod command;
pub mod controllable;
pub mod dialog;
pub(crate) mod dismiss;
pub(crate) mod focus;
pub(crate) mod form_input;
pub mod hover_card;
pub mod id;
pub mod keys;
pub mod menu;
pub mod menubar;
pub mod popover;
mod popup;
pub(crate) mod presence;
pub mod progress;
pub mod radio_group;
pub mod roving_focus;
pub mod select;
pub mod switch;
pub mod tabs;
pub(crate) mod timer;
pub mod toast;
pub mod tooltip;

pub use checkbox::{CheckboxOptions, CheckboxState, CheckedState};
pub use combobox::{ComboboxOptions, ComboboxState};
pub use command::{CommandGroup, CommandOptions, CommandState};
pub use controllable::{Controllable, OnChange};
pub use dialog::{
    Dialog, DialogClose, DialogCloseProps, DialogContent, DialogContentProps, DialogDescription,
    DialogDescriptionProps, DialogOptions, DialogProps, DialogState, DialogTitle, DialogTitleProps,
    DialogTrigger, DialogTriggerProps,
};
pub use hover_card::{HoverCardOptions, HoverCardState};
pub use keys::{Held, Key};
pub use menu::{Align, MenuOptions, MenuRadioGroup, MenuState, OnSelect};
pub use menubar::MenubarState;
pub use popover::{PopoverOptions, PopoverState};
pub use progress::{ProgressOptions, ProgressState, ProgressStatus};
pub use radio_group::{RadioGroupOptions, RadioGroupState};
pub use roving_focus::{Direction, ItemOptions, RovingFocusGroup, RovingFocusOptions};
pub use select::{SelectOptions, SelectState};
pub use switch::{SwitchOptions, SwitchState};
pub use tabs::{ActivationMode, TabsOptions, TabsState};
pub use tooltip::{TooltipOptions, TooltipState};

pub mod accordion;
pub mod collapsible;
mod reveal;
pub mod slider;
pub mod toggle;
pub use accordion::{AccordionItemState, AccordionOptions, AccordionState, AccordionType};
pub use collapsible::{CollapsibleOptions, CollapsibleState};
pub use slider::{SliderOptions, SliderState};
pub use toggle::{ToggleGroupOptions, ToggleGroupState, ToggleOptions, ToggleState};
