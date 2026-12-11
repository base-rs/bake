// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Chooses a task result's text form for the generated adapter.
//!
//! The adapter calls `(&&&TextForm::of(&output)).bake_text_kind().text(&output)`.
//! As in `task_error`, method lookup tries each trait at a different reference
//! depth, so the most specific rule that applies is chosen at compile time:
//!
//! 1. A [`Value`] or a floating-point number is data: it has no text form,
//!    even though it implements `Display`, so it is written as an outline,
//!    as a result without `Display` is. (`Display` would write `3.0` as `3`,
//!    and a `Value` as compact JSON.)
//! 2. Any other [`Display`] value's text form is its `Display` output.
//! 3. Anything else has no text form, and the `text` format writes it as an
//!    outline of `key: value` lines.

use crate::{Context, Value};
use std::fmt::Display;
use std::marker::PhantomData;

pub struct TextForm<T>(PhantomData<T>);

impl<T> TextForm<T> {
    pub fn of(_: &T) -> Self {
        Self(PhantomData)
    }
}

pub struct Data;
pub struct Shown;

pub trait ValueText {
    fn bake_text_kind(&self) -> Data {
        Data
    }
}

impl ValueText for &&TextForm<Value> {}
impl ValueText for &&TextForm<f64> {}
impl ValueText for &&TextForm<f32> {}

pub trait DisplayText {
    fn bake_text_kind(&self) -> Shown {
        Shown
    }
}

impl<T: Display> DisplayText for &TextForm<T> {}

pub trait DataText {
    fn bake_text_kind(&self) -> Data {
        Data
    }
}

impl<T> DataText for TextForm<T> {}

impl Data {
    pub fn text<T>(self, _: &T) -> Option<String> {
        None
    }
}

impl Shown {
    pub fn text<T: Display>(self, value: &T) -> Option<String> {
        Some(value.to_string())
    }
}

/// Record the text form of the result the running task is about to return.
pub fn set(context: &mut Context, text: Option<String>) {
    context.set_text(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Report;

    impl Display for Report {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("3 packages")
        }
    }

    // The references select the rule, as in the generated adapter.
    #[allow(clippy::needless_borrow)]
    #[test]
    fn display_values_have_a_text_form_and_data_does_not() {
        let report = Report;
        assert_eq!(
            (&&&TextForm::of(&report)).bake_text_kind().text(&report),
            Some("3 packages".into())
        );
        let value = Value::from(3);
        assert_eq!(
            (&&&TextForm::of(&value)).bake_text_kind().text(&value),
            None
        );
        let whole = 3.0_f64;
        assert_eq!(
            (&&&TextForm::of(&whole)).bake_text_kind().text(&whole),
            None
        );
        let single = 3.0_f32;
        assert_eq!(
            (&&&TextForm::of(&single)).bake_text_kind().text(&single),
            None
        );
        let list = vec![1, 2];
        assert_eq!((&&&TextForm::of(&list)).bake_text_kind().text(&list), None);
    }
}
