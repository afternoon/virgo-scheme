//! The type checker: turns the [`crate::ast`] into typed [`crate::ir`].
//!
//! Function definitions state their types, so checking never crosses a
//! function boundary. Inside a body, the types of `let` variables and
//! `lambda` parameters are inferred by unification. Nothing is generalised:
//! every variable has one type.

use std::collections::HashMap;
use std::rc::Rc;

use crate::ast;
use crate::error::TypeError;
use crate::ir::{Expr, ExprKind, ExprRef, Function, Item, Local, LocalId};
use crate::prim::Prim;
use crate::span::Span;
use crate::types::Type;

type Result<T> = std::result::Result<T, TypeError>;

fn err<T>(span: Span, message: impl Into<String>) -> Result<T> {
    Err(TypeError {
        message: message.into(),
        span,
    })
}

/// Checks programs, remembering the functions defined so far. A REPL keeps
/// one of these for the whole session.
#[derive(Default)]
pub struct Checker {
    globals: HashMap<String, Type>,
}

impl Checker {
    pub fn new() -> Self {
        Checker::default()
    }

    /// The type of a top-level function defined earlier.
    pub fn global(&self, name: &str) -> Option<&Type> {
        self.globals.get(name)
    }

    /// Checks a group of top-level forms as one unit.
    ///
    /// All the functions in the group are in scope throughout it, so they
    /// may be mutually recursive and used before their definitions. If any
    /// form fails, the checker is left as it was.
    ///
    /// A function may be defined again only with the type it already has.
    /// Existing callers were checked against that type, so they stay valid.
    pub fn check(&mut self, items: &[ast::Item]) -> Result<Vec<Item>> {
        let mut globals = self.globals.clone();
        let mut in_this_group: Vec<&str> = Vec::new();

        for item in items {
            let ast::Item::Define(def) = item else {
                continue;
            };
            let name = def.name.name.as_str();
            if Prim::from_name(name).is_some() {
                return err(
                    def.name.span,
                    format!("`{name}` is built in and cannot be redefined"),
                );
            }
            if in_this_group.contains(&name) {
                return err(def.name.span, format!("`{name}` is defined more than once"));
            }
            in_this_group.push(name);

            let ty = signature(def)?;
            predicate_returns_boolean(def, &ty)?;
            if let Some(existing) = self.globals.get(name) {
                if *existing != ty {
                    return err(
                        def.name.span,
                        format!(
                            "`{name}` already has type {existing}; \
                             redefining it with a different type is not supported yet"
                        ),
                    );
                }
            }
            globals.insert(name.to_string(), ty);
        }

        let mut checked = Vec::with_capacity(items.len());
        for item in items {
            checked.push(match item {
                ast::Item::Define(def) => Item::Function(Rc::new(function(&globals, def)?)),
                ast::Item::Expr(expr) => {
                    let mut infer = Infer::new(&globals);
                    let typed = infer.expr(expr)?;
                    Item::Expr(infer.finish(&typed)?)
                }
            });
        }

        self.globals = globals;
        Ok(checked)
    }
}

/// A name ending in `?` promises a yes-or-no answer, so such a function must
/// return a boolean. The reverse is not required: `not` and `<` return
/// booleans without the mark.
fn predicate_returns_boolean(def: &ast::FnDef, ty: &Type) -> Result<()> {
    let Type::Fn { ret, .. } = ty else {
        unreachable!("a definition's type is a function type")
    };
    if def.name.name.ends_with('?') && **ret != Type::Boolean {
        return err(
            def.ret.span,
            format!(
                "`{}` ends in `?`, so it must return boolean, not {ret}",
                def.name.name
            ),
        );
    }
    Ok(())
}

/// The type a definition declares.
fn signature(def: &ast::FnDef) -> Result<Type> {
    let params = def
        .params
        .iter()
        .map(|p| resolve_type(&p.ty))
        .collect::<Result<_>>()?;
    Ok(Type::function(params, resolve_type(&def.ret)?))
}

fn resolve_type(ty: &ast::TypeExpr) -> Result<Type> {
    match &ty.kind {
        ast::TypeExprKind::Name(name) => match name.as_str() {
            "number" => Ok(Type::Number),
            "boolean" => Ok(Type::Boolean),
            _ => err(ty.span, format!("unknown type `{name}`")),
        },
        ast::TypeExprKind::Fn { params, ret } => Ok(Type::function(
            params.iter().map(resolve_type).collect::<Result<_>>()?,
            resolve_type(ret)?,
        )),
    }
}

