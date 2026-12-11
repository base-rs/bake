// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Streams: results read item by item, and tasks that read them.
//!
//! A task returns a stream as an [`Iterator`], as `outcome` describes, and
//! reads the previous result as one with a
//! `#[bake(input)] items: bake::Stream<T>` parameter.

use crate::{Context, Error, Result, Value};
use serde::de::DeserializeOwned;
use std::fmt;
use std::marker::PhantomData;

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
