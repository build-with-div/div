//! First / last / invert / play for the retained rows of a changing list.

use crate::spring::translate;
use div::AnimationId;
use div::prelude::*;
use std::{cell::RefCell, rc::Rc};

pub(crate) const DURATION_MS: f64 = 240.0;

pub(crate) fn panel() -> ViewNode {
    let list = create_node_ref();
    let animations = Rc::new(RefCell::new(Vec::new()));
    let rotating = animations.clone();
    let expanded = create_signal(false);
    view! {
        <section>
            <h2>"Layout transitions"</h2>
            <button id="rotate-list" type="button" on:click={move |_| {
                let list = list.get().expect("mounted list");
                change(&list, &rotating, || {
                    if let Some(first) = list.first_child()? {
                        list.move_before(&first, None)?;
                    }
                    Ok(())
                }).expect("animate list reorder");
            }}>"Rotate list"</button>
            <button id="resize-list" type="button" aria-pressed={expanded.get()} on:click={move |_| {
                let list = list.get().expect("mounted list");
                let wide = !expanded.get_untracked();
                change(&list, &animations, || {
                    list.set_attribute("class", if wide { "wide" } else { "" })
                }).expect("animate list resize");
                expanded.set(wide);
            }}>"Toggle width"</button>
            <ol id="layout-list" ref={list}>
                <li id="row-a">"Design"</li>
                <li id="row-b">"Build"</li>
                <li id="row-c">"Ship"</li>
            </ol>
        </section>
    }
}

fn change(
    list: &Element,
    active: &RefCell<Vec<AnimationId>>,
    mutate: impl FnOnce() -> Result<(), Error>,
) -> Result<(), Error> {
    let document = current_document();
    let mut firsts = Vec::new();
    let mut child = list.first_child()?;
    while let Some(row) = child {
        child = row.next_sibling()?;
        if let Some(first) = row.bounding_rect()? {
            firsts.push((row, first));
        }
    }
    for id in active.take() {
        document.cancel_animation(id)?;
    }
    mutate()?;
    if super::reduced(&document) {
        return Ok(());
    }
    // Read all final boxes before installing any transforms. The first boxes
    // are visual boxes, so another change can start during the previous one.
    let moves = firsts
        .into_iter()
        .map(|(row, first)| Ok((row.bounding_rect()?, row, first)))
        .collect::<Result<Vec<_>, Error>>()?;
    let mut active = active.borrow_mut();
    for (last, row, first) in moves {
        let Some(last) = last else { continue };
        if last == first || last.width == 0.0 || last.height == 0.0 {
            continue;
        }
        let mut from = translate(first.x - last.x, first.y - last.y);
        from.0.push(TransformOperation::Scale(
            first.width / last.width,
            first.height / last.height,
        ));
        let mut to = translate(0.0, 0.0);
        to.0.push(TransformOperation::Scale(1.0, 1.0));
        active.push(row.animate(
            StyleProperty::Transform,
            Keyframes::from_values(from, to),
            AnimationOptions {
                duration_ms: DURATION_MS,
                ..Default::default()
            },
        )?);
    }
    Ok(())
}
