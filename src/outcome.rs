// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A task's outcome: its result as the following task receives it, a value or
//! a stream, with its text form.
//!
//! The generated adapter calls
//! `(&&&&ResultOf::of(&output)).bake_result_kind().outcome(output)`. As in
//! `task_error`, method lookup tries each trait at a different reference
//! depth, so the first rule that applies to the result's type is chosen at
//! compile time. Each rule's requirements are on its `outcome` method, so a
//! type that meets none of them is reported as missing what its rule needs:
//!
//! 1. An [`Iterator`] of `Result<T, E>` items, whose error converts into
//!    `Box<dyn std::error::Error + Send + Sync>`, is a fallible stream: each
//!    `Ok` value is an item, and an `Err` fails the command when it is read,
//!    keeping its sources, as a task's own error does.
//! 2. Any other [`Iterator`] of `Result<T, E>` items is a fallible stream
//!    whose error must implement [`Display`], and keeps its message only.
//! 3. Any other [`Iterator`] is a stream: its items are converted as they are
//!    read, and output tasks write each one as it arrives, so a large result
//!    never has to fit in memory. An [`Outcome`] is passed on as it is.
//! 4. Anything else is a value, converted at once.
//!
//! Items and values must implement `Serialize`. A result has a text form only
//! when its task is marked `#[bake::task(text)]`, which requires a value: its
//! `Display` output.

use crate::stream::Items;
use crate::task_error::BoxedError;
use crate::{Error, Result, Value};
use serde::Serialize;
use std::fmt::Display;
use std::marker::PhantomData;

/// A task's result, as the following task receives it.
/// What a task produces: its result as the following task receives it, a
/// value or a stream, and a value's text form, if it has one.
///
/// A `#[bake::task]` function returns its result, and Bake makes its outcome
/// by the rules above. A task that returns an `Outcome` itself chooses when
/// it runs, as Bake's input tasks choose a value or a stream by the format
/// they read; so does a function given to [`Task::new`](crate::Task::new).
pub struct Outcome {
    pub(crate) content: Content,
    /// The value's text form, which the `text` output format writes instead.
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
    pub fn value(value: Value) -> Self {
        Self {
            content: Content::Value(value),
            text: None,
        }
    }

    /// A value with a text form, which the `text` output format writes
    /// instead of the value.
    pub fn with_text(value: Value, text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::value(value)
        }
    }

    /// A stream, whose items are read as a following task needs them. An
    /// `Err` item fails the command where it is read.
    pub fn stream(items: impl Iterator<Item = Result<Value>> + 'static) -> Self {
        Self {
            content: Content::Stream(Box::new(items)),
            text: None,
        }
    }
}

impl From<Value> for Outcome {
    fn from(value: Value) -> Self {
        Self::value(value)
    }
}

impl std::fmt::Debug for Outcome {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut outcome = formatter.debug_struct("Outcome");
        match &self.content {
            Content::Value(value) => outcome.field("value", value),
            Content::Stream(_) => outcome.field("stream", &"unread"),
            Content::Read => outcome.field("stream", &"read"),
        };
        outcome.field("text", &self.text).finish()
    }
}

pub struct ResultOf<T>(PhantomData<T>);

impl<T> ResultOf<T> {
    pub fn of(_: &T) -> Self {
        Self(PhantomData)
    }
}

pub struct SourcedStream;
pub struct MessageStream;
pub struct Stream;
pub struct Passed;
pub struct Single;

pub trait SourcedStreamResult {
    fn bake_result_kind(&self) -> SourcedStream {
        SourcedStream
    }
}

impl<T, Item, E> SourcedStreamResult for &&&ResultOf<T>
where
    T: Iterator<Item = std::result::Result<Item, E>>,
    E: Into<BoxedError>,
{
}

pub trait MessageStreamResult {
    fn bake_result_kind(&self) -> MessageStream {
        MessageStream
    }
}

impl<T, Item, E> MessageStreamResult for &&ResultOf<T> where
    T: Iterator<Item = std::result::Result<Item, E>>
{
}

pub trait StreamResult {
    fn bake_result_kind(&self) -> Stream {
        Stream
    }
}

impl<T: Iterator> StreamResult for &ResultOf<T> {}

pub trait OutcomeResult {
    fn bake_result_kind(&self) -> Passed {
        Passed
    }
}

impl OutcomeResult for &ResultOf<Outcome> {}

pub trait ValueResult {
    fn bake_result_kind(&self) -> Single {
        Single
    }
}

impl<T> ValueResult for ResultOf<T> {}

impl SourcedStream {
    pub fn outcome<T, Item, E>(self, output: T) -> Result<Outcome>
    where
        T: Iterator<Item = std::result::Result<Item, E>> + 'static,
        Item: Serialize,
        E: Into<BoxedError>,
    {
        Ok(Outcome::stream(output.map(|item| {
            // A `bake::Error` comes back as it is, keeping the task it belongs to.
            item.map_err(|error| Error::from_boxed(error.into()))
                .and_then(crate::value)
        })))
    }
}

