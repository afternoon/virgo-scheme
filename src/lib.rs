//! Virgo: a statically typed Scheme-like language that compiles to Rust.
//!
//! This crate is the compiler library. It has a front end (parser, syntax
//! analysis and type checker) for a small core language, and two back ends
//! that consume the typed result: an interpreter and a Rust emitter.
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
//! The same program as Rust source:
//!
//! ```
//! let rust = virgo::emit_rust("(define (add (x number) (y number) number) (+ x y))").unwrap();
//! assert!(rust.contains("fn v_add(x_0: i64, y_1: i64) -> i64"));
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
pub mod emit;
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
pub use session::{compile, emit_rust, Outcome, Session};
pub use sexpr::{Sexpr, SexprKind};
pub use span::{LineCol, Span};
pub use types::Type;
pub use value::Value;