fn function(globals: &HashMap<String, Type>, def: &ast::FnDef) -> Result<Function> {
    let mut infer = Infer::new(globals);
    let mut params = Vec::with_capacity(def.params.len());
    for param in &def.params {
        let ty = resolve_type(&param.ty)?;
        params.push(infer.bind(&param.name.name, ty));
    }
    let ret = resolve_type(&def.ret)?;

    let body = infer.expr(&def.body)?;
    if !infer.unify(&ret, &body.ty) {
        return err(
            def.body.span,
            format!(
                "`{}` is declared to return {}, but its body has type {}",
                def.name.name,
                ret,
                infer.show(&body.ty)
            ),
        );
    }

    Ok(Function {
        name: def.name.name.clone(),
        params,
        ret,
        body: infer.finish(&body)?,
        span: def.span,
    })
}

/// The state for checking one top-level form.
struct Infer<'a> {
    globals: &'a HashMap<String, Type>,
    /// What each type variable has been found to stand for, if anything yet.
    solutions: Vec<Option<Type>>,
    /// Local variables in scope, innermost last.
    scope: Vec<Local>,
    next_local: u32,
}

impl<'a> Infer<'a> {
    fn new(globals: &'a HashMap<String, Type>) -> Self {
        Infer {
            globals,
            solutions: Vec::new(),
            scope: Vec::new(),
            next_local: 0,
        }
    }

    fn fresh(&mut self) -> Type {
        self.solutions.push(None);
        Type::Var(self.solutions.len() as u32 - 1)
    }

    /// Makes a new local variable. It is not in scope until [`Self::bind`]
    /// or the caller pushes it.
    fn local(&mut self, name: &str, ty: Type) -> Local {
        let id = LocalId(self.next_local);
        self.next_local += 1;
        Local {
            id,
            name: name.to_string(),
            ty,
        }
    }

    /// Makes a new local variable and brings it into scope.
    fn bind(&mut self, name: &str, ty: Type) -> Local {
        let local = self.local(name, ty);
        self.scope.push(local.clone());
        local
    }

    /// Follows solved variables at the top of a type. The result is a
    /// variable only if that variable is still unknown.
    fn resolve(&self, ty: &Type) -> Type {
        let mut ty = ty;
        while let Type::Var(v) = ty {
            match &self.solutions[*v as usize] {
                Some(solution) => ty = solution,
                None => break,
            }
        }
        ty.clone()
    }

    /// Replaces every solved variable throughout a type.
    fn substitute(&self, ty: &Type) -> Type {
        match self.resolve(ty) {
            Type::Fn { params, ret } => Type::function(
                params.iter().map(|p| self.substitute(p)).collect(),
                self.substitute(&ret),
            ),
            other => other,
        }
    }

    fn show(&self, ty: &Type) -> String {
        self.substitute(ty).to_string()
    }

    fn occurs(&self, var: u32, ty: &Type) -> bool {
        match self.resolve(ty) {
            Type::Var(v) => v == var,
            Type::Fn { params, ret } => {
                params.iter().any(|p| self.occurs(var, p)) || self.occurs(var, &ret)
            }
            Type::Number | Type::Boolean => false,
        }
    }

    /// Makes two types equal by solving variables, or reports that it cannot.
    fn unify(&mut self, a: &Type, b: &Type) -> bool {
        match (self.resolve(a), self.resolve(b)) {
            (Type::Var(x), Type::Var(y)) if x == y => true,
            (Type::Var(v), other) | (other, Type::Var(v)) => {
                // A variable cannot stand for a type that contains it: that
                // type would be infinitely large.
                if self.occurs(v, &other) {
                    return false;
                }
                self.solutions[v as usize] = Some(other);
                true
            }
            (Type::Number, Type::Number) | (Type::Boolean, Type::Boolean) => true,
            (
                Type::Fn {
                    params: p1,
                    ret: r1,
                },
                Type::Fn {
                    params: p2,
                    ret: r2,
                },
            ) => {
                p1.len() == p2.len()
                    && p1.iter().zip(&p2).all(|(x, y)| self.unify(x, y))
                    && self.unify(&r1, &r2)
            }
            _ => false,
        }
    }

