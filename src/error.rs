// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::fmt;

type Source = Box<dyn std::error::Error + Send + Sync + 'static>;

/// An actionable task, argument, registration, or process error.
///
/// An error can keep the error that caused it. `Display` writes the message
/// followed by each cause (`message: cause: cause`), and so does `Debug`, which
/// Rust prints when `main` returns an error. `source()` returns the cause for
/// callers that inspect it.
pub struct Error {
    repr: Repr,
    /// What went wrong, and in which task, for reporting.
    kind: Option<(Kind, Option<String>)>,
    /// Whether the error belongs to the task that produced the stream it was
    /// read from, so the tasks it reaches pass it on as it is.
    owned: bool,
}

/// The kind of an error, as reported: an unknown task, an invalid command
/// line, or a task that failed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Task,
    Argument,
    Failure,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Argument => "argument",
            Self::Failure => "failure",
        }
    }

    fn summary(self) -> &'static str {
        match self {
            Self::Task => "Unknown task",
            Self::Argument => "Invalid arguments",
            Self::Failure => "Task failed",
        }
    }
}

/// How `bake::main()` reports an error: a summary, the kind and task when
/// known, and the error's messages as a chain.
pub(crate) struct Report {
    pub(crate) summary: &'static str,
    pub(crate) kind: Option<&'static str>,
    pub(crate) task: Option<String>,
    pub(crate) chain: Chain,
}

enum Repr {
    Message {
        message: String,
        source: Option<Source>,
    },
    /// Another error, shown and inspected as itself.
    Error(Source),
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            repr: Repr::Message {
                message: message.into(),
                source: None,
            },
            kind: None,
            owned: false,
        }
    }

    /// An error with `message` that was caused by `source`.
    pub fn with_source(message: impl Into<String>, source: impl Into<Source>) -> Self {
        Self {
            repr: Repr::Message {
                message: message.into(),
                source: Some(source.into()),
            },
            kind: None,
            owned: false,
        }
    }

    /// Wrap another error, keeping its message and its sources.
    pub fn from_error(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::from_boxed(Box::new(error))
    }

    /// Wrap a boxed error, keeping its message and its sources: a boxed
    /// `bake::Error` comes back as it is.
    pub(crate) fn from_boxed(error: Source) -> Self {
        match error.downcast::<Self>() {
            Ok(error) => *error,
            Err(error) => Self {
                repr: Repr::Error(error),
                kind: None,
                owned: false,
            },
        }
    }

    /// This error as a source of another: a wrapped error itself, so callers
    /// can downcast to it, and any other error boxed.
    pub(crate) fn into_source(self) -> Source {
        match self.repr {
            Repr::Error(error) => error,
            repr @ Repr::Message { .. } => Box::new(Self {
                repr,
                kind: None,
                owned: false,
            }),
        }
    }

    /// Classify this error for reporting.
    pub(crate) fn with_kind(mut self, kind: Kind, task: Option<&str>) -> Self {
        self.kind = Some((kind, task.map(str::to_owned)));
        self
    }

    /// This error as one of `task`'s, which produced the stream it was read
    /// from, unless it already belongs to the task that produced it.
    pub(crate) fn produced_by(self, task: &str) -> Self {
        if self.owned {
            return self;
        }
        let mut error =
            Self::with_source(task, self.into_source()).with_kind(Kind::Failure, Some(task));
        error.owned = true;
        error
    }

    /// This error as an ordinary failure of the task that produced it, which
    /// the task it reaches wraps as it would any other error.
    pub(crate) fn disowned(mut self) -> Self {
        self.owned = false;
        self
    }

    pub(crate) fn owned(&self) -> bool {
        self.owned
    }

    /// This error as `bake::main()` reports it. When the error's own message
    /// is just its task's name, the task is reported as a field and the chain
    /// starts at its cause.
    pub(crate) fn report(&self) -> Report {
        let (kind, task) = match &self.kind {
            Some((kind, task)) => (Some(*kind), task.clone()),
            None => (None, None),
        };
        let mut chain = self.chain();
        if task.as_deref() == Some(chain.message.as_str())
            && let Some(source) = chain.source.take()
        {
            chain = *source;
        }
        Report {
            summary: kind.map_or("Command failed", Kind::summary),
            kind: kind.map(Kind::name),
            task,
            chain,
        }
    }

    /// This error's own message, without its sources.
    fn message(&self) -> String {
        match &self.repr {
            Repr::Message { message, .. } => message.clone(),
            Repr::Error(error) => error.to_string(),
        }
    }

    /// This error's message followed by each cause's, once each.
    fn messages(&self) -> Vec<String> {
        let mut messages = vec![self.message()];
        let mut text = messages[0].clone();
        let mut cause = std::error::Error::source(self);
        while let Some(error) = cause {
            let message = match error.downcast_ref::<Self>() {
                Some(error) => error.message(),
                None => error.to_string(),
            };
            // Many errors already include their source in their message.
            if !message.is_empty() && !text.ends_with(&message) {
                text.push_str(": ");
                text.push_str(&message);
                messages.push(message);
            }
            cause = error.source();
        }
        messages
    }

    fn render(&self) -> String {
        self.messages().join(": ")
    }

    /// This error as a chain of errors that each show only their own message,
    /// for reporters such as `base-console` that print each cause themselves.
    pub(crate) fn chain(&self) -> Chain {
        let mut messages = self.messages();
        let mut chain = Chain {
            message: messages.pop().unwrap_or_default(),
            source: None,
        };
        while let Some(message) = messages.pop() {
            chain = Chain {
                message,
                source: Some(Box::new(chain)),
            };
        }
        chain
    }
}

