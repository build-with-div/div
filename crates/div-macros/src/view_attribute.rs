//! The attributes of an element in `view!`: `name=`, `class:`, `prop:`,
//! `style:`, `on:` and `ref=`.
//!
//! A value that can read a signal becomes an effect, so it follows the
//! signal. A value that cannot (a literal, a variable, a field, or
//! `format!`, `if` and `==` over those) is read once where it stands, by
//! reference, so a variable can be used again; if its type is a signal, a
//! memo or a closure, `div::__attribute` follows it.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::parse::{ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::{Expr, Ident, LitInt, LitStr, Token};

use crate::view::{
    custom_declaration_tokens, dynamic_type_tokens, parse_attr_value_expr, property_tokens,
    static_style, typed_value_tokens, unknown_property, Attr,
};

// ─── Parsing ────────────────────────────────────────────────────────

/// A name of words joined by dashes, as `background-color`, `--accent` or
/// `mt-4`, or in quotes, as `"md:flex"`.
pub(crate) fn parse_name(input: ParseStream) -> syn::Result<String> {
    if input.peek(LitStr) {
        return Ok(input.parse::<LitStr>()?.value());
    }
    let mut name = String::new();
    let dashes = |name: &mut String| -> syn::Result<bool> {
        let before = name.len();
        while input.peek(Token![-]) && !input.peek2(Token![>]) {
            input.parse::<Token![-]>()?;
            name.push('-');
        }
        Ok(name.len() > before)
    };
    dashes(&mut name)?;
    loop {
        if input.peek(LitInt) {
            name.push_str(&input.parse::<LitInt>()?.to_string());
        } else {
            name.push_str(&input.call(Ident::parse_any)?.unraw().to_string());
        }
        if !dashes(&mut name)? {
            return Ok(name);
        }
    }
}

/// `on:event`, `on:event:once:capture` and so on, after the `on:`.
pub(crate) fn parse_event(input: ParseStream, span: Span) -> syn::Result<Attr> {
    let name = parse_name(input)?;
    let mut options = ListenerFlags::default();
    while input.peek(Token![:]) {
        input.parse::<Token![:]>()?;
        let flag: Ident = input.call(Ident::parse_any)?;
        let twice = match flag.to_string().as_str() {
            "capture" => std::mem::replace(&mut options.capture, true),
            "once" => std::mem::replace(&mut options.once, true),
            "passive" => options.passive.replace(true).is_some(),
            "nonpassive" => options.passive.replace(false).is_some(),
            other => {
                return Err(syn::Error::new(
                    flag.span(),
                    format!(
                        "unknown listener option `{other}`; use `capture`, `once`, `passive` or \
                         `nonpassive`"
                    ),
                ))
            }
        };
        if twice {
            return Err(syn::Error::new(
                flag.span(),
                "this listener option is given twice",
            ));
        }
    }
    input.parse::<Token![=]>()?;
    Ok(Attr::Event {
        name,
        options,
        handler: parse_attr_value_expr(input)?,
        span,
    })
}

/// `class:name={..}` or `prop:name={..}`, after the colon.
pub(crate) fn parse_directive(
    input: ParseStream,
    span: Span,
    directive: &str,
) -> syn::Result<Attr> {
    let name = parse_name(input)?;
    if !input.peek(Token![=]) {
        return Err(input.error(format!(
            "`{directive}:{name}` needs a value: `{directive}:{name}={{..}}`"
        )));
    }
    input.parse::<Token![=]>()?;
    let value = parse_attr_value_expr(input)?;
    Ok(if directive == "class" {
        Attr::Class { name, value, span }
    } else {
        Attr::Prop { name, value, span }
    })
}

#[cfg_attr(test, derive(Debug))]
#[derive(Default)]
pub(crate) struct ListenerFlags {
    capture: bool,
    once: bool,
    passive: Option<bool>,
}

impl ListenerFlags {
    fn is_default(&self) -> bool {
        !self.capture && !self.once && self.passive.is_none()
    }

