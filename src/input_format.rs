// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::path::Path;

/// The formats the input tasks read.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, crate::Choices)]
#[bake(runtime = crate)]
#[non_exhaustive]
pub enum InputFormat {
    /// The whole input as one string.
    Text,
    /// A stream of one string per line, without its line ending.
    Lines,
    /// One JSON value.
    Json,
    /// A stream of one JSON value per line, skipping blank lines.
    Ndjson,
}

impl InputFormat {
    /// The input format a file's extension names: JSON, NDJSON, or text.
    pub(crate) fn inferred(file: &Path) -> Option<Self> {
        match crate::output::extension(file)?.as_str() {
            "json" => Some(Self::Json),
            "ndjson" => Some(Self::Ndjson),
            "txt" | "text" => Some(Self::Text),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_have_stable_names() {
        for format in [
            InputFormat::Text,
            InputFormat::Lines,
            InputFormat::Json,
            InputFormat::Ndjson,
        ] {
            assert_eq!(format.to_string().parse::<InputFormat>().unwrap(), format);
        }
        assert_eq!(
            <InputFormat as crate::Choices>::choices(),
            ["text", "lines", "json", "ndjson"]
        );
        assert!(
            "raw"
                .parse::<InputFormat>()
                .unwrap_err()
                .to_string()
                .contains("use text, lines, json, or ndjson")
        );
    }
}
