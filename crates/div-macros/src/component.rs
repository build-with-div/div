//! `#[component]` attribute macro implementation.
//!
//! Transforms a function with named parameters into a component with a
//! generated `Props` struct and a builder that `view!` calls.
//!
//! The props struct is public and unchanged in shape: a required prop is a
//! field of its own type, and an optional prop (`#[prop(optional)]` or
//! `#[prop(default = expr)]`) is an `Option` of it, which the component
//! resolves to `Default::default()` or the expression.
//!
//! The builder (`TagProps::__builder()`, hidden from the docs) has one type
//! parameter per required prop, `div::__props::Unset` until its setter is
//! called and `div::__props::Set<T>` after. Each required prop also gets a
//! hidden trait that only `Set<T>` implements, with a diagnostic that names
//! the component and the prop; `__build()` requires each parameter to
//! implement its prop's trait, so a missing required prop is a compile error
//! that says which one.

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::{Expr, Ident, ItemFn, Type};

/// Entry point for the `#[component]` attribute macro.
pub(crate) fn component_macro(_attr: TokenStream, input: TokenStream) -> TokenStream {
    let func: ItemFn = match syn::parse2(input) {
        Ok(f) => f,
        Err(err) => return err.to_compile_error(),
    };

    match transform_component(func) {
        Ok(ts) => ts,
        Err(err) => err.to_compile_error(),
    }
}

/// How a prop is filled when `view!` leaves it out.
enum Fill {
    /// It must be given.
    Required,
    /// `Default::default()`.
    Optional,
    /// The expression of `#[prop(default = expr)]`.
    Default(Box<Expr>),
}

/// One component parameter.
struct Prop<'a> {
    ident: &'a Ident,
    ty: &'a Type,
    fill: Fill,
    /// `#[prop(children)]`: required, and documented as the children.
    children: bool,
}

/// Perform the component transformation.
fn transform_component(func: ItemFn) -> syn::Result<TokenStream> {
    let vis = &func.vis;
    let fn_name = &func.sig.ident;
    let fn_attrs = &func.attrs;
    let return_type = &func.sig.output;
    let stmts = &func.block.stmts;
    let generics = &func.sig.generics;

    let props_name = format_ident!("{}Props", fn_name);
    let builder_name = format_ident!("__{}PropsBuilder", fn_name);

    let mut props = Vec::new();
    for param in &func.sig.inputs {
        let typed = match param {
            syn::FnArg::Typed(t) => t,
            syn::FnArg::Receiver(r) => {
                return Err(syn::Error::new_spanned(
                    r,
                    "components cannot have a `self` parameter",
                ));
            }
        };

        let ident = match &*typed.pat {
            syn::Pat::Ident(pat_ident) => &pat_ident.ident,
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "component parameters must be simple identifiers",
                ));
            }
        };
        let (fill, children) = prop_options(&typed.attrs)?;
        props.push(Prop {
            ident,
            ty: &typed.ty,
            fill,
            children,
        });
    }

    let mut struct_fields = Vec::new();
    let mut destructure_stmts = Vec::new();
    for prop in &props {
        let Prop { ident, ty, .. } = prop;
        match &prop.fill {
            Fill::Required => {
                let doc = if prop.children {
                    "Auto-generated children prop."
                } else {
                    "Auto-generated required prop."
                };
                struct_fields.push(quote! {
                    #[doc = #doc]
                    pub #ident: #ty
                });
                destructure_stmts.push(quote! {
                    #[allow(unused_variables)]
                    let #ident: #ty = props.#ident;
                });
            }
            Fill::Optional => {
                struct_fields.push(quote! {
                    /// Auto-generated optional prop: `None` is `Default::default()`.
                    pub #ident: ::std::option::Option<#ty>
                });
                destructure_stmts.push(quote! {
                    #[allow(unused_variables)]
                    let #ident: #ty = props.#ident.unwrap_or_default();
                });
            }
            Fill::Default(expr) => {
                struct_fields.push(quote! {
                    /// Auto-generated prop with a default: `None` is the default.
                    pub #ident: ::std::option::Option<#ty>
                });
                destructure_stmts.push(quote! {
                    #[allow(unused_variables)]
                    let #ident: #ty = props.#ident.unwrap_or_else(|| #expr);
                });
            }
        }
    }

    let builder = builder_items(vis, fn_name, &props_name, &builder_name, &props);
    let span = fn_name.span();

    Ok(quote_spanned! {span=>
        /// Auto-generated props struct for the [`#fn_name`] component.
        #[allow(non_camel_case_types)]
        #vis struct #props_name {
            #(#struct_fields),*
        }

        #builder

        #(#fn_attrs)*
        #vis fn #fn_name #generics (props: #props_name) #return_type {
            #(#destructure_stmts)*
            #(#stmts)*
        }
    })
}

