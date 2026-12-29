//! Resolve defaults before constructing a public props struct with plain fields.

use super::{quote, Fill, Ident, Prop, TokenStream};

pub(super) fn parse(current: &Fill, meta: syn::meta::ParseNestedMeta<'_>) -> syn::Result<Fill> {
    let builder = meta.path.is_ident("builder_default");
    if !matches!(current, Fill::Required) {
        return Err(
            meta.error(if builder || matches!(current, Fill::BuilderDefault(_)) {
                "choose only one of `builder_default`, `optional` and `default`"
            } else {
                "a prop takes one of `optional` and `default`"
            }),
        );
    }
    if meta.path.is_ident("optional") {
        return Ok(Fill::Optional);
    }
    let expr = Box::new(meta.value()?.parse()?);
    Ok(if builder {
        Fill::BuilderDefault(expr)
    } else {
        Fill::Default(expr)
    })
}

pub(super) fn finish(
    name: &Ident,
    props: &[Prop<'_>],
    trait_of: impl Fn(&Prop<'_>) -> Ident,
) -> TokenStream {
    let fields = props.iter().map(|prop| prop.ident);
    // Bind in declaration order so a default can borrow an earlier field,
    // for example an item's label can default to a copy of its value.
    let bindings = props.iter().map(|prop| {
        let field = prop.ident;
        let value = match &prop.fill {
            Fill::Required => {
                let getter = trait_of(prop);
                quote! { #getter::__take(self.#field) }
            }
            Fill::BuilderDefault(expr) => quote! { self.#field.unwrap_or_else(|| #expr) },
            Fill::Default(_) | Fill::Optional => quote! { self.#field },
        };
        quote! { let #field = #value; }
    });
    quote! {
        #(#bindings)*
        #name { #(#fields),* }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::component_macro;

    #[test]
    fn builder_default_cannot_be_combined_with_other_defaults() {
        for options in [
            quote! { optional, builder_default = 1 },
            quote! { builder_default = 1, optional },
            quote! { builder_default = 1, default = 2 },
            quote! { builder_default = 1, builder_default = 2 },
        ] {
            let input = quote! {
                fn Meter(#[prop(#options)] steps: u8) -> ViewNode { ViewNode::Empty }
            };
            let output = component_macro(TokenStream::new(), input).to_string();
            assert!(output.contains("compile_error"), "{output}");
            assert!(
                output.contains("choose only one of `builder_default`"),
                "{output}"
            );
        }
    }
}
