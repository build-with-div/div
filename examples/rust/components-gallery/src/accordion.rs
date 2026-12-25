//! Accordion gallery section.
use div::prelude::*;
use div_components::primitives::{AccordionOptions, AccordionState};
use div_components::*;

/// Two sections, one initially open.
pub fn section() -> ViewNode {
    let state = AccordionState::new(AccordionOptions {
        default_value: vec!["delivery".into()],
        ..Default::default()
    });
    view! { <Accordion state={state}>
        <AccordionItem value="delivery"><AccordionTrigger>"How is it delivered?"</AccordionTrigger><AccordionContent>"A download link arrives by email."</AccordionContent></AccordionItem>
        <AccordionItem value="returns"><AccordionTrigger>"How do returns work?"</AccordionTrigger><AccordionContent>"Contact support with your order number."</AccordionContent></AccordionItem>
    </Accordion> }
}