    fn expr(&mut self, e: &ast::Expr) -> Result<ExprRef> {
        let (kind, ty) = match &e.kind {
            ast::ExprKind::Int(n) => (ExprKind::Int(*n), Type::Number),
            ast::ExprKind::Bool(b) => (ExprKind::Bool(*b), Type::Boolean),
            ast::ExprKind::Var(name) => self.variable(name, e.span)?,

            ast::ExprKind::If {
                cond,
                then,
                els,
                form,
            } => {
                let cond_ir = self.expr(cond)?;
                let then_ir = self.expr_after(cond, &cond_ir, *form, then)?;
                let els_ir = self.expr(els)?;
                let ty = match form {
                    ast::IfForm::If => {
                        if !self.unify(&then_ir.ty, &els_ir.ty) {
                            return err(
                                els.span,
                                format!(
                                    "`if` branches must have the same type: \
                                     the first is {}, the second is {}",
                                    self.show(&then_ir.ty),
                                    self.show(&els_ir.ty)
                                ),
                            );
                        }
                        then_ir.ty.clone()
                    }
                    // Both branches of a rewritten `and` or `or` are either
                    // an operand or a constant, and operands are booleans.
                    ast::IfForm::And | ast::IfForm::Or => {
                        self.operand(*form, then, &then_ir)?;
                        self.operand(*form, els, &els_ir)?;
                        Type::Boolean
                    }
                };
                (
                    ExprKind::If {
                        cond: cond_ir,
                        then: then_ir,
                        els: els_ir,
                    },
                    ty,
                )
            }

            ast::ExprKind::Let { bindings, body } => {
                // Check every initialiser before any variable is in scope.
                let mut typed = Vec::with_capacity(bindings.len());
                for (name, init) in bindings {
                    let init = self.expr(init)?;
                    let local = self.local(&name.name, init.ty.clone());
                    typed.push((local, init));
                }
                let outer = self.scope.len();
                self.scope.extend(typed.iter().map(|(l, _)| l.clone()));
                let body = self.expr(body);
                self.scope.truncate(outer);
                let body = body?;
                let ty = body.ty.clone();
                (
                    ExprKind::Let {
                        bindings: typed,
                        body,
                    },
                    ty,
                )
            }

            ast::ExprKind::Lambda { params, body } => {
                let outer = self.scope.len();
                let params: Vec<Local> = params
                    .iter()
                    .map(|p| {
                        let ty = self.fresh();
                        self.bind(&p.name, ty)
                    })
                    .collect();
                let body = self.expr(body);
                self.scope.truncate(outer);
                let body = body?;
                let ty = Type::function(
                    params.iter().map(|p| p.ty.clone()).collect(),
                    body.ty.clone(),
                );
                (ExprKind::Lambda { params, body }, ty)
            }

            ast::ExprKind::Call { callee, args } => self.call(e, callee, args)?,
        };
        Ok(Expr::new(kind, ty, e.span))
    }

    /// Checks the condition of an `if`, `and` or `or`, then the first branch.
    /// The condition is checked first so that its error comes first.
    fn expr_after(
        &mut self,
        cond: &ast::Expr,
        cond_ir: &Expr,
        form: ast::IfForm,
        then: &ast::Expr,
    ) -> Result<ExprRef> {
        match form {
            ast::IfForm::If => {
                if !self.unify(&Type::Boolean, &cond_ir.ty) {
                    return err(
                        cond.span,
                        format!(
                            "`if` condition must be a boolean, found {}",
                            self.show(&cond_ir.ty)
                        ),
                    );
                }
            }
            ast::IfForm::And | ast::IfForm::Or => self.operand(form, cond, cond_ir)?,
        }
        self.expr(then)
    }

    /// Requires an operand of `and` or `or` to be a boolean.
    fn operand(&mut self, form: ast::IfForm, operand: &ast::Expr, ir: &Expr) -> Result<()> {
        if self.unify(&Type::Boolean, &ir.ty) {
            return Ok(());
        }
        err(
            operand.span,
            format!(
                "`{}` operands must be booleans, found {}",
                form.keyword(),
                self.show(&ir.ty)
            ),
        )
    }

