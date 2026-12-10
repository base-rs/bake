// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Turns a task's result into the value it returns, for the generated adapter.
//!
//! The adapter calls `(&&ResultOf::of(&output)).bake_result_kind().finish(context, output)`.
//! As in `task_error`, method lookup chooses at compile time:
//!
//! 1. An [`Iterator`] whose items implement `Serialize` is a stream: its items
//!    are converted as they are read, and output tasks write each one as it
//!    arrives, so a large result never has to fit in memory.
//! 2. Any other result is converted to a [`Value`] at once.

use crate::{Context, Result, Value};
use serde::Serialize;
use std::marker::PhantomData;

/// The items of a streamed result, converted as they are read.
pub(crate) type Stream = Box<dyn Iterator<Item = Result<Value>>>;

pub struct ResultOf<T>(PhantomData<T>);

impl<T> ResultOf<T> {
    pub fn of(_: &T) -> Self {
        Self(PhantomData)
    }
}

pub struct Streamed;
pub struct Single;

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

impl Streamed {
    /// Leave the items unread, for the following task: output tasks write
    /// them one by one, and any other task receives them collected.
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
