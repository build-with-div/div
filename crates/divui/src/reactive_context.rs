//! Context: values a scope provides to the scopes nested in it.
//!
//! A compound component's root calls [`provide_context`] and its parts call
//! [`use_context`], so the parts find their root's state without taking it as
//! a prop. A value belongs to the reactive scope that was current when it was
//! provided, and is dropped when that scope is disposed.

use std::any::{Any, TypeId};
use std::rc::Rc;

use crate::runtime::RUNTIME;

/// Provide `value` to the current scope and every scope nested in it.
///
/// A component runs in a scope of its own, so a value it provides is seen by
/// the components it renders, and by content `Show`, `For` and `DynChild`
/// create inside it later, but not by its siblings. A nested scope that
/// provides the same type shadows this value for the scopes inside it.
///
/// Providing a type that this scope already provides replaces the earlier
/// value, which is dropped then: the last value wins.
///
/// # Panics
///
/// Panics when there is no current scope, as outside a mounted view or a
/// [`create_scope`](crate::create_scope): no scope would own the value, so
/// nothing would ever drop it.
pub fn provide_context<T: Clone + 'static>(value: T) {
    let replaced = RUNTIME.with(|rt| {
        let mut rt = rt.borrow_mut();
        let scope = rt
            .current_scope
            .and_then(|id| rt.scopes.get_mut(id.0 as usize))
            .and_then(Option::as_mut);
        let Some(scope) = scope else {
            return Err(());
        };
        let key = TypeId::of::<T>();
        let value: Rc<dyn Any> = Rc::new(value);
        match scope.contexts.iter_mut().find(|(id, _)| *id == key) {
            Some((_, slot)) => Ok(Some(std::mem::replace(slot, value))),
            None => {
                scope.contexts.push((key, value));
                Ok(None)
            }
        }
    });
    match replaced {
        // The replaced value may hold signals or scopes: it is dropped here,
        // after the runtime borrow has ended.
        Ok(replaced) => drop(replaced),
        Err(()) => panic!(
            "provide_context::<{}>() was called with no current scope; provide context in a \
             component's body or inside create_scope",
            std::any::type_name::<T>()
        ),
    }
}

/// The value of type `T` provided by the nearest enclosing scope: the current
/// scope, then its parent, and so on. `None` when no enclosing scope provides
/// one, or when there is no current scope.
///
/// Read context in a component's body or in an effect. A component body and
/// every run of an effect (re-runs included) see the scope that created them.
/// An event listener, a media query `change` listener and an async task run
/// with no current scope, whatever code caused them to run, so `use_context`
/// there returns `None`. Read the value in the body and move it into the
/// closure instead:
///
/// ```ignore
/// let tabs = expect_context::<TabsState>();
/// button.on("click", move |_| tabs.select("account"))?;
/// ```
pub fn use_context<T: Clone + 'static>() -> Option<T> {
    let found = RUNTIME.with(|rt| {
        let rt = rt.borrow();
        let key = TypeId::of::<T>();
        let mut scope = rt.current_scope;
        while let Some(id) = scope {
            let Some(Some(slot)) = rt.scopes.get(id.0 as usize) else {
                return None;
            };
            if let Some((_, value)) = slot.contexts.iter().find(|(id, _)| *id == key) {
                return Some(Rc::clone(value));
            }
            scope = slot.parent;
        }
        None
    })?;
    // `T::clone` runs after the runtime borrow has ended, so it may use the
    // runtime.
    found.downcast_ref::<T>().cloned()
}

/// The value of type `T` provided by the nearest enclosing scope, as
/// [`use_context`].
///
/// # Panics
///
/// Panics naming the type when no enclosing scope provides one.
pub fn expect_context<T: Clone + 'static>() -> T {
    use_context::<T>().unwrap_or_else(|| {
        panic!(
            "expect_context::<{}>(): no enclosing scope provides this type; provide it with \
             provide_context in an ancestor component, and read it in a component's body or an \
             effect, not in a listener or an async task",
            std::any::type_name::<T>()
        )
    })
}
