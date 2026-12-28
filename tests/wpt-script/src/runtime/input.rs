//! Events and real input for the generated WPT tests: `addEventListener` on
//! elements and the `Event` a listener receives, `getEvent` of WPT's
//! `pointerevents/pointerevent_support.js`, and `test_driver.Actions`, which
//! drives Div's own pointer input ([`Document::dispatch_pointer_input`]) one
//! WebDriver tick per frame.
//!
//! Sources: the WPT testdriver documentation ("testdriver.js Automation",
//! section "Actions"), WebDriver ("12. Elements" and "15. Actions"), the
//! capability table `tools/wpt_script/capabilities.json`, the Chromium 147
//! results in `tests/wpt-script/chromium/pointerevents.json`, this runner's
//! own microtask convention ([`Rt::checkpoint`]), and the `divui` API.
//!
//! Where those sources leave a rule open, this file either stops the subtest
//! as [`Throw::Unsupported`] with its reason, or follows one of these named
//! choices:
//!
//! - `addPointer`'s `set` defaults to true;
//! - `getEvent` listens once, in the bubble phase, and resolves with the
//!   event;
//! - `pointerDown()` and `pointerUp()` use the main button, which the
//!   Chromium record needs for its `click`;
//! - a touch without contact does not move, and a pen moves while it hovers
//!   (WebDriver allows a no-op for either);
//! - WebDriver's "get or create an input source" is read as reusing a
//!   pointer source of the same subtype;
//! - an element origin is resolved when its tick is dispatched (WebDriver),
//!   not when `send()` is called (the capability table's note);
//! - a `pointerMove` is one move, without the interpolation WebDriver allows
//!   over a tick's duration;
//! - WebDriver input state lasts one page (one [`Rt`]), not one WebDriver
//!   session;
//! - a `send()` that fails rejects with an `Error` whose message names the
//!   WebDriver error, such as `test_driver.Actions: stale element
//!   reference`;
//! - a `send()` resolves with `undefined`, right after its last tick's
//!   events and before that frame's rendering steps.
//!
//! Two known gaps give results that differ from a browser's:
//!
//! - **Click counts follow the wall clock.** Div's document counts repeated
//!   clicks by its own clock when an input arrives
//!   ([`PointerInput::click_count`]), not by the runner's virtual time. Two
//!   presses far apart in virtual time but close in real time can count as
//!   a double click, depending on the machine's speed.
//! - **A microtask checkpoint can run in the middle of a script step.** A
//!   listener performs a checkpoint when it is the outermost listener, but
//!   this file cannot see other scripts on the stack. So when a test step
//!   calls `b.remove()` on a focused element `b` with a `blur` listener, Div
//!   dispatches `blur` inside `remove()`, and the microtasks the step queued
//!   earlier run before the step's next statement instead of after the step.
//!   Only the runtime, which knows every script it runs, can fix this.
//!
//! [`Document::dispatch_pointer_input`]: div::Document::dispatch_pointer_input

use super::promise::JsPromise;
use super::{Host, Inner, Res, Rt, Throw, Value};
use div::{
    Element, Event, EventPhase, ListenerOptions, Modifiers, MouseButton, PointerId, PointerInput,
    PointerInputKind, PointerType, Rect,
};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

/// The helper that provides `test_driver` (testdriver documentation,
/// "Markup").
pub(super) const TESTDRIVER: &str = "resources/testdriver.js";
/// The helper that provides `test_driver.Actions` (testdriver documentation,
/// "Actions", "Markup").
pub(super) const TESTDRIVER_ACTIONS: &str = "resources/testdriver-actions.js";
/// The helper that provides `getEvent` (`tools/wpt_script/intrinsics.json`).
pub(super) const POINTEREVENT_SUPPORT: &str = "pointerevents/pointerevent_support.js";

/// The smallest WebDriver pointer id of a pen or touch source (WebDriver
/// 15.3, "get a pointer id": the minimum id is 2 for a subtype other than
/// `"mouse"`).
const FIRST_NON_MOUSE_POINTER_ID: i32 = 2;

thread_local! {
    /// How many listener callbacks are running on this thread. The runtime
    /// performs a microtask checkpoint when a script or callback has
    /// finished and the stack is empty ([`Rt::checkpoint`]), so only the
    /// outermost listener performs one. This counts listeners only: a
    /// listener Div calls from inside another script (a test step, a timer
    /// or an animation frame callback) also counts as outermost, and its
    /// checkpoint runs while that script is still on the stack (a named gap
    /// in the module documentation).
    static LISTENER_DEPTH: Cell<u32> = const { Cell::new(0) };

    /// The state this file keeps for each live runtime on this thread,
    /// besides the fields `Rt` holds for it.
    static SESSIONS: RefCell<Vec<Session>> = const { RefCell::new(Vec::new()) };
}

/// What this file keeps for one runtime, which runs one page: one WebDriver
/// top-level browsing context.
struct Session {
    runtime: Weak<Inner>,
    /// The input state map (WebDriver 15.3): pointer sources by input id.
    /// A source leaves it only by Release Actions (15.8), which no translated
    /// call performs, so it lasts as long as the page.
    sources: HashMap<Rc<str>, Rc<PointerSource>>,
    /// The ids of the registrations in `Rt`'s `listeners`, by event type and
    /// callback identity: the candidates `addEventListener` compares with
    /// `is_same_node` to notice a duplicate. An id whose registration or
    /// element is gone is dropped when it is next looked at.
    registrations: HashMap<(Rc<str>, usize), Vec<u64>>,
}

/// A `test_driver.Actions` builder (testdriver documentation, "Actions"):
/// one pointer input source and the actions it performs, one per tick.
pub struct Actions {
    /// The pointer source `addPointer` named, which is also the default one.
    pointer: RefCell<Option<Declared>>,
    /// The pointer source's actions, in order: action *i* is tick *i*
    /// (WebDriver 15.5, "extract an action sequence").
    actions: RefCell<Vec<PointerAction>>,
}

/// A pointer source as a builder names it: its input id and subtype. The
/// source and its state are the session's ([`Rt::session_source`]).
#[derive(Clone)]
struct Declared {
    name: Rc<str>,
    kind: PointerType,
}

/// A WebDriver pointer input source (WebDriver 15.2.3) and its state, which
/// the ticks update as they are dispatched.
struct PointerSource {
    /// The source's subtype.
    kind: PointerType,
    /// The pointer Div dispatches for: Div's mouse for a mouse, and
    /// WebDriver's pointer id for a pen or touch.
    id: PointerId,
    /// The source's `x` and `y` items, in viewport CSS pixels; (0, 0) at
    /// first.
    position: Cell<(f64, f64)>,
    /// Whether button 0 is in the source's `pressed` set.
    pressed: Cell<bool>,
}

/// One action of the pointer source, with its arguments validated when the
/// builder method was called.
#[derive(Clone)]
enum PointerAction {
    /// `pointerMove(x, y, {origin})`.
    Move { x: f64, y: f64, origin: Origin },
    /// `pointerDown()`: press button 0.
    Down,
    /// `pointerUp()`: release button 0.
    Up,
}

/// A `pointerMove`'s origin (WebDriver 15.5, "get coordinates relative to an
/// origin").
#[derive(Clone)]
enum Origin {
    /// `"viewport"`: the offsets are viewport coordinates.
    Viewport,
    /// An element: the offsets are from its in-view center point.
    Element(Element),
}

/// One tick of a `send()` waiting in the actions queue (`Rt`'s
/// `pending_input`). It stays at the front of the queue while it is
/// dispatched.
pub(super) struct Tick {
    source: Rc<PointerSource>,
    action: PointerAction,
    /// The promise `send()` returned. Every tick of one `send()` shares it.
    sent: Rc<JsPromise>,
    /// This is the last tick of its `send()`, which settles after it.
    last: bool,
    /// The promises of `send()`s with nothing to dispatch, made while this
    /// was the last tick queued: they resolve once `sent` has settled.
    followers: Vec<Rc<JsPromise>>,
}

/// One listener added by `addEventListener` (`Rt`'s `listeners`, which keeps
/// them in the order of their ids): its element and the callback its Div
/// listener calls. Its type and callback identity key the session's index of
/// registrations ([`Session::registrations`]).
pub(super) struct Registered {
    /// The id the Div listener's closure looks the callback up by.
    id: u64,
    element: Element,
    callback: Value,
    /// Div removes a `once` listener before it is first called
    /// ([`ListenerOptions::once`]); its registration goes with it.
    once: bool,
}

