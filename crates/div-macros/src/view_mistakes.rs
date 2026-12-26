//! What `view!` says about common mistakes: what is wrong and what to write.

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::parse::ParseStream;
use syn::{Ident, Lit, LitStr, Token};

use crate::svg_names::Context;
use crate::view::Attr;

/// The HTML elements that have no content and so no closing tag (HTML
/// Standard, section 13.1.2 "Elements", "Void elements").
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

/// The elements the HTML Standard defines, the obsolete ones of its section
/// 16.2 included.
const HTML: &[&str] = &[
    "a",
    "abbr",
    "acronym",
    "address",
    "applet",
    "area",
    "article",
    "aside",
    "audio",
    "b",
    "base",
    "basefont",
    "bdi",
    "bdo",
    "bgsound",
    "big",
    "blink",
    "blockquote",
    "body",
    "br",
    "button",
    "canvas",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "data",
    "datalist",
    "dd",
    "del",
    "details",
    "dfn",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "fieldset",
    "figcaption",
    "figure",
    "font",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "i",
    "iframe",
    "img",
    "input",
    "ins",
    "isindex",
    "kbd",
    "keygen",
    "label",
    "legend",
    "li",
    "link",
    "listing",
    "main",
    "map",
    "mark",
    "marquee",
    "math",
    "menu",
    "menuitem",
    "meta",
    "meter",
    "multicol",
    "nav",
    "nextid",
    "nobr",
    "noembed",
    "noframes",
    "noscript",
    "object",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "param",
    "picture",
    "plaintext",
    "pre",
    "progress",
    "q",
    "rb",
    "rp",
    "rt",
    "rtc",
    "ruby",
    "s",
    "samp",
    "script",
    "search",
    "section",
    "select",
    "selectedcontent",
    "slot",
    "small",
    "source",
    "spacer",
    "span",
    "strike",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "svg",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "track",
    "tt",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
    "xmp",
];

/// Events of the web platform's standards. A name here is only recognised in
/// a wrong spelling; Div does not send all of them.
const EVENTS: &[&str] = &[
    "abort",
    "animationend",
    "animationiteration",
    "animationstart",
    "auxclick",
    "beforeinput",
    "beforetoggle",
    "blur",
    "cancel",
    "change",
    "click",
    "close",
    "contextmenu",
    "copy",
    "cut",
    "dblclick",
    "drag",
    "dragend",
    "dragenter",
    "dragleave",
    "dragover",
    "dragstart",
    "drop",
    "error",
    "focus",
    "focusin",
    "focusout",
    "input",
    "invalid",
    "keydown",
    "keypress",
    "keyup",
    "load",
    "mousedown",
    "mouseenter",
    "mouseleave",
    "mousemove",
    "mouseout",
    "mouseover",
    "mouseup",
    "paste",
    "pointercancel",
    "pointerdown",
    "pointerenter",
    "pointerleave",
    "pointermove",
    "pointerout",
    "pointerover",
    "pointerup",
    "reset",
    "resize",
    "scroll",
    "scrollend",
    "select",
    "submit",
    "toggle",
    "touchcancel",
    "touchend",
    "touchmove",
    "touchstart",
    "transitionend",
    "wheel",
];

pub(crate) fn is_void(name: &str) -> bool {
    VOID.contains(&name)
}

// ─── Mistakes in the syntax ─────────────────────────────────────────

/// An opened element with no closing tag before `view!` or its parent ends.
pub(crate) fn unclosed(tag: &Ident) -> syn::Error {
    let message = if is_void(&tag.to_string()) {
        format!("`<{tag}>` has no content, so close it in the tag itself: `<{tag} />`")
    } else {
        format!(
            "`<{tag}>` is never closed; add `</{tag}>` after its content, or write `<{tag} />` \
             if it has none"
        )
    };
    syn::Error::new(tag.span(), message)
}

