use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Member, parse_macro_input};

/// Delegate the widget contract to one explicitly selected field.
#[proc_macro_derive(Widget, attributes(widget))]
pub fn widget(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
fn expand(mut input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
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
        .push(syn::parse_quote!(#ty: ::myr::Widget));
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let name = &input.ident;
    Ok(quote! {
        impl #impl_generics ::myr::Widget for #name #ty_generics #where_clause {
            type Settings = <#ty as ::myr::Widget>::Settings;
            type Message = <#ty as ::myr::Widget>::Message;
            fn render(&mut self, frame: &mut ::myr::ratatui::Frame, view: ::myr::widget::View) {
                ::myr::Widget::render(&mut self.#member, frame, view);
            }
            fn event(&mut self, event: ::myr::widget::Event, now: ::std::time::Instant) -> ::myr::widget::Outcome<Self::Message> {
                ::myr::Widget::event(&mut self.#member, event, now)
            }
            fn copy_text(&self) -> Option<::std::string::String> {
                ::myr::Widget::copy_text(&self.#member)
            }
            fn copy_regions(&self) -> Option<::std::vec::Vec<::myr::ratatui::layout::Rect>> {
                ::myr::Widget::copy_regions(&self.#member)
            }
            fn overlay_active(&self) -> bool {
                ::myr::Widget::overlay_active(&self.#member)
            }
            fn captures_pointer(&self, button: ::myr::crossterm::event::MouseButton) -> bool {
                ::myr::Widget::captures_pointer(&self.#member, button)
            }
            fn context(&self, pane: ::myr::focus::PaneId) -> Option<::myr::focus::Context> {
                ::myr::Widget::context(&self.#member, pane)
            }
            fn bindings(&self, pane: ::myr::focus::PaneId) -> ::std::vec::Vec<::myr::keys::Binding> {
                ::myr::Widget::bindings(&self.#member, pane)
            }
            fn commands(&self) -> ::std::vec::Vec<::myr::commands::Command> {
                ::myr::Widget::commands(&self.#member)
            }
            fn take_editor_request(&mut self) -> Option<::myr::editor::Request> {
                ::myr::Widget::take_editor_request(&mut self.#member)
            }
            fn editor_finished(&mut self, result: ::std::io::Result<::std::process::ExitStatus>) -> ::myr::widget::Outcome<Self::Message> {
                ::myr::Widget::editor_finished(&mut self.#member, result)
            }
            fn validate_settings(&self, settings: &::myr::layout::ResolvedWidgetSettings) -> Result<(), ::myr::layout::Error>
            where Self::Settings: 'static {
                ::myr::Widget::validate_settings(&self.#member, settings)
            }
            fn configure_resolved(&mut self, settings: &::myr::layout::ResolvedWidgetSettings) -> Result<(), ::myr::layout::Error>
            where Self::Settings: 'static {
                ::myr::Widget::configure_resolved(&mut self.#member, settings)
            }
            fn configure(&mut self, settings: &Self::Settings) {
                ::myr::Widget::configure(&mut self.#member, settings);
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
        ] {
            assert!(expand(syn::parse2(input).unwrap()).is_err());
        }
    }
}