impl Rt {
    /// `element.addEventListener(type, callback, options)` on Div's
    /// [`Element::on_with`]: a function callback with no option but `once`
    /// (`capabilities.json`, `.addEventListener()`). The callback is called
    /// with the event's current target as `this` and the [`Event`], and a
    /// microtask checkpoint follows the outermost one. What it throws is
    /// reported as uncaught.
    ///
    /// Other options (`capture`, `passive`, `signal`, a boolean), a callback
    /// that is not a function, missing arguments, and registering the same
    /// callback for the same type on the same element twice stop the subtest:
    /// their rules belong to the DOM Standard, which this slice's sources do
    /// not include.
    pub(super) fn add_event_listener(&self, element: &Element, args: Vec<Value>) -> Res {
        let mut args = args.into_iter();
        let (Some(event_type), Some(callback)) = (args.next(), args.next()) else {
            return Err(Throw::unsupported("addEventListener:missing-arguments"));
        };
        let once = self.listener_once(args.next().unwrap_or_default())?;
        if args.any(|extra| !matches!(extra, Value::Undefined)) {
            return Err(Throw::unsupported("addEventListener:extra-arguments"));
        }
        let identity = match &callback {
            Value::Function(function) => Rc::as_ptr(function) as usize,
            other => {
                return Err(Throw::unsupported(format!(
                    "addEventListener:callback:{}",
                    other.kind()
                )))
            }
        };
        let event_type: Rc<str> = Rc::from(self.to_string(&event_type)?.as_str());
        let key = (event_type.clone(), identity);
        if self.is_registered(element, &key)? {
            return Err(Throw::unsupported("addEventListener:duplicate"));
        }
        let id = self.0.listener_order.get() + 1;
        self.0.listener_order.set(id);
        let runtime = Rc::downgrade(&self.0);
        element
            .on_with(
                &event_type,
                ListenerOptions {
                    once,
                    ..ListenerOptions::default()
                },
                move |event| {
                    if let Some(inner) = runtime.upgrade() {
                        Rt(inner).invoke_listener(id, event);
                    }
                },
            )
            .map_err(|error| Throw::unsupported(format!("addEventListener ({error:?})")))?;
        self.0.listeners.borrow_mut().push(Registered {
            id,
            element: element.clone(),
            callback,
            once,
        });
        self.with_session(|session| session.registrations.entry(key).or_default().push(id));
        Ok(Value::Undefined)
    }

    /// The `once` flag of `addEventListener`'s third argument: absent, or a
    /// plain object whose only own property is `once`.
    fn listener_once(&self, options: Value) -> Result<bool, Throw> {
        match options {
            Value::Undefined => Ok(false),
            Value::Object(object) if !object.array && object.record.is_none() => {
                let properties = object.properties.borrow();
                let mut once = false;
                for (name, value) in properties.iter() {
                    match &**name {
                        "once" => once = self.truthy(value),
                        other => {
                            return Err(Throw::unsupported(format!(
                                "addEventListener:option:{other}"
                            )))
                        }
                    }
                }
                Ok(once)
            }
            other => Err(Throw::unsupported(format!(
                "addEventListener:options:{}",
                other.kind()
            ))),
        }
    }

    /// Whether the callback of `key` already listens for its type on
    /// `element`. Only the registrations with the same type and callback
    /// are compared, since a Div element has no identity but
    /// [`Element::is_same_node`]. A registration Div no longer has (a
    /// `once` listener that ran, or one on an element `Element::remove`
    /// destroyed, whose listeners Div drops with it) is forgotten here.
    fn is_registered(&self, element: &Element, key: &(Rc<str>, usize)) -> Result<bool, Throw> {
        let ids = self
            .with_session(|session| session.registrations.get(key).cloned().unwrap_or_default());
        let mut gone = HashSet::new();
        let mut found = false;
        for id in ids {
            let other = {
                let listeners = self.0.listeners.borrow();
                listener_index(&listeners, id).map(|index| listeners[index].element.clone())
            };
            let Some(other) = other else {
                gone.insert(id);
                continue;
            };
            match other.is_connected() {
                Err(error) if is_destroyed(&error) => {
                    gone.insert(id);
                    continue;
                }
                Err(error) => {
                    return Err(Throw::unsupported(format!("element-identity ({error:?})")))
                }
                Ok(_) => {}
            }
            match other.is_same_node(element) {
                Ok(true) => {
                    found = true;
                    break;
                }
                Ok(false) => {}
                // The new element is gone: `on_with` reports it.
                Err(error) if is_destroyed(&error) => {}
                Err(error) => {
                    return Err(Throw::unsupported(format!("element-identity ({error:?})")))
                }
            }
        }
        if !gone.is_empty() {
            {
                let mut listeners = self.0.listeners.borrow_mut();
                for id in &gone {
                    if let Some(index) = listener_index(&listeners, *id) {
                        listeners.remove(index);
                    }
                }
            }
            self.with_session(|session| {
                if let Some(ids) = session.registrations.get_mut(key) {
                    ids.retain(|id| !gone.contains(id));
                    if ids.is_empty() {
                        session.registrations.remove(key);
                    }
                }
            });
        }
        Ok(found)
    }

    /// Run the callback of listener `id` for `event`, as Div calls it.
    fn invoke_listener(&self, id: u64, event: &Event) {
        let callback = {
            let mut listeners = self.0.listeners.borrow_mut();
            let Some(index) = listener_index(&listeners, id) else {
                return;
            };
            if listeners[index].once {
                listeners.remove(index).callback
            } else {
                listeners[index].callback.clone()
            }
        };
        let this = match current_target(event) {
            Ok(this) => this,
            Err(thrown) => {
                self.uncaught(thrown);
                return;
            }
        };
        let depth = LISTENER_DEPTH.with(|depth| depth.replace(depth.get() + 1));
        let result = self.call(
            &callback,
            this,
            vec![Value::Host(Host::Event(event.clone()))],
        );
        LISTENER_DEPTH.with(|count| count.set(depth));
        if let Err(thrown) = result {
            self.uncaught(thrown);
        }
        if depth == 0 {
            self.checkpoint();
        }
    }

    /// A member of an event a listener received, from Div's [`Event`]:
    /// `type` and `eventPhase` (`capabilities.json`), `target` (which the
    /// translated pages read), and `currentTarget` (what a listener's `this`
    /// is). Every other member stops the subtest: no translated page reads
    /// one, and the slice's sources do not give their values.
    pub(super) fn event_member(&self, event: &Event, key: &str) -> Res {
        match key {
            "type" => Ok(Value::str(&event.event_type)),
            // `include/divui.h`'s `DivUiEventPhase` numbers the phases, and
            // `div-ffi` reports 0 outside a dispatch. Chromium's record of
            // `pointerup_after_pointerdown_target_removed.html` shows 2 at
            // the target.
            "eventPhase" => Ok(Value::Number(match event.phase() {
                None => 0.0,
                Some(EventPhase::Capture) => 1.0,
                Some(EventPhase::Target) => 2.0,
                Some(EventPhase::Bubble) => 3.0,
            })),
            // Div reports no target only once it has destroyed the element
            // (`div::Event::target`). A listener's event always had one, and
            // what the web gives for it then is not in this slice's sources.
            "target" => event
                .target()
                .map(|element| Value::Host(Host::Element(element)))
                .ok_or_else(|| Throw::unsupported("surface:Event.target(destroyed)")),
            "currentTarget" => current_target(event),
            _ => Err(Throw::unsupported(format!("surface:Event.{key}"))),
        }
    }

    /// `getEvent(type, target)` of `pointerevent_support.js`, as the
    /// generated tests use it: a promise that a listener added to `target`
    /// now, for the first `type` event, resolves with that event. The helper's
    /// third argument, `target` other than an element, and anything after
    /// are not translated (`capabilities.json`, `harness:getEvent`).
    pub(super) fn get_event(&self, args: Vec<Value>) -> Res {
        let mut args = args.into_iter();
        let event_type = args.next().unwrap_or_default();
        let target = args.next().unwrap_or_default();
        if args.any(|extra| !matches!(extra, Value::Undefined)) {
            return Err(Throw::unsupported("harness:getEvent(test)"));
        }
        let element = match target {
            Value::Host(Host::Element(element)) => element,
            other => {
                return Err(Throw::unsupported(format!(
                    "harness:getEvent(target:{})",
                    other.kind()
                )))
            }
        };
        let promise = self.new_promise();
        let resolve = {
            let promise = promise.clone();
            Value::function("", move |rt, _, args| {
                rt.resolve_promise(&promise, args.into_iter().next().unwrap_or_default());
                Ok(Value::Undefined)
            })
        };
        self.add_event_listener(
            &element,
            vec![
                event_type,
                resolve,
                Value::object(vec![("once", Value::Bool(true))]),
            ],
        )?;
        Ok(Value::Host(Host::Promise(promise)))
    }

    /// A member of `test_driver`. Only `Actions` is translated, and only
    /// when the page loaded `testdriver-actions.js` (testdriver documentation,
    /// "Actions", "Markup").
    pub(super) fn test_driver_member(&self, key: &str) -> Res {
        match key {
            "Actions" if self.has_helper(TESTDRIVER_ACTIONS) => {
                Ok(Value::Host(Host::Constructor("test_driver.Actions")))
            }
            other => Err(Throw::unsupported(format!("surface:test_driver.{other}"))),
        }
    }