/// The builder struct, its setters and `__build`, and one diagnostic trait
/// per required prop.
fn builder_items(
    vis: &syn::Visibility,
    fn_name: &Ident,
    props_name: &Ident,
    builder_name: &Ident,
    props: &[Prop<'_>],
) -> TokenStream {
    let unset = quote! { ::div::__props::Unset };
    let set = quote! { ::div::__props::Set };

    // One type parameter per required prop, in order.
    let required: Vec<(usize, &Prop<'_>)> = props
        .iter()
        .enumerate()
        .filter(|(_, prop)| matches!(prop.fill, Fill::Required))
        .collect();
    let params: Vec<Ident> = (0..required.len())
        .map(|index| format_ident!("__P{}", index))
        .collect();
    let param_of = |index: usize| {
        required
            .iter()
            .position(|(prop_index, _)| *prop_index == index)
            .map(|position| &params[position])
    };
    let trait_of = |prop: &Prop<'_>| format_ident!("__{}Needs_{}", props_name, prop.ident.unraw());

    let fields = props.iter().enumerate().map(|(index, prop)| {
        let ident = prop.ident;
        let ty = prop.ty;
        match param_of(index) {
            Some(param) => quote! { #ident: #param },
            None => quote! { #ident: ::std::option::Option<#ty> },
        }
    });
    let start = props.iter().map(|prop| {
        let ident = prop.ident;
        match prop.fill {
            Fill::Required => quote! { #ident: #unset },
            _ => quote! { #ident: ::std::option::Option::None },
        }
    });

    // A required prop's setter moves its parameter to `Set<T>`; every other
    // field is carried over.
    let setters = props.iter().enumerate().map(|(index, prop)| {
        let ident = prop.ident;
        let ty = prop.ty;
        match param_of(index) {
            Some(own) => {
                let after = params.iter().map(|param| {
                    if param == own {
                        quote! { #set<#ty> }
                    } else {
                        quote! { #param }
                    }
                });
                let moved = props.iter().map(|other| {
                    let field = other.ident;
                    if field == ident {
                        quote! { #field: #set(value) }
                    } else {
                        quote! { #field: self.#field }
                    }
                });
                quote! {
                    #[allow(clippy::type_complexity)]
                    pub fn #ident(self, value: #ty) -> #builder_name<#(#after),*> {
                        #builder_name { #(#moved),* }
                    }
                }
            }
            None => quote! {
                pub fn #ident(mut self, value: #ty) -> Self {
                    self.#ident = ::std::option::Option::Some(value);
                    self
                }
            },
        }
    });

    let traits = required.iter().map(|(_, prop)| {
        let name = trait_of(prop);
        let prop_name = prop.ident.unraw().to_string();
        let message = format!("the component `<{fn_name}>` needs the prop `{prop_name}`");
        let label = format!("`{prop_name}` is missing");
        let note = format!("give it as `{prop_name}=...` in `view!`");
        quote! {
            #[doc(hidden)]
            #[allow(non_camel_case_types)]
            #[diagnostic::on_unimplemented(message = #message, label = #label, note = #note)]
            #vis trait #name<T> {
                fn __take(self) -> T;
            }
            impl<T> #name<T> for #set<T> {
                fn __take(self) -> T {
                    self.0
                }
            }
        }
    });
    let bounds = required.iter().zip(&params).map(|((_, prop), param)| {
        let name = trait_of(prop);
        let ty = prop.ty;
        quote! { #param: #name<#ty> }
    });
    let finish = props.iter().map(|prop| {
        let ident = prop.ident;
        match prop.fill {
            Fill::Required => {
                let name = trait_of(prop);
                quote! { #ident: #name::__take(self.#ident) }
            }
            _ => quote! { #ident: self.#ident },
        }
    });
    let unset_params = params.iter().map(|_| &unset);
    let generics = if params.is_empty() {
        quote! {}
    } else {
        quote! { <#(#params),*> }
    };
    let start_type = if params.is_empty() {
        quote! { #builder_name }
    } else {
        quote! { #builder_name<#(#unset_params),*> }
    };

    quote! {
        #(#traits)*

        /// Builds [`#props_name`] for `view!`; not for direct use.
        #[doc(hidden)]
        #[allow(non_camel_case_types)]
        #vis struct #builder_name #generics {
            #(#fields),*
        }

        impl #props_name {
            /// A builder with no props given; `view!` calls it.
            #[doc(hidden)]
            #vis fn __builder() -> #start_type {
                #builder_name { #(#start),* }
            }
        }

        #[allow(non_camel_case_types)]
        impl #generics #builder_name #generics {
            #(#setters)*

            /// The props, once every required prop is given.
            pub fn __build(self) -> #props_name
            where
                #(#bounds),*
            {
                #props_name { #(#finish),* }
            }
        }
    }
}

/// Parse the `#[prop(..)]` attributes of one parameter: how it is filled
/// when omitted, and whether it is the children.
fn prop_options(attrs: &[syn::Attribute]) -> syn::Result<(Fill, bool)> {
    let mut fill = Fill::Required;
    let mut children = false;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("prop")) {
        attr.parse_nested_meta(|meta| {
            let fills_already = !matches!(fill, Fill::Required);
            if meta.path.is_ident("optional") {
                if fills_already {
                    return Err(meta.error("a prop takes one of `optional` and `default`"));
                }
                fill = Fill::Optional;
                Ok(())
            } else if meta.path.is_ident("default") {
                if fills_already {
                    return Err(meta.error("a prop takes one of `optional` and `default`"));
                }
                let expr: Expr = meta.value()?.parse()?;
                fill = Fill::Default(Box::new(expr));
                Ok(())
            } else if meta.path.is_ident("children") {
                children = true;
                Ok(())
            } else {
                Err(meta.error(
                    "unknown prop option; expected `optional`, `default = expr` or `children`",
                ))
            }
        })?;
    }
    Ok((fill, children))
}

// ─── Tests ──────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;

    fn expand(input: TokenStream) -> String {
        component_macro(TokenStream::new(), input).to_string()
    }

    #[test]
    fn basic_component() {
        let output_str = expand(quote! {
            fn Counter(initial: i32) -> ViewNode {
                let _ = initial;
                ViewNode::Empty
            }
        });
        assert!(output_str.contains("CounterProps"));
        assert!(output_str.contains("pub initial : i32"));
        assert!(output_str.contains("props : CounterProps"));
    }

    #[test]
    fn optional_prop() {
        let output_str = expand(quote! {
            fn Card(title: String, #[prop(optional)] subtitle: String) -> ViewNode {
                let _ = (title, subtitle);
                ViewNode::Empty
            }
        });
        assert!(output_str.contains("pub title : String"));
        assert!(output_str.contains("Option < String >"));
        assert!(output_str.contains("unwrap_or_default"));
    }

    #[test]
    fn default_prop_uses_its_expression() {
        let output_str = expand(quote! {
            fn Meter(#[prop(default = 7)] steps: u8) -> ViewNode {
                let _ = steps;
                ViewNode::Empty
            }
        });
        assert!(output_str.contains("pub steps : :: std :: option :: Option < u8 >"));
        let compact = output_str.replace(' ', "");
        assert!(compact.contains("unwrap_or_else(||7)"), "{output_str}");
    }

    #[test]
    fn builder_has_one_parameter_per_required_prop() {
        let output_str = expand(quote! {
            fn Card(title: String, #[prop(optional)] subtitle: String, count: u32) -> ViewNode {
                ViewNode::Empty
            }
        });
        assert!(output_str.contains("struct __CardPropsBuilder < __P0 , __P1 >"));
        assert!(output_str.contains(
            "fn __builder () -> __CardPropsBuilder < :: div :: __props :: Unset , :: div :: __props :: Unset >"
        ));
        // The required setters move their own parameter only.
        assert!(output_str.contains(
            "pub fn title (self , value : String) -> __CardPropsBuilder < :: div :: __props :: Set < String > , __P1 >"
        ));
        assert!(output_str.contains(
            "pub fn count (self , value : u32) -> __CardPropsBuilder < __P0 , :: div :: __props :: Set < u32 > >"
        ));
        // The optional setter takes the plain value.
        assert!(output_str.contains("pub fn subtitle (mut self , value : String) -> Self"));
        assert!(output_str.contains(
            "where __P0 : __CardPropsNeeds_title < String > , __P1 : __CardPropsNeeds_count < u32 >"
        ));
    }

    #[test]
    fn a_missing_prop_diagnostic_names_the_component_and_the_prop() {
        let output_str = expand(quote! {
            fn Card(title: String) -> ViewNode {
                ViewNode::Empty
            }
        });
        assert!(output_str.contains(
            "diagnostic :: on_unimplemented (message = \"the component `<Card>` needs the prop `title`\" , label = \"`title` is missing\""
        ));
        assert!(output_str.contains("trait __CardPropsNeeds_title < T >"));
        assert!(output_str.contains(
            "impl < T > __CardPropsNeeds_title < T > for :: div :: __props :: Set < T >"
        ));
    }

    #[test]
    fn a_raw_identifier_prop_names_its_trait_without_the_prefix() {
        let output_str = expand(quote! {
            fn Field(r#type: String) -> ViewNode {
                ViewNode::Empty
            }
        });
        assert!(output_str.contains("__FieldPropsNeeds_type"));
        assert!(output_str.contains("needs the prop `type`"));
    }

    #[test]
    fn only_optional_props_need_no_parameters() {
        let output_str = expand(quote! {
            fn Note(#[prop(optional)] text: String) -> ViewNode {
                ViewNode::Empty
            }
        });
        assert!(output_str.contains("struct __NotePropsBuilder {"));
        assert!(output_str.contains("fn __builder () -> __NotePropsBuilder {"));
    }

    #[test]
    fn optional_and_default_together_is_an_error() {
        let output_str = expand(quote! {
            fn Bad(#[prop(optional, default = 1)] count: u32) -> ViewNode {
                ViewNode::Empty
            }
        });
        assert!(output_str.contains("compile_error"));
        assert!(output_str.contains("one of `optional` and `default`"));
    }

    #[test]
    fn an_unknown_prop_option_is_an_error() {
        let output_str = expand(quote! {
            fn Bad(#[prop(sometimes)] count: u32) -> ViewNode {
                ViewNode::Empty
            }
        });
        assert!(output_str.contains("compile_error"));
        assert!(output_str.contains("unknown prop option"));
    }

    #[test]
    fn no_params() {
        let output_str = expand(quote! {
            fn EmptyComponent() -> ViewNode {
                ViewNode::Empty
            }
        });
        assert!(output_str.contains("EmptyComponentProps"));
        assert!(output_str.contains("props : EmptyComponentProps"));
    }

    #[test]
    fn self_param_error() {
        let output_str = expand(quote! {
            fn Bad(self) -> ViewNode {
                ViewNode::Empty
            }
        });
        assert!(output_str.contains("compile_error"));
    }
}