impl MessageStream {
    pub fn outcome<T, Item, E>(self, output: T) -> Result<Outcome>
    where
        T: Iterator<Item = std::result::Result<Item, E>> + 'static,
        Item: Serialize,
        E: Display,
    {
        Ok(Outcome::stream(output.map(|item| {
            item.map_err(|error| Error::new(error.to_string()))
                .and_then(crate::value)
        })))
    }
}

impl Stream {
    pub fn outcome<T>(self, output: T) -> Result<Outcome>
    where
        T: Iterator + 'static,
        T::Item: Serialize,
    {
        Ok(Outcome::stream(output.map(crate::value)))
    }
}

impl Passed {
    pub fn outcome(self, output: Outcome) -> Result<Outcome> {
        Ok(output)
    }
}

impl Single {
    pub fn outcome<T: Serialize>(self, output: T) -> Result<Outcome> {
        crate::value(output).map(Outcome::value)
    }
}

/// The rules whose results can have a text form: only a value's.
#[diagnostic::on_unimplemented(
    message = "a task marked `text` must return a value, not a stream or an `Outcome`",
    label = "only a value returned as it is can be given a text form"
)]
pub trait TextRule {}

impl TextRule for Single {}

/// A `#[bake::task(text)]` task's outcome: its value, with its `Display`
/// output as its text form.
pub fn text_outcome<T: Serialize + Display>(_: impl TextRule, output: T) -> Result<Outcome> {
    let text = output.to_string();
    Ok(Outcome::with_text(crate::value(output)?, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A result that cannot be converted to a value.
    struct Broken;

    /// A result with a text form.
    struct Shown<T>(T);

    impl<T> Display for Shown<T> {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("shown")
        }
    }

    impl<T: Serialize> Serialize for Shown<T> {
        fn serialize<S: serde::Serializer>(
            &self,
            serializer: S,
        ) -> std::result::Result<S::Ok, S::Error> {
            self.0.serialize(serializer)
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
            (&&&&ResultOf::of(&output))
                .bake_result_kind()
                .outcome(output)
        }};
    }

    /// An outcome's content: its value, or each of its items, or the error
    /// they end with.
    fn content(outcome: Result<Outcome>) -> std::result::Result<Value, String> {
        match outcome.map_err(|error| error.to_string())?.content {
            Content::Value(value) => Ok(value),
            Content::Stream(items) => items
                .collect::<Result<Vec<_>>>()
                .map(|items| serde_json::json!({ "stream": items }))
                .map_err(|error| error.to_string()),
            Content::Read => unreachable!("a new outcome has not been read"),
        }
    }

    #[test]
    fn results_are_values_or_streams_without_a_text_form() {
        let stream = |items: Value| Ok(serde_json::json!({ "stream": items }));
        assert_eq!(content(outcome!(3.0_f64)), Ok(Value::from(3.0)));
        assert_eq!(content(outcome!(vec![1, 2])), Ok(serde_json::json!([1, 2])));
        assert_eq!(content(outcome!(1..3)), stream(serde_json::json!([1, 2])));
        let items: Vec<Result<u64>> = vec![Ok(1), Err(Error::new("bad"))];
        assert_eq!(content(outcome!(items.into_iter())), Err("bad".into()));
        let items: Vec<std::result::Result<u64, std::rc::Rc<str>>> =
            vec![Err("not sendable".into())];
        assert_eq!(
            content(outcome!(items.into_iter())),
            Err("not sendable".into())
        );
        assert!(content(outcome!(Broken)).is_err());
        assert_eq!(outcome!(String::from("text")).unwrap().text, None);
        let passed = outcome!(Outcome::value(Value::from(3)));
        assert_eq!(content(passed), Ok(Value::from(3)));
    }

    #[test]
    fn outcomes_describe_their_content() {
        assert_eq!(
            format!("{:?}", Outcome::from(Value::from(3))),
            "Outcome { value: Number(3), text: None }"
        );
        assert_eq!(
            format!("{:?}", Outcome::with_text(Value::Null, "nothing")),
            r#"Outcome { value: Null, text: Some("nothing") }"#
        );
        let stream = Outcome::stream(std::iter::empty());
        assert_eq!(
            format!("{stream:?}"),
            r#"Outcome { stream: "unread", text: None }"#
        );
        let read = Outcome {
            content: Content::Read,
            text: None,
        };
        assert_eq!(
            format!("{read:?}"),
            r#"Outcome { stream: "read", text: None }"#
        );
    }

    #[test]
    fn text_tasks_add_their_text_form() {
        let outcome = text_outcome(Single, 3.5).unwrap();
        assert_eq!(outcome.text.as_deref(), Some("3.5"));
        assert!(text_outcome(Single, Shown(Broken)).is_err());
    }
}
