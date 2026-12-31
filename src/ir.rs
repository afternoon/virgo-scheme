//! The typed intermediate representation: what the type checker produces and
//! what both back ends consume.
//!
//! Compared with the [`crate::ast`]:
//!
//! - every expression carries its type, and no type is unknown;
//! - every variable reference says what it refers to: a local, a top-level
//!   function or a built-in;
//! - every local variable has an id that is unique within its top-level
//!   form, so shadowing has been resolved.

use std::rc::Rc;

use crate::prim::Prim;
use crate::span::Span;
use crate::types::Type;

pub type ExprRef = Rc<Expr>;

/// Identifies a local variable within one top-level form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalId(pub u32);

/// A local variable at the place where it is introduced.
#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub id: LocalId,
    pub name: String,
    pub ty: Type,
}

/// A top-level function.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub name: String,
    pub params: Vec<Local>,
    pub ret: Type,
    pub body: ExprRef,
    pub span: Span,
}

impl Function {
    pub fn ty(&self) -> Type {
        Type::function(
            self.params.iter().map(|p| p.ty.clone()).collect(),
            self.ret.clone(),
        )
    }
}

/// One top-level form.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Function(Rc<Function>),
    Expr(ExprRef),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Int(i64),
    Bool(bool),
    /// A local variable. The name is kept for error messages and readable
    /// generated code; the id is what identifies it.
    Local {
        id: LocalId,
        name: String,
    },
    /// A top-level function, looked up by name when it is used.
    Global(String),
    Prim(Prim),
    If {
        cond: ExprRef,
        then: ExprRef,
        els: ExprRef,
    },
    /// Every initialiser is evaluated before any of the variables is bound.
    Let {
        bindings: Vec<(Local, ExprRef)>,
        body: ExprRef,
    },
    Lambda {
        params: Vec<Local>,
        body: ExprRef,
    },
    Call {
        callee: ExprRef,
        args: Vec<ExprRef>,
    },
}

impl Expr {
    pub fn new(kind: ExprKind, ty: Type, span: Span) -> ExprRef {
        Rc::new(Expr { kind, ty, span })
    }
}
