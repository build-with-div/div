//! Context: `provide_context`, `use_context` and `expect_context`, scoped to
//! the reactive owner (RFC 0003, request 1), and the scope each component and
//! each effect run gets.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;
use div::{create_scope, dispose_scope};

#[derive(Clone, Debug, PartialEq)]
struct Theme(&'static str);

#[derive(Clone, Debug, PartialEq)]
struct Locale(&'static str);

/// Sets its flag when the last handle to it is dropped.
struct Probe {
    dropped: Rc<Cell<bool>>,
    /// When set, the drop also uses the reactive runtime.
    touch_runtime: bool,
}

impl Drop for Probe {
    fn drop(&mut self) {
        if self.touch_runtime {
            let signal = create_signal(0);
            signal.set(1);
            dispose_scope(create_scope(|| {}));
        }
        self.dropped.set(true);
    }
}

fn probe(touch_runtime: bool) -> (Rc<Probe>, Rc<Cell<bool>>) {
    let dropped = Rc::new(Cell::new(false));
    let probe = Rc::new(Probe {
        dropped: dropped.clone(),
        touch_runtime,
    });
    (probe, dropped)
}

fn headless() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap()
}

fn text_of(app: &HeadlessApp, id: &str) -> String {
    app.document()
        .element_by_id(id)
        .unwrap()
        .unwrap()
        .text_content()
        .unwrap()
}

fn theme() -> &'static str {
    use_context::<Theme>().map_or("none", |theme| theme.0)
}

#[test]
fn a_provided_value_is_seen_in_child_and_grandchild_scopes() {
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let record = seen.clone();
    create_scope(move || {
        provide_context(Theme("dark"));
        record.borrow_mut().push(theme());
        create_scope(|| {
            record.borrow_mut().push(theme());
            create_scope(|| record.borrow_mut().push(theme()));
        });
    });
    assert_eq!(*seen.borrow(), ["dark", "dark", "dark"]);
}

#[test]
fn the_nearest_provider_wins_and_a_sibling_sees_the_parent() {
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let record = seen.clone();
    create_scope(move || {
        provide_context(Theme("dark"));
        create_scope(|| {
            provide_context(Theme("light"));
            record.borrow_mut().push(theme());
            create_scope(|| record.borrow_mut().push(theme()));
        });
        create_scope(|| record.borrow_mut().push(theme()));
        record.borrow_mut().push(theme());
    });
    assert_eq!(*seen.borrow(), ["light", "light", "dark", "dark"]);
}

#[test]
fn providing_a_type_twice_in_one_scope_keeps_the_last_and_drops_the_first() {
    let (first, first_dropped) = probe(false);
    let (second, second_dropped) = probe(false);
    let first_ptr = Rc::as_ptr(&first);
    let second_ptr = Rc::as_ptr(&second);
    let observed = Rc::new(Cell::new(None));
    let record = observed.clone();
    let scope = create_scope(move || {
        provide_context(first);
        assert_eq!(Rc::as_ptr(&expect_context::<Rc<Probe>>()), first_ptr);
        provide_context(second);
        record.set(Some(first_dropped.get()));
        assert_eq!(Rc::as_ptr(&expect_context::<Rc<Probe>>()), second_ptr);
    });
    assert_eq!(
        observed.get(),
        Some(true),
        "the replaced value is dropped when it is replaced"
    );
    assert!(!second_dropped.get());
    dispose_scope(scope);
    assert!(second_dropped.get());
}

#[test]
fn distinct_types_do_not_collide() {
    create_scope(|| {
        provide_context(Theme("dark"));
        provide_context(Locale("fr"));
        provide_context(7_u32);
        assert_eq!(use_context::<Theme>(), Some(Theme("dark")));
        assert_eq!(use_context::<Locale>(), Some(Locale("fr")));
        assert_eq!(use_context::<u32>(), Some(7));
        assert_eq!(use_context::<u64>(), None);
    });
}

#[test]
fn use_context_is_none_without_a_provider_or_a_scope() {
    assert_eq!(use_context::<Theme>(), None);
    create_scope(|| {
        provide_context(Locale("fr"));
        assert_eq!(use_context::<Theme>(), None);
    });
    // After the scope, there is no current scope again.
    assert_eq!(use_context::<Locale>(), None);
}

#[test]
#[should_panic(expected = "expect_context::<context::Theme>()")]
fn expect_context_panics_naming_the_type() {
    create_scope(|| {
        expect_context::<Theme>();
    });
}

#[test]
#[should_panic(expected = "provide_context::<context::Theme>() was called with no current scope")]
fn provide_context_outside_any_scope_panics() {
    provide_context(Theme("dark"));
}

