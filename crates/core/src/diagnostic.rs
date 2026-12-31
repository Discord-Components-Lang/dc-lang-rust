//! Coordinates always refer to the unmodified UTF-8 input.
use serde::Serialize;
use std::ops::Range;

/// Zero-based source location. Use line and character for the LSP default encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Position {
    /// Absolute UTF-8 byte offset.
    pub byte: usize,
    /// Line number, with CRLF counted once.
    pub line: usize,
    /// UTF-16 code units from the beginning of the line.
    pub character: usize,
    /// Unicode scalar values from the beginning of the line.
    pub column: usize,
}
impl Position {
    fn new(source: &str, byte: usize) -> Self {
        let before = &source[..byte];
        let tail = before.rsplit('\n').next().unwrap();
        Self {
            byte,
            line: before.bytes().filter(|&b| b == b'\n').count(),
            character: tail.encode_utf16().count(),
            column: tail.chars().count(),
        }
    }
}

/// First compilation error, with a half-open source range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    /// DC001 for lexical errors, DC002 for syntax, DC003 for validation, DC004 for imports.
    pub code: &'static str,
    /// Human-readable description without a location prefix.
    pub message: String,
    /// Project-relative filename for module compilation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Original diagnostic at the next import hop, retaining its exact range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<Box<Diagnostic>>,
    /// Inclusive start.
    pub start: Position,
    /// Exclusive end. Both positions coincide at EOF.
    pub end: Position,
}
impl Diagnostic {
    pub(crate) fn new(
        source: &str,
        span: Range<usize>,
        code: &'static str,
        message: String,
    ) -> Self {
        Self {
            file: None,
            cause: None,
            code,
            message,
            start: Position::new(source, span.start),
            end: Position::new(source, span.end),
        }
    }
}
impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.start.line + 1,
            self.start.column + 1,
            self.message
        )
    }
}
impl std::error::Error for Diagnostic {}