/// `close` ends an element, but the open one is `open`.
pub(crate) fn mismatched(open: &Ident, close: &Ident) -> syn::Error {
    if is_void(&open.to_string()) {
        return unclosed(open);
    }
    let mut error = syn::Error::new(
        close.span(),
        format!("mismatched closing tag: expected `</{open}>`, found `</{close}>`"),
    );
    error.combine(syn::Error::new(
        open.span(),
        format!("this `<{open}>` is the element that is still open"),
    ));
    error
}

/// A `<` that no element name follows. The `<` has been read.
pub(crate) fn not_a_tag(input: ParseStream) -> syn::Error {
    if input.peek(Token![/]) {
        let name = {
            let ahead = input.fork();
            let _ = ahead.parse::<Token![/]>();
            ahead.call(Ident::parse_any).ok()
        };
        return match name {
            Some(name) => syn::Error::new(
                name.span(),
                format!("`</{name}>` closes nothing: no `<{name}>` is open here"),
            ),
            None => input.error("`</>` closes nothing; `view!` has no `<>` fragments"),
        };
    }
    if input.peek(Token![!]) {
        return input
            .error("`view!` has no HTML comments; use a Rust comment: `// ...` or `/* ... */`");
    }
    if input.peek(Token![>]) {
        return input.error(
            "`<>` is not needed: `view!` takes several elements, texts and `{..}` side by side",
        );
    }
    if input.peek(syn::token::Brace) {
        return input.error(
            "an element's name cannot be an expression; choose between views with \
             `{if .. { view! { .. } } else { view! { .. } }}`",
        );
    }
    input.error("expected an element name after `<`, such as `<div>`")
}

/// Something that is no element, text or `{..}` where a child stands.
/// `cut_value` is the attribute before it, if its value had no braces.
pub(crate) fn not_a_node(input: ParseStream, cut_value: Option<&str>) -> syn::Error {
    if let Some(name) = cut_value.filter(|_| tag_goes_on(input)) {
        return input.error(format!(
            "the value of `{name}` ended at the `>` before this; put a value that has a `>` in \
             it in braces: `{name}={{a > b}}`"
        ));
    }
    if let Ok(literal) = input.fork().parse::<Lit>() {
        let text = quote::ToTokens::to_token_stream(&literal).to_string();
        if text.starts_with('\'') {
            return input.error(format!(
                "text goes in double quotes: `\"{}\"`",
                text.trim_matches('\'')
            ));
        }
        return input.error(format!(
            "text goes in quotes: `\"{text}\"`; a value goes in braces: `{{{text}}}`"
        ));
    }
    let ahead = input.fork();
    let mut words = Vec::new();
    while ahead.peek(Ident::peek_any) && words.len() < 6 {
        match ahead.call(Ident::parse_any) {
            Ok(word) => words.push(word.to_string()),
            Err(_) => break,
        }
    }
    let code = (ahead.peek(Token![.]) && ahead.peek2(Ident::peek_any))
        || (ahead.peek(Token![!]) && ahead.peek2(syn::token::Paren))
        || ahead.peek(Token![::])
        || ahead.peek(syn::token::Paren);
    match words.as_slice() {
        [] => input.error(
            "expected `<`, a string literal, or `{expression}`: text goes in quotes, as `\"text\"`",
        ),
        [word, ..] if code => input.error(format!(
            "a Rust value goes in braces: `{{{word}..}}`; text goes in quotes: `\"{}\"`",
            words.join(" ")
        )),
        [word] => input.error(format!(
            "text goes in quotes: `\"{word}\"`; a value goes in braces: `{{{word}}}`"
        )),
        words => input.error(format!("text goes in quotes: `\"{}\"`", words.join(" "))),
    }
}

/// Whether a `>` comes before the next `<`: what looks like a child is then
/// still part of the tag.
fn tag_goes_on(input: ParseStream) -> bool {
    let ahead = input.fork();
    while !ahead.is_empty() && !ahead.peek(Token![<]) {
        if ahead.peek(Token![>]) {
            return true;
        }
        if ahead.parse::<TokenTree>().is_err() {
            return false;
        }
    }
    false
}

