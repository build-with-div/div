//! Proc macros for Div — JSX-like `view!` and `#[component]` attribute.

use proc_macro::TokenStream;

mod component;
mod css_macro;
mod css_place;
mod font_face_tokens;
mod style_macro;
mod stylesheet_macro;
mod svg_names;
mod typed_style_cases;
mod view;
mod view_attribute;
mod view_mistakes;

/// JSX-like declarative UI macro.
///
/// Generates Rust code that creates DOM elements, sets attributes and styles,
/// wires event handlers, and builds a reactive UI tree.
///
/// # Syntax
///
/// ```ignore
/// view! {
///     <div class="container">
///         <h1>"Hello!"</h1>
///         <button on:click=move |_| count.set(count.get() + 1)>
///             "Count: " {count.get()}
///         </button>
///     </div>
/// }
/// ```
///
/// ## Supported features
///
/// - Static HTML elements with children and self-closing tags
/// - String literal text nodes: `"text"`
/// - Expression children: `{expression}` (see below)
/// - Event handlers: `on:click=expr`
/// - Static styles: `style:width="100px"`
/// - Dynamic typed styles: `style:opacity={signal.get()}`
/// - Standard and boolean HTML attributes
/// - Component instantiation via PascalCase tags
/// - Multiple root nodes (returns a `Fragment`)
///
/// A tag that looks like a misspelt HTML element (`<buton>`), an element
/// `Element::create` refuses (`<script>`), an SVG element inside an HTML one,
/// `className` or `onclick`, and an attribute given twice are compile errors.
///
/// ## Components
///
/// On a component tag, `name=value` and `name="text"` set props. An
/// `on:event=handler` is attached to the element the component returns (each
/// top-level element of a fragment), so `<Button on:click=...>` handles
/// clicks on the button it renders. A component that returns no element (only
/// text, or nothing) panics when built with a listener; give it a handler
/// prop instead. `style:` and valueless attributes are compile errors
/// on a component: style the element it renders, or write `name=true`.
///
/// ## Expression children
///
/// A `{expression}` child shows text or a view, chosen by its type:
///
/// - Text (`ToString`, such as `{count.get()}` or `{name}`) becomes a text
///   node, re-run in an effect so it follows the signals it reads. Its
///   expression must be `'static`, as the effect keeps it.
/// - A view (`IntoView`: `ViewNode`, `Vec<ViewNode>`, `Option<..>`), such as
///   `{For(..)}`, `{Show(..)}`, `{children}` or
///   `{items.iter().map(..).collect::<Vec<_>>()}`, is built once and mounted
///   as itself. It may borrow locals.
///
/// A variable moves into the view, as text always did. A field or other
/// place (`{props.title}`) is borrowed, so it shows as text; to show a view
/// stored in a field, move it out with `{props.content.into_view()}`.
///
/// ## Note
///
/// Expressions containing bare `>` (comparison) in attribute values must
/// be wrapped in braces: `attr={a > b}`.
#[proc_macro]
pub fn view(input: TokenStream) -> TokenStream {
    view::view_macro(input.into()).into()
}

/// A CSS declaration block compiled to a typed `div::Style`.
///
/// Each value is parsed at compile time with the same grammar as `view!`'s
/// `style:` attributes and emitted as the constructor of its typed value, so
/// nothing is parsed at run time. An unknown property or an invalid value is
/// a compile error.
///
/// A shorthand such as `margin`, `flex` or `border` expands into its
/// longhands, and resets those the value does not mention to their initial
/// values. As in CSS, a later declaration of a longhand wins over an earlier
/// one, whichever shorthand it came from. `div::typed_style::Shorthand` lists
/// the shorthands; `tests/fidelity/fixtures/shorthands-v1/div-gaps.json` in
/// Div's repository lists the values Chrome reads otherwise.
///
/// ```ignore
/// let card = style! { display: flex; justify-content: space-between; padding: 8px 16px };
/// element.apply_style(&card)?;
/// ```
///
/// CSS that Rust cannot split into tokens, such as `#3e3` or a single-quoted
/// string, goes in a string literal: `style!("color: #3e3")`. The braced form
/// reads the macro call's source text, so inside another macro use the
/// string form as well.
#[proc_macro]
pub fn style(input: TokenStream) -> TokenStream {
    let source = proc_macro::Span::call_site().source_text();
    style_macro::expand(input.into(), source).into()
}

/// CSS style rules compiled to a typed `div::typed_style::stylesheet::StyleSheet`.
///
/// Selectors and values are parsed at compile time, with the same grammar as
/// `style!` (shorthands included), and emitted as constructors, so nothing is
/// parsed at run time.
/// The macro defines a module holding the sheet, as `SHEET`, and a `classes`
/// module with one `ClassId` per class the selectors use.
/// An unknown property, an invalid value, an unsupported selector or
/// at-rule, and a misspelt class are compile errors.
///
/// ```ignore
/// div::stylesheet!(pub cards, "src/cards.css");
/// div::stylesheet!(theme {
///     @layer base, components;
///     @layer components { .card { padding: 8px; &:hover { opacity: 0.9 } } }
/// });
///
/// document.adopt_stylesheet(&cards::SHEET)?;
/// element.add_class(&cards::classes::card);
/// ```
///
/// The braced form reads the macro call's source text, as `style!` does;
/// inside another macro, use the file form.
#[proc_macro]
pub fn stylesheet(input: TokenStream) -> TokenStream {
    let source = proc_macro::Span::call_site().source_text();
    stylesheet_macro::expand(input.into(), source).into()
}

