// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Streams: results read item by item, and tasks that read them.
//!
//! The adapter calls `(&&&&ResultOf::of(&output)).bake_result_kind().finish(context, output)`.
//! As in `task_error`, method lookup chooses at compile time:
//!
//! 1. An [`Iterator`] of `Result<T, E>` items, where `T` implements
//!    `Serialize`, is a fallible stream: each `Ok` value is an item, and an
//!    `Err` fails the command when it is read. An `E` that converts into
//!    `Box<dyn std::error::Error + Send + Sync>`, such as `bake::Error`, any
//!    `Send + Sync` standard error, a boxed error, `anyhow::Error`, or
//!    `String`, keeps its sources, and a `bake::Error`, boxed or not, the task
//!    it belongs to.
//! 2. Any other `E` that implements [`Display`](std::fmt::Display), such as
//!    an error that is not `Send`, becomes an error with its message.
//! 3. Any other [`Iterator`] whose items implement `Serialize` is a stream: its
//!    items are converted as they are read, and output tasks write each one as
//!    it arrives, so a large result never has to fit in memory.
//! 4. Any other result is converted to a [`Value`] at once.
//!
//! A task reads the previous result as a stream with a
//! `#[bake(input)] items: bake::Stream<T>` parameter.

use crate::{Context, Error, Result, Value};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fmt;
use std::marker::PhantomData;

/// An error that keeps its sources when it fails a stream.
type BoxedError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// The items of a streamed result, converted as they are read.
pub(crate) type Items = Box<dyn Iterator<Item = Result<Value>>>;

/// The previous task's result, read item by item as the task iterates.
///
/// Take it with a `#[bake(input)] items: bake::Stream<T>` parameter. A stream
/// arrives unread, an array as its elements, and `null`, such as at the start
/// of a chain, as no items; any other result is an error. Each item is
/// deserialized into `T`, which defaults to [`Value`], as it is read. An item
/// that is an error, or that does not deserialize, is an `Err`, which a task
/// returning a stream of `bake::Result` items can pass on to fail the command
/// at that point.
pub struct Stream<T = Value> {
    items: Items,
    index: usize,
    item: PhantomData<fn() -> T>,
}

impl<T> Stream<T> {
    /// The previous result as a stream.
    pub(crate) fn from_context(context: &mut Context) -> Result<Self> {
        let items: Items = match context.take_stream() {
            Some(items) => items,
            None => match context.previous_value()?.clone() {
                Value::Array(values) => Box::new(values.into_iter().map(Ok)),
                Value::Null => Box::new(std::iter::empty()),
                _ => {
                    return Err(Error::new(
                        "expected a stream or an array as input, not a single value",
                    ));
                }
            },
        };
        Ok(Self {
            items,
            index: 0,
            item: PhantomData,
        })
    }
}

impl<T: DeserializeOwned> Iterator for Stream<T> {
    type Item = Result<T>;

    fn next(&mut self) -> Option<Result<T>> {
        let item = self.items.next()?;
        self.index += 1;
        Some(item.and_then(|value| {
            serde_json::from_value(value)
                .map_err(|error| Error::new(format!("item {}: {error}", self.index)))
        }))
    }
}

impl<T> fmt::Debug for Stream<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Stream")
            .field("read", &self.index)
            .finish_non_exhaustive()
    }
}

/// Mark the task as reading the previous result as a stream.
pub fn reads_stream(task: crate::Task) -> crate::Task {
    task.reads_stream()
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
pub struct Single;

pub trait ErrorStreamResult {
    fn bake_result_kind(&self) -> ErrorStreamed {
        ErrorStreamed
    }
}

impl<T, Item, E> ErrorStreamResult for &&&ResultOf<T>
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

impl<T, Item, E> MessageStreamResult for &&ResultOf<T>
where
    T: Iterator<Item = std::result::Result<Item, E>> + 'static,
    Item: Serialize,
    E: fmt::Display,
{
}

pub trait StreamResult {
    fn bake_result_kind(&self) -> Streamed {
        Streamed
    }
}

impl<T> StreamResult for &ResultOf<T>
where
    T: Iterator + 'static,
    T::Item: Serialize,
{
}

pub trait ValueResult {
    fn bake_result_kind(&self) -> Single {
        Single
    }
}

impl<T> ValueResult for ResultOf<T> {}

impl ErrorStreamed {
    pub fn finish<T, Item, E>(self, context: &mut Context, output: T) -> Result<Value>
    where
        T: Iterator<Item = std::result::Result<Item, E>> + 'static,
        Item: Serialize,
        E: Into<BoxedError>,
    {
        // A `bake::Error` comes back as it is, keeping the task it belongs to.
        context.set_stream(Box::new(output.map(|item| {
            item.map_err(|error| Error::from_boxed(error.into()))
                .and_then(crate::value)
        })));
        Ok(Value::Null)
    }
}

impl MessageStreamed {
    pub fn finish<T, Item, E>(self, context: &mut Context, output: T) -> Result<Value>
    where
        T: Iterator<Item = std::result::Result<Item, E>> + 'static,
        Item: Serialize,
        E: fmt::Display,
    {
        context.set_stream(Box::new(output.map(|item| {
            item.map_err(|error| Error::new(error.to_string()))
                .and_then(crate::value)
        })));
        Ok(Value::Null)
    }
}

impl Streamed {
    pub fn finish<T>(self, context: &mut Context, output: T) -> Result<Value>
    where
        T: Iterator + 'static,
        T::Item: Serialize,
    {
        context.set_stream(Box::new(output.map(crate::value)));
        Ok(Value::Null)
    }
}

impl Single {
    pub fn finish<T: Serialize>(self, _: &mut Context, output: T) -> Result<Value> {
        crate::value(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Registry;

    #[test]
    fn streams_describe_their_progress() {
        let mut context = Registry::new().context(".");
        let mut stream: Stream = Stream::from_context(&mut context).unwrap();
        assert!(stream.next().is_none());
        assert_eq!(format!("{stream:?}"), "Stream { read: 0, .. }");
    }
}
