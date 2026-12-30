//! Errors from reading source text.

use std::fmt;

use crate::span::Span;

/// Something wrong with the source text, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub kind: ParseErrorKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParseErrorKind {
    /// A string with no closing quote. The span is the opening quote.
    UnterminatedString,
    /// A `#|` with no matching `|#`. The span is the opening `#|`.
    UnterminatedBlockComment,
    /// A backslash escape in a string that Virgo does not know.
    InvalidEscape(String),
    /// A token that starts like a number but is not one.
    InvalidNumber(String),
    /// An integer literal that does not fit in 64 bits.
    IntegerOutOfRange(String),
    /// A `#\` character literal that names no character.
    InvalidChar(String),
    /// A `#` form that Virgo does not have.
    UnknownHashSyntax(String),
    /// `[`, `]`, `{` or `}`, which are reserved for future use.
    ReservedDelimiter(char),
    /// A lone `.`: Virgo has no dotted pairs.
    DottedPair,
    /// A `)` with no matching `(`.
    UnexpectedCloseParen,
    /// A `(` with no matching `)`. The span is the opening paren.
    UnclosedList,
    /// A prefix such as `'` or `#;` with nothing after it to apply to.
    MissingDatum(&'static str),
    /// Lists nested more deeply than [`crate::parser::MAX_DEPTH`].
    TooDeep,
    /// `parse_one` was given no expression.
    Empty,
    /// `parse_one` was given more than one expression. The span is the second.
    TrailingInput,
}

impl ParseError {
    pub fn new(kind: ParseErrorKind, span: Span) -> Self {
        ParseError { kind, span }
    }

    /// The error with its line and column, for showing to a person:
    /// `3:7: unexpected ')'`.
    pub fn render(&self, src: &str) -> String {
        format!("{}: {}", self.span.line_col(src), self)
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ParseErrorKind::*;
        match &self.kind {
            UnterminatedString => f.write_str("string has no closing '\"'"),
            UnterminatedBlockComment => f.write_str("block comment has no closing '|#'"),
            InvalidEscape(e) => write!(f, "unknown string escape '{e}'"),
            InvalidNumber(t) => write!(f, "'{t}' is not a valid number"),
            IntegerOutOfRange(t) => write!(f, "integer '{t}' does not fit in 64 bits"),
            InvalidChar(t) => write!(f, "'{t}' is not a valid character literal"),
            UnknownHashSyntax(t) => write!(f, "unknown syntax '{t}'"),
            ReservedDelimiter(c) => write!(f, "'{c}' is reserved; use parentheses"),
            DottedPair => f.write_str("dotted pairs are not supported"),
            UnexpectedCloseParen => f.write_str("unexpected ')'"),
            UnclosedList => f.write_str("'(' has no closing ')'"),
            MissingDatum(prefix) => write!(f, "expected an expression after '{prefix}'"),
            TooDeep => f.write_str("expressions are nested too deeply"),
            Empty => f.write_str("expected an expression, found none"),
            TrailingInput => f.write_str("expected one expression, found more"),
        }
    }
}

impl std::error::Error for ParseError {}
