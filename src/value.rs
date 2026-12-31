//! Values the interpreter computes with.

use std::fmt;
use std::rc::Rc;

use crate::ir::{ExprRef, Function, LocalId};
use crate::prim::Prim;

#[derive(Clone)]
pub enum Value {
    Int(i64),
    Bool(bool),
    /// A top-level function.
    Function(Rc<Function>),
    /// A `lambda` together with the variables it can see.
    Closure(Rc<Closure>),
    Prim(Prim),
}

pub struct Closure {
    pub params: Vec<LocalId>,
    pub body: ExprRef,
    pub env: Env,
}

/// The local variables in scope: a linked list, innermost first. Extending
/// it never changes the original, so closures can share it freely.
#[derive(Clone, Default)]
pub struct Env(Option<Rc<Binding>>);

struct Binding {
    id: LocalId,
    value: Value,
    next: Env,
}

impl Env {
    pub fn new() -> Env {
        Env(None)
    }

    /// A new environment with one more variable in front.
    pub fn bind(&self, id: LocalId, value: Value) -> Env {
        Env(Some(Rc::new(Binding {
            id,
            value,
            next: self.clone(),
        })))
    }

    pub fn lookup(&self, id: LocalId) -> Option<&Value> {
        let mut env = self;
        while let Some(binding) = &env.0 {
            if binding.id == id {
                return Some(&binding.value);
            }
            env = &binding.next;
        }
        None
    }
}

/// Prints a value the way the REPL and compiled programs show it.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::Bool(true) => f.write_str("#t"),
            Value::Bool(false) => f.write_str("#f"),
            Value::Function(_) | Value::Closure(_) | Value::Prim(_) => f.write_str("#<procedure>"),
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
