// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Error, Registry, Result};
use base_console::{Console, OutputFormat};
use std::io::Write;
use std::process::ExitCode;

/// Run a task binary: install `base-console` for diagnostics on stderr,
/// discover the linked tasks, run the command line, and report any error.
///
/// A task binary's `main` is `fn main() -> ExitCode { bake::main() }`, so how
/// task binaries run and report errors is maintained in Bake rather than in
/// each project. `RUST_LOG` selects which diagnostics are shown, defaulting to
/// `info`, but never hides the error that fails the command. Diagnostics and
/// errors are terminal text when stderr is a terminal and newline-delimited
/// JSON otherwise, or always with a leading `--json`.
pub fn main() -> ExitCode {
    let json = std::env::args_os()
        .nth(1)
        .is_some_and(|flag| flag == "--json");
    let format = if json {
        OutputFormat::Json
    } else {
        OutputFormat::Auto
    };
    install_console(format);
    exit_code(
        Registry::discover().and_then(Registry::run),
        Console::default().with_format(format),
    )
}

/// Install `base-console` for the diagnostics tasks emit, filtered by
/// `RUST_LOG`, or by its default filter when the variable is invalid. A
/// subscriber the process already installed is kept.
fn install_console(format: OutputFormat) {
    let _ = filtered(Console::default().with_env_filter())
        .with_format(format)
        .try_init();
}

/// A console filtered by `RUST_LOG`, or by its default filter when the
/// variable is invalid.
fn filtered<Error>(console: std::result::Result<Console, Error>) -> Console {
    console.unwrap_or_default()
}

/// Report an error through `console`, and convert the result to an exit code.
fn exit_code<W: Write + Send + 'static>(result: Result<()>, console: Console<W>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report(&error, console);
            ExitCode::FAILURE
        }
    }
}

/// Report an error with its summary as the message, the failing task and the
/// kind of error as fields when known, and its causes. It is reported through
/// its own subscriber, so that neither `RUST_LOG` nor a subscriber the process
/// installed can hide it.
fn report<W: Write + Send + 'static>(error: &Error, console: Console<W>) {
    let report = error.report();
    tracing::subscriber::with_default(console.subscriber(), || {
        tracing::error!(
            target: "bake",
            task = report.task.as_deref(),
            kind = report.kind,
            error = &report.chain as &(dyn std::error::Error + 'static),
            "{}",
            report.summary
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Kind;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);

    impl Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn reported(result: Result<()>, format: OutputFormat) -> (ExitCode, String) {
        let buffer = Buffer::default();
        let console = Console::default()
            .with_format(format)
            .with_writer(buffer.clone());
        let code = exit_code(result, console);
        let text = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
        (code, text)
    }

    #[test]
    fn reports_each_cause_once() {
        let error = Error::with_source(
            "greet",
            Error::with_source("reading names.txt", std::io::Error::other("denied")),
        );
        let (code, text) = reported(Err(error), OutputFormat::Json);
        assert_eq!(code, ExitCode::FAILURE);
        let event: serde_json::Value = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(event["level"], "ERROR");
        assert_eq!(event["fields"]["message"], "Command failed");
        assert!(event["fields"]["task"].is_null());
        assert_eq!(event["fields"]["error"]["message"], "greet");
        assert_eq!(
            event["fields"]["error"]["causes"],
            serde_json::json!(["reading names.txt", "denied"])
        );

        let (_, text) = reported(Err(Error::new("unknown task")), OutputFormat::Text);
        assert!(text.contains("error: unknown task"), "{text}");
    }

    #[test]
    fn reports_the_task_and_kind_separately_from_the_error() {
        let failure = Error::with_source("add", Error::new("addition overflow"))
            .with_kind(Kind::Failure, Some("add"));
        let (_, text) = reported(Err(failure), OutputFormat::Json);
        let event: serde_json::Value = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(event["fields"]["message"], "Task failed");
        assert_eq!(event["fields"]["task"], "add");
        assert_eq!(event["fields"]["kind"], "failure");
        assert_eq!(event["fields"]["error"]["message"], "addition overflow");

        let unknown = Error::new("unknown task \"gret\"").with_kind(Kind::Task, Some("gret"));
        let (_, text) = reported(Err(unknown), OutputFormat::Json);
        let event: serde_json::Value = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(event["fields"]["message"], "Unknown task");
        assert_eq!(event["fields"]["kind"], "task");
        assert_eq!(event["fields"]["error"]["message"], "unknown task \"gret\"");

        let separator = Error::new("expected a task after ::").with_kind(Kind::Argument, None);
        let (_, text) = reported(Err(separator), OutputFormat::Text);
        assert!(text.contains("Invalid arguments"), "{text}");
        assert!(text.contains("kind=\"argument\""), "{text}");
    }

    #[test]
    fn errors_are_reported_whatever_the_installed_subscriber_filters() {
        // As a global console would with `RUST_LOG=off`.
        let silent = tracing::subscriber::NoSubscriber::default();
        let (code, text) = tracing::subscriber::with_default(silent, || {
            reported(Err(Error::new("task failed")), OutputFormat::Json)
        });
        assert_eq!(code, ExitCode::FAILURE);
        assert!(text.contains("task failed"), "{text}");
    }

    #[test]
    fn success_reports_nothing() {
        let (code, text) = reported(Ok(()), OutputFormat::Json);
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(text.is_empty());
    }

    #[test]
    fn an_invalid_filter_falls_back_to_the_default() {
        let _ = filtered::<()>(Err(()));
    }

    #[test]
    fn installing_the_console_again_does_not_fail() {
        install_console(OutputFormat::Json);
        install_console(OutputFormat::Auto);
    }
}
