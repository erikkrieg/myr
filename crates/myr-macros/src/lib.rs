//! Derive `myr::Widget` for a wrapper by marking one field with `#[widget]`.
//! Enable Myr's `derive` feature to use the macro through `myr`.
use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Member, parse_macro_input};

/// Delegate the widget contract to one explicitly selected field.
/// For a dependency renamed to `ui`, use `#[derive(ui::Widget)]` and put
/// `#[widget(crate = ::ui)]` on the struct. Keep `#[widget]` on the field.
#[proc_macro_derive(Widget, attributes(widget))]
pub fn widget(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
fn expand(mut input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    let mut runtime = None;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("widget")) {
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("crate") {
                return Err(meta.error("Expected #[widget(crate = path)]"));
            }
            if runtime.is_some() {
                return Err(meta.error("Duplicate widget crate path"));
            }
            runtime = Some(meta.value()?.call(syn::Path::parse_mod_style)?);
            Ok(())
        })?;
    }
    let runtime = runtime.unwrap_or_else(|| syn::parse_quote!(::myr));
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            &input,
            "Widget can only be derived for structs",
        ));
    };
    let fields: Vec<_> = data
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| f.attrs.iter().any(|a| a.path().is_ident("widget")))
        .collect();
    if fields.len() != 1 {
        return Err(syn::Error::new_spanned(
            &input,
            "Select exactly one delegate field with #[widget]",
        ));
    }
    let (index, field) = fields[0];
    for attr in &field.attrs {
        if attr.path().is_ident("widget") {
            attr.meta.require_path_only()?;
        }
    }
    let member = field
        .ident
        .clone()
        .map(Member::Named)
        .unwrap_or_else(|| Member::Unnamed(index.into()));
    let ty = &field.ty;
    input
        .generics
        .make_where_clause()
        .predicates
        .push(syn::parse_quote!(#ty: #runtime::Widget));
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let name = &input.ident;
    Ok(quote! {
        impl #impl_generics #runtime::Widget for #name #ty_generics #where_clause {
            type Settings = <#ty as #runtime::Widget>::Settings;
            type Message = <#ty as #runtime::Widget>::Message;
            #runtime::__myr_forward_widget!(self => self.#member);
            fn configure(&mut self, settings: &Self::Settings) {
                #runtime::Widget::configure(&mut self.#member, settings);
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_ambiguous_or_invalid_delegates() {
        for input in [
            quote!(
                struct Missing {
                    field: u8,
                }
            ),
            quote!(
                struct Many {
                    #[widget]
                    a: u8,
                    #[widget]
                    b: u8,
                }
            ),
            quote!(
                enum Unsupported {
                    A,
                }
            ),
            quote!(
                struct Options(#[widget(unknown)] u8);
            ),
            quote!(
                #[widget(crate = ::ui, crate = ::other)]
                struct Duplicate(#[widget] u8);
            ),
            quote!(
                #[widget(runtime = ::ui)]
                struct Unknown(#[widget] u8);
            ),
        ] {
            assert!(expand(syn::parse2(input).unwrap()).is_err());
        }
    }
}