    /// `new test_driver.Actions()`. A `defaultTickDuration` argument is not
    /// translated: ticks here are frames (testdriver documentation, class
    /// `Actions`, whose default of 16 ms is one 60 Hz frame).
    pub(super) fn construct_actions(&self, args: Vec<Value>) -> Res {
        if !self.has_helper(TESTDRIVER_ACTIONS) {
            return Err(Throw::unsupported("surface:test_driver.Actions"));
        }
        if args.iter().any(|arg| !matches!(arg, Value::Undefined)) {
            return Err(Throw::unsupported(
                "test_driver.Actions(defaultTickDuration)",
            ));
        }
        Ok(Value::Host(Host::Actions(Rc::new(Actions {
            pointer: RefCell::new(None),
            actions: RefCell::new(Vec::new()),
        }))))
    }

    /// A member of a `test_driver.Actions`: `addPointer`, `pointerMove`,
    /// `pointerDown`, `pointerUp` and `send` (testdriver documentation,
    /// "Actions", "API"). The builder methods return the builder.
    pub(super) fn actions_member(&self, actions: &Rc<Actions>, key: &str) -> Res {
        let actions = actions.clone();
        let method = |name: &'static str, build: fn(&Rt, &Rc<Actions>, Vec<Value>) -> Res| {
            let actions = actions.clone();
            Value::function(name, move |rt, _, args| build(rt, &actions, args))
        };
        Ok(match key {
            "addPointer" => method("addPointer", add_pointer),
            "pointerMove" => method("pointerMove", pointer_move),
            "pointerDown" => method("pointerDown", |rt, actions, args| {
                press(rt, actions, args, PointerAction::Down)
            }),
            "pointerUp" => method("pointerUp", |rt, actions, args| {
                press(rt, actions, args, PointerAction::Up)
            }),
            "send" => {
                let actions = actions.clone();
                Value::function("send", move |rt, _, args| rt.send_actions(&actions, args))
            }
            other => {
                return Err(Throw::unsupported(format!(
                    "surface:test_driver.Actions.{other}"
                )))
            }
        })
    }

    /// `actions.send()`, WebDriver's Perform Actions (15.7). The sequence's
    /// pointer source is got or created in the session's input state now
    /// (15.5, "process an input source action sequence"), and its ticks wait
    /// in the actions queue (15.6) behind those of every earlier `send()`,
    /// one per frame ([`Rt::run_input_tick`]). The promise resolves after
    /// the last tick, or rejects when a tick fails (testdriver documentation,
    /// `Actions.send`). A `send()` with nothing to dispatch also waits for
    /// the queue: it resolves once the sequence queued before it has settled,
    /// or at once when nothing is queued.
    fn send_actions(&self, actions: &Rc<Actions>, args: Vec<Value>) -> Res {
        if args.iter().any(|arg| !matches!(arg, Value::Undefined)) {
            return Err(Throw::unsupported("test_driver.Actions.send(arguments)"));
        }
        let steps = actions.actions.borrow().clone();
        let declared = actions.pointer.borrow().clone();
        let sent = self.new_promise();
        match declared {
            Some(declared) if !steps.is_empty() => {
                let source = self.session_source(&declared)?;
                let count = steps.len();
                let mut pending = self.0.pending_input.borrow_mut();
                for (index, action) in steps.into_iter().enumerate() {
                    pending.push_back(Tick {
                        source: source.clone(),
                        action,
                        sent: sent.clone(),
                        last: index + 1 == count,
                        followers: Vec::new(),
                    });
                }
            }
            // Whether a source named with no action enters the input state
            // depends on the sequence testdriver sends, which its
            // documentation does not show.
            Some(_) => {
                return Err(Throw::unsupported(
                    "test_driver.Actions.send(pointer-without-actions)",
                ))
            }
            None => {
                let waiting = {
                    let mut pending = self.0.pending_input.borrow_mut();
                    match pending.back_mut() {
                        Some(last) => {
                            last.followers.push(sent.clone());
                            true
                        }
                        None => false,
                    }
                };
                if !waiting {
                    self.resolve_promise(&sent, Value::Undefined);
                }
            }
        }
        Ok(Value::Host(Host::Promise(sent)))
    }

    /// The session's pointer source for `declared` (WebDriver 15.5, "process
    /// an input source action sequence", and 15.3, "get or create an input
    /// source"): the one with its input id, or a new one at (0, 0) with no
    /// button pressed (15.2.3) and the id "get a pointer id" gives, the
    /// smallest free one from 2 for a pen or touch.
    ///
    /// 15.3's text reads as refusing every existing pointer source, while
    /// its optional subtype argument and the caller's check of `pointerType`
    /// against the source's subtype only make sense if one is reused, and
    /// Release Actions (15.8) is what clears the state of the virtual
    /// devices. So a source of the same subtype is reused. Another subtype
    /// is an "invalid argument" error whose form in testdriver is not
    /// documented, and Div has one mouse: neither is translated.
    fn session_source(&self, declared: &Declared) -> Result<Rc<PointerSource>, Throw> {
        self.with_session(|session| {
            if let Some(source) = session.sources.get(&declared.name) {
                return if source.kind == declared.kind {
                    Ok(source.clone())
                } else {
                    Err(Throw::unsupported(
                        "test_driver.Actions:pointer-type-changed",
                    ))
                };
            }
            let id = match declared.kind {
                PointerType::Mouse => {
                    if session
                        .sources
                        .values()
                        .any(|source| source.kind == PointerType::Mouse)
                    {
                        return Err(Throw::unsupported("test_driver.Actions:second-mouse"));
                    }
                    PointerId::MOUSE
                }
                _ => {
                    let taken: HashSet<i32> = session
                        .sources
                        .values()
                        .filter(|source| source.kind != PointerType::Mouse)
                        .map(|source| source.id.0)
                        .collect();
                    let mut id = FIRST_NON_MOUSE_POINTER_ID;
                    while taken.contains(&id) {
                        id = id
                            .checked_add(1)
                            .ok_or_else(|| Throw::unsupported("test_driver.Actions:pointer-ids"))?;
                    }
                    PointerId(id)
                }
            };
            let source = Rc::new(PointerSource {
                kind: declared.kind,
                id,
                position: Cell::new((0.0, 0.0)),
                pressed: Cell::new(false),
            });
            session
                .sources
                .insert(declared.name.clone(), source.clone());
            Ok(source)
        })
    }

    /// Dispatch the tick at the front of the actions queue, if any: called
    /// once per frame, before its rendering steps. A tick's events are
    /// dispatched and the UI work they made ready runs before the next tick
    /// (WebDriver 15.6, "dispatch actions inner"). The tick leaves the queue
    /// only afterwards, so that a `send()` its listeners make waits behind
    /// it. After the last tick of a `send()` its promise resolves; a tick
    /// that fails rejects it and drops the rest of its ticks. The `send()`s
    /// that waited for it with nothing to dispatch resolve next.
    pub(super) fn run_input_tick(&self) {
        let next = self
            .0
            .pending_input
            .borrow()
            .front()
            .map(|tick| (tick.source.clone(), tick.action.clone(), tick.sent.clone()));
        let Some((source, action, sent)) = next else {
            return;
        };
        let outcome = self.dispatch_action(&source, &action);
        let finished = {
            let mut pending = self.0.pending_input.borrow_mut();
            let mut followers = Vec::new();
            let mut finished = false;
            match outcome {
                Ok(()) => {
                    if pending
                        .front()
                        .is_some_and(|tick| Rc::ptr_eq(&tick.sent, &sent))
                    {
                        if let Some(tick) = pending.pop_front() {
                            finished = tick.last;
                            followers = tick.followers;
                        }
                    }
                }
                Err(_) => {
                    while pending
                        .front()
                        .is_some_and(|tick| Rc::ptr_eq(&tick.sent, &sent))
                    {
                        if let Some(tick) = pending.pop_front() {
                            followers.extend(tick.followers);
                        }
                    }
                    finished = true;
                }
            }
            finished.then_some(followers)
        };
        if let Some(followers) = finished {
            match outcome {
                Ok(()) => self.resolve_promise(&sent, Value::Undefined),
                Err(thrown) => self.settle(&sent, Err(thrown)),
            }
            for follower in followers {
                self.resolve_promise(&follower, Value::Undefined);
            }
        }
        self.checkpoint();
    }

    /// One tick's action for `source` (WebDriver 15.6.3, "Pointer actions").
    fn dispatch_action(&self, source: &PointerSource, action: &PointerAction) -> Result<(), Throw> {
        match action {
            PointerAction::Move { x, y, origin } => {
                let (x, y) = self.move_target(*x, *y, origin)?;
                // "Perform a pointer move": nothing is dispatched when the
                // pointer stays where it is, and a touch that is not in
                // contact cannot move (WebDriver allows a no-op for a pen or
                // touch without buttons; a pen still hovers). The move is
                // one move, not interpolated over the tick's duration.
                let moved = (x, y) != source.position.get();
                let hovering_touch = source.kind == PointerType::Touch && !source.pressed.get();
                source.position.set((x, y));
                if moved && !hovering_touch {
                    self.dispatch_pointer(source, PointerInputKind::Move)?;
                }
            }
            // "Dispatch a pointerDown action": a pressed button is not
            // pressed again.
            PointerAction::Down => {
                if !source.pressed.replace(true) {
                    self.dispatch_pointer(source, PointerInputKind::Down)?;
                }
            }
            // "Dispatch a pointerUp action": only a pressed button is
            // released.
            PointerAction::Up => {
                if source.pressed.replace(false) {
                    self.dispatch_pointer(source, PointerInputKind::Up)?;
                }
            }
        }
        Ok(())
    }

    /// A `pointerMove`'s viewport point (WebDriver 15.5, "get coordinates
    /// relative to an origin", and 15.6.3, "dispatch a pointerMove action"),
    /// resolved when the tick is dispatched.
    fn move_target(&self, x: f64, y: f64, origin: &Origin) -> Result<(f64, f64), Throw> {
        let (width, height) = self.viewport_size()?;
        let (x, y) = match origin {
            Origin::Viewport => (x, y),
            Origin::Element(element) => {
                // WebDriver 12, "Elements", "get a known element": an element
                // that is not connected is stale, and so is one
                // `Element::remove` destroyed, whose handle Div reports as
                // stale.
                let connected = element.is_connected();
                if connected.as_ref().err().is_some_and(is_destroyed) {
                    return Err(Throw::error("test_driver.Actions: stale element reference"));
                }
                let connected = connected
                    .map_err(|error| Throw::unsupported(format!("input:origin ({error:?})")))?;
                if !connected {
                    return Err(Throw::error("test_driver.Actions: stale element reference"));
                }
                let rects = element
                    .client_rects()
                    .map_err(|error| Throw::unsupported(format!("input:origin ({error:?})")))?;
                let Some((center_x, center_y)) = in_view_center(&rects, width, height) else {
                    return Err(Throw::unsupported("input:origin-without-box"));
                };
                (center_x + x, center_y + y)
            }
        };
        if !(0.0..=width).contains(&x) || !(0.0..=height).contains(&y) {
            return Err(Throw::error(
                "test_driver.Actions: move target out of bounds",
            ));
        }
        Ok((x, y))
    }

    /// The viewport's size in CSS pixels: the web's `innerWidth` and
    /// `innerHeight`, which WebDriver's bounds use.
    fn viewport_size(&self) -> Result<(f64, f64), Throw> {
        let viewport = self
            .document()
            .viewport()
            .map_err(|error| Throw::unsupported(format!("input:viewport ({error:?})")))?;
        Ok((viewport.logical_width(), viewport.logical_height()))
    }

    /// Give Div one input of `source` at its position: button 0 (the main
    /// button, or a pen's or finger's contact), no modifiers (no key source),
    /// no pressure (WebDriver: properties the action does not set take the
    /// value of hardware without them), and the runner's virtual time as the
    /// input's time, which Div uses for a touch's fling speed. The click
    /// count is left to Div's document (see the module documentation's
    /// gaps). Then run the UI work it made ready, as a real input does.
    fn dispatch_pointer(
        &self,
        source: &PointerSource,
        kind: PointerInputKind,
    ) -> Result<(), Throw> {
        let (x, y) = source.position.get();
        let input = PointerInput {
            pointer_id: source.id,
            pointer_type: source.kind,
            kind,
            x: x as f32,
            y: y as f32,
            button: MouseButton::Main,
            modifiers: Modifiers::NONE,
            pressure: None,
            click_count: None,
            time_ms: Some(self.0.now_ms.get()),
        };
        self.document()
            .dispatch_pointer_input(input)
            .map_err(|error| Throw::unsupported(format!("input:dispatch ({error:?})")))?;
        self.0
            .app
            .borrow_mut()
            .headless()
            .run_ready_tasks()
            .map_err(|error| Throw::unsupported(format!("input:tasks ({error:?})")))
    }

    /// Use this runtime's [`Session`], made empty the first time. Sessions
    /// of runtimes that were dropped are let go first. `use_it` must not run
    /// script.
    fn with_session<T>(&self, use_it: impl FnOnce(&mut Session) -> T) -> T {
        SESSIONS.with(|sessions| {
            let mut sessions = sessions.borrow_mut();
            sessions.retain(|session| session.runtime.strong_count() > 0);
            let index = match sessions
                .iter()
                .position(|session| std::ptr::eq(session.runtime.as_ptr(), Rc::as_ptr(&self.0)))
            {
                Some(index) => index,
                None => {
                    sessions.push(Session {
                        runtime: Rc::downgrade(&self.0),
                        sources: HashMap::new(),
                        registrations: HashMap::new(),
                    });
                    sessions.len() - 1
                }
            };
            use_it(&mut sessions[index])
        })
    }
}

