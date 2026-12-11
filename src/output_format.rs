// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

/// Built-in result encodings accepted by the default `output` task.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, crate::Choices)]
#[bake(runtime = crate)]
#[non_exhaustive]
pub enum OutputFormat {
    /// A result's text form: plain text for strings, and an outline of
    /// `key: value` lines for structured values without one.
    Text,
    /// Indented JSON.
    Json,
    /// One compact JSON value per line; the input must be an array.
    Ndjson,
}
