// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Converts a task function's error into [`Error`], by the same rules as a
//! fallible stream's item errors (see `outcome`).
//!
//! The adapter calls `(&&Kind::of(&error)).bake_error_kind().convert(error)`.
//! Method lookup tries each trait at a different reference depth, so the more
//! specific conversion that applies is chosen at compile time:
//!
//! 1. An error that converts into `Box<dyn std::error::Error + Send + Sync>`
//!    keeps its sources: [`Error`] itself, any `Send + Sync` standard error,
//!    a boxed error, `anyhow::Error`, or a `String`. An [`Error`], boxed or
//!    not, comes back as it is.
//! 2. Any other error must implement [`Display`], and keeps its message only.

use crate::Error;
use std::fmt::Display;
use std::marker::PhantomData;

/// An error that keeps its sources.
pub(crate) type BoxedError = Box<dyn std::error::Error + Send + Sync + 'static>;

pub struct Kind<E>(PhantomData<E>);

impl<E> Kind<E> {
    pub fn of(_: &E) -> Self {
        Self(PhantomData)
    }
}

pub struct Sourced;
pub struct Message;

pub trait SourcedKind {
    fn bake_error_kind(&self) -> Sourced {
        Sourced
    }
}

impl<E: Into<BoxedError>> SourcedKind for &Kind<E> {}

pub trait MessageKind {
    fn bake_error_kind(&self) -> Message {
        Message
    }
}

impl<E> MessageKind for Kind<E> {}

impl Sourced {
    pub fn convert(self, error: impl Into<BoxedError>) -> Error {
        Error::from_boxed(error.into())
    }
}

impl Message {
    pub fn convert(self, error: impl Display) -> Error {
        Error::new(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, MessageKind as _, SourcedKind as _};
    use crate::Error;

    macro_rules! convert {
        ($error:expr) => {{
            let error = $error;
            (&&Kind::of(&error)).bake_error_kind().convert(error)
        }};
    }

    #[test]
    fn bake_errors_are_unchanged() {
        let error = convert!(Error::with_source("outer", Error::new("inner")));
        assert_eq!(error.to_string(), "outer: inner");
        assert!(std::error::Error::source(&error).is_some());
    }

    #[test]
    fn standard_errors_keep_their_sources() {
        let inner = std::io::Error::other("denied");
        let error = convert!(std::io::Error::other(Error::with_source("reading", inner)));
        assert_eq!(error.to_string(), "reading: denied");
        assert!(std::error::Error::source(&error).is_some());
    }

    #[test]
    fn display_values_keep_their_message() {
        let error = convert!("plain message");
        assert_eq!(error.to_string(), "plain message");
        assert!(std::error::Error::source(&error).is_none());
        // A value that cannot be boxed as a `Send` error keeps its message.
        let error = convert!(std::rc::Rc::<str>::from("not sendable"));
        assert_eq!(error.to_string(), "not sendable");
    }

    #[test]
    fn boxed_errors_keep_their_sources() {
        let inner = std::io::Error::other("denied");
        let boxed: Box<dyn std::error::Error + Send + Sync> =
            Box::new(std::io::Error::other(Error::with_source("reading", inner)));
        let error = convert!(boxed);
        assert_eq!(error.to_string(), "reading: denied");
        assert!(std::error::Error::source(&error).is_some());
    }
}