/// `addPointer(name, pointerType, set)`: the builder's one pointer source,
/// which becomes its default (testdriver documentation, `Actions.addPointer`;
/// WebDriver 15.2.3 for the subtypes). `set` may be omitted or `true`.
fn add_pointer(_: &Rt, actions: &Rc<Actions>, args: Vec<Value>) -> Res {
    let mut args = args.into_iter();
    let Some(Value::Str(name)) = args.next() else {
        return Err(Throw::unsupported("test_driver.Actions.addPointer(name)"));
    };
    let kind = match args.next() {
        Some(Value::Str(kind)) => match &*kind {
            "mouse" => PointerType::Mouse,
            "pen" => PointerType::Pen,
            "touch" => PointerType::Touch,
            other => {
                return Err(Throw::unsupported(format!(
                    "test_driver.Actions.addPointer(pointerType:{other})"
                )))
            }
        },
        _ => {
            return Err(Throw::unsupported(
                "test_driver.Actions.addPointer(pointerType)",
            ))
        }
    };
    if !matches!(
        args.next(),
        None | Some(Value::Undefined) | Some(Value::Bool(true))
    ) {
        return Err(Throw::unsupported("test_driver.Actions.addPointer(set)"));
    }
    if args.any(|extra| !matches!(extra, Value::Undefined)) {
        return Err(Throw::unsupported(
            "test_driver.Actions.addPointer(arguments)",
        ));
    }
    let mut pointer = actions.pointer.borrow_mut();
    if pointer.is_some() {
        return Err(Throw::unsupported("test_driver.Actions:second-pointer"));
    }
    *pointer = Some(Declared { name, kind });
    drop(pointer);
    Ok(builder(actions))
}

/// `pointerMove(x, y, {origin})`: `origin` is `"viewport"` (the default,
/// WebDriver 15.5 "process a pointer move action") or an element, in an
/// options object as the documentation's example passes it. Another origin,
/// another member of the options, or a positional origin is not translated.
fn pointer_move(rt: &Rt, actions: &Rc<Actions>, args: Vec<Value>) -> Res {
    let mut args = args.into_iter();
    let coordinate = |value: Option<Value>| match value {
        Some(Value::Number(number)) if number.is_finite() => Ok(number),
        _ => Err(Throw::unsupported("test_driver.Actions.pointerMove(x, y)")),
    };
    let x = coordinate(args.next())?;
    let y = coordinate(args.next())?;
    let origin = match args.next() {
        None | Some(Value::Undefined) => Origin::Viewport,
        Some(Value::Object(object)) if !object.array && object.record.is_none() => {
            let properties = object.properties.borrow();
            let mut origin = Origin::Viewport;
            for (name, value) in properties.iter() {
                if &**name != "origin" {
                    return Err(Throw::unsupported(format!(
                        "test_driver.Actions.pointerMove(option:{name})"
                    )));
                }
                origin = match value {
                    Value::Undefined => Origin::Viewport,
                    Value::Str(text) if &**text == "viewport" => Origin::Viewport,
                    Value::Host(Host::Element(element)) => Origin::Element(element.clone()),
                    other => {
                        return Err(Throw::unsupported(format!(
                            "test_driver.Actions.pointerMove(origin:{})",
                            describe(rt, other)
                        )))
                    }
                };
            }
            origin
        }
        Some(other) => {
            return Err(Throw::unsupported(format!(
                "test_driver.Actions.pointerMove(options:{})",
                other.kind()
            )))
        }
    };
    if args.any(|extra| !matches!(extra, Value::Undefined)) {
        return Err(Throw::unsupported(
            "test_driver.Actions.pointerMove(arguments)",
        ));
    }
    require_pointer(actions)?;
    actions
        .actions
        .borrow_mut()
        .push(PointerAction::Move { x, y, origin });
    Ok(builder(actions))
}

