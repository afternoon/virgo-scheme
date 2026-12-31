//! Virgo: a statically typed Scheme-like language that compiles to Rust.
//!
//! This crate is the compiler library. So far it holds the front end
//! (parser, syntax analysis and type checker) for a small core language, and
//! an interpreter that runs the typed result.
//!
//! ```
//! let mut session = virgo::Session::new();
//! let output = session
//!     .run("(define (add (x number) (y number) number) (+ x y))
//!           (add 2 3)")
//!     .unwrap();
//! assert_eq!(output, ["5"]);
//! ```
//!
//! The parser can also be used on its own:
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

pub mod ast;
pub mod check;
pub mod error;
pub mod interp;
pub mod ir;
pub mod lexer;
pub mod parser;
pub mod prim;
pub mod repl;
pub mod session;
pub mod sexpr;
pub mod span;
pub mod syntax;
pub mod types;
pub mod value;

pub use error::{Error, ParseError, ParseErrorKind, RuntimeError, SyntaxError, TypeError};
pub use parser::{parse, parse_one};
pub use session::{Outcome, Session};
pub use sexpr::{Sexpr, SexprKind};
pub use span::{LineCol, Span};
pub use value::Value;
