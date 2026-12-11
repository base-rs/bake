// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::documentation::documentation_help;
use crate::parameter::{Declaration, options, parameter, parameter_list};
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, LitStr};

pub(crate) fn expand(item: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    const SHAPE: &str = "option groups must be non-generic structs with named fields";
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(&item.generics, SHAPE));
    }
    let runtime = crate::runtime(&item.attrs, "other options belong on fields")?;
    let Data::Struct(data) = &item.data else {
        return Err(syn::Error::new_spanned(&item.ident, SHAPE));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(&item.ident, SHAPE));
    };
    let arguments = format_ident!("__bake_arguments", span = proc_macro2::Span::mixed_site());
    let mut descriptors = Vec::new();
    let mut values = Vec::new();
    for field in &fields.named {
        let Some(identifier) = &field.ident else {
            unreachable!("fields of a struct with named fields have names")
        };
        let name = identifier.to_string().trim_start_matches("r#").to_owned();
        let mut settings = options(&mut field.attrs.clone())?;
        // A field's documentation is its help, unless `help` gives other text.
        if settings.help.is_none() && !settings.flatten {
            settings.help = documentation_help(&field.attrs)
                .map(|help| LitStr::new(&help, proc_macro2::Span::call_site()));
        }
        let parsed = parameter(
            &name,
            &field.ty,
            settings,
            &runtime,
            &arguments,
            Declaration::Group,
            field,
        )?;
        descriptors.push(parsed.descriptors);
        let value = parsed.value;
        values.push(quote!(#identifier: #value));
    }
    let group = &item.ident;
    let parameters = parameter_list(&runtime, &descriptors);
    Ok(quote! {
        impl #runtime::Options for #group {
            fn parameters() -> ::std::vec::Vec<#runtime::Parameter> {
                #parameters
            }

            fn from_arguments(#arguments: &#runtime::Arguments) -> #runtime::Result<Self> {
                ::core::result::Result::Ok(Self { #(#values),* })
            }
        }
    })
}
