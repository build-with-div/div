//! [`ErrorBoundary`]: show something else in place of content that panicked.

#![allow(non_snake_case)]

use crate::context::current_document;
use crate::document::{Document, DocumentInner};
use crate::effect::create_effect;
use crate::element::Element;
use crate::events::EventCallback;
use crate::panics::{self, PanicPolicy, Payload};
use crate::reported_error::ReportedError;
use crate::runtime::{current_scope, ScopeId};
use crate::scope::{create_kept_scope, dispose_scope};
use crate::signal::{create_signal, Signal};
use crate::region::{Content, Region};
use crate::view_node::{IntoView, ViewNode};
use div_style::{Display, StyleProperty};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A handle to an [`ErrorBoundary`]: its error view gets one, and
/// [`use_error_boundary`] returns that of the nearest boundary.
#[derive(Clone)]
pub struct ErrorBoundaryHandle {
    inner: Rc<Boundary>,
}

struct Boundary {
    document: Weak<DocumentInner>,
    error: RefCell<Option<ReportedError>>,
    /// Changes when the boundary has to show its other view.
    changed: Signal<u64>,
}

impl ErrorBoundaryHandle {
    /// Replace the boundary's content by its error view and report `message`
    /// to [`Document::on_error`]. For an error that is no panic, such as a
    /// file that did not load.
    pub fn fail(&self, message: impl std::fmt::Display) {
        self.report_and_show(ReportedError::new(message.to_string()));
    }

    /// Drop the error view and build the boundary's content again, with new
    /// state. Does nothing while the content is shown.
    pub fn retry(&self) {
        if self.inner.error.take().is_some() {
            self.changed();
        }
    }

    /// Make a listener whose panic shows the boundary's error view.
    ///
    /// Listeners registered by content already belong to the boundary.
    /// Use this for callbacks registered outside its content scope.
    ///
    /// ```ignore
    /// let boundary = use_error_boundary().unwrap();
    /// view! { <button on:click=boundary.catch(move |_| save())>"Save"</button> }
    /// ```
    pub fn catch<A: 'static>(&self, listener: impl Fn(A) + 'static) -> impl Fn(A) + 'static {
        let boundary = self.clone();
        move |argument| {
            if let Err(payload) = panics::catch(|| listener(argument)) {
                boundary.failed(payload, "a listener");
            }
        }
    }

    /// Handle a panic of code that belongs to the boundary's content.
    pub(crate) fn failed(&self, payload: Payload, context: impl Into<String>) {
        self.report_and_show(panics::describe(payload, context));
    }

    fn report_and_show(&self, error: ReportedError) {
        let document = self
            .inner
            .document
            .upgrade()
            .map(|inner| Document { inner });
        panics::report(document.as_ref(), &error);
        // The first of several errors is the one that is shown.
        if self.inner.error.borrow().is_none() {
            self.inner.error.replace(Some(error));
            self.changed();
        }
    }

    fn changed(&self) {
        let changed = self.inner.changed;
        if let Some(count) = crate::untrack(|| changed.try_get()) {
            changed.set(count + 1);
        }
    }
}

impl std::fmt::Debug for ErrorBoundaryHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ErrorBoundaryHandle")
            .field("error", &self.inner.error.borrow())
            .finish()
    }
}

/// The nearest [`ErrorBoundary`] around the component or effect that is
/// running, if there is one. Like [`use_context`](crate::use_context), call
/// it in the component's body and move the handle into listeners and tasks.
pub fn use_error_boundary() -> Option<ErrorBoundaryHandle> {
    crate::reactive_context::use_context()
}

/// Bind a DOM listener to the region that registered it, not the one that
/// later dispatches the event. Cross-document listeners do not take it.
pub(crate) fn bind_listener(document: &Document, callback: EventCallback) -> EventCallback {
    let Some(boundary) = use_error_boundary() else {
        return callback;
    };
    if !boundary
        .inner
        .document
        .ptr_eq(&Rc::downgrade(&document.inner))
    {
        return callback;
    }
    Rc::new(move |event| {
        if let Err(payload) = panics::catch(|| callback(event)) {
            boundary.failed(payload, format!("the `{}` listener", event.event_type));
        }
    })
}

