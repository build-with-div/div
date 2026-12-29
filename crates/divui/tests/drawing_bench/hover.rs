use div::{stylesheet, Document, Modifiers, MouseButton, MouseEventType};
stylesheet!(button {
    .probe {
        position:absolute; left:20px; top:20px; width:120px; height:40px;
        background-color:rgb(30,60,90);
        transition:background-color 150ms linear;
    }
    .probe:hover { background-color:rgb(150,180,210) }
});

pub fn install(doc: &Document) {
    doc.adopt_stylesheet(&button::SHEET).unwrap();
    let element = div::Element::create(doc, "button").unwrap();
    element.set_class("probe").unwrap();
    element.set_text("Open").unwrap();
    doc.body().append_child(&element).unwrap();
}

pub fn enter(doc: &Document) {
    doc.dispatch_mouse_event(
        MouseEventType::Move,
        50.,
        40.,
        MouseButton::Main,
        Modifiers::NONE,
    )
    .unwrap();
}
