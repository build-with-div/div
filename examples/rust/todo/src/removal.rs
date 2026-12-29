use super::*;

/// Move focus before detaching the button so it never falls back to the window.
pub(super) fn remove(items: Signal<Vec<Item>>, id: u32) {
    let next = items.with_untracked(|list| {
        let at = list.iter().position(|item| item.id == id)?;
        list.get(at + 1)
            .or_else(|| list.get(at.checked_sub(1)?))
            .map(|item| item.id)
    });
    let target = next
        .map(|id| format!("remove-{id}"))
        .unwrap_or_else(|| "title".into());
    current_document()
        .element_by_id(&target)
        .unwrap()
        .expect("a remaining control")
        .focus()
        .unwrap();
    items.update(|list| list.retain(|item| item.id != id));
}
