// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use syn::{Attribute, Expr};

/// The lines of an item's documentation comments, trimmed.
pub(crate) fn documentation(attributes: &[Attribute]) -> Vec<String> {
    let mut lines = Vec::new();
    for attribute in attributes {
        if attribute.path().is_ident("doc")
            && let syn::Meta::NameValue(value) = &attribute.meta
            && let Expr::Lit(value) = &value.value
            && let syn::Lit::Str(value) = &value.lit
        {
            lines.push(value.value().trim().to_owned());
        }
    }
    lines
}

/// The first paragraph of an item's documentation, on one line, as help.
pub(crate) fn documentation_help(attributes: &[Attribute]) -> Option<String> {
    let help = documentation(attributes)
        .into_iter()
        .skip_while(String::is_empty)
        .take_while(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let help = plain_text(&help);
    (!help.is_empty()).then_some(help)
}

/// Documentation as plain text for help: `` `code` `` as `code`, and a link
/// `[text](url)` as its text.
pub(crate) fn plain_text(markdown: &str) -> String {
    let mut text = String::new();
    let mut rest = markdown;
    while let Some(start) = rest.find('[') {
        let link = rest[start..]
            .find("](")
            .map(|middle| start + middle)
            .and_then(|middle| rest[middle..].find(')').map(|end| (middle, middle + end)));
        let Some((middle, end)) = link else {
            break;
        };
        text.push_str(&rest[..start]);
        text.push_str(&rest[start + 1..middle]);
        rest = &rest[end + 1..];
    }
    text.push_str(rest);
    text.replace('`', "")
}
