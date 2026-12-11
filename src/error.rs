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

    /// What this error and each of its causes says beyond its own cause, each
    /// shown once; empty parts are left out, unless all of them are empty.
    ///
    /// The chain is read once, from its innermost cause outwards, keeping how
    /// each part shows with its causes, so a chain of `bake::Error`s costs no
    /// more than its length.
    fn messages(&self) -> Vec<String> {
        let mut links: Vec<&(dyn std::error::Error + 'static)> = vec![self];
        let mut cause = std::error::Error::source(self);
        while let Some(error) = cause {
            links.push(error);
            cause = error.source();
        }
        let mut messages = Vec::new();
        // How the part after the current one shows, with its causes.
        let mut shown: Option<String> = None;
        for link in links.into_iter().rev() {
            let (text, ours) = match link.downcast_ref::<Self>() {
                Some(Self {
                    repr: Repr::Message { message, .. },
                    ..
                }) => (message.clone(), true),
                Some(Self {
                    repr: Repr::Error(error),
                    ..
                }) => (error.to_string(), true),
                None => (link.to_string(), false),
            };
            let own = match own_part(&text, shown.as_deref()) {
                Part::Own(own) => own,
                // The message already shows its causes, so they are left out.
                Part::Whole => {
                    messages.clear();
                    shown = None;
                    text.clone()
                }
            };
            // A `bake::Error` shows its own message and its causes; any other
            // error shows as it does.
            shown = Some(match (ours, shown) {
                (false, _) => text,
                (true, Some(rest)) if !own.is_empty() => format!("{own}: {rest}"),
                (true, Some(rest)) => rest,
                (true, None) => own.clone(),
            });
            messages.push(own);
        }
        messages.reverse();
        messages.retain(|message| !message.is_empty());
        if messages.is_empty() {
            messages.push(String::new());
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

/// What a part of an error chain says beyond its cause.
enum Part {
    /// Its own message, shown before its cause.
    Own(String),
    /// Its whole message, which already shows its cause in words of its own,
    /// so the cause is not shown again.
    Whole,
}

/// What `message` says beyond `cause`, the rendering of its cause. Many
/// errors show their cause after their own message and `": "`, as
/// `io::Error::other`, `anyhow`, and a message written as
/// `format!("reading config: {error}")` do, show only their cause, as a
/// transparent wrapper does, or repeat a message that starts their cause; that
/// part is left out, so each cause is shown once, by itself. A message that
/// ends with its cause after other punctuation or a space, such as
/// `request timed out` with the cause `timed out`, is kept whole, with its
/// cause left out, rather than rewritten. A message that only ends like its
/// cause, as `std_outer` does with `outer`, is kept with its cause.
fn own_part(message: &str, cause: Option<&str>) -> Part {
    let Some(cause) = cause.filter(|cause| !cause.is_empty()) else {
        return Part::Own(message.to_owned());
    };
    if message == cause
        || cause
            .strip_prefix(message)
            .is_some_and(|rest| rest.starts_with(": "))
    {
        return Part::Own(String::new());
    }
    let Some(own) = message.strip_suffix(cause) else {
        return Part::Own(message.to_owned());
    };
    if let Some(own) = own.strip_suffix(": ") {
        return Part::Own(own.to_owned());
    }
    match own.chars().next_back() {
        Some(character) if !character.is_alphanumeric() && character != '_' => Part::Whole,
        _ => Part::Own(message.to_owned()),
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

    /// Shows and reports its inner error's cause as its own, as `anyhow`'s
    /// boxed errors and `#[error(transparent)]` do.
    #[derive(Debug)]
    struct Transparent(Error);

    impl fmt::Display for Transparent {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            fmt::Display::fmt(&self.0, formatter)
        }
    }

    impl std::error::Error for Transparent {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            std::error::Error::source(&self.0)
        }
    }

    /// Shows its cause, and gives it as its source.
    #[derive(Debug)]
    struct Forward(std::io::Error);

    impl fmt::Display for Forward {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            fmt::Display::fmt(&self.0, formatter)
        }
    }

    impl std::error::Error for Forward {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }

    #[test]
    fn shows_each_cause_once_through_wrappers_that_show_their_cause() {
        // A wrapper that only shows its cause adds nothing of its own.
        let forward = Error::with_source("task", Forward(std::io::Error::other("root")));
        assert_eq!(forward.to_string(), "task: root");
        let nested = || {
            Error::with_source(
                "middle",
                Error::with_source("inner", std::io::Error::other("root")),
            )
        };
        // `io::Error::other` shows its inner error's whole chain, and gives
        // that error's own cause as its source.
        let wrapped = Error::with_source("outer", std::io::Error::other(nested()));
        assert_eq!(wrapped.to_string(), "outer: middle: inner: root");
        // A transparent wrapper shows the inner chain and skips the inner
        // error itself.
        let transparent = Error::with_source("task", Transparent(nested()));
        assert_eq!(transparent.to_string(), "task: middle: inner: root");
        let boxed = Error::from_boxed(Box::new(Transparent(nested())));
        assert_eq!(boxed.to_string(), "middle: inner: root");
        // A message that ends like its cause, but not at a separator, is kept.
        let named = Error::with_source("std_outer", std::io::Error::other("outer"));
        assert_eq!(named.to_string(), "std_outer: outer");
    }

    #[test]
    fn shows_each_cause_once_when_a_message_already_shows_it() {
        let denied = || std::io::Error::other("permission denied");
        let error = denied();
        let reading = Error::with_source(format!("reading config: {error}"), error);
        assert_eq!(reading.to_string(), "reading config: permission denied");
        assert_eq!(reading.chain().to_string(), "reading config");
        let same = Error::with_source("permission denied", denied());
        assert_eq!(same.to_string(), "permission denied");
        let named = Error::with_source("build", Error::new("build"));
        assert_eq!(named.to_string(), "build");
        // An error that shows only its cause adds nothing, even at the top.
        assert_eq!(
            Error::from_error(Forward(denied())).to_string(),
            "permission denied"
        );
        // A cause shown in other words is shown once, in those words.
        #[derive(Debug)]
        struct Dash(std::io::Error);
        impl fmt::Display for Dash {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "w - {}", self.0)
            }
        }
        impl std::error::Error for Dash {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                Some(&self.0)
            }
        }
        let dash = Error::with_source("t", Dash(denied()));
        assert_eq!(dash.to_string(), "t: w - permission denied");
        let timed_out = Error::with_source(
            "request timed out",
            std::io::Error::from(std::io::ErrorKind::TimedOut),
        );
        assert_eq!(timed_out.to_string(), "request timed out");
        // A message that its cause starts with, as a task's name can be.
        let task = Error::with_source(
            "build",
            Error::with_source("build", std::io::Error::other("x")),
        );
        assert_eq!(task.to_string(), "build: x");
        // An empty cause leaves the message as it is.
        let empty = Error::with_source("t:", std::io::Error::other(""));
        assert_eq!(empty.to_string(), "t:");
        // An error with no message at all shows as empty.
        assert_eq!(Error::new("").to_string(), "");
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
