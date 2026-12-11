// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Compile ordinary Rust functions into explicit Bake task descriptors.

mod choices;
mod documentation;
mod options;
mod parameter;
mod task;

use proc_macro::TokenStream;
use syn::{Attribute, DeriveInput, ItemFn, Path, parse_macro_input};

/// Preserve a synchronous function and generate `function_task()` beside it.
/// Task functions return a Result whose successful value implements Serialize.
#[proc_macro_attribute]
pub fn task(attributes: TokenStream, input: TokenStream) -> TokenStream {
    let function = parse_macro_input!(input as ItemFn);
    or_compile_error(task::expand(attributes.into(), function)).into()
}

/// Implement `bake::Options` for a struct whose named fields become named options of every task that flattens it with `#[bake(flatten)]`.
///
/// Fields take the same options as task parameters, except `positional`, `context`, and `input`: a scalar field without a default is a required named option. Use `#[bake(runtime = ::alias)]` on the struct if the core dependency was renamed from bake.
#[proc_macro_derive(Options, attributes(bake))]
pub fn options_group(input: TokenStream) -> TokenStream {
    let item = parse_macro_input!(input as DeriveInput);
    or_compile_error(options::expand(item)).into()
}

/// Implement `bake::Choices`, `FromStr`, and `Display` for an enum whose
/// variants have no fields, naming each value after its variant in kebab case,
/// so the enum can be a task parameter whose help lists its values.
///
/// `#[bake(name = "...")]` on a variant gives it another name, and
/// `#[bake(runtime = ::alias)]` on the enum names a renamed core dependency.
#[proc_macro_derive(Choices, attributes(bake))]
pub fn choices(input: TokenStream) -> TokenStream {
    let item = parse_macro_input!(input as DeriveInput);
    or_compile_error(choices::expand(item)).into()
}

/// The generated code, or the error as a compile error.
fn or_compile_error(output: syn::Result<proc_macro2::TokenStream>) -> proc_macro2::TokenStream {
    output.unwrap_or_else(syn::Error::into_compile_error)
}

/// The core crate's path for a derived item: `::bake`, or the path a
/// `#[bake(runtime = ...)]` attribute gives, which is the only option the
/// item itself takes. `elsewhere` says where the other options belong.
fn runtime(attributes: &[Attribute], elsewhere: &str) -> syn::Result<Path> {
    let mut runtime: Path = syn::parse_quote!(::bake);
    for attribute in attributes
        .iter()
        .filter(|attribute| attribute.path().is_ident("bake"))
    {
        attribute.parse_nested_meta(|meta| {
            if meta.path.is_ident("runtime") {
                runtime = meta.value()?.parse()?;
                Ok(())
            } else {
                Err(meta.error(format!("expected runtime; {elsewhere}")))
            }
        })?;
    }
    Ok(runtime)
}

#[cfg(test)]
mod expansion_tests;