/// One message of an error and the rest of its causes.
#[derive(Debug)]
pub(crate) struct Chain {
    message: String,
    source: Option<Box<Chain>>,
}

impl fmt::Display for Chain {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for Chain {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.render())
    }
}

/// The same as `Display`, as `anyhow` does, because Rust prints `Debug` when
/// `main` returns an error: `Error: greet: missing argument "name"`.
impl fmt::Debug for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.render())
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.repr {
            Repr::Message { source, .. } => source
                .as_deref()
                .map(|source| source as &(dyn std::error::Error + 'static)),
            Repr::Error(error) => error.source(),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::from_error(error)
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::from_error(error)
    }
}

pub type Result<Output = ()> = std::result::Result<Output, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Failure {
        message: &'static str,
        source: Option<Box<Failure>>,
    }

    impl fmt::Display for Failure {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str(self.message)
        }
    }

    impl std::error::Error for Failure {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.source
                .as_deref()
                .map(|source| source as &(dyn std::error::Error + 'static))
        }
    }

    fn failure(message: &'static str, source: Option<Failure>) -> Failure {
        Failure {
            message,
            source: source.map(Box::new),
        }
    }

    #[test]
    fn converts_io_and_json_errors() {
        let io_error = Error::from(std::io::Error::other("file unavailable"));
        assert_eq!(io_error.to_string(), "file unavailable");

        let json_error = serde_json::from_str::<serde_json::Value>("{").unwrap_err();
        let error = Error::from(json_error);
        assert!(error.to_string().contains("EOF while parsing"));
    }

    #[test]
    fn wrapped_errors_keep_their_sources() {
        let error = Error::from_error(failure(
            "tool missing",
            Some(failure("build failed", Some(failure("no network", None)))),
        ));

        assert_eq!(error.to_string(), "tool missing: build failed: no network");
        let source = std::error::Error::source(&error).unwrap();
        assert_eq!(source.to_string(), "build failed");
        assert!(source.downcast_ref::<Failure>().is_some());
    }

    #[test]
    fn messages_with_sources_show_each_cause_once() {
        let error = Error::with_source(
            "greet",
            Error::with_source("reading names.txt", std::io::Error::other("denied")),
        );
        assert_eq!(error.to_string(), "greet: reading names.txt: denied");
        assert_eq!(format!("{error:?}"), "greet: reading names.txt: denied");
        let chain = error.chain();
        assert_eq!(chain.to_string(), "greet");
        let cause = std::error::Error::source(&chain).unwrap();
        assert_eq!(cause.to_string(), "reading names.txt");
        assert_eq!(cause.source().unwrap().to_string(), "denied");
        assert!(cause.source().unwrap().source().is_none());

        let error = Error::from_error(failure(
            "build failed: no network",
            Some(failure("no network", None)),
        ));
        assert_eq!(error.to_string(), "build failed: no network");
    }

    #[test]
    fn wrapping_a_bake_error_returns_it() {
        let error = Error::from_error(Error::with_source("outer", Error::new("inner")));
        assert_eq!(error.to_string(), "outer: inner");
        assert!(matches!(error.repr, Repr::Message { .. }));
    }
}
