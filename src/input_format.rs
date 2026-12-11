// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Error, Result};
use std::fmt;
use std::str::FromStr;

/// The formats the input tasks read.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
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
    /// The input format a file extension selects, as for output.
    pub(crate) fn inferred(file: &std::path::Path) -> Option<Self> {
        crate::output::inferred_format(file).map(|format| match format {
            crate::OutputFormat::Json => Self::Json,
            crate::OutputFormat::Ndjson => Self::Ndjson,
            _ => Self::Text,
        })
    }
}

impl crate::Choices for InputFormat {
    fn choices() -> &'static [&'static str] {
        &["text", "lines", "json", "ndjson"]
    }
}

impl FromStr for InputFormat {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "text" => Ok(Self::Text),
            "lines" => Ok(Self::Lines),
            "json" => Ok(Self::Json),
            "ndjson" => Ok(Self::Ndjson),
            _ => Err(Error::new(format!(
                "unknown input format {value:?}; use text, lines, json, or ndjson"
            ))),
        }
    }
}

impl fmt::Display for InputFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Text => "text",
            Self::Lines => "lines",
            Self::Json => "json",
            Self::Ndjson => "ndjson",
        })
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
