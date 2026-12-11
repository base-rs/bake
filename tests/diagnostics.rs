// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Which task the diagnostics emitted while tasks run show. This is its own
//! test binary because `tracing` shares which callsites are enabled across
//! threads, so a subscriber installed by a test running alongside could
//! disable the task spans this one records.

use bake::{Context, Registry, Result, Value};
use std::sync::{Arc, Mutex};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// Records the task whose span each diagnostic was emitted in.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Recorded>>);

#[derive(Default)]
struct Recorded {
    /// Each span's task name, by its identifier less one.
    names: Vec<String>,
    /// The spans entered, innermost last.
    entered: Vec<usize>,
    /// The task each event was emitted in.
    events: Vec<String>,
}

struct TaskName<'a>(&'a mut String);

impl tracing::field::Visit for TaskName<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "name" {
            *self.0 = format!("{value:?}");
        }
    }
}

impl Subscriber for Recorder {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, span: &Attributes<'_>) -> Id {
        let mut name = String::new();
        span.record(&mut TaskName(&mut name));
        let mut recorded = self.0.lock().unwrap();
        recorded.names.push(name);
        Id::from_u64(recorded.names.len() as u64)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &Event<'_>) {
        let mut recorded = self.0.lock().unwrap();
        let task = recorded
            .entered
            .last()
            .map(|&span| recorded.names[span].clone());
        recorded.events.push(task.unwrap_or_default());
    }
    fn enter(&self, span: &Id) {
        let span = span.into_u64() as usize - 1;
        self.0.lock().unwrap().entered.push(span);
    }
    fn exit(&self, _: &Id) {
        self.0.lock().unwrap().entered.pop();
    }
}

/// Stream two numbers, logging as each is produced.
#[bake::task]
fn produce() -> Result<impl Iterator<Item = u64>> {
    tracing::info!("streaming");
    Ok((1..=2).inspect(|number| tracing::info!(number, "producing")))
}

/// Call `produce`, which collects its stream.
#[bake::task]
fn relay(context: &mut Context) -> Result<Value> {
    tracing::info!("relaying");
    context.call("produce", &[])
}

/// The task each diagnostic showed, running `arguments`.
fn diagnostics(arguments: &[&str]) -> Vec<String> {
    let recorder = Recorder::default();
    tracing::subscriber::with_default(recorder.clone(), || {
        let mut registry = Registry::default();
        registry.register(produce_task()).unwrap();
        registry.register(relay_task()).unwrap();
        let arguments: Vec<_> = arguments
            .iter()
            .map(|&argument| argument.to_owned())
            .collect();
        registry.run_arguments(".", &arguments).unwrap();
    });
    let recorded = recorder.0.lock().unwrap();
    recorded.events.clone()
}

#[test]
fn diagnostics_producing_a_stream_show_the_task_that_produces_it() {
    // Written by `output`, which reads the stream, its items are produced in
    // `produce`.
    assert_eq!(diagnostics(&["produce"]), ["produce"; 3]);
    // Collected by `Context::call` in `relay`, likewise.
    assert_eq!(
        diagnostics(&["relay"]),
        ["relay", "produce", "produce", "produce"]
    );
}
