//! A running Virgo session: source text goes in, definitions and values come
//! out. The REPL and the `run` command are both thin layers over this.

use crate::check::Checker;
use crate::emit::emit_program;
use crate::error::Error;
use crate::interp::Interpreter;
use crate::ir::Item;
use crate::parser::parse;
use crate::syntax::analyze;
use crate::types::Type;
use crate::value::Value;

/// What one top-level form produced.
#[derive(Debug, Clone)]
pub enum Outcome {
    /// A function was defined.
    Defined { name: String, ty: Type },
    /// An expression was evaluated.
    Value { value: Value, ty: Type },
}

/// Parses and type checks a whole program.
pub fn compile(src: &str) -> Result<Vec<Item>, Error> {
    let forms = parse(src)?;
    let items = analyze(&forms)?;
    Ok(Checker::new().check(&items)?)
}

/// Compiles a whole program to Rust source text.
pub fn emit_rust(src: &str) -> Result<String, Error> {
    Ok(emit_program(&compile(src)?))
}

#[derive(Default)]
pub struct Session {
    checker: Checker,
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
    /// The forms are treated as one unit. If any of them fails to parse, is
    /// not valid syntax or does not type check, nothing is defined or run.
    /// All the functions in the unit are defined before any expression runs,
    /// so they can refer to each other and to functions further down.
    pub fn eval(&mut self, src: &str, sink: &mut dyn FnMut(Outcome)) -> Result<(), Error> {
        let forms = parse(src)?;
        let items = analyze(&forms)?;
        let items = self.checker.check(&items)?;

        for item in &items {
            if let Item::Function(function) = item {
                self.interp.define(function.clone());
            }
        }

        for item in &items {
            match item {
                Item::Function(function) => sink(Outcome::Defined {
                    name: function.name.clone(),
                    ty: function.ty(),
                }),
                Item::Expr(expr) => sink(Outcome::Value {
                    value: self.interp.eval(expr)?,
                    ty: expr.ty.clone(),
                }),
            }
        }
        Ok(())
    }

    /// Runs `src` and returns the printed value of each top-level
    /// expression. Definitions produce no output.
    pub fn run(&mut self, src: &str) -> Result<Vec<String>, Error> {
        let mut lines = Vec::new();
        self.eval(src, &mut |outcome| {
            if let Outcome::Value { value, .. } = outcome {
                lines.push(value.to_string());
            }
        })?;
        Ok(lines)
    }
}