/// A `{..}` child that is not one expression. `content` is what is in the
/// braces.
pub(crate) fn not_an_expression(
    content: &TokenStream,
    span: Span,
    error: syn::Error,
) -> syn::Error {
    if content.is_empty() {
        return syn::Error::new(
            span,
            "this `{}` is empty; put a value in it or remove it (a comment needs no braces in \
             `view!`)",
        );
    }
    let trees: Vec<TokenTree> = content.clone().into_iter().collect();
    let statements = matches!(&trees[0], TokenTree::Ident(word) if *word == "let")
        || trees
            .iter()
            .any(|tree| matches!(tree, TokenTree::Punct(punct) if punct.as_char() == ';'));
    if statements {
        return syn::Error::new(
            span,
            "a `{..}` child is one expression; for statements write a block in it: \
             `{{ let name = ..; name }}`",
        );
    }
    if let Some(element) = element_in(content.clone()) {
        return syn::Error::new(
            element,
            "an element inside `{..}` needs a `view!` of its own: `{view! { <p>\"text\"</p> }}`",
        );
    }
    // At the end of the braces the error has no token to point at.
    let message = error.to_string();
    if message.starts_with("unexpected end of input") {
        return syn::Error::new(span, message);
    }
    error
}

/// The first `<` that stands where Rust expects a value, as in `cond && <p>`
/// or `|item| <li>`.
fn element_in(content: TokenStream) -> Option<Span> {
    let mut before_value = true;
    let mut trees = content.into_iter().peekable();
    while let Some(tree) = trees.next() {
        match &tree {
            TokenTree::Punct(punct) if punct.as_char() == '<' && before_value => {
                if matches!(trees.peek(), Some(TokenTree::Ident(_))) {
                    return Some(tree.span());
                }
            }
            TokenTree::Group(group) if group.delimiter() != proc_macro2::Delimiter::None => {
                if let Some(element) = element_in(group.stream()) {
                    return Some(element);
                }
            }
            _ => {}
        }
        // `Vec<T>` and `a < b` have a name or a value before the `<`.
        before_value =
            matches!(&tree, TokenTree::Punct(punct) if !matches!(punct.as_char(), ':' | '<' | '?'));
    }
    None
}

/// A `{..}` child whose expression never has a value to show.
pub(crate) fn shows_nothing(expr: &syn::Expr, span: Span) -> Option<syn::Error> {
    let message = match expr {
        syn::Expr::ForLoop(_) | syn::Expr::While(_) => {
            "a loop has no value, so it shows nothing; collect the views: \
             `{items.iter().map(|item| view! { .. }).collect::<Vec<_>>()}`, or use `For(..)` for \
             a list that changes"
        }
        syn::Expr::If(condition) if !ends_in_else(condition) => {
            "an `if` without an `else` has no value to show; add `else { .. }`, or write \
             `{condition.then(|| view! { .. })}`"
        }
        syn::Expr::Let(_) => {
            "a `{..}` child is one expression; for statements write a block in it: \
             `{{ let name = ..; name }}`"
        }
        _ => return None,
    };
    Some(syn::Error::new(span, message))
}

fn ends_in_else(condition: &syn::ExprIf) -> bool {
    match &condition.else_branch {
        None => false,
        Some((_, branch)) => match &**branch {
            syn::Expr::If(condition) => ends_in_else(condition),
            _ => true,
        },
    }
}

/// Something in a tag that no attribute can start with.
pub(crate) fn not_an_attribute(input: ParseStream, tag: &Ident, first: bool) -> syn::Error {
    if first && (input.peek(Token![::]) || input.peek(Token![.])) {
        return input.error(format!(
            "`view!` takes the name of a component without its path; import it with \
             `use {tag}::..;` and write its name"
        ));
    }
    if first && input.peek(Token![-]) {
        return input.error(format!(
            "`view!` has no element names with a dash, as `{tag}-..`; make the element with \
             `Element::create` and put it in the view as `{{..}}`"
        ));
    }
    if input.peek(Token![<]) || input.peek(LitStr) {
        return input.error(format!("the tag `<{tag}` has no `>` before this"));
    }
    if input.peek(Token![,]) {
        return input.error("attributes are separated by spaces; remove the comma");
    }
    if input.peek(Token![@]) {
        return input.error("`view!` writes a listener as `on:click={move |event| ..}`");
    }
    if input.peek(syn::token::Brace) {
        return input.error(
            "`view!` cannot spread attributes; write each one as `name={value}`, or set them \
             with `ref={|element| ..}`",
        );
    }
    if input.peek(Token![=]) {
        return input
            .error("an attribute name is missing before this `=`, or a space stands in it");
    }
    if input.peek(Token![:]) {
        return input.error(
            "this `:` follows no directive; `view!` has `on:`, `style:`, `class:` and `prop:`",
        );
    }
    input.error(format!(
        "expected an attribute, `>` or `/>` in the tag `<{tag}`"
    ))
}