/// Show `children`, and `fallback` in their place once something in them
/// panics: a component while it is built, now or later in a `Show`, `For` or
/// `DynChild`, or an effect. The rest of the app is not affected.
///
/// `fallback` gets the error and a handle whose
/// [`retry`](ErrorBoundaryHandle::retry) builds the children again. The
/// failed content and its state are gone by then; state that has to survive
/// belongs outside the boundary. The error is also reported to
/// [`Document::on_error`]. A boundary catches whatever the document's
/// [`PanicPolicy`] is.
///
/// A panic in `fallback` goes to the next boundary outwards. One in a
/// DOM listener registered inside the content also shows the error view.
/// A task or an animation frame callback only reports its error; use [`ErrorBoundaryHandle::catch`] or
/// [`ErrorBoundaryHandle::fail`] to show the error view for it too.
///
/// What it shows goes straight into the parent, with no element around it.
///
/// ```ignore
/// view! {
///     <main>
///         {ErrorBoundary(
///             |error, boundary| view! {
///                 <p role="alert">{format!("No chart: {}", error.message)}</p>
///                 <button on:click=move |_| boundary.retry()>"Try again"</button>
///             },
///             move || view! { <Chart data=data /> },
///         )}
///     </main>
/// }
/// ```
#[track_caller]
pub fn ErrorBoundary<F, FV, C, V>(fallback: F, children: C) -> ViewNode
where
    F: Fn(ReportedError, ErrorBoundaryHandle) -> FV + 'static,
    FV: IntoView,
    C: Fn() -> V + 'static,
    V: IntoView,
{
    let document = current_document();
    let region = Region::new(&document);
    let shown = region.clone();
    let owner = current_scope();
    let content: Cell<Option<ScopeId>> = Cell::new(None);
    let changed = create_signal(0);
    let boundary = ErrorBoundaryHandle {
        inner: Rc::new(Boundary {
            document: Rc::downgrade(&document.inner),
            error: RefCell::new(None),
            changed,
        }),
    };
    create_effect(move || {
        changed.get();
        let Some(document) = region.document() else {
            return;
        };
        end_scope(&document, content.take());
        region.clear();
        let failed = boundary.inner.error.borrow().is_some();
        if !failed {
            let built = panics::catch(|| {
                build_in(
                    &document,
                    |build| create_kept_scope(owner, build),
                    || {
                        crate::reactive_context::provide_context(boundary.clone());
                        children().into_view()
                    },
                )
            });
            match built {
                Ok((scope, view)) => {
                    content.set(Some(scope));
                    return region.show(view);
                }
                Err(payload) => {
                    let error = panics::describe(payload, "a component");
                    panics::report(Some(&document), &error);
                    boundary.inner.error.borrow_mut().get_or_insert(error);
                }
            }
        }
        let error = boundary.inner.error.borrow().clone();
        if let Some(error) = error {
            let (scope, view) = build_in(
                &document,
                |build| create_kept_scope(owner, build),
                || fallback(error, boundary.clone()).into_view(),
            );
            content.set(Some(scope));
            region.show(view);
        }
    });
    ViewNode::Region(shown)
}

/// End the scope of what a boundary shows. A cleanup that panics must not
/// keep the new content from being shown.
fn end_scope(document: &Document, scope: Option<ScopeId>) {
    if let Some(scope) = scope {
        if let Err(payload) = panics::catch(|| dispose_scope(scope)) {
            panics::report(Some(document), &panics::describe(payload, "a cleanup"));
        }
    }
}

/// Build a view in a scope that `scope` makes.
fn build_in(
    document: &Document,
    scope: impl Fn(&mut dyn FnMut()) -> ScopeId,
    view: impl FnOnce() -> ViewNode,
) -> (ScopeId, Content) {
    let mut view = Some(view);
    let mut content = Content::default();
    let scope = scope(&mut || {
        if let Some(view) = view.take() {
            content = Content::new(document, view());
        }
    });
    (scope, content)
}

/// Build content in a scope that `scope` makes: the content of a window, a
/// `Show` branch, a `For` row or a `DynChild`. The caller puts it in place.
///
/// If it panics, an [`ErrorBoundary`] around it handles that. With none, and
/// [`PanicPolicy::Report`], the document's error view takes its place.
pub(crate) fn build_region(
    document: &Document,
    scope: impl Fn(&mut dyn FnMut()) -> ScopeId,
    build: impl FnOnce() -> ViewNode,
) -> (ScopeId, Content) {
    let contained =
        panics::policy(Some(document)) == PanicPolicy::Report && use_error_boundary().is_none();
    if !contained {
        return build_in(document, scope, build);
    }
    let error = match panics::catch(|| build_in(document, &scope, build)) {
        Ok(built) => return built,
        Err(payload) => panics::describe(payload, "a component"),
    };
    document.report(&error);
    let custom = document.inner.error_view.borrow().clone();
    if let Some(custom) = custom {
        match panics::catch(|| build_in(document, &scope, || custom(error.clone()))) {
            Ok(built) => return built,
            Err(payload) => document.report(&panics::describe(payload, "the app's error view")),
        }
    }
    build_in(document, scope, || default_error_view(document, &error))
}

pub(crate) type ErrorView = Rc<dyn Fn(ReportedError) -> ViewNode>;

impl Document {
    /// Choose what takes the place of a component that panicked with no
    /// [`ErrorBoundary`] around it, under [`PanicPolicy::Report`]. Without
    /// this a short notice does, which names the panic and its place in a
    /// build with debug assertions.
    pub fn set_error_view<V: IntoView>(&self, view: impl Fn(ReportedError) -> V + 'static) {
        self.inner
            .error_view
            .replace(Some(Rc::new(move |error| view(error).into_view())));
    }
}

fn default_error_view(document: &Document, error: &ReportedError) -> ViewNode {
    let build = || -> Result<Element, crate::Error> {
        let notice = Element::create(document, "div")?;
        notice.set_attribute("role", "alert")?;
        notice.set_attribute(
            "style",
            "display: block; margin: 8px; padding: 12px; border: 1px solid rgb(200, 60, 60); \
             background-color: rgb(255, 244, 244); color: rgb(110, 20, 20); font-size: 14px",
        )?;
        let title = Element::create(document, "div")?;
        title.set_text("This part of the app stopped working.")?;
        notice.append_child(&title)?;
        if cfg!(debug_assertions) {
            let detail = Element::create(document, "div")?;
            detail.set_text(&error.to_string())?;
            notice.append_child(&detail)?;
        }
        Ok(notice)
    };
    build().map_or(ViewNode::Empty, ViewNode::Element)
}