/// `pointerDown()` and `pointerUp()`: press or release the main button.
/// Chromium's record of `pointerup_after_pointerdown_target_removed.html`
/// passes, and its test waits for a `click`, which only the main button
/// makes. The documentation lists `button` and `sourceName` as positional
/// parameters, yet its example passes `pointerMove`'s origin in an options
/// object, so their call shape is not settled; it also calls `button` a
/// string, where WebDriver has an integer. Any argument is not translated.
fn press(_: &Rt, actions: &Rc<Actions>, args: Vec<Value>, action: PointerAction) -> Res {
    if args.iter().any(|arg| !matches!(arg, Value::Undefined)) {
        return Err(Throw::unsupported(
            "test_driver.Actions.pointerDown/Up(arguments)",
        ));
    }
    require_pointer(actions)?;
    actions.actions.borrow_mut().push(action);
    Ok(builder(actions))
}

/// Check that the builder has the pointer source its actions are for: the
/// one `addPointer` named is the default (testdriver documentation,
/// `Actions.addPointer`).
fn require_pointer(actions: &Actions) -> Result<(), Throw> {
    if actions.pointer.borrow().is_some() {
        Ok(())
    } else {
        Err(Throw::unsupported("test_driver.Actions:default-pointer"))
    }
}

/// The builder itself, which its methods return for chaining (testdriver
/// documentation, "Actions": "These return the Actions object itself").
fn builder(actions: &Rc<Actions>) -> Value {
    Value::Host(Host::Actions(actions.clone()))
}

/// A short description of a value for an unsupported reason.
fn describe(rt: &Rt, value: &Value) -> String {
    match value {
        Value::Str(_) | Value::Number(_) | Value::Bool(_) => rt
            .to_string(value)
            .unwrap_or_else(|_| value.kind().to_owned()),
        other => other.kind().to_owned(),
    }
}

/// Whether a node query failed because Div destroyed the node.
fn is_destroyed(error: &div::Error) -> bool {
    matches!(error, div::Error::Engine(div::EngineError::StaleHandle))
}

/// Where registration `id` is in `listeners`. They are in the order of their
/// ids: each is pushed with the next id, and removing one keeps the order.
fn listener_index(listeners: &[Registered], id: u64) -> Option<usize> {
    listeners
        .binary_search_by_key(&id, |listener| listener.id)
        .ok()
}

/// An event's current target, which is also its listener's `this`: the
/// element whose listener is running (`div::Event::current_target`), or
/// `null` once the dispatch is over (Div clears it then, and its phase is
/// none). During a dispatch Div reports none only for an element it
/// destroyed; what the web gives then is not in this slice's sources.
fn current_target(event: &Event) -> Res {
    match (event.current_target(), event.phase()) {
        (Some(element), _) => Ok(Value::Host(Host::Element(element))),
        (None, None) => Ok(Value::Null),
        (None, Some(_)) => Err(Throw::unsupported("surface:Event.currentTarget(destroyed)")),
    }
}