#[test]
fn disposing_the_providing_scope_drops_the_value_and_a_later_scope_sees_none() {
    let (value, dropped) = probe(false);
    let scope = create_scope(move || provide_context(value));
    assert!(!dropped.get());
    dispose_scope(scope);
    assert!(
        dropped.get(),
        "the provided value is dropped with its scope"
    );

    // The disposed scope's storage is reused, but its id is not, and the new
    // scope starts with no context.
    let found = Rc::new(Cell::new(true));
    let record = found.clone();
    let later = create_scope(move || record.set(use_context::<Rc<Probe>>().is_some()));
    assert_ne!(later, scope, "the id is not reused");
    assert!(!found.get());
}

#[test]
fn values_that_use_the_runtime_when_dropped_are_dropped_outside_its_borrow() {
    let (replaced, replaced_dropped) = probe(true);
    let (kept, kept_dropped) = probe(true);
    let scope = create_scope(move || {
        provide_context(replaced);
        provide_context(kept);
    });
    assert!(replaced_dropped.get());
    dispose_scope(scope);
    assert!(kept_dropped.get());
}

#[test]
fn a_disposed_child_scope_is_forgotten_by_its_parent() {
    // Disposing a child, then the parent, must not dispose whichever scope
    // reuses the child's storage.
    let child = Cell::new(None);
    let parent = create_scope(|| child.set(Some(create_scope(|| {}))));
    let child = child.get().unwrap();
    dispose_scope(child);
    let (value, dropped) = probe(false);
    let unrelated = create_scope(move || provide_context(value));
    assert_ne!(unrelated, child, "the id is not reused");
    dispose_scope(parent);
    assert!(
        !dropped.get(),
        "the unrelated scope survives its old parent"
    );
    dispose_scope(unrelated);
    assert!(dropped.get());
}

#[test]
fn an_effect_re_run_sees_the_context_of_the_scope_that_created_it() {
    let trigger = create_signal(0);
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let record = seen.clone();
    create_scope(move || {
        provide_context(Theme("dark"));
        create_effect(move || {
            trigger.get();
            record.borrow_mut().push(theme());
        });
    });
    // Triggered outside any scope.
    trigger.set(1);
    // Triggered inside a scope that provides another value.
    create_scope(move || {
        provide_context(Theme("light"));
        trigger.set(2);
        assert_eq!(
            theme(),
            "light",
            "the current scope is restored after the run"
        );
    });
    assert_eq!(*seen.borrow(), ["dark", "dark", "dark"]);
}

#[test]
fn content_show_for_and_dyn_child_create_later_finds_the_context() {
    let open = create_signal(false);
    let items = create_signal(vec![1]);
    let version = create_signal(0);
    let mut app = headless();
    app.mount(move || {
        provide_context(Theme("dark"));
        view! {
            <div>
                <p id="show">{Show(move || open.get(), || "closed", || theme())}</p>
                <p id="for">{For(move || items.get(), |item| *item, |_| theme())}</p>
                <p id="dyn">{DynChild(move || format!("{}:{}", version.get(), theme()))}</p>
            </div>
        }
    })
    .unwrap();
    assert_eq!(text_of(&app, "show"), "closed");
    assert_eq!(text_of(&app, "for"), "dark");
    assert_eq!(text_of(&app, "dyn"), "0:dark");

    // Changed outside any scope: the new content is built in its owner's scope.
    open.set(true);
    items.set(vec![1, 2, 3]);
    version.set(1);
    assert_eq!(text_of(&app, "show"), "dark");
    assert_eq!(text_of(&app, "for"), "darkdarkdark");
    assert_eq!(text_of(&app, "dyn"), "1:dark");
}

/// Provides a theme to what it renders.
#[component]
fn Themed(name: &'static str) -> ViewNode {
    provide_context(Theme(name));
    view! { <span id="inner">{theme()}<ThemeName id={"nested"} /></span> }
}

/// Renders the theme it sees.
#[component]
fn ThemeName(id: &'static str) -> ViewNode {
    let name = theme();
    view! { <b id={id}>{name}</b> }
}

#[test]
fn a_component_provides_to_what_it_renders_not_to_its_siblings() {
    let mut app = headless();
    app.mount(|| {
        view! {
            <div>
                <ThemeName id={"before"} />
                <Themed name={"dark"} />
                <ThemeName id={"after"} />
            </div>
        }
    })
    .unwrap();
    assert_eq!(text_of(&app, "nested"), "dark");
    assert_eq!(text_of(&app, "inner"), "darkdark");
    assert_eq!(text_of(&app, "before"), "none");
    assert_eq!(text_of(&app, "after"), "none");
}
