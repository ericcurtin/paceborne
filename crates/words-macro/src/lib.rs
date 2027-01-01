// SPDX-License-Identifier: Apache-2.0
//! `rsx!` and `say!`. Both look like the ones everybody knows, and also find the text in another language.

mod walk;

use proc_macro::TokenStream;

/// The `rsx!` of Dioxus, with its text and the names for screen readers in the chosen language.
#[proc_macro]
pub fn rsx(input: TokenStream) -> TokenStream {
    let body = walk::page(input.into());
    quote::quote! { ::dioxus::prelude::rsx! { #body } }.into()
}

/// Like `format!`, for text that people read.
#[proc_macro]
pub fn say(input: TokenStream) -> TokenStream {
    walk::sentence(input.into()).into()
}
