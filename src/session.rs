//! A running Virgo session: source text goes in, definitions and values come
//! out. The REPL and the `run` command are both thin layers over this.

use crate::ast::Item;
use crate::error::{Error, SyntaxError};
use crate::interp::Interpreter;
use crate::parser::parse;
use crate::prim::Prim;
use crate::syntax::analyze;
use crate::value::Value;

/// What one top-level form produced.
#[derive(Debug, Clone)]
pub enum Outcome {
    /// A function was defined. `signature` is its type as written.
    Defined { name: String, signature: String },
    /// An expression was evaluated.
    Value(Value),
}

#[derive(Default)]
pub struct Session {
    interp: Interpreter,
}

impl Session {
    pub fn new() -> Self {
        Session::default()
    }

    pub fn interpreter_mut(&mut self) -> &mut Interpreter {
        &mut self.interp
    }

    /// Runs every form in `src`, passing each result to `sink` as it is
    /// produced.
    ///
    /// The forms are treated as one unit. If any of them fails to parse or is
    /// not valid syntax, nothing is defined or run. All the functions in the
    /// unit are defined before any expression runs, so they can refer to each
    /// other and to functions further down.
    pub fn eval(&mut self, src: &str, sink: &mut dyn FnMut(Outcome)) -> Result<(), Error> {
        let forms = parse(src)?;
        let items = analyze(&forms)?;

        let mut defined: Vec<&str> = Vec::new();
        for item in &items {
            let Item::Define(def) = item else { continue };
            let name = def.name.name.as_str();
            if Prim::from_name(name).is_some() {
                return Err(redefinition(
                    def.name.span,
                    format!("`{name}` is built in and cannot be redefined"),
                ));
            }
            if defined.contains(&name) {
                return Err(redefinition(
                    def.name.span,
                    format!("`{name}` is defined more than once"),
                ));
            }
            defined.push(name);
        }

        for item in &items {
            if let Item::Define(def) = item {
                self.interp.define(def);
            }
        }

        for item in &items {
            match item {
                Item::Define(def) => {
                    let mut signature = String::from("(->");
                    for param in &def.params {
                        signature.push_str(&format!(" {}", param.ty));
                    }
                    signature.push_str(&format!(" {})", def.ret));
                    sink(Outcome::Defined {
                        name: def.name.name.clone(),
                        signature,
                    });
                }
                Item::Expr(expr) => sink(Outcome::Value(self.interp.eval(expr)?)),
            }
        }
        Ok(())
    }

    /// Runs `src` and returns the printed value of each top-level
    /// expression. Definitions produce no output.
    pub fn run(&mut self, src: &str) -> Result<Vec<String>, Error> {
        let mut lines = Vec::new();
        self.eval(src, &mut |outcome| {
            if let Outcome::Value(value) = outcome {
                lines.push(value.to_string());
            }
        })?;
        Ok(lines)
    }
}

fn redefinition(span: crate::span::Span, message: String) -> Error {
    Error::Syntax(SyntaxError { message, span })
}