/// An element's in-view center point (WebDriver 12.1, "Interactability"):
/// the center of the part of its first client rectangle with a non-zero
/// width and height (or of its first one) inside the initial viewport of
/// `width` by `height`, rounded down. `None` when it has no rectangle.
fn in_view_center(rects: &[Rect], width: f64, height: f64) -> Option<(f64, f64)> {
    let rect = rects
        .iter()
        .find(|rect| rect.width != 0.0 && rect.height != 0.0)
        .or_else(|| rects.first())?;
    let (x, y) = (f64::from(rect.x), f64::from(rect.y));
    let (w, h) = (f64::from(rect.width), f64::from(rect.height));
    let left = x.min(x + w).max(0.0);
    let right = x.max(x + w).min(width);
    let top = y.min(y + h).max(0.0);
    let bottom = y.max(y + h).min(height);
    Some((
        ((left + right) / 2.0).floor(),
        ((top + bottom) / 2.0).floor(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    type Log = Rc<RefCell<Vec<String>>>;
    type Slot = Rc<RefCell<Option<Result<Value, Throw>>>>;

    /// A page that loaded the three helpers, with one 100×50 `div`.
    fn page() -> (Rt, Element) {
        let rt = Rt::new(None);
        for helper in [TESTDRIVER, TESTDRIVER_ACTIONS, POINTEREVENT_SUPPORT] {
            rt.load_helper(helper);
        }
        let target = sized_box(&rt, None);
        (rt, target)
    }

    /// A 100×50 `div` appended to `parent` (the body when None).
    fn sized_box(rt: &Rt, parent: Option<&Element>) -> Element {
        let element = rt.element("div", &[], parent).unwrap();
        rt.set_style(&element, "width", &Value::str("100px"))
            .unwrap();
        rt.set_style(&element, "height", &Value::str("50px"))
            .unwrap();
        element
    }

    fn host(element: &Element) -> Value {
        Value::Host(Host::Element(element.clone()))
    }

    /// A listener that logs `type(eventPhase)`, as the pointer events tests'
    /// `logEvent` does.
    fn logger(log: &Log) -> Value {
        let log = log.clone();
        Value::function("logEvent", move |rt, _, args| {
            let event = args.into_iter().next().unwrap_or_default();
            let kind = rt.to_string(&rt.get(&event, "type")?)?;
            let phase = rt.to_string(&rt.get(&event, "eventPhase")?)?;
            log.borrow_mut().push(format!("{kind}({phase})"));
            Ok(Value::Undefined)
        })
    }

    /// A callback that logs `text`.
    fn note(log: &Log, text: &'static str) -> Value {
        let log = log.clone();
        Value::function("", move |_, _, _| {
            log.borrow_mut().push(text.to_owned());
            Ok(Value::Undefined)
        })
    }

    fn listen(rt: &Rt, element: &Element, kind: &str, callback: Value) -> Res {
        rt.add_event_listener(element, vec![Value::str(kind), callback])
    }

    fn center(element: &Element) -> (f32, f32) {
        let rect = element.bounding_rect().unwrap().unwrap();
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    /// Div's mouse input, without `test_driver`.
    fn mouse(rt: &Rt, kind: PointerInputKind, (x, y): (f32, f32)) {
        rt.document()
            .dispatch_pointer_input(PointerInput::mouse(kind, x, y))
            .unwrap();
    }

    fn click(rt: &Rt, at: (f32, f32)) {
        for kind in [
            PointerInputKind::Move,
            PointerInputKind::Down,
            PointerInputKind::Up,
        ] {
            mouse(rt, kind, at);
        }
    }

    fn is_unsupported(result: Res) -> bool {
        matches!(result, Err(Throw::Unsupported(_)))
    }

    fn promise_of(promise: &Value) -> Rc<JsPromise> {
        match promise {
            Value::Host(Host::Promise(promise)) => promise.clone(),
            _ => panic!("not a promise"),
        }
    }

    /// Where a promise's settlement is recorded once it settles.
    fn settlement(rt: &Rt, promise: &Value) -> Slot {
        let slot = Slot::default();
        let out = slot.clone();
        rt.add_reaction(
            &promise_of(promise),
            Box::new(move |_, settled| *out.borrow_mut() = Some(settled)),
        );
        slot
    }

    /// Log `name` when `promise` settles.
    fn on_settled(rt: &Rt, promise: &Value, log: &Log, name: &'static str) {
        let log = log.clone();
        rt.add_reaction(
            &promise_of(promise),
            Box::new(move |_, _| log.borrow_mut().push(name.to_owned())),
        );
    }

    fn call(rt: &Rt, object: &Value, name: &str, args: Vec<Value>) -> Value {
        rt.call_method(object, name, args).unwrap()
    }

    fn new_actions(rt: &Rt) -> Value {
        let constructor = rt.test_driver_member("Actions").unwrap();
        rt.construct(&constructor, Vec::new()).unwrap()
    }

    /// `new test_driver.Actions().addPointer(name, kind)`.
    fn named_actions(rt: &Rt, name: &str, kind: &str) -> Value {
        call(
            rt,
            &new_actions(rt),
            "addPointer",
            vec![Value::str(name), Value::str(kind)],
        )
    }

    /// `new test_driver.Actions().addPointer("p", kind)`.
    fn actions(rt: &Rt, kind: &str) -> Value {
        named_actions(rt, "p", kind)
    }

    fn move_to(rt: &Rt, actions: &Value, element: &Element) -> Value {
        let origin = Value::object(vec![("origin", host(element))]);
        call(
            rt,
            actions,
            "pointerMove",
            vec![Value::Number(0.0), Value::Number(0.0), origin],
        )
    }

    /// Move to `element`, press and release.
    fn tap(rt: &Rt, actions: &Value, element: &Element) -> Value {
        let actions = move_to(rt, actions, element);
        call(rt, &actions, "pointerDown", Vec::new());
        call(rt, &actions, "pointerUp", Vec::new())
    }

    fn frames(rt: &Rt, count: usize) {
        for _ in 0..count {
            rt.frame();
        }
    }

    /// Why the page stopped as unsupported, if it did.
    fn unsupported_reason(rt: &Rt) -> Option<String> {
        rt.0.unsupported.borrow().clone()
    }

    /// The pointer type and id of each `pointerdown` at `element`, as Div
    /// reports them.
    fn pointer_downs(element: &Element) -> Rc<RefCell<Vec<(PointerType, PointerId)>>> {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let out = seen.clone();
        element
            .on_with("pointerdown", ListenerOptions::default(), move |event| {
                if let Some(info) = event.pointer_info() {
                    out.borrow_mut().push((info.pointer_type, info.pointer_id));
                }
            })
            .unwrap();
        seen
    }

    #[test]
    fn a_listener_gets_the_event_with_the_element_as_this() {
        let (rt, target) = page();
        let log = Log::default();
        let saved = Rc::new(RefCell::new(Value::Undefined));
        let callback = {
            let (log, saved, element) = (log.clone(), saved.clone(), host(&target));
            Value::function("", move |rt, this, args| {
                let event = args.into_iter().next().unwrap_or_default();
                let kind = rt.to_string(&rt.get(&event, "type")?)?;
                let phase = rt.to_string(&rt.get(&event, "eventPhase")?)?;
                let target = rt.strict_equals(&rt.get(&event, "target")?, &element)?;
                let current = rt.strict_equals(&rt.get(&event, "currentTarget")?, &element)?;
                let this = rt.strict_equals(&this, &element)?;
                log.borrow_mut()
                    .push(format!("{kind}({phase}) {target} {current} {this}"));
                *saved.borrow_mut() = event;
                Ok(Value::Undefined)
            })
        };
        listen(&rt, &target, "pointerdown", callback).unwrap();
        rt.frame();
        let at = center(&target);
        mouse(&rt, PointerInputKind::Move, at);
        mouse(&rt, PointerInputKind::Down, at);
        assert_eq!(*log.borrow(), ["pointerdown(2) true true true"]);
        // After the dispatch the event is in no phase and has no current
        // target; its target stays.
        let event = saved.borrow().clone();
        assert_eq!(
            rt.to_number(&rt.get(&event, "eventPhase").unwrap())
                .unwrap(),
            0.0
        );
        assert!(matches!(
            rt.get(&event, "currentTarget").unwrap(),
            Value::Null
        ));
        assert!(rt
            .strict_equals(&rt.get(&event, "target").unwrap(), &host(&target))
            .unwrap());
        // Members no translated page reads are not translated.
        for key in [
            "pointerType",
            "pointerId",
            "button",
            "buttons",
            "detail",
            "bubbles",
            "preventDefault",
            "timeStamp",
        ] {
            assert!(is_unsupported(rt.get(&event, key)), "{key}");
        }
    }

    #[test]
    fn an_ancestor_hears_the_event_in_the_bubble_phase() {
        let (rt, parent) = page();
        let child = sized_box(&rt, Some(&parent));
        let log = Log::default();
        listen(&rt, &parent, "pointerdown", logger(&log)).unwrap();
        listen(&rt, &child, "pointerdown", logger(&log)).unwrap();
        rt.frame();
        let at = center(&child);
        mouse(&rt, PointerInputKind::Move, at);
        mouse(&rt, PointerInputKind::Down, at);
        assert_eq!(*log.borrow(), ["pointerdown(2)", "pointerdown(3)"]);
    }

    /// A page whose box's `pointerdown` listener removes the box, then reads
    /// `key` of its event: why the page stopped.
    fn read_after_removal(key: &'static str) -> Option<String> {
        let (rt, target) = page();
        let read = Value::function("", move |rt, _, args| {
            let event = args.into_iter().next().unwrap_or_default();
            let element = rt.get(&event, key)?;
            rt.call_method(&element, "remove", Vec::new())?;
            rt.get(&event, key)?;
            Ok(Value::Undefined)
        });
        listen(&rt, &target, "pointerdown", read).unwrap();
        rt.frame();
        let at = center(&target);
        mouse(&rt, PointerInputKind::Move, at);
        mouse(&rt, PointerInputKind::Down, at);
        unsupported_reason(&rt)
    }

    #[test]
    fn a_destroyed_target_or_current_target_is_not_translated() {
        assert_eq!(
            read_after_removal("target").as_deref(),
            Some("surface:Event.target(destroyed)")
        );
        assert_eq!(
            read_after_removal("currentTarget").as_deref(),
            Some("surface:Event.currentTarget(destroyed)")
        );
    }

    #[test]
    fn a_once_listener_runs_once_and_can_be_added_again() {
        let (rt, target) = page();
        let log = Log::default();
        let callback = logger(&log);
        let once = || Value::object(vec![("once", Value::Bool(true))]);
        let add = |callback: &Value| {
            rt.add_event_listener(&target, vec![Value::str("click"), callback.clone(), once()])
        };
        add(&callback).unwrap();
        rt.frame();
        let at = center(&target);
        click(&rt, at);
        click(&rt, at);
        assert_eq!(*log.borrow(), ["click(2)"]);
        // It left the element's listeners when it ran.
        add(&callback).unwrap();
        click(&rt, at);
        assert_eq!(*log.borrow(), ["click(2)", "click(2)"]);
    }

    #[test]
    fn registrations_the_sources_do_not_settle_are_unsupported() {
        let (rt, target) = page();
        let callback = logger(&Log::default());
        listen(&rt, &target, "click", callback.clone()).unwrap();
        // The DOM Standard's rules for these are not in this slice's sources.
        assert!(is_unsupported(listen(
            &rt,
            &target,
            "click",
            callback.clone()
        )));
        assert!(is_unsupported(listen(&rt, &target, "click", Value::Null)));
        assert!(is_unsupported(listen(
            &rt,
            &target,
            "click",
            Value::object(vec![("handleEvent", callback.clone())])
        )));
        assert!(is_unsupported(
            rt.add_event_listener(&target, vec![Value::str("click")])
        ));
        for options in [
            Value::Bool(true),
            Value::object(vec![("capture", Value::Bool(false))]),
            Value::object(vec![
                ("once", Value::Bool(true)),
                ("passive", Value::Bool(true)),
            ]),
            Value::object(vec![("signal", Value::Null)]),
        ] {
            let args = vec![Value::str("pointerup"), logger(&Log::default()), options];
            assert!(is_unsupported(rt.add_event_listener(&target, args)));
        }
        // Another type, or another callback, is another listener.
        listen(&rt, &target, "mouseup", callback.clone()).unwrap();
        listen(&rt, &target, "click", logger(&Log::default())).unwrap();
        // A registration on an element Div destroyed is let go when its
        // callback is next added for the same type.
        let doomed = sized_box(&rt, None);
        listen(&rt, &doomed, "click", callback.clone()).unwrap();
        let before = rt.0.listeners.borrow().len();
        doomed.remove().unwrap();
        let other = sized_box(&rt, None);
        listen(&rt, &other, "click", callback).unwrap();
        assert_eq!(rt.0.listeners.borrow().len(), before);
    }

    #[test]
    fn what_a_listener_throws_is_reported_and_microtasks_run_after_it() {
        let (rt, target) = page();
        let log = Log::default();
        let first = {
            let later = note(&log, "microtask");
            let log = log.clone();
            Value::function("", move |rt, _, _| {
                log.borrow_mut().push("pointerdown".to_owned());
                let resolved = Value::Host(Host::Promise(rt.promise_resolve(Value::Undefined)));
                rt.call_method(&resolved, "then", vec![later.clone()])?;
                Err(Throw::error("Error: thrown by a listener"))
            })
        };
        listen(&rt, &target, "pointerdown", first).unwrap();
        listen(&rt, &target, "mousedown", note(&log, "mousedown")).unwrap();
        rt.frame();
        let at = center(&target);
        mouse(&rt, PointerInputKind::Move, at);
        mouse(&rt, PointerInputKind::Down, at);
        assert_eq!(*log.borrow(), ["pointerdown", "microtask", "mousedown"]);
        assert_eq!(
            rt.0.harness_error.borrow().as_deref(),
            Some("Error: thrown by a listener")
        );
    }

    #[test]
    fn a_nested_listener_leaves_the_checkpoint_to_the_outermost_one() {
        let (rt, target) = page();
        let log = Log::default();
        listen(&rt, &target, "ping", note(&log, "ping")).unwrap();
        let outer = {
            let (later, log, target) = (note(&log, "microtask"), log.clone(), target.clone());
            Value::function("", move |rt, _, _| {
                let resolved = Value::Host(Host::Promise(rt.promise_resolve(Value::Undefined)));
                rt.call_method(&resolved, "then", vec![later.clone()])?;
                // Div dispatches a distinct event inside this one.
                rt.document()
                    .dispatch_event(&target, &Event::new("ping", false, false))
                    .map_err(|error| Throw::error(format!("{error:?}")))?;
                log.borrow_mut().push("after".to_owned());
                Ok(Value::Undefined)
            })
        };
        listen(&rt, &target, "pointerdown", outer).unwrap();
        rt.frame();
        let at = center(&target);
        mouse(&rt, PointerInputKind::Move, at);
        mouse(&rt, PointerInputKind::Down, at);
        assert_eq!(*log.borrow(), ["ping", "after", "microtask"]);
    }

    #[test]
    fn get_event_resolves_with_the_first_such_event() {
        let (rt, target) = page();
        let get_event = rt.global("getEvent").unwrap();
        let promise = rt
            .call(
                &get_event,
                Value::Undefined,
                vec![Value::str("click"), host(&target)],
            )
            .unwrap();
        let slot = settlement(&rt, &promise);
        rt.frame();
        assert!(slot.borrow().is_none());
        click(&rt, center(&target));
        let event = match slot.borrow_mut().take() {
            Some(Ok(event)) => event,
            _ => panic!("getEvent's promise did not resolve"),
        };
        assert_eq!(
            rt.to_string(&rt.get(&event, "type").unwrap()).unwrap(),
            "click"
        );
        let with_test = vec![Value::str("click"), host(&target), Value::Null];
        assert!(is_unsupported(rt.call(
            &get_event,
            Value::Undefined,
            with_test
        )));
        let at_window = vec![Value::str("click"), Value::Host(Host::Window)];
        assert!(is_unsupported(rt.call(
            &get_event,
            Value::Undefined,
            at_window
        )));
    }

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn the_in_view_center_point_is_webdrivers() {
        fn center(rects: &[Rect]) -> Option<(f64, f64)> {
            in_view_center(rects, 800.0, 600.0)
        }
        assert_eq!(center(&[rect(10.0, 20.0, 100.0, 50.0)]), Some((60.0, 45.0)));
        // Clipped to the viewport, then rounded down.
        assert_eq!(
            center(&[rect(-20.0, -10.0, 100.0, 50.0)]),
            Some((40.0, 20.0))
        );
        assert_eq!(
            center(&[rect(700.0, 580.0, 200.0, 50.0)]),
            Some((750.0, 590.0))
        );
        assert_eq!(center(&[rect(0.0, 0.0, 5.0, 3.0)]), Some((2.0, 1.0)));
        assert_eq!(center(&[rect(50.0, 0.0, -20.0, 10.0)]), Some((40.0, 5.0)));
        // The first rectangle with an area, else the first.
        let empty_first = [rect(0.0, 0.0, 0.0, 10.0), rect(10.0, 10.0, 20.0, 20.0)];
        assert_eq!(center(&empty_first), Some((20.0, 20.0)));
        assert_eq!(center(&[rect(4.0, 6.0, 0.0, 0.0)]), Some((4.0, 6.0)));
        assert_eq!(center(&[]), None);
    }

    #[test]
    fn a_sequence_dispatches_one_tick_per_frame_and_then_resolves() {
        let (rt, target) = page();
        let log = Log::default();
        for kind in ["pointermove", "pointerdown", "pointerup"] {
            listen(&rt, &target, kind, logger(&log)).unwrap();
        }
        let actions = tap(&rt, &actions(&rt, "mouse"), &target);
        let slot = settlement(&rt, &call(&rt, &actions, "send", Vec::new()));
        assert!(log.borrow().is_empty());
        let mut seen = Vec::new();
        for _ in 0..3 {
            assert!(slot.borrow().is_none());
            rt.frame();
            seen.push(log.borrow().len());
        }
        assert_eq!(seen, [1, 2, 3]);
        assert_eq!(
            *log.borrow(),
            ["pointermove(2)", "pointerdown(2)", "pointerup(2)"]
        );
        assert!(matches!(&*slot.borrow(), Some(Ok(Value::Undefined))));
    }

    #[test]
    fn moves_go_to_the_in_view_center_or_the_viewport_point() {
        let (rt, first) = page();
        let second = sized_box(&rt, None);
        let log = Log::default();
        listen(&rt, &first, "pointerdown", logger(&log)).unwrap();
        listen(&rt, &second, "mousedown", logger(&log)).unwrap();
        rt.frame();
        let (x, y) = center(&first);
        let actions = actions(&rt, "mouse");
        call(
            &rt,
            &actions,
            "pointerMove",
            vec![Value::Number(f64::from(x)), Value::Number(f64::from(y))],
        );
        call(&rt, &actions, "pointerDown", Vec::new());
        call(&rt, &actions, "pointerUp", Vec::new());
        // From the second box's center, 10px down stays in it.
        let origin = Value::object(vec![("origin", host(&second))]);
        call(
            &rt,
            &actions,
            "pointerMove",
            vec![Value::Number(0.0), Value::Number(10.0), origin],
        );
        call(&rt, &actions, "pointerDown", Vec::new());
        call(&rt, &actions, "pointerUp", Vec::new());
        call(&rt, &actions, "send", Vec::new());
        frames(&rt, 6);
        assert_eq!(*log.borrow(), ["pointerdown(2)", "mousedown(2)"]);
    }

    #[test]
    fn a_pressed_button_is_not_pressed_again() {
        let (rt, target) = page();
        let log = Log::default();
        for kind in ["pointerdown", "pointerup"] {
            listen(&rt, &target, kind, logger(&log)).unwrap();
        }
        let actions = move_to(&rt, &actions(&rt, "mouse"), &target);
        for name in ["pointerDown", "pointerDown", "pointerUp", "pointerUp"] {
            call(&rt, &actions, name, Vec::new());
        }
        call(&rt, &actions, "send", Vec::new());
        frames(&rt, 5);
        assert_eq!(*log.borrow(), ["pointerdown(2)", "pointerup(2)"]);
    }

    #[test]
    fn a_touch_moves_only_in_contact_and_a_pen_hovers() {
        for (kind, pointer_type, expected) in [
            (
                "touch",
                PointerType::Touch,
                vec!["pointerdown(2)", "pointerup(2)"],
            ),
            (
                "pen",
                PointerType::Pen,
                vec!["pointermove(2)", "pointerdown(2)", "pointerup(2)"],
            ),
        ] {
            let (rt, target) = page();
            let log = Log::default();
            for name in ["pointermove", "pointerdown", "pointerup"] {
                listen(&rt, &target, name, logger(&log)).unwrap();
            }
            let downs = pointer_downs(&target);
            let actions = tap(&rt, &actions(&rt, kind), &target);
            call(&rt, &actions, "send", Vec::new());
            frames(&rt, 3);
            assert_eq!(*log.borrow(), expected, "{kind}");
            // WebDriver's "get a pointer id" gives the first pen or touch 2.
            assert_eq!(*downs.borrow(), [(pointer_type, PointerId(2))], "{kind}");
        }
    }

    #[test]
    fn builders_share_the_pages_pointer_sources() {
        let (rt, target) = page();
        let log = Log::default();
        for kind in ["pointermove", "pointerdown", "pointerup"] {
            listen(&rt, &target, kind, logger(&log)).unwrap();
        }
        // One builder presses; another, naming the same source, releases.
        let press = move_to(&rt, &actions(&rt, "mouse"), &target);
        let press = call(&rt, &press, "pointerDown", Vec::new());
        call(&rt, &press, "send", Vec::new());
        let release = call(&rt, &actions(&rt, "mouse"), "pointerUp", Vec::new());
        call(&rt, &release, "send", Vec::new());
        // A third starts where the source is, so this move is no move.
        let (x, y) = center(&target);
        let still = call(
            &rt,
            &actions(&rt, "mouse"),
            "pointerMove",
            vec![
                Value::Number(f64::from(x).floor()),
                Value::Number(f64::from(y).floor()),
            ],
        );
        call(&rt, &still, "send", Vec::new());
        frames(&rt, 4);
        assert_eq!(
            *log.borrow(),
            ["pointermove(2)", "pointerdown(2)", "pointerup(2)"]
        );
    }

    #[test]
    fn each_pen_or_touch_source_gets_the_smallest_free_id() {
        let (rt, target) = page();
        let downs = pointer_downs(&target);
        for name in ["p", "q", "p"] {
            let actions = tap(&rt, &named_actions(&rt, name, "pen"), &target);
            call(&rt, &actions, "send", Vec::new());
        }
        frames(&rt, 9);
        let ids: Vec<PointerId> = downs.borrow().iter().map(|(_, id)| *id).collect();
        assert_eq!(ids, [PointerId(2), PointerId(3), PointerId(2)]);
        // The source keeps its subtype, and Div has one mouse.
        let pen_as_touch = tap(&rt, &named_actions(&rt, "p", "touch"), &target);
        assert!(is_unsupported(rt.call_method(
            &pen_as_touch,
            "send",
            Vec::new()
        )));
        let first_mouse = tap(&rt, &named_actions(&rt, "m", "mouse"), &target);
        call(&rt, &first_mouse, "send", Vec::new());
        let second_mouse = tap(&rt, &named_actions(&rt, "n", "mouse"), &target);
        assert!(is_unsupported(rt.call_method(
            &second_mouse,
            "send",
            Vec::new()
        )));
    }

    #[test]
    fn a_move_out_of_the_viewport_rejects_and_drops_the_rest() {
        let (rt, target) = page();
        let log = Log::default();
        listen(&rt, &target, "pointerdown", logger(&log)).unwrap();
        let actions = actions(&rt, "mouse");
        call(
            &rt,
            &actions,
            "pointerMove",
            vec![Value::Number(801.0), Value::Number(0.0)],
        );
        call(&rt, &actions, "pointerDown", Vec::new());
        let slot = settlement(&rt, &call(&rt, &actions, "send", Vec::new()));
        rt.frame();
        assert!(matches!(&*slot.borrow(), Some(Err(Throw::Error(_)))));
        assert!(rt.0.pending_input.borrow().is_empty());
        frames(&rt, 2);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_detached_or_removed_origin_is_a_stale_element() {
        for destroy in [false, true] {
            let (rt, target) = page();
            let actions = move_to(&rt, &actions(&rt, "mouse"), &target);
            let slot = settlement(&rt, &call(&rt, &actions, "send", Vec::new()));
            if destroy {
                target.remove().unwrap();
            } else {
                target.detach().unwrap();
            }
            rt.frame();
            assert!(
                matches!(&*slot.borrow(), Some(Err(Throw::Error(_)))),
                "destroyed: {destroy}"
            );
        }
    }

    #[test]
    fn sends_queue_behind_each_other() {
        let (rt, target) = page();
        let first = move_to(&rt, &actions(&rt, "mouse"), &target);
        call(&rt, &first, "pointerDown", Vec::new());
        let second = call(&rt, &actions(&rt, "mouse"), "pointerUp", Vec::new());
        let first = settlement(&rt, &call(&rt, &first, "send", Vec::new()));
        let second = settlement(&rt, &call(&rt, &second, "send", Vec::new()));
        frames(&rt, 2);
        assert!(first.borrow().is_some() && second.borrow().is_none());
        rt.frame();
        assert!(second.borrow().is_some());
    }

    #[test]
    fn an_empty_send_waits_for_the_actions_queue() {
        let (rt, target) = page();
        let order = Log::default();
        let actions = tap(&rt, &actions(&rt, "mouse"), &target);
        // A listener of the last tick sends an empty sequence.
        let during = {
            let order = order.clone();
            Value::function("", move |rt, _, _| {
                let constructor = rt.test_driver_member("Actions")?;
                let empty = rt.construct(&constructor, Vec::new())?;
                let sent = rt.call_method(&empty, "send", Vec::new())?;
                on_settled(rt, &sent, &order, "during");
                Ok(Value::Undefined)
            })
        };
        listen(&rt, &target, "pointerup", during).unwrap();
        on_settled(
            &rt,
            &call(&rt, &actions, "send", Vec::new()),
            &order,
            "sent",
        );
        // An empty sequence sent while ticks are queued waits for them.
        let queued = call(&rt, &new_actions(&rt), "send", Vec::new());
        on_settled(&rt, &queued, &order, "queued");
        rt.checkpoint();
        assert!(order.borrow().is_empty());
        frames(&rt, 3);
        assert_eq!(*order.borrow(), ["sent", "queued", "during"]);
        // With nothing queued it resolves at once.
        let idle = call(&rt, &new_actions(&rt), "send", Vec::new());
        on_settled(&rt, &idle, &order, "idle");
        rt.checkpoint();
        assert_eq!(order.borrow().last().map(String::as_str), Some("idle"));
    }

    #[test]
    fn options_the_sources_do_not_settle_are_unsupported() {
        let (rt, target) = page();
        let constructor = rt.test_driver_member("Actions").unwrap();
        assert!(is_unsupported(
            rt.construct(&constructor, vec![Value::Number(32.0)])
        ));
        assert!(is_unsupported(rt.test_driver_member("click")));
        let bare = new_actions(&rt);
        // Actions need a pointer source from `addPointer` first.
        assert!(is_unsupported(rt.call_method(
            &bare,
            "pointerDown",
            Vec::new()
        )));
        assert!(is_unsupported(rt.call_method(&bare, "addTick", Vec::new())));
        for args in [
            vec![Value::str("p"), Value::str("stylus")],
            vec![Value::str("p")],
            vec![Value::str("p"), Value::str("mouse"), Value::Bool(false)],
        ] {
            assert!(is_unsupported(rt.call_method(&bare, "addPointer", args)));
        }
        let actions = actions(&rt, "mouse");
        assert!(is_unsupported(rt.call_method(
            &actions,
            "addPointer",
            vec![Value::str("q"), Value::str("touch")]
        )));
        // A named source with no action.
        assert!(is_unsupported(rt.call_method(&actions, "send", Vec::new())));
        let at = |options: Value| vec![Value::Number(1.0), Value::Number(1.0), options];
        for options in [
            Value::object(vec![("origin", Value::str("pointer"))]),
            Value::object(vec![
                ("origin", host(&target)),
                ("duration", Value::Number(0.0)),
            ]),
            Value::object(vec![("sourceName", Value::str("p"))]),
            Value::str("viewport"),
        ] {
            assert!(is_unsupported(rt.call_method(
                &actions,
                "pointerMove",
                at(options)
            )));
        }
        assert!(is_unsupported(rt.call_method(
            &actions,
            "pointerMove",
            vec![Value::str("1"), Value::Number(1.0)]
        )));
        // `pointerDown` and `pointerUp` take no argument: neither a button
        // nor a positional source name.
        for args in [
            vec![Value::Number(0.0)],
            vec![Value::Undefined, Value::str("p")],
            vec![Value::Undefined, Value::Null],
        ] {
            assert!(is_unsupported(rt.call_method(
                &actions,
                "pointerDown",
                args.clone()
            )));
            assert!(is_unsupported(rt.call_method(&actions, "pointerUp", args)));
        }
        let viewport = Value::object(vec![("origin", Value::str("viewport"))]);
        rt.call_method(&actions, "pointerMove", at(viewport))
            .unwrap();
        // Without `testdriver-actions.js` there is no `test_driver.Actions`.
        let without = Rt::new(None);
        without.load_helper(TESTDRIVER);
        assert!(is_unsupported(without.test_driver_member("Actions")));
    }

    /// The statuses Chromium recorded for the subtests of `file`, from
    /// `chromium/pointerevents.json`.
    fn chromium_statuses(file: &str) -> Vec<String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("chromium/pointerevents.json");
        let text = std::fs::read_to_string(path).unwrap();
        let key = format!("\"{file}\": {{");
        let start = text
            .find(&key)
            .unwrap_or_else(|| panic!("{file} is recorded"));
        let record = &text[start..];
        let record = &record[..record.find("\"oracle\"").unwrap()];
        record
            .split("\"status\": \"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap_or_default().to_owned())
            .collect()
    }

    /// `pointerup_after_pointerdown_target_removed.html` with `kind`: the
    /// events its parent logs, and whether `done` was clicked.
    fn removed_target_log(kind: &str) -> (String, bool) {
        let (rt, parent) = page();
        let child = sized_box(&rt, Some(&parent));
        let done = sized_box(&rt, None);
        let log = Log::default();
        listen(&rt, &parent, "pointerup", logger(&log)).unwrap();
        listen(&rt, &parent, "mouseup", logger(&log)).unwrap();
        let remove = Value::function("", |rt, _, args| {
            let event = args.into_iter().next().unwrap_or_default();
            let target = rt.get(&event, "target")?;
            rt.call_method(&target, "remove", Vec::new())
        });
        let once = Value::object(vec![("once", Value::Bool(true))]);
        rt.add_event_listener(&child, vec![Value::str("pointerdown"), remove, once])
            .unwrap();
        let clicked = rt
            .get_event(vec![Value::str("click"), host(&done)])
            .unwrap();
        let clicked = settlement(&rt, &clicked);
        let actions = tap(&rt, &actions(&rt, kind), &parent);
        let actions = tap(&rt, &actions, &done);
        let sent = settlement(&rt, &call(&rt, &actions, "send", Vec::new()));
        frames(&rt, 6);
        assert!(matches!(&*sent.borrow(), Some(Ok(_))), "{kind}");
        let clicked = matches!(&*clicked.borrow(), Some(Ok(_)));
        let joined = log.borrow().join(",");
        (joined, clicked)
    }

    #[test]
    fn a_removed_pointerdown_target_matches_chromium() {
        // The test asserts this log after `done`'s click; Chromium 147
        // passes it for each pointer type.
        for kind in ["mouse", "pen", "touch"] {
            let file =
                format!("pointerevents/pointerup_after_pointerdown_target_removed.html?{kind}");
            assert_eq!(chromium_statuses(&file), ["PASS"], "{file}");
            let (log, clicked) = removed_target_log(kind);
            assert_eq!(log, "pointerup(2),mouseup(2)", "{kind}");
            assert!(clicked, "{kind}");
        }
    }
}
