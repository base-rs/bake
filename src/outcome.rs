// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A task's outcome: its result as the following task receives it, a value or
//! a stream, with its text form.
//!
//! The generated adapter calls
//! `(&&&&&&ResultOf::of(&output)).bake_result_kind().outcome(output)`. As in
//! `task_error`, method lookup tries each trait at a different reference
//! depth, so the most specific rule that applies is chosen at compile time:
//!
//! 1. An [`Iterator`] of `Result<T, E>` items, where `T` implements
//!    `Serialize`, is a fallible stream: each `Ok` value is an item, and an
//!    `Err` fails the command when it is read. An `E` that converts into
//!    `Box<dyn std::error::Error + Send + Sync>`, such as `bake::Error`, any
//!    `Send + Sync` standard error, a boxed error, `anyhow::Error`, or
//!    `String`, keeps its sources, and a `bake::Error`, boxed or not, the task
//!    it belongs to.
//! 2. Any other `E` that implements [`Display`], such as an error that is not
//!    `Send`, becomes an error with its message.
//! 3. Any other [`Iterator`] whose items implement `Serialize` is a stream: its
//!    items are converted as they are read, and output tasks write each one as
//!    it arrives, so a large result never has to fit in memory.
//! 4. A [`Value`] or a floating-point number is data: it has no text form,
//!    even though it implements `Display`, so the `text` format writes it as
//!    an outline, as it does a result without `Display`. (`Display` would
//!    write `3.0` as `3`, and a `Value` as compact JSON.) An [`Outcome`],
//!    which Bake's input tasks return, is passed on as it is.
//! 5. Any other [`Display`] value's text form is its `Display` output.
//! 6. Anything else is converted to a [`Value`] at once, without a text form.

use crate::stream::Items;
use crate::{Error, Result, Value};
use serde::Serialize;
use std::fmt::Display;
use std::marker::PhantomData;

/// An error that keeps its sources when it fails a stream.
type BoxedError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// A task's result, as the following task receives it.
pub struct Outcome {
    pub(crate) content: Content,
    /// The result's text form, if its type implements `Display`.
    pub(crate) text: Option<String>,
}

/// A result: a value, or a stream until it is read.
pub(crate) enum Content {
    /// A result read whole.
    Value(Value),
    /// A streamed result, not yet read.
    Stream(Items),
    /// A streamed result that a task has taken to read item by item, so it
    /// cannot also be read whole.
    Read,
}

impl Outcome {
    /// A value without a text form.
    pub(crate) fn value(value: Value) -> Self {
        Self {
            content: Content::Value(value),
            text: None,
        }
    }

    /// A stream, left unread until a following task needs it.
    pub(crate) fn stream(items: Items) -> Self {
        Self {
            content: Content::Stream(items),
            text: None,
        }
    }
}

pub struct ResultOf<T>(PhantomData<T>);

impl<T> ResultOf<T> {
    pub fn of(_: &T) -> Self {
        Self(PhantomData)
    }
}

pub struct ErrorStreamed;
pub struct MessageStreamed;
pub struct Streamed;
pub struct Passed;
pub struct Data;
pub struct Shown;

pub trait ErrorStreamResult {
    fn bake_result_kind(&self) -> ErrorStreamed {
        ErrorStreamed
    }
}

impl<T, Item, E> ErrorStreamResult for &&&&&ResultOf<T>
where
    T: Iterator<Item = std::result::Result<Item, E>> + 'static,
    Item: Serialize,
    E: Into<BoxedError>,
{
}

pub trait MessageStreamResult {
    fn bake_result_kind(&self) -> MessageStreamed {
        MessageStreamed
    }
}

impl<T, Item, E> MessageStreamResult for &&&&ResultOf<T>
where
    T: Iterator<Item = std::result::Result<Item, E>> + 'static,
    Item: Serialize,
    E: Display,
{
}

pub trait StreamResult {
    fn bake_result_kind(&self) -> Streamed {
        Streamed
    }
}

