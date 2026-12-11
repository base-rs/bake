// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! How the previous result reaches a task's `#[bake(input)]` parameter.

use crate::{Context, Error, Result, Stream};
use serde::de::DeserializeOwned;

/// How the previous result reaches a task's `#[bake(input)]` parameter, for
/// the generated adapter.
///
/// Any type that implements `Deserialize` receives the whole previous result,
/// deserialized: [`Value`](crate::Value) as it is, or a type of the task's
/// own, such as a saved plan, so a result that does not fit fails the task
/// before it runs. A [`Stream<T>`](crate::Stream) receives it item by item.
/// It is sealed: with the implementation for every `Deserialize` type,
/// deriving `Deserialize` for a type that implemented it would conflict, and
/// an implementation that claimed to read a stream without taking it would
/// leave it unread for tasks called from the task's body.
pub trait Input: Sized + sealed::Sealed {
    /// Whether the task reads a streamed result unread, item by item, rather
    /// than read whole first.
    const READS_STREAM: bool = false;

    /// Take the previous result from `context`.
    fn from_context(context: &mut Context) -> Result<Self>;
}

mod sealed {
    use serde::de::DeserializeOwned;

    /// Only bake implements `Input`.
    pub trait Sealed {}

    impl<T: DeserializeOwned> Sealed for T {}
    impl<T> Sealed for crate::Stream<T> {}
}

impl<T: DeserializeOwned> Input for T {
    fn from_context(context: &mut Context) -> Result<Self> {
        T::deserialize(context.previous_value()?)
            .map_err(|error| Error::new(format!("input: {error}")))
    }
}

impl<T> Input for Stream<T> {
    const READS_STREAM: bool = true;

    fn from_context(context: &mut Context) -> Result<Self> {
        Stream::from_context(context)
    }
}
