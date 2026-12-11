// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use quote::quote;
use syn::{Data, DeriveInput, Fields, LitStr};

pub(crate) fn expand(item: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    const SHAPE: &str = "choices must be a non-generic enum whose variants have no fields";
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(syn::Error::new_spanned(&item.generics, SHAPE));
    }
    let runtime = crate::runtime(&item.attrs, "names belong on variants")?;
    let Data::Enum(data) = &item.data else {
        return Err(syn::Error::new_spanned(&item.ident, SHAPE));
    };
    if data.variants.is_empty() {
        return Err(syn::Error::new_spanned(
            &item.ident,
            "choices need at least one variant",
        ));
    }
    let mut variants = Vec::new();
    let mut names = Vec::new();
    for variant in &data.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(syn::Error::new_spanned(variant, SHAPE));
        }
        let mut name = None;
        for attribute in variant
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("bake"))
        {
            attribute.parse_nested_meta(|meta| {
                if meta.path.is_ident("name") {
                    let value: LitStr = meta.value()?.parse()?;
                    name = Some(value.value());
                    Ok(())
                } else {
                    Err(meta.error("expected name"))
                }
            })?;
        }
        let name = name.unwrap_or_else(|| kebab_case(&variant.ident.to_string()));
        if names.contains(&name) {
            return Err(syn::Error::new_spanned(
                variant,
                format!("duplicate choice {name:?}"),
            ));
        }
        variants.push(&variant.ident);
        names.push(name);
    }
    let expected = match names.as_slice() {
        [only] => only.clone(),
        [rest @ .., last] => format!("{}, or {last}", rest.join(", ")),
        [] => unreachable!("checked above"),
    };
    let message = format!("use {expected}");
    let enumeration = &item.ident;
    Ok(quote! {
        impl #runtime::Choices for #enumeration {
            fn choices() -> &'static [&'static str] {
                &[#(#names),*]
            }
        }

        impl ::core::str::FromStr for #enumeration {
            type Err = #runtime::Error;

            fn from_str(value: &str) -> #runtime::Result<Self> {
                match value {
                    #(#names => ::core::result::Result::Ok(Self::#variants),)*
                    _ => ::core::result::Result::Err(#runtime::Error::new(::std::format!(
                        "unknown value {value:?}; {}",
                        #message
                    ))),
                }
            }
        }

        impl ::core::fmt::Display for #enumeration {
            fn fmt(&self, formatter: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                formatter.write_str(match self {
                    #(Self::#variants => #names,)*
                })
            }
        }
    })
}

/// A variant name in kebab case: `ReleaseWithDebug` is `release-with-debug`,
/// and `HttpServer` or `HTTPServer` is `http-server`.
pub(crate) fn kebab_case(name: &str) -> String {
    let characters: Vec<char> = name.chars().collect();
    let mut kebab = String::new();
    for (index, character) in characters.iter().enumerate() {
        if character.is_uppercase() && index > 0 {
            let previous = characters[index - 1];
            let next_lowercase = characters
                .get(index + 1)
                .is_some_and(|next| next.is_lowercase());
            if previous.is_lowercase()
                || previous.is_ascii_digit()
                || (previous.is_uppercase() && next_lowercase)
            {
                kebab.push('-');
            }
        }
        kebab.extend(character.to_lowercase());
    }
    kebab
}
