//! A fixed working set should not acquire new live objects per mount.
//! Element lifetimes follow DOM §4.2.3, plus Div's invalidation contract for
//! `Element::remove` and scoped reactive work (`dispose_scope`, `spawn_local`).

#![cfg(feature = "testing")]

use div::prelude::*;
use div::testing::LifecycleCounts;
use div::{task, Image};
use std::{cell::Cell, rc::Rc, time::Duration};

fn picture(color: &str) -> Image {
    Image::from_bytes(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="{color}"/></svg>"#).into_bytes()).unwrap()
}

struct PendingTimer(Rc<Cell<usize>>);

impl Drop for PendingTimer {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

#[test]
fn ten_thousand_mounts_and_unmounts_keep_lifecycle_counts_flat() {
    const ROUNDS: usize = 10_000;
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_physical_size(100, 56, 1.0).unwrap()).unwrap();
    let doc = app.document().clone();
    app.mount(|| ViewNode::Empty).unwrap();
    let timers = Rc::new(Cell::new(0));
    let pictures = [picture("red"), picture("blue")];
    let idle = LifecycleCounts::read(&doc).unwrap();
    let mut warmed = None;
    for round in 0..ROUNDS {
        let image = pictures[round % pictures.len()].clone();
        let button = Rc::new(std::cell::RefCell::new(None));
        let capture = Rc::clone(&button);
        let pending = Rc::clone(&timers);
        app.mount(move || {
            let count = create_signal(0);
            task::spawn_local(async move {
                pending.set(pending.get() + 1);
                let _timer = PendingTimer(pending);
                task::time::sleep(Duration::from_secs(3600)).await;
            }).detach();
            view! {
                <div>
                    <button ref={|element: &Element| { capture.replace(Some(element.clone())); }} on:click=move |_| count.update(|n| *n += 1)>{count.get()}</button>
                    <img src=image />
                </div>
            }
        }).unwrap();
        app.run_ready_tasks().unwrap();
        assert_eq!(timers.get(), 1);
        let button = button.take().unwrap();
        button.dispatch_click_event().unwrap();
        assert_eq!(button.text_content().unwrap(), "1");
        app.render_at(round as f64).unwrap();
        doc.dispatch_pending_events().unwrap();
        let mounted = LifecycleCounts::read(&doc).unwrap();
        assert_eq!(
            mounted.engine.image_resources,
            idle.engine.image_resources + 1
        );
        assert_eq!(mounted.image_states, idle.image_states + 1);
        assert_eq!(mounted.listeners, idle.listeners + 1);
        app.mount(|| ViewNode::Empty).unwrap();
        app.run_ready_tasks().unwrap();
        assert_eq!(timers.get(), 0);
        let now = LifecycleCounts::read(&doc).unwrap();
        assert_eq!(now.engine.live_nodes, idle.engine.live_nodes);
        assert_eq!(now.reactive, idle.reactive);
        assert_eq!(now.listeners, idle.listeners);
        assert_eq!(now.engine.image_resources, idle.engine.image_resources);
        assert_eq!(now.image_states, idle.image_states);
        // Warm both images and both sides of retained layout reuse first.
        match warmed {
            Some(counts) => assert_eq!(now, counts, "mount cycle {round}"),
            None if round == 15 => {
                assert!(now.decoded_images.1 > idle.decoded_images.1);
                warmed = Some(now);
            }
            None => {}
        }
    }
}

#[test]
fn text_replacement_releases_removed_listeners_and_images() {
    let doc = Document::new(100, 56).unwrap();
    let container = Element::create(&doc, "div").unwrap();
    doc.body().append_child(&container).unwrap();
    let idle = LifecycleCounts::read(&doc).unwrap();
    let image = Element::create(&doc, "img").unwrap();
    container.append_child(&image).unwrap();
    let picture = picture("red");
    image.set_image(&picture).unwrap();
    let owner = Rc::new(());
    let weak = Rc::downgrade(&owner);
    image
        .on("click", move |_| {
            let _ = &owner;
        })
        .unwrap();
    assert!(weak.upgrade().is_some());
    container.set_text("replacement").unwrap();
    assert_eq!(container.text_content().unwrap(), "replacement");
    assert!(image.text_content().is_err());
    assert!(weak.upgrade().is_none());
    let now = LifecycleCounts::read(&doc).unwrap();
    assert_eq!(now.engine.image_resources, idle.engine.image_resources);
    assert_eq!(now.image_states, idle.image_states);
    assert_eq!(now.listeners, idle.listeners);
}
