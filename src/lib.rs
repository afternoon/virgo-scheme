//! Virgo: a statically typed Scheme-like language that compiles to Rust.
//!
//! This crate is the compiler library. So far it holds the first stage of the
//! front end: the s-expression data model and the parser that produces it.
//!
//! ```
//! let forms = virgo::parse("(define (add (x number) (y number) number) (+ x y))").unwrap();
//! assert_eq!(forms.len(), 1);
//! assert_eq!(forms[0].head(), Some("define"));
//! assert_eq!(
//!     forms[0].to_string(),
//!     "(define (add (x number) (y number) number) (+ x y))"
//! );
//! ```
//!
//! Errors carry a position:
//!
//! ```
//! let src = "(define x\n  (+ 1 2";
//! let err = virgo::parse(src).unwrap_err();
//! assert_eq!(err.render(src), "2:3: '(' has no closing ')'");
//! ```

pub mod error;
pub mod lexer;
pub mod parser;
pub mod sexpr;
pub mod span;

pub use error::{ParseError, ParseErrorKind};
pub use parser::{parse, parse_one};
pub use sexpr::{Sexpr, SexprKind};
pub use span::{LineCol, Span};