/// A block of CSS with a class of its own, as a `div::ScopedStyle`.
///
/// The block is read at compile time with `stylesheet!`'s grammar: nested
/// rules, where `&` is the element the block is given to, and `@media` work,
/// and an unknown property or an invalid value is a compile error.
///
/// ```ignore
/// static BUTTON: ScopedStyle = css! {
///     padding: 8px 16px;
///     background-color: var(--primary);
///     &:hover { opacity: 0.9 }
///     @media (max-width: 600px) { padding: 6px 12px }
/// };
///
/// view! { <button class={BUTTON}>"Save"</button> }
/// element.apply_scoped(&BUTTON)?;
/// ```
///
/// A document adopts the block's rules the first time it is used there. The
/// class name comes from the text, so it is the same in every build. Write
/// CSS that Rust cannot read as tokens, or a block inside another macro, as
/// a string: `css!("color: #3e3")`.
#[proc_macro]
pub fn css(input: TokenStream) -> TokenStream {
    let source = proc_macro::Span::call_site().source_text();
    css_macro::expand(input.into(), source).into()
}

/// Component attribute macro.
///
/// Transforms a function into a component by generating a props struct
/// and rewriting the function to accept it.
///
/// # Examples
///
/// ```ignore
/// #[component]
/// fn Counter(initial: i32) -> impl IntoView {
///     let count = create_signal(initial);
///     view! { <p>{count}</p> }
/// }
///
/// // Generates:
/// // pub struct CounterProps { pub initial: i32 }
/// // pub fn Counter(props: CounterProps) -> impl IntoView { ... }
/// ```
///
/// ## Optional props
///
/// `#[prop(optional)]` may be left out in `view!` and is then the type's
/// `Default`; `#[prop(default = expr)]` is then `expr`. A given prop is its
/// plain value. In the props struct both are `Option<T>`.
/// Use `#[prop(builder_default = expr)]` to keep a plain `T` field for
/// callers constructing the struct directly. The builder evaluates `expr`
/// only for an omitted prop. It can borrow earlier fields.
///
/// ```ignore
/// #[component]
/// fn Card(
///     title: String,
///     #[prop(optional)] subtitle: String,
///     #[prop(default = 1)] level: u8,
/// ) -> impl IntoView {
///     // ...
/// }
///
/// view! { <Card title="Plans" /> }            // subtitle "", level 1
/// view! { <Card title="Plans" level=2 /> }    // subtitle "", level 2
/// ```
///
/// ## Converting props
///
/// `#[prop(into)]` makes the prop's setter take anything that converts into
/// its type (`impl Into<T>`). With `optional`, a prop of type `Option<T>` is
/// then given as a plain `T` and is `None` when left out:
///
/// ```ignore
/// #[component]
/// fn TabsTrigger(value: String, #[prop(optional, into)] state: Option<TabsState>) -> ViewNode {
///     let state = state.or_else(use_context::<TabsState>);
///     // ...
/// }
///
/// view! { <TabsTrigger value="a" state={tabs.clone()} /> } // Some(tabs)
/// view! { <TabsTrigger value="a" /> }                      // None
/// ```
///
/// Other props take exactly their type, so their values are inferred as
/// before.
///
/// ## Children
///
/// `view!` passes a component's children as the `children` prop, a
/// `div::Children` that builds them when the component calls `build()`. A
/// component that provides context to its children takes
/// `children: Children` and calls `build()` after `provide_context`; the
/// macro gives the props struct the lifetime `Children` borrows. A
/// `children: Vec<ViewNode>` prop takes them built, as before: the
/// `children` setter always converts, as with `into`.
///
/// `view!` calls a builder the macro generates
/// (`CardProps::__builder().title(..).__build()`). Leaving out a required
/// prop is a compile error naming the component and the prop, and so is
/// giving a prop twice.
#[proc_macro_attribute]
pub fn component(attr: TokenStream, input: TokenStream) -> TokenStream {
    component::component_macro(attr.into(), input.into()).into()
}

/// Test support, not public API: every property's initial value that
/// `parse_literal` accepts, plus every line of `typed_style_corpus.txt`,
/// parsed at compile time and emitted as
/// `(StyleProperty, literal, constructed StyleValue)` tuples. The tests
/// compare each constructed value with the runtime parse of its literal.
#[doc(hidden)]
#[proc_macro]
pub fn __typed_style_literal_cases(input: TokenStream) -> TokenStream {
    typed_style_cases::expand(input.into()).into()
}