    pub(crate) fn tokens(&self) -> TokenStream {
        let Self {
            capture,
            once,
            passive,
        } = self;
        let passive = match passive {
            Some(passive) => quote!(::core::option::Option::Some(#passive)),
            None => quote!(::core::option::Option::None),
        };
        quote!(::div::ListenerOptions { capture: #capture, once: #once, passive: #passive })
    }
}

// ─── Code generation ────────────────────────────────────────────────

/// The statements of an element's attributes, run where `__el` exists.
pub(crate) struct ElementStatements {
    /// In source order, before the children exist.
    pub(crate) before: TokenStream,
    /// After the children: a `<select>` takes a `prop:value` only once its
    /// options are there, and `ref=` hands over the finished element.
    pub(crate) after: TokenStream,
}

pub(crate) fn element_statements(attrs: &[Attr]) -> ElementStatements {
    let is_class = |attr: &&Attr| {
        matches!(attr, Attr::Class { .. })
            || matches!(attr, Attr::Static { name, .. } | Attr::Dynamic { name, .. } if name == "class")
    };
    let shared_classes = attrs.iter().filter(is_class).count() > 1;
    let mut before = TokenStream::new();
    let mut after = TokenStream::new();
    let mut references = TokenStream::new();
    let mut bases = 0_usize;
    let mut classes = TokenStream::new();
    for attr in attrs {
        if shared_classes && is_class(&attr) {
            classes.extend(class_source(attr, &mut bases));
            continue;
        }
        match attr {
            Attr::Prop { .. } => after.extend(statement(attr)),
            Attr::Ref { .. } => references.extend(statement(attr)),
            _ => before.extend(statement(attr)),
        }
    }
    if shared_classes {
        before.extend(quote! {{
            let __classes = ::div::__attribute::ClassList::new(&__el, #bases);
            #classes
            __classes.ready();
        }});
    }
    after.extend(references);
    ElementStatements { before, after }
}

/// One contribution to an element with several class sources.
fn class_source(attr: &Attr, bases: &mut usize) -> TokenStream {
    let (value, span, body) = match attr {
        Attr::Static { value, span, .. } => {
            let index = *bases;
            *bases += 1;
            return quote_spanned! {*span=>
                __classes.base(#index, ::std::string::String::from(#value));
            };
        }
        Attr::Dynamic { value, span, .. } => {
            let index = *bases;
            *bases += 1;
            let body = quote_spanned! {*span=>
                if let ::core::option::Option::Some(__element) = __classes.element() {
                    let mut __text = ::std::string::String::new();
                    (&&&&::div::__attribute::Value(__value)).__class(&__element, &mut __text);
                    __classes.base(#index, __text);
                }
            };
            (value, *span, body)
        }
        Attr::Class { name, value, span } => {
            if let Err(error) = class_token(name, *span) {
                return error.to_compile_error();
            }
            let body = quote_spanned! {*span=>
                __classes.toggle(#name, ::div::__attribute::truth(__value));
            };
            (value, *span, body)
        }
        _ => unreachable!("not a class source"),
    };
    let follow = each(value, span, &body);
    quote_spanned! {span=> {
        let __classes = ::std::rc::Rc::clone(&__classes);
        #follow
    }}
}

fn class_token(name: &str, span: Span) -> syn::Result<()> {
    if name.is_empty() || name.contains(|c: char| c.is_ascii_whitespace()) {
        return Err(syn::Error::new(
            span,
            format!("`class:\"{name}\"`: name exactly one class"),
        ));
    }
    Ok(())
}

/// Run `body` with `__value`, a reference to the value of `expr`: once, or
/// again on each change of a signal it reads.
fn each(expr: &Expr, span: Span, body: &TokenStream) -> TokenStream {
    // A closure written in place is called, as one held by a variable is.
    if let Expr::Closure(closure) = expr {
        if closure.inputs.is_empty() {
            return quote_spanned! {span=> {
                #[allow(unused_imports)]
                use ::div::__attribute::traits::*;
                let __read = #closure;
                ::div::__attribute::follow(move || {
                    let __current = __read();
                    (&&&::div::__attribute::Source(&__current)).__source().__now(|__value| { #body });
                });
            }};
        }
    }
    if reads_no_signal(expr) {
        quote_spanned! {span=> {
            #[allow(unused_imports)]
            use ::div::__attribute::traits::*;
            (&&&::div::__attribute::Source(&(#expr))).__source().__each(move |__value| { #body });
        }}
    } else {
        quote_spanned! {span=> {
            #[allow(unused_imports)]
            use ::div::__attribute::traits::*;
            ::div::__attribute::follow(move || {
                (&&&::div::__attribute::Source(&(#expr))).__source().__now(|__value| { #body });
            });
        }}
    }
}

/// `each` for a body that writes to `__target`, the attribute's element.
fn each_target(expr: &Expr, span: Span, body: &TokenStream) -> TokenStream {
    let follow = each(expr, span, body);
    quote_spanned! {span=> {
        let __target = ::div::__attribute::Target::new(&__el);
        #follow
    }}
}

/// Whether evaluating `expr` cannot read a signal, whatever its names mean:
/// it only names places, combines them with operators, formats them or
/// copies them. Any other call may read one.
fn reads_no_signal(expr: &Expr) -> bool {
    let all = |list: &Punctuated<Expr, Token![,]>| list.iter().all(reads_no_signal);
    match expr {
        Expr::Lit(_) | Expr::Path(_) => true,
        Expr::Paren(inner) => reads_no_signal(&inner.expr),
        Expr::Group(inner) => reads_no_signal(&inner.expr),
        Expr::Field(inner) => reads_no_signal(&inner.base),
        Expr::Reference(inner) => reads_no_signal(&inner.expr),
        Expr::Unary(inner) => reads_no_signal(&inner.expr),
        Expr::Cast(inner) => reads_no_signal(&inner.expr),
        Expr::Index(inner) => reads_no_signal(&inner.expr) && reads_no_signal(&inner.index),
        Expr::Binary(inner) => reads_no_signal(&inner.left) && reads_no_signal(&inner.right),
        Expr::Array(inner) => all(&inner.elems),
        Expr::Tuple(inner) => all(&inner.elems),
        Expr::Let(inner) => reads_no_signal(&inner.expr),
        Expr::If(inner) => {
            reads_no_signal(&inner.cond)
                && block_reads_no_signal(&inner.then_branch)
                && inner
                    .else_branch
                    .as_ref()
                    .is_none_or(|(_, other)| reads_no_signal(other))
        }
        Expr::Match(inner) => {
            reads_no_signal(&inner.expr)
                && inner.arms.iter().all(|arm| {
                    reads_no_signal(&arm.body)
                        && arm
                            .guard
                            .as_ref()
                            .is_none_or(|(_, guard)| reads_no_signal(guard))
                })
        }
        Expr::Block(inner) => inner.label.is_none() && block_reads_no_signal(&inner.block),
        // `Some(x)`, `None` and the like; a function may read a signal.
        Expr::Call(call) => {
            let constructor = match &*call.func {
                Expr::Path(path) => path
                    .path
                    .segments
                    .last()
                    .is_some_and(|last| last.ident.to_string().starts_with(char::is_uppercase)),
                _ => false,
            };
            constructor && all(&call.args)
        }
        Expr::MethodCall(call) => {
            matches!(
                call.method.to_string().as_str(),
                "clone"
                    | "to_string"
                    | "to_owned"
                    | "as_str"
                    | "as_ref"
                    | "as_deref"
                    | "is_some"
                    | "is_none"
                    | "is_empty"
                    | "len"
            ) && call.args.is_empty()
                && reads_no_signal(&call.receiver)
        }
        Expr::Macro(call) => {
            let formats = ["format", "concat", "stringify", "env", "include_str"]
                .iter()
                .any(|name| call.mac.path.is_ident(name));
            formats
                && Punctuated::<FormatArgument, Token![,]>::parse_terminated
                    .parse2(call.mac.tokens.clone())
                    .is_ok_and(|arguments| {
                        arguments
                            .iter()
                            .all(|argument| reads_no_signal(&argument.0))
                    })
        }
        _ => false,
    }
}

fn block_reads_no_signal(block: &syn::Block) -> bool {
    matches!(block.stmts.as_slice(), [syn::Stmt::Expr(expr, None)] if reads_no_signal(expr))
}

/// An argument of `format!`: `value` or `name = value`.
struct FormatArgument(Expr);

impl syn::parse::Parse for FormatArgument {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        if input.peek(Ident) && input.peek2(Token![=]) && !input.peek2(Token![==]) {
            input.parse::<Ident>()?;
            input.parse::<Token![=]>()?;
        }
        input.parse().map(Self)
    }
}

/// The statement of one attribute.
fn statement(attr: &Attr) -> TokenStream {
    match attr {
        Attr::Static { name, value, span } => {
            quote_spanned! {*span=>
                __el.set_attribute(#name, #value).expect("set attribute");
            }
        }
        Attr::Bool { name, span } => {
            quote_spanned! {*span=>
                __el.set_attribute(#name, "").expect("set attribute");
            }
        }
        Attr::Dynamic { name, value, span } if name == "class" => {
            let body = quote_spanned! {*span=>
                __target.class(|__element, __text| {
                    (&&&&::div::__attribute::Value(__value)).__class(__element, __text);
                });
            };
            each_target(value, *span, &body)
        }
        Attr::Dynamic { name, value, span } if name == "style" => {
            let body = quote_spanned! {*span=>
                (&&&&::div::__attribute::Value(__value)).__style_block(&__target);
            };
            each_target(value, *span, &body)
        }
        Attr::Dynamic { name, value, span } => {
            let body = quote_spanned! {*span=>
                __target.attribute(#name, (&&&&::div::__attribute::Value(__value)).__attribute(#name));
            };
            each_target(value, *span, &body)
        }
        Attr::Class { name, value, span } => {
            // The only class source of its element.
            let mut bases = 0;
            let toggle = class_source(
                &Attr::Class {
                    name: name.clone(),
                    value: value.clone(),
                    span: *span,
                },
                &mut bases,
            );
            quote_spanned! {*span=> {
                let __classes = ::div::__attribute::ClassList::new(&__el, 0);
                #toggle
                __classes.ready();
            }}
        }
        Attr::Prop { name, value, span } => live_property(name, value, *span),
        Attr::Ref { value, span } => match value {
            Expr::Closure(closure) => quote_spanned! {*span=>
                ::div::__call_ref(&__el, #closure);
            },
            value => quote_spanned! {*span=>
                ::div::ElementRef::set_element(#value, &__el);
            },
        },
        Attr::Event {
            name,
            options,
            handler,
            span,
        } => {
            if options.is_default() {
                return quote_spanned! {*span=>
                    __el.on(#name, #handler).expect("set event handler");
                };
            }
            let options = options.tokens();
            quote_spanned! {*span=>
                __el.on_with(#name, #options, #handler).expect("set event handler");
            }
        }
        Attr::StyleStatic { prop, value, span } => style_text(prop, value, *span),
        Attr::StyleDynamic { prop, expr, span } => style_value(prop, expr, *span),
    }
}

/// `prop:name={..}`: the live state of a form control, which the user also
/// changes, apart from the attribute that holds its default.
fn live_property(name: &str, value: &Expr, span: Span) -> TokenStream {
    let text = |method: TokenStream| {
        quote_spanned! {span=>
            __target.#method((&&&&::div::__attribute::Value(__value)).__attribute(#name));
        }
    };
    let flag = |method: TokenStream| {
        quote_spanned! {span=>
            __target.#method(::div::__attribute::truth(__value));
        }
    };
    let body = match name {
        "value" => text(quote!(value)),
        "textContent" => text(quote!(text_content)),
        "checked" => flag(quote!(checked)),
        "indeterminate" => flag(quote!(indeterminate)),
        _ => {
            return syn::Error::new(
                span,
                format!(
                    "`prop:{name}` is not a live property Div has; they are `value`, `checked`, \
                     `indeterminate` and `textContent`. Write any other as the attribute `{name}={{..}}`"
                ),
            )
            .to_compile_error()
        }
    };
    each_target(value, span, &body)
}

/// `style:property="value"`: the literal is parsed here, once, and the
/// element receives the typed values through their constructors (RFC 0001).
fn style_text(prop: &str, value: &LitStr, span: Span) -> TokenStream {
    let fail = |error: String| syn::Error::new(value.span(), error).to_compile_error();
    if prop.starts_with("--") {
        let root = quote!(::div::typed_style);
        let custom = div_style::CustomPropertyName::new(prop)
            .and_then(|name| Ok((name, div_style::UnparsedValue::parse(value.value().trim())?)));
        let (name, parsed) = match custom {
            Ok(custom) => custom,
            Err(error) => return fail(format!("`style:{prop}`: {}", error.0)),
        };
        let style = div_style::Style::default().with_custom_property(name, parsed);
        return match custom_declaration_tokens(&style.custom_declarations()[0], &root) {
            Ok(call) => quote_spanned! {span=>
                __el.apply_style(&#root::Style::default() #call).expect("set a custom property");
            },
            Err(error) => fail(error),
        };
    }
    let declarations = match static_style(prop, &value.value()) {
        Ok(declarations) => declarations,
        Err(error) => return fail(error),
    };
    let mut statements = TokenStream::new();
    for (property, parsed) in declarations {
        let constructed = match typed_value_tokens(&parsed) {
            Ok(tokens) => tokens,
            Err(error) => return fail(error),
        };
        let property = property_tokens(property);
        statements.extend(quote_spanned! {span=>
            __el.set_property(#property, #constructed).expect("set typed style");
        });
    }
    statements
}

/// `style:property={..}`: a value of the property's type, CSS text, or an
/// `Option` of either.
fn style_value(prop: &str, expr: &Expr, span: Span) -> TokenStream {
    if prop.starts_with("--") {
        if let Err(error) = div_style::CustomPropertyName::new(prop) {
            return syn::Error::new(span, format!("`style:{prop}`: {}", error.0))
                .to_compile_error();
        }
        let body = quote_spanned! {span=>
            __target.custom_property(
                #prop,
                (&&&&::div::__attribute::Value(__value)).__attribute(#prop),
            );
        };
        return each_target(expr, span, &body);
    }
    let Some(property) = div_style::longhand_named(prop) else {
        // A shorthand has no type of its own, so it takes CSS text.
        if div_style::expand_declaration(prop, "unset").is_none() {
            return syn::Error::new(span, unknown_property(prop)).to_compile_error();
        }
        let body = quote_spanned! {span=>
            let __write: ::div::__attribute::StyleWrite<::div::__attribute::TextOnly> =
                (&&&&::div::__attribute::Value(__value)).__style();
            __target.style(#prop, ::core::option::Option::None, __write);
        };
        return each_target(expr, span, &body);
    };
    let expected = dynamic_type_tokens(property);
    let property = property_tokens(property);
    if converts(expr) {
        // `.into()` needs the property's type to convert to.
        return quote_spanned! {span=> {
            let __target = ::div::__attribute::Target::new(&__el);
            ::div::__attribute::follow(move || {
                let __typed: #expected = #expr;
                __target.style(
                    #prop,
                    ::core::option::Option::Some(#property),
                    ::div::__attribute::StyleWrite::Typed(__typed),
                );
            });
        }};
    }
    let body = quote_spanned! {span=>
        let __write: ::div::__attribute::StyleWrite<#expected> =
            (&&&&::div::__attribute::Value(__value)).__style();
        __target.style(#prop, ::core::option::Option::Some(#property), __write);
    };
    each_target(expr, span, &body)
}

/// Whether `expr`'s own type is left open by a conversion.
fn converts(expr: &Expr) -> bool {
    match expr {
        Expr::MethodCall(call) => call.method == "into",
        Expr::Paren(inner) => converts(&inner.expr),
        Expr::Group(inner) => converts(&inner.expr),
        Expr::Block(inner) => {
            matches!(inner.block.stmts.last(), Some(syn::Stmt::Expr(last, None)) if converts(last))
        }
        Expr::If(inner) => {
            matches!(inner.then_branch.stmts.last(), Some(syn::Stmt::Expr(last, None)) if converts(last))
                || inner
                    .else_branch
                    .as_ref()
                    .is_some_and(|(_, other)| converts(other))
        }
        Expr::Match(inner) => inner.arms.iter().any(|arm| converts(&arm.body)),
        Expr::Call(call) => matches!(&*call.func, Expr::Path(path)
            if path.path.segments.last().is_some_and(|last| last.ident == "default")),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn once(expr: TokenStream) -> bool {
        reads_no_signal(&syn::parse2(expr).unwrap())
    }

    #[test]
    fn only_an_expression_that_can_read_a_signal_gets_an_effect() {
        for expr in [
            quote!(id),
            quote!(props.title),
            quote!(&self.items[0].name),
            quote!(true),
            quote!(Some(-1)),
            quote!(if selected { "page" } else { "false" }),
            quote!(format!("{prefix}-{}", index + 1)),
            quote!(format!("{a}{b}", b = name.clone())),
            quote!(match size {
                Size::Small => "sm",
                _ => "lg",
            }),
            quote!([base, extra.as_str()]),
        ] {
            assert!(once(expr.clone()), "{expr}");
        }
        for expr in [
            quote!(count.get()),
            quote!(count.get() > 3),
            quote!(!open.get()),
            quote!(if open.get() { "a" } else { "b" }),
            quote!(if open { "a" } else { label() }),
            quote!(format!("{}px", width.get())),
            quote!(vec![label.get()]),
            quote!(Some(label.get())),
            quote!({
                let x = 1;
                x
            }),
        ] {
            assert!(!once(expr.clone()), "{expr}");
        }
    }

    #[test]
    fn names_may_start_with_dashes_and_hold_numbers() {
        let name = |tokens: TokenStream| parse_name.parse2(tokens).unwrap();
        assert_eq!(name(quote!(background - color)), "background-color");
        assert_eq!(name(quote!(--accent - foreground)), "--accent-foreground");
        assert_eq!(name(quote!(mt - 4)), "mt-4");
        assert_eq!(name(quote!(--chart - 1)), "--chart-1");
        assert_eq!(name(quote!("md:flex")), "md:flex");
        assert_eq!(name(quote!(type)), "type");
    }
}
