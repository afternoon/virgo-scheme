//! The abstract syntax tree for the core language: what [`crate::syntax`]
//! builds from s-expressions.
//!
//! Names here are still plain strings. Nothing has been resolved or type
//! checked yet.

use std::fmt;
use std::rc::Rc;

use crate::span::Span;

/// Expressions are shared, so that closures and interpreter frames can hold
/// on to the code they will run without copying it.
pub type ExprRef = Rc<Expr>;

/// A name at the place where it is introduced.
#[derive(Debug, Clone, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

/// A type as written in the source.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeExpr {
    pub kind: TypeExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeExprKind {
    /// A named type such as `number`.
    Name(String),
    /// A function type, `(-> param ... ret)`.
    Fn {
        params: Vec<TypeExpr>,
        ret: Box<TypeExpr>,
    },
}

impl fmt::Display for TypeExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            TypeExprKind::Name(name) => f.write_str(name),
            TypeExprKind::Fn { params, ret } => {
                f.write_str("(->")?;
                for param in params {
                    write!(f, " {param}")?;
                }
                write!(f, " {ret})")
            }
        }
    }
}

/// A function parameter, `(name type)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: Ident,
    pub ty: TypeExpr,
}

/// A top-level function definition,
/// `(define (name (param type) ... ret) body)`.
#[derive(Debug, Clone, PartialEq)]
pub struct FnDef {
    pub name: Ident,
    pub params: Vec<Param>,
    pub ret: TypeExpr,
    pub body: ExprRef,
    pub span: Span,
}

/// One top-level form.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Define(FnDef),
    Expr(ExprRef),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Int(i64),
    Bool(bool),
    Var(String),
    If {
        cond: ExprRef,
        then: ExprRef,
        els: ExprRef,
        /// What the programmer wrote. `and` and `or` are rewritten to `if`,
        /// and this lets errors still talk about `and` and `or`.
        form: IfForm,
    },
    /// Scheme's `let`: every initialiser is evaluated in the outer scope.
    Let {
        bindings: Vec<(Ident, ExprRef)>,
        body: ExprRef,
    },
    Lambda {
        params: Vec<Ident>,
        body: ExprRef,
    },
    Call {
        callee: ExprRef,
        args: Vec<ExprRef>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IfForm {
    If,
    And,
    Or,
}

impl IfForm {
    pub fn keyword(self) -> &'static str {
        match self {
            IfForm::If => "if",
            IfForm::And => "and",
            IfForm::Or => "or",
        }
    }
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> ExprRef {
        Rc::new(Expr { kind, span })
    }
}
