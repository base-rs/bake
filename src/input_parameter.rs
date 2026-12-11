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
/// It is not for other crates to implement: with the implementation for every
/// `Deserialize` type, deriving `Deserialize` for a type that implemented it
/// would conflict.
pub trait Input: Sized {
    /// Whether the task reads a streamed result unread, item by item, rather
    /// than read whole first.
    const READS_STREAM: bool = false;

    /// Take the previous result from `context`.
    fn from_context(context: &mut Context) -> Result<Self>;
}

impl<T: DeserializeOwned> Input for T {
    fn from_context(context: &mut Context) -> Result<Self> {
        T::deserialize(context.previous()).map_err(|error| Error::new(format!("input: {error}")))
    }
}

impl<T> Input for Stream<T> {
    const READS_STREAM: bool = true;

    fn from_context(context: &mut Context) -> Result<Self> {
        Stream::from_context(context)
    }
}
