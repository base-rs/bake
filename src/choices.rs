// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Parameter;
use std::marker::PhantomData;

/// A type whose values are one of a fixed set of names, such as an output
/// format. Task help shows the names in place of the type, as in
/// `--format <text|json|ndjson>`, and the task listing includes them.
///
/// Derive it for an enum whose variants have no fields. The derive also
/// implements `FromStr` and `Display` with each variant's name in kebab case,
/// so the enum can be a task parameter directly:
///
/// ```
/// #[derive(bake::Choices, Debug, PartialEq)]
/// enum Profile {
///     Debug,
///     Release,
///     ReleaseWithDebug,
/// }
///
/// assert_eq!(<Profile as bake::Choices>::choices(), ["debug", "release", "release-with-debug"]);
/// assert_eq!("release".parse::<Profile>().unwrap(), Profile::Release);
/// assert_eq!(Profile::ReleaseWithDebug.to_string(), "release-with-debug");
/// assert!("fast".parse::<Profile>().is_err());
/// ```
///
/// Implement it by hand for a type that parses other spellings too; its
/// choices are the names help shows.
pub trait Choices {
    /// The names a value can take, in the order help shows them.
    fn choices() -> &'static [&'static str];
}

/// Finds a parameter type's choices for the generated task adapter: the
/// method lookup takes the `Choices` implementation when there is one.
pub struct ChoicesOf<T>(PhantomData<T>);

impl<T> ChoicesOf<T> {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

pub trait HasChoices {
    fn bake_choices(&self) -> &'static [&'static str];
}

impl<T: Choices> HasChoices for &ChoicesOf<T> {
    fn bake_choices(&self) -> &'static [&'static str] {
        T::choices()
    }
}

pub trait NoChoices {
    fn bake_choices(&self) -> &'static [&'static str] {
        &[]
    }
}

impl<T> NoChoices for ChoicesOf<T> {}

/// Record a parameter's choices, if its type has any.
pub fn with_choices(parameter: Parameter, choices: &[&str]) -> Parameter {
    if choices.is_empty() {
        parameter
    } else {
        parameter.choices(choices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OutputFormat;

    // The references select the implementation, as in the generated adapter.
    #[allow(clippy::needless_borrow)]
    #[test]
    fn finds_the_choices_of_types_that_have_them() {
        assert_eq!(
            (&&ChoicesOf::<OutputFormat>::new()).bake_choices(),
            ["text", "json", "ndjson"]
        );
        assert!((&&ChoicesOf::<String>::new()).bake_choices().is_empty());
        let parameter = with_choices(Parameter::new::<String>("name"), &[]);
        assert!(parameter.choices.is_empty());
    }
}