/// `name=` with nothing after it.
pub(crate) fn no_value(input: ParseStream) -> syn::Error {
    input.error("the attribute has no value after its `=`: write `name=\"text\"` or `name={value}`")
}

/// `on:click` or `style:color` with no `=` after it.
pub(crate) fn no_equals(input: ParseStream, directive: &str, name: &str) -> syn::Error {
    let value = match directive {
        "on" => "{move |event| ..}",
        "style" => "\"..\"",
        _ => "{..}",
    };
    input.error(format!(
        "`{directive}:{name}` needs a value: `{directive}:{name}={value}`"
    ))
}

/// A value without braces that is no complete expression.
pub(crate) fn cut_expression(tokens: &TokenStream, error: &syn::Error) -> syn::Error {
    syn::Error::new_spanned(
        tokens,
        format!(
            "this value is not a whole expression ({error}); put it in braces, which it needs \
             if it has a `>` in it: `name={{a > b}}`"
        ),
    )
}

// ─── Mistakes in names ──────────────────────────────────────────────

/// Compile errors for an HTML or SVG element that cannot be what was meant.
pub(crate) fn check_element(tag: &Ident, attrs: &[Attr], context: Context) -> TokenStream {
    let name = tag.to_string();
    let mut errors = TokenStream::new();
    let mut fail = |span: Span, message: String| {
        errors.extend(syn::Error::new(span, message).to_compile_error());
    };
    if context.is_html(&name) {
        let lower = name.to_ascii_lowercase();
        if let Some(instead) = div_style::advice::refused_element(&lower) {
            fail(tag.span(), format!("a view has no `<{name}>`: {instead}"));
        } else if Context::Root.is_html(&name) {
            // One and two letters are too near to every short name.
            let known = lower.len() < 3 || HTML.contains(&lower.as_str());
            let near = (!known)
                .then(|| div_style::advice::closest(&lower, HTML.iter().copied()))
                .flatten();
            if let Some(near) = near {
                fail(
                    tag.span(),
                    format!("HTML has no element `<{name}>`; did you mean `<{near}>`?"),
                );
            }
        } else {
            fail(
                tag.span(),
                format!("`<{name}>` is an SVG element; put it inside an `<svg>`"),
            );
        }
    }
    let mut given: Vec<&str> = Vec::new();
    for attr in attrs {
        let (name, span) = match attr {
            Attr::Static { name, span, .. }
            | Attr::Dynamic { name, span, .. }
            | Attr::Bool { name, span } => (name.as_str(), *span),
            Attr::Event { name, span, .. } => {
                if let Some(event) = event_name(name) {
                    if event != name {
                        fail(*span, format!("write the event as `on:{event}`"));
                    }
                }
                continue;
            }
            _ => continue,
        };
        if let Some(message) = attribute_mistake(name) {
            fail(span, message);
        }
        // `class` may be given in several parts, which are joined.
        if name != "class" && given.contains(&name) {
            fail(
                span,
                format!("the attribute `{name}` is given twice on `<{tag}>`; keep one"),
            );
        }
        given.push(name);
    }
    errors
}

/// The event that `click`, `Click`, `onclick` and `onClick` mean. A name of
/// the app's own events is `None`.
fn event_name(written: &str) -> Option<&'static str> {
    let lower = written.to_ascii_lowercase();
    let known = |name: &str| EVENTS.iter().copied().find(|event| *event == name);
    known(&lower)
        .or_else(|| known(lower.strip_prefix("on")?))
        .or_else(|| matches!(&*lower, "doubleclick" | "ondoubleclick").then_some("dblclick"))
}

