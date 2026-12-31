//! Errors from every stage, each with the source position it refers to.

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

    /// True when the text is not wrong, just unfinished: more input could
    /// complete it. A REPL uses this to keep reading lines.
    pub fn is_incomplete(&self) -> bool {
        matches!(
            self.kind,
            ParseErrorKind::UnclosedList
                | ParseErrorKind::UnterminatedString
                | ParseErrorKind::UnterminatedBlockComment
        )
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

/// Well-formed s-expressions that are not a valid Virgo form.
#[derive(Debug, Clone, PartialEq)]
pub struct SyntaxError {
    pub message: String,
    pub span: Span,
}

/// A program that is well-formed but does not type check.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeError {
    pub message: String,
    pub span: Span,
}

/// A failure while a program runs. The span is the expression being
/// evaluated at the time.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeError {
    pub message: String,
    pub span: Span,
}

/// Any error, from any stage.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    Parse(ParseError),
    Syntax(SyntaxError),
    Type(TypeError),
    Runtime(RuntimeError),
}

impl Error {
    pub fn span(&self) -> Span {
        match self {
            Error::Parse(e) => e.span,
            Error::Syntax(e) => e.span,
            Error::Type(e) => e.span,
            Error::Runtime(e) => e.span,
        }
    }

    /// The error with its line and column: `3:7: unexpected ')'`.
    pub fn render(&self, src: &str) -> String {
        format!("{}: {}", self.span().line_col(src), self)
    }

    /// See [`ParseError::is_incomplete`].
    pub fn is_incomplete(&self) -> bool {
        matches!(self, Error::Parse(e) if e.is_incomplete())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Parse(e) => e.fmt(f),
            Error::Syntax(e) => f.write_str(&e.message),
            Error::Type(e) => f.write_str(&e.message),
            Error::Runtime(e) => f.write_str(&e.message),
        }
    }
}

impl std::error::Error for Error {}

impl From<ParseError> for Error {
    fn from(e: ParseError) -> Self {
        Error::Parse(e)
    }
}

impl From<SyntaxError> for Error {
    fn from(e: SyntaxError) -> Self {
        Error::Syntax(e)
    }
}

impl From<TypeError> for Error {
    fn from(e: TypeError) -> Self {
        Error::Type(e)
    }
}

impl From<RuntimeError> for Error {
    fn from(e: RuntimeError) -> Self {
        Error::Runtime(e)
    }
}