    /// Finds what a name refers to: the innermost local, then a top-level
    /// function, then a built-in.
    fn variable(&self, name: &str, span: Span) -> Result<(ExprKind, Type)> {
        if let Some(local) = self.scope.iter().rev().find(|l| l.name == name) {
            let kind = ExprKind::Local {
                id: local.id,
                name: local.name.clone(),
            };
            return Ok((kind, local.ty.clone()));
        }
        if let Some(ty) = self.globals.get(name) {
            return Ok((ExprKind::Global(name.to_string()), ty.clone()));
        }
        match Prim::from_name(name) {
            Some(prim) => Ok((ExprKind::Prim(prim), prim.ty())),
            None => err(span, format!("unknown variable `{name}`")),
        }
    }

    fn call(
        &mut self,
        call: &ast::Expr,
        callee: &ast::Expr,
        args: &[ast::ExprRef],
    ) -> Result<(ExprKind, Type)> {
        let callee_ir = self.expr(callee)?;
        let args_ir = args
            .iter()
            .map(|arg| self.expr(arg))
            .collect::<Result<Vec<_>>>()?;

        let ret = match self.resolve(&callee_ir.ty) {
            Type::Fn { params, ret } => {
                if params.len() != args.len() {
                    let who = match &callee.kind {
                        ast::ExprKind::Var(name) => format!("`{name}`"),
                        _ => "this function".to_string(),
                    };
                    return err(
                        call.span,
                        format!(
                            "{who} expects {}, found {}",
                            count(params.len(), "argument"),
                            args.len()
                        ),
                    );
                }
                for ((param, arg), arg_ir) in params.iter().zip(args).zip(&args_ir) {
                    if !self.unify(param, &arg_ir.ty) {
                        return err(
                            arg.span,
                            format!(
                                "expected {}, found {}",
                                self.show(param),
                                self.show(&arg_ir.ty)
                            ),
                        );
                    }
                }
                *ret
            }
            // The function's type is not known yet, so this call is what
            // determines it.
            Type::Var(_) => {
                let ret = self.fresh();
                let wanted =
                    Type::function(args_ir.iter().map(|a| a.ty.clone()).collect(), ret.clone());
                if !self.unify(&callee_ir.ty, &wanted) {
                    return err(
                        callee.span,
                        "this function would need an infinitely large type",
                    );
                }
                ret
            }
            other => return err(callee.span, format!("cannot call a value of type {other}")),
        };

        let kind = ExprKind::Call {
            callee: callee_ir,
            args: args_ir,
        };
        Ok((kind, ret))
    }

    /// Rebuilds a checked expression with every type variable replaced by
    /// its solution. It is an error for any type to remain unknown.
    fn finish(&self, e: &Expr) -> Result<ExprRef> {
        let local = |local: &Local, what: &str, span: Span| -> Result<Local> {
            let ty = self.substitute(&local.ty);
            if !ty.is_resolved() {
                return err(
                    span,
                    format!("cannot infer the type of {what} `{}`", local.name),
                );
            }
            Ok(Local {
                ty,
                ..local.clone()
            })
        };

        let kind = match &e.kind {
            ExprKind::Int(_)
            | ExprKind::Bool(_)
            | ExprKind::Local { .. }
            | ExprKind::Global(_)
            | ExprKind::Prim(_) => e.kind.clone(),
            ExprKind::If { cond, then, els } => ExprKind::If {
                cond: self.finish(cond)?,
                then: self.finish(then)?,
                els: self.finish(els)?,
            },
            ExprKind::Let { bindings, body } => ExprKind::Let {
                bindings: bindings
                    .iter()
                    .map(|(l, init)| Ok((local(l, "variable", init.span)?, self.finish(init)?)))
                    .collect::<Result<_>>()?,
                body: self.finish(body)?,
            },
            ExprKind::Lambda { params, body } => ExprKind::Lambda {
                params: params
                    .iter()
                    .map(|p| local(p, "parameter", e.span))
                    .collect::<Result<_>>()?,
                body: self.finish(body)?,
            },
            ExprKind::Call { callee, args } => ExprKind::Call {
                callee: self.finish(callee)?,
                args: args.iter().map(|a| self.finish(a)).collect::<Result<_>>()?,
            },
        };

        let ty = self.substitute(&e.ty);
        if !ty.is_resolved() {
            return err(e.span, "cannot infer the type of this expression");
        }
        Ok(Expr::new(kind, ty, e.span))
    }
}

fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;
    use crate::syntax::analyze;

    fn check_with(checker: &mut Checker, src: &str) -> std::result::Result<Vec<Item>, String> {
        let forms = parse(src).unwrap();
        let items = analyze(&forms).unwrap_or_else(|e| panic!("{src}: {}", e.message));
        checker
            .check(&items)
            .map_err(|e| format!("{} at `{}`", e.message, e.span.text(src)))
    }

    fn check(src: &str) -> std::result::Result<Vec<Item>, String> {
        check_with(&mut Checker::new(), src)
    }

    /// The type of the last top-level expression in `src`.
    fn type_of(src: &str) -> String {
        let items = check(src).unwrap_or_else(|e| panic!("{src}: {e}"));
        match items.last() {
            Some(Item::Expr(e)) => e.ty.to_string(),
            other => panic!("expected an expression, got {other:?}"),
        }
    }

    fn error(src: &str) -> String {
        match check(src) {
            Ok(_) => panic!("{src} should not type check"),
            Err(e) => e,
        }
    }

    #[test]
    fn literals() {
        assert_eq!(type_of("1"), "number");
        assert_eq!(type_of("#t"), "boolean");
    }

    #[test]
    fn built_ins() {
        assert_eq!(type_of("+"), "(-> number number number)");
        assert_eq!(type_of("<"), "(-> number number boolean)");
        assert_eq!(type_of("not"), "(-> boolean boolean)");
        assert_eq!(type_of("(+ 1 2)"), "number");
        assert_eq!(type_of("(= 1 2)"), "boolean");
        assert_eq!(type_of("(not (< 1 2))"), "boolean");
    }

    #[test]
    fn if_takes_the_type_of_its_branches() {
        assert_eq!(type_of("(if #t 1 2)"), "number");
        assert_eq!(type_of("(if (= 1 2) #t #f)"), "boolean");
        assert_eq!(type_of("(if #t + -)"), "(-> number number number)");
    }

    #[test]
    fn if_errors() {
        assert_eq!(
            error("(if 1 2 3)"),
            "`if` condition must be a boolean, found number at `1`"
        );
        assert_eq!(
            error("(if #t 1 #f)"),
            "`if` branches must have the same type: \
             the first is number, the second is boolean at `#f`"
        );
        assert_eq!(
            error("(if #t + not)"),
            "`if` branches must have the same type: the first is (-> number number number), \
             the second is (-> boolean boolean) at `not`"
        );
    }

    #[test]
    fn and_or_need_booleans() {
        assert_eq!(type_of("(and #t (= 1 1))"), "boolean");
        assert_eq!(type_of("(or)"), "boolean");
        assert_eq!(type_of("(and (= 1 1))"), "boolean");
        assert_eq!(
            type_of("(lambda (p q) (or p (and q p)))"),
            "(-> boolean boolean boolean)"
        );
        let message = "`and` operands must be booleans, found number";
        assert_eq!(error("(and 1 #t)"), format!("{message} at `1`"));
        assert_eq!(error("(and #t 2)"), format!("{message} at `2`"));
        assert_eq!(error("(and #t #f 3)"), format!("{message} at `3`"));
        assert_eq!(error("(and 4)"), format!("{message} at `4`"));
        assert_eq!(
            error("(or 1)"),
            "`or` operands must be booleans, found number at `1`"
        );
        assert_eq!(
            error("(or #f +)"),
            "`or` operands must be booleans, found (-> number number number) at `+`"
        );
    }

    #[test]
    fn let_variables_take_the_type_of_their_initialiser() {
        assert_eq!(type_of("(let ((x 1)) x)"), "number");
        assert_eq!(type_of("(let ((x 1) (y #t)) (if y x 0))"), "number");
        assert_eq!(type_of("(let ((f +)) (f 1 2))"), "number");
        assert_eq!(type_of("(let () #t)"), "boolean");
    }

    #[test]
    fn let_initialisers_do_not_see_each_other() {
        assert_eq!(
            error("(let ((x 1) (y x)) y)"),
            "unknown variable `x` at `x`"
        );
        assert_eq!(type_of("(let ((x #t)) (let ((x 1) (y x)) y))"), "boolean");
    }

    #[test]
    fn locals_shadow_functions_and_built_ins() {
        assert_eq!(type_of("(let ((+ 1)) +)"), "number");
        assert_eq!(type_of("(define (f number) 1) (let ((f #t)) f)"), "boolean");
        assert_eq!(
            error("(let ((+ 1)) (+ 1 2))"),
            "cannot call a value of type number at `+`"
        );
    }

    #[test]
    fn lambda_parameter_types_are_inferred_from_use() {
        assert_eq!(type_of("(lambda (x) (+ x 1))"), "(-> number number)");
        assert_eq!(
            type_of("(lambda (x y) (if x y 0))"),
            "(-> boolean number number)"
        );
        assert_eq!(type_of("(lambda () 1)"), "(-> number)");
        assert_eq!(
            type_of("(lambda (f) (+ (f 1) 1))"),
            "(-> (-> number number) number)"
        );
        assert_eq!(
            type_of("(lambda (f) (if (f) 1 2))"),
            "(-> (-> boolean) number)"
        );
    }

    #[test]
    fn lambda_parameter_types_are_inferred_from_context() {
        assert_eq!(type_of("((lambda (x) x) 5)"), "number");
        assert_eq!(
            type_of("((lambda (f x) (f (f x))) (lambda (n) (+ n 1)) 5)"),
            "number"
        );
        assert_eq!(
            type_of("(let ((inc (lambda (x) (+ x 1)))) (inc 2))"),
            "number"
        );
        let src = "
            (define (twice (f (-> number number)) (x number) number) (f (f x)))
            (twice (lambda (n) (* n 2)) 5)";
        assert_eq!(type_of(src), "number");
    }

    #[test]
    fn a_function_can_return_a_lambda_checked_against_its_declared_type() {
        let src = "
            (define (adder (n number) (-> number number)) (lambda (x) (+ x n)))
            (adder 1)";
        assert_eq!(type_of(src), "(-> number number)");
        let src = "
            (define (ignore (-> boolean number)) (lambda (unused) 0))
            (ignore)";
        assert_eq!(type_of(src), "(-> boolean number)");
    }

    #[test]
    fn types_that_cannot_be_inferred_are_errors() {
        assert_eq!(
            error("(lambda (x) x)"),
            "cannot infer the type of parameter `x` at `(lambda (x) x)`"
        );
        assert_eq!(
            error("(lambda (x) 1)"),
            "cannot infer the type of parameter `x` at `(lambda (x) 1)`"
        );
        assert_eq!(
            error("(let ((id (lambda (x) x))) 1)"),
            "cannot infer the type of variable `id` at `(lambda (x) x)`"
        );
        assert_eq!(
            error("(lambda (f x) (f (f x)))"),
            "cannot infer the type of parameter `f` at `(lambda (f x) (f (f x)))`"
        );
    }

    #[test]
    fn each_variable_has_one_type() {
        // `id` cannot be used at both boolean and number.
        assert_eq!(
            error("(let ((id (lambda (x) x))) (if (id #t) (id 1) 2))"),
            "expected boolean, found number at `1`"
        );
    }

    #[test]
    fn self_application_is_rejected() {
        assert_eq!(
            error("(lambda (f) (f f))"),
            "this function would need an infinitely large type at `f`"
        );
    }

    #[test]
    fn call_errors() {
        assert_eq!(error("(+ 1 #t)"), "expected number, found boolean at `#t`");
        assert_eq!(error("(not 1)"), "expected boolean, found number at `1`");
        assert_eq!(
            error("(+ 1 2 3)"),
            "`+` expects 2 arguments, found 3 at `(+ 1 2 3)`"
        );
        assert_eq!(
            error("(not)"),
            "`not` expects 1 argument, found 0 at `(not)`"
        );
        assert_eq!(
            error("((lambda (x) (+ x 1)) 1 2)"),
            "this function expects 1 argument, found 2 at `((lambda (x) (+ x 1)) 1 2)`"
        );
        assert_eq!(error("(1 2)"), "cannot call a value of type number at `1`");
        assert_eq!(
            error("((+ 1 2))"),
            "cannot call a value of type number at `(+ 1 2)`"
        );
        assert_eq!(error("(f 1)"), "unknown variable `f` at `f`");
        assert_eq!(
            error("(+ 1 (lambda (x) x))"),
            "expected number, found (-> _ _) at `(lambda (x) x)`"
        );
    }

    #[test]
    fn function_definitions() {
        let items = check("(define (add (x number) (y number) number) (+ x y))").unwrap();
        let [Item::Function(f)] = items.as_slice() else {
            panic!("expected one function");
        };
        assert_eq!(f.name, "add");
        assert_eq!(f.ty().to_string(), "(-> number number number)");
        assert_eq!(f.body.ty, Type::Number);
    }

    #[test]
    fn functions_are_values() {
        let src = "
            (define (add (x number) (y number) number) (+ x y))
            (define (apply2 (f (-> number number number)) number) (f 1 2))";
        assert_eq!(type_of(&format!("{src} add")), "(-> number number number)");
        assert_eq!(type_of(&format!("{src} (apply2 add)")), "number");
        assert_eq!(type_of(&format!("{src} (apply2 +)")), "number");
        assert_eq!(
            error(&format!("{src} (apply2 not)")),
            "expected (-> number number number), found (-> boolean boolean) at `not`"
        );
    }

    #[test]
    fn recursion_and_forward_references() {
        let src = "
            (even? 4)
            (define (even? (n number) boolean) (if (= n 0) #t (odd? (- n 1))))
            (define (odd? (n number) boolean) (if (= n 0) #f (even? (- n 1))))
            (define (fact (n number) number) (if (= n 0) 1 (* n (fact (- n 1)))))
            (fact 5)";
        assert_eq!(type_of(src), "number");
    }

    #[test]
    fn definition_errors() {
        assert_eq!(
            error("(define (f (x number) boolean) x)"),
            "`f` is declared to return boolean, but its body has type number at `x`"
        );
        assert_eq!(
            error("(define (f (x number) (-> number)) (lambda (y) x))"),
            "`f` is declared to return (-> number), but its body has type (-> _ number) \
             at `(lambda (y) x)`"
        );
        assert_eq!(
            error("(define (f (x int) number) x)"),
            "unknown type `int` at `int`"
        );
        assert_eq!(
            error("(define (f (x number) a) x)"),
            "unknown type `a` at `a`"
        );
        assert_eq!(
            error("(define (f (g (-> number string)) number) 1)"),
            "unknown type `string` at `string`"
        );
        assert_eq!(
            error("(define (f (x number) number) (+ x #t))"),
            "expected number, found boolean at `#t`"
        );
        assert_eq!(
            error("(define (f (x number) number) (f))"),
            "`f` expects 1 argument, found 0 at `(f)`"
        );
        assert_eq!(
            error("(define (f (x boolean) number) (f 1))"),
            "expected boolean, found number at `1`"
        );
    }

    #[test]
    fn a_name_ending_in_a_question_mark_must_return_boolean() {
        check("(define (zero? (n number) boolean) (= n 0))").unwrap();
        check("(define (ready? boolean) #t)").unwrap();
        assert_eq!(
            error("(define (zero? (n number) number) n)"),
            "`zero?` ends in `?`, so it must return boolean, not number at `number`"
        );
        assert_eq!(
            error("(define (tester? (-> number boolean)) (lambda (n) (= n 0)))"),
            "`tester?` ends in `?`, so it must return boolean, \
             not (-> number boolean) at `(-> number boolean)`"
        );
        // The rule is reported before the body is looked at.
        assert_eq!(
            error("(define (odd? (n number) number) (+ n #t))"),
            "`odd?` ends in `?`, so it must return boolean, not number at `number`"
        );
    }

    #[test]
    fn a_boolean_function_does_not_need_a_question_mark() {
        check("(define (is-zero (n number) boolean) (= n 0))").unwrap();
        // A question mark elsewhere in the name means nothing.
        check("(define (what?-count (n number) number) n)").unwrap();
    }

    #[test]
    fn names_cannot_be_defined_twice_or_clash_with_built_ins() {
        assert_eq!(
            error("(define (f number) 1) (define (f number) 2)"),
            "`f` is defined more than once at `f`"
        );
        assert_eq!(
            error("(define (not (x boolean) boolean) x)"),
            "`not` is built in and cannot be redefined at `not`"
        );
    }

    #[test]
    fn redefinition_must_keep_the_type() {
        let mut checker = Checker::new();
        check_with(&mut checker, "(define (f (x number) number) x)").unwrap();
        check_with(&mut checker, "(define (f (x number) number) (+ x 1))").unwrap();
        assert_eq!(
            check_with(&mut checker, "(define (f (x boolean) number) 1)").unwrap_err(),
            "`f` already has type (-> number number); \
             redefining it with a different type is not supported yet at `f`"
        );
        assert_eq!(
            checker.global("f").unwrap().to_string(),
            "(-> number number)"
        );
    }

    #[test]
    fn a_failed_group_defines_nothing() {
        let mut checker = Checker::new();
        let result = check_with(
            &mut checker,
            "(define (good number) 1) (define (bad number) #t)",
        );
        assert!(result.is_err());
        assert!(checker.global("good").is_none());
        assert_eq!(
            check_with(&mut checker, "(good)").unwrap_err(),
            "unknown variable `good` at `good`"
        );
    }

    #[test]
    fn earlier_definitions_stay_in_scope() {
        let mut checker = Checker::new();
        check_with(&mut checker, "(define (one number) 1)").unwrap();
        let items = check_with(&mut checker, "(+ (one) 1)").unwrap();
        assert!(matches!(items.as_slice(), [Item::Expr(e)] if e.ty == Type::Number));
    }

    /// Collects (name, id) for every local introduced or used in `e`.
    fn locals(e: &Expr, out: &mut Vec<(String, u32)>) {
        match &e.kind {
            ExprKind::Local { id, name } => out.push((format!("use {name}"), id.0)),
            ExprKind::If { cond, then, els } => {
                locals(cond, out);
                locals(then, out);
                locals(els, out);
            }
            ExprKind::Let { bindings, body } => {
                for (local, init) in bindings {
                    locals(init, out);
                    out.push((format!("bind {}", local.name), local.id.0));
                }
                locals(body, out);
            }
            ExprKind::Lambda { params, body } => {
                for p in params {
                    out.push((format!("bind {}", p.name), p.id.0));
                }
                locals(body, out);
            }
            ExprKind::Call { callee, args } => {
                locals(callee, out);
                args.iter().for_each(|a| locals(a, out));
            }
            _ => {}
        }
    }

    #[test]
    fn shadowed_variables_get_distinct_ids() {
        let items = check("(let ((x 1)) (+ x (let ((x 2)) x)))").unwrap();
        let [Item::Expr(e)] = items.as_slice() else {
            panic!()
        };
        let mut found = Vec::new();
        locals(e, &mut found);
        let found: Vec<_> = found.iter().map(|(s, id)| (s.as_str(), *id)).collect();
        assert_eq!(
            found,
            [("bind x", 0), ("use x", 0), ("bind x", 1), ("use x", 1)]
        );
    }

    #[test]
    fn parameters_are_numbered_before_body_locals() {
        let items =
            check("(define (f (a number) (b number) number) (let ((c a)) (+ b c)))").unwrap();
        let [Item::Function(f)] = items.as_slice() else {
            panic!()
        };
        let ids: Vec<_> = f.params.iter().map(|p| (p.name.as_str(), p.id.0)).collect();
        assert_eq!(ids, [("a", 0), ("b", 1)]);
        let mut found = Vec::new();
        locals(&f.body, &mut found);
        let found: Vec<_> = found.iter().map(|(s, id)| (s.as_str(), *id)).collect();
        assert_eq!(
            found,
            [("use a", 0), ("bind c", 2), ("use b", 1), ("use c", 2)]
        );
    }

    fn assert_resolved(e: &Expr) {
        assert!(e.ty.is_resolved(), "unresolved type at {:?}", e.kind);
        match &e.kind {
            ExprKind::If { cond, then, els } => {
                assert_resolved(cond);
                assert_resolved(then);
                assert_resolved(els);
            }
            ExprKind::Let { bindings, body } => {
                for (local, init) in bindings {
                    assert!(local.ty.is_resolved());
                    assert_resolved(init);
                }
                assert_resolved(body);
            }
            ExprKind::Lambda { params, body } => {
                assert!(params.iter().all(|p| p.ty.is_resolved()));
                assert_resolved(body);
            }
            ExprKind::Call { callee, args } => {
                assert_resolved(callee);
                args.iter().for_each(|a| assert_resolved(a));
            }
            _ => {}
        }
    }

    #[test]
    fn finished_ir_has_no_unknown_types() {
        let src = "
            (define (compose (f (-> number number)) (g (-> number number)) (-> number number))
              (lambda (x) (f (g x))))
            ((compose (lambda (a) (+ a 1)) (lambda (b) (* b 2))) 5)
            (let ((k (lambda (x y) (if y x 0)))) (k 1 #t))";
        for item in check(src).unwrap() {
            match item {
                Item::Function(f) => assert_resolved(&f.body),
                Item::Expr(e) => assert_resolved(&e),
            }
        }
    }
}