fn attribute_mistake(name: &str) -> Option<String> {
    match name {
        "className" => return Some("write the attribute as `class`".to_owned()),
        "htmlFor" => return Some("write the attribute as `for`".to_owned()),
        _ => {}
    }
    let event = name
        .strip_prefix("on")
        .and_then(|_| event_name(name))
        .filter(|event| name.len() > event.len())?;
    Some(format!(
        "`{name}` would hold JavaScript, which Div does not run; write \
         `on:{event}={{move |event| ..}}`"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each compile error of `view!` for `source`: its message, and the
    /// source text of the token it starts at.
    fn errors(source: &str) -> Vec<(String, String)> {
        let input: TokenStream = source.parse().expect("Rust tokens");
        let mut found = Vec::new();
        collect(crate::view::view_macro(input), &mut found);
        found
    }

    fn collect(stream: TokenStream, found: &mut Vec<(String, String)>) {
        let trees: Vec<TokenTree> = stream.into_iter().collect();
        for (index, tree) in trees.iter().enumerate() {
            let TokenTree::Group(group) = tree else {
                continue;
            };
            let call = index >= 2
                && matches!(&trees[index - 2], TokenTree::Ident(name) if *name == "compile_error");
            if !call {
                collect(group.stream(), found);
                continue;
            }
            let message: LitStr = syn::parse2(group.stream()).expect("one string");
            let start = trees[index - 2].span().source_text().unwrap_or_default();
            found.push((message.value(), start));
        }
    }

    /// The mistake, a part of the message, and the token it points at.
    const MISTAKES: &[(&str, &str, &str)] = &[
        // Tags.
        (
            "<div><p>\"a\"</p>",
            "`<div>` is never closed; add `</div>`",
            "div",
        ),
        (
            "<div><br></div>",
            "`<br>` has no content, so close it in the tag itself: `<br />`",
            "br",
        ),
        (
            "<p><img src=\"a.png\"></p>",
            "`<img>` has no content, so close it in the tag itself: `<img />`",
            "img",
        ),
        ("<b><i>\"a\"</b></i>", "expected `</i>`, found `</b>`", "b"),
        (
            "<p>\"a\"</p></div>",
            "`</div>` closes nothing: no `<div>` is open here",
            "div",
        ),
        ("<><p /></>", "`<>` is not needed", ">"),
        (
            "<!-- note --><p />",
            "`view!` has no HTML comments; use a Rust comment",
            "!",
        ),
        ("<div class=\"a\"", "the tag `<div` is never closed", "div"),
        (
            "<div <p /></div>",
            "the tag `<div` has no `>` before this",
            "<",
        ),
        (
            "<ui::Button />",
            "takes the name of a component without its path",
            ":",
        ),
        ("<my-tag />", "has no element names with a dash", "-"),
        ("<sapn>\"a\"</sapn>", "did you mean `<span>`?", "sapn"),
        ("<script />", "Div runs no JavaScript", "script"),
        ("<style />", "write the CSS with `stylesheet!`", "style"),
        (
            "<div><path d=\"M0 0\" /></div>",
            "`<path>` is an SVG element; put it inside an `<svg>`",
            "path",
        ),
        // Children.
        (
            "<p>Hello world</p>",
            "text goes in quotes: `\"Hello world\"`",
            "Hello",
        ),
        (
            "<p>name</p>",
            "text goes in quotes: `\"name\"`; a value goes in braces: `{name}`",
            "name",
        ),
        (
            "<p>count.get()</p>",
            "a Rust value goes in braces: `{count..}`",
            "count",
        ),
        ("<p>5</p>", "a value goes in braces: `{5}`", "5"),
        ("<p>{}</p>", "this `{}` is empty", "{}"),
        (
            "<p>{let x = 1; x}</p>",
            "for statements write a block in it",
            "{let x = 1; x}",
        ),
        (
            "<ul>{for x in list { x }}</ul>",
            "a loop has no value, so it shows nothing",
            "{for x in list { x }}",
        ),
        (
            "<p>{if open { \"a\" }}</p>",
            "an `if` without an `else` has no value to show",
            "{if open { \"a\" }}",
        ),
        (
            "<p>{open && <b>\"a\"</b>}</p>",
            "needs a `view!` of its own",
            "<",
        ),
        // Attributes.
        (
            "<button disabled=a > b>\"a\"</button>",
            "the value of `disabled` ended at the `>` before this",
            "b",
        ),
        (
            "<div class= />",
            "the attribute has no value after its `=`",
            "/",
        ),
        ("<div id=\"a\", class=\"b\" />", "separated by spaces", ","),
        ("<div {rest} />", "cannot spread attributes", "{"),
        ("<button @click={f} />", "on:click={move |event| ..}", "@"),
        ("<button on:click />", "`on:click` needs a value", "/"),
        (
            "<button onclick={f} />",
            "`onclick` would hold JavaScript, which Div does not run; write `on:click=",
            "onclick",
        ),
        ("<input onChange={f} />", "write `on:change=", "onChange"),
        (
            "<button on:onClick={f} />",
            "write the event as `on:click`",
            "on",
        ),
        (
            "<div className=\"a\" />",
            "write the attribute as `class`",
            "className",
        ),
        (
            "<label htmlFor=\"a\" />",
            "write the attribute as `for`",
            "htmlFor",
        ),
        (
            "<div id=\"a\" id=\"b\" />",
            "the attribute `id` is given twice on `<div>`",
            "id",
        ),
        (
            "<div style:colr=\"red\" />",
            "did you mean `color`?",
            "\"red\"",
        ),
        (
            "<div style:width=\"100\" />",
            "a length needs a unit: `100px`",
            "\"100\"",
        ),
        // Components.
        (
            "<Card style:color=\"red\" />",
            "does not apply to the component `<Card>`; style the element it renders",
            "style",
        ),
        (
            "<Card open />",
            "needs a value, for example `open=true`",
            "open",
        ),
        (
            "<Card aria-label=\"a\" />",
            "give the component a prop `aria_label`",
            "aria",
        ),
    ];

    #[test]
    fn each_mistake_says_what_is_wrong_and_where() {
        let mut wrong = Vec::new();
        for (source, message, place) in MISTAKES {
            let found = errors(source);
            let first = found.first();
            if !first.is_some_and(|(text, start)| text.contains(message) && start == place) {
                wrong.push(format!("{source}\n    {found:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_mismatched_tag_shows_both_ends() {
        let found = errors("<b><i>\"a\"</b></i>");
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[1]
            .0
            .contains("this `<i>` is the element that is still open"));
        assert_eq!(found[1].1, "i");
    }

    #[test]
    fn every_wrong_name_of_a_view_is_reported() {
        let found = errors("<sapn /><div><buton className=\"a\" /></div>");
        assert_eq!(found.len(), 3, "{found:?}");
    }

    #[test]
    fn right_views_have_no_errors() {
        for source in [
            "<br /><p>\"a\"</p>",
            "<div class=\"a\" class={b} class:c={d}>{e}</div>",
            "<svg><path d=\"M0 0\" /><text>\"a\"</text></svg>",
            "<path d=\"M0 0\" />",
            "<foreignObject><p /></foreignObject>",
            "<p>{if a { \"b\" } else if c { \"d\" } else { \"e\" }}</p>",
            "<p>{{ let x = 1; x }}</p>",
            "<p>{a < b}{Vec::<u8>::new().len()}</p>",
            "<p>{items.iter().map(|item| view! { <li>{item}</li> }).collect::<Vec<_>>()}</p>",
            "<button on:click=move |_| f() disabled=a>\"b\"</button>",
            "<div on:my-event={f} on:rowdoubleclick={f} once=\"a\" only=\"b\" />",
            "<blink /><marquee /><q /><x1 />",
        ] {
            assert_eq!(errors(source), [], "{source}");
        }
    }
}