impl<T> StreamResult for &&&ResultOf<T>
where
    T: Iterator + 'static,
    T::Item: Serialize,
{
}

pub trait OutcomeResult {
    fn bake_result_kind(&self) -> Passed {
        Passed
    }
}

impl OutcomeResult for &&ResultOf<Outcome> {}

pub trait DataResult {
    fn bake_result_kind(&self) -> Data {
        Data
    }
}

impl DataResult for &&ResultOf<Value> {}
impl DataResult for &&ResultOf<f64> {}
impl DataResult for &&ResultOf<f32> {}

pub trait DisplayResult {
    fn bake_result_kind(&self) -> Shown {
        Shown
    }
}

impl<T: Display> DisplayResult for &ResultOf<T> {}

pub trait ValueResult {
    fn bake_result_kind(&self) -> Data {
        Data
    }
}

impl<T> ValueResult for ResultOf<T> {}

impl ErrorStreamed {
    pub fn outcome<T, Item, E>(self, output: T) -> Result<Outcome>
    where
        T: Iterator<Item = std::result::Result<Item, E>> + 'static,
        Item: Serialize,
        E: Into<BoxedError>,
    {
        // A `bake::Error` comes back as it is, keeping the task it belongs to.
        Ok(Outcome::stream(Box::new(output.map(|item| {
            item.map_err(|error| Error::from_boxed(error.into()))
                .and_then(crate::value)
        }))))
    }
}

impl MessageStreamed {
    pub fn outcome<T, Item, E>(self, output: T) -> Result<Outcome>
    where
        T: Iterator<Item = std::result::Result<Item, E>> + 'static,
        Item: Serialize,
        E: Display,
    {
        Ok(Outcome::stream(Box::new(output.map(|item| {
            item.map_err(|error| Error::new(error.to_string()))
                .and_then(crate::value)
        }))))
    }
}

impl Streamed {
    pub fn outcome<T>(self, output: T) -> Result<Outcome>
    where
        T: Iterator + 'static,
        T::Item: Serialize,
    {
        Ok(Outcome::stream(Box::new(output.map(crate::value))))
    }
}

impl Passed {
    pub fn outcome(self, output: Outcome) -> Result<Outcome> {
        Ok(output)
    }
}

impl Data {
    pub fn outcome<T: Serialize>(self, output: T) -> Result<Outcome> {
        crate::value(output).map(Outcome::value)
    }
}

impl Shown {
    pub fn outcome<T: Serialize + Display>(self, output: T) -> Result<Outcome> {
        let text = output.to_string();
        Ok(Outcome {
            text: Some(text),
            ..Outcome::value(crate::value(output)?)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Serialize)]
    struct Report;

    impl Display for Report {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("3 packages")
        }
    }

    /// A result with a text form that cannot be converted to a value.
    struct Broken;

    impl Display for Broken {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("broken")
        }
    }

    impl Serialize for Broken {
        fn serialize<S: serde::Serializer>(&self, _: S) -> std::result::Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("cannot serialize"))
        }
    }

    /// The outcome the generated adapter makes of a result.
    macro_rules! outcome {
        ($output:expr) => {{
            let output = $output;
            #[allow(clippy::needless_borrow)]
            (&&&&&&ResultOf::of(&output))
                .bake_result_kind()
                .outcome(output)
        }};
    }

    #[test]
    fn display_values_have_a_text_form_and_data_does_not() {
        let text = |outcome: Result<Outcome>| outcome.unwrap().text;
        assert_eq!(text(outcome!(Report)).as_deref(), Some("3 packages"));
        assert_eq!(
            text(outcome!(String::from("text"))).as_deref(),
            Some("text")
        );
        assert_eq!(text(outcome!(Value::from(3))), None);
        assert_eq!(text(outcome!(3.0_f64)), None);
        assert_eq!(text(outcome!(3.0_f32)), None);
        assert_eq!(text(outcome!(vec![1, 2])), None);
        assert!(outcome!(Broken).is_err());
    }
}
