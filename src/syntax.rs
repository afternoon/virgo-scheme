//! Syntax analysis: recognises the core forms in parsed s-expressions and
//! builds the [`crate::ast`].
//!
//! `and` and `or` are rewritten into `if` here, so later stages never see
//! them.

use crate::ast::{
    Expr, ExprKind, ExprRef, FnDef, Ident, IfForm, Item, Param, TypeExpr, TypeExprKind,
};
use crate::error::SyntaxError;
use crate::sexpr::{Sexpr, SexprKind};
use crate::span::Span;

/// The deepest an expression tree may be. Later compiler passes recurse over
/// the tree, so this bound keeps them from overflowing the stack.
pub const MAX_EXPR_DEPTH: usize = 200;

/// Words with a fixed meaning. They cannot be used as variable names.
const KEYWORDS: &[&str] = &[
    "define",
    "lambda",
    "if",
    "let",
    "and",
    "or",
    "->",
    "_",
    "else",
    // Reserved for forms that are planned but not built yet.
    "quote",
    "quasiquote",
    "unquote",
    "unquote-splicing",
    "begin",
    "cond",
    "match",
    "define-type",
    "set!",
    "let*",
    "letrec",
];

pub fn is_keyword(name: &str) -> bool {
    KEYWORDS.contains(&name)
}

type Result<T> = std::result::Result<T, SyntaxError>;

fn err<T>(span: Span, message: impl Into<String>) -> Result<T> {
    Err(SyntaxError {
        message: message.into(),
        span,
    })
}

/// Analyses a sequence of top-level forms.
pub fn analyze(forms: &[Sexpr]) -> Result<Vec<Item>> {
    forms.iter().map(item).collect()
}

fn item(form: &Sexpr) -> Result<Item> {
    if form.head() == Some("define") {
        define(form).map(Item::Define)
    } else {
        expr(form, 0).map(Item::Expr)
    }
}

fn define(form: &Sexpr) -> Result<FnDef> {
    let items = form.as_list().expect("caller checked this is a list");
    let Some(signature) = items.get(1) else {
        return err(form.span, "`define` needs a signature and a body");
    };
    let sig = match &signature.kind {
        SexprKind::List(sig) => sig,
        SexprKind::Symbol(_) => {
            return err(
                signature.span,
                "defining a value is not supported yet; only functions can be defined",
            )
        }
        _ => return err(signature.span, "expected a function signature"),
    };

    let Some((name_form, rest)) = sig.split_first() else {
        return err(signature.span, "expected a function name");
    };
    let name = binder(name_form)?;
    let Some((ret_form, param_forms)) = rest.split_last() else {
        return err(
            signature.span,
            format!(
                "`{0}` has no return type: write `({0} ... type)`",
                name.name
            ),
        );
    };

    let params = param_forms.iter().map(param).collect::<Result<Vec<_>>>()?;
    let ret = return_type(ret_form)?;
    no_duplicates(params.iter().map(|p| &p.name), "parameter")?;
    let body = single_body(&items[2..], form.span, 1)?;

    Ok(FnDef {
        name,
        params,
        ret,
        body,
        span: form.span,
    })
}

fn param(form: &Sexpr) -> Result<Param> {
    match &form.kind {
        SexprKind::Symbol(name) => err(
            form.span,
            format!("parameter `{name}` needs a type: write `({name} type)`"),
        ),
        SexprKind::List(parts) if parts.len() == 2 && parts[0].as_symbol().is_some() => Ok(Param {
            name: binder(&parts[0])?,
            ty: type_expr(&parts[1])?,
        }),
        _ => err(form.span, "expected a parameter of the form `(name type)`"),
    }
}

/// The last element of a signature. A `(name type)` pair there almost
/// certainly means the return type was left off, so say that.
fn return_type(form: &Sexpr) -> Result<TypeExpr> {
    if let Some([first, _]) = form.as_list() {
        if first.as_symbol().is_some_and(|s| s != "->") {
            return err(
                form.span,
                format!(
                    "the last element of a signature is the return type, but `{form}` \
                     looks like a parameter; add a return type after it"
                ),
            );
        }
    }
    type_expr(form)
}

fn type_expr(form: &Sexpr) -> Result<TypeExpr> {
    let kind = match &form.kind {
        SexprKind::Symbol(name) if name == "->" => {
            return err(form.span, "`->` must be written as `(-> type ... type)`")
        }
        SexprKind::Symbol(name) => TypeExprKind::Name(name.clone()),
        SexprKind::List(parts) if form.head() == Some("->") => {
            let Some((ret, params)) = parts[1..].split_last() else {
                return err(form.span, "a function type needs a return type");
            };
            TypeExprKind::Fn {
                params: params.iter().map(type_expr).collect::<Result<_>>()?,
                ret: Box::new(type_expr(ret)?),
            }
        }
        _ => return err(form.span, format!("`{form}` is not a type")),
    };
    Ok(TypeExpr {
        kind,
        span: form.span,
    })
}

/// A name being introduced: a function, parameter or `let` variable.
fn binder(form: &Sexpr) -> Result<Ident> {
    match form.as_symbol() {
        Some(name) if is_keyword(name) => err(
            form.span,
            format!("`{name}` is a keyword and cannot be used as a name"),
        ),
        Some(name) => Ok(Ident {
            name: name.to_string(),
            span: form.span,
        }),
        None => err(form.span, "expected a name"),
    }
}

fn no_duplicates<'a>(names: impl Iterator<Item = &'a Ident>, what: &str) -> Result<()> {
    let mut seen: Vec<&str> = Vec::new();
    for ident in names {
        if seen.contains(&ident.name.as_str()) {
            return err(
                ident.span,
                format!("{what} `{}` appears more than once", ident.name),
            );
        }
        seen.push(&ident.name);
    }
    Ok(())
}

fn single_body(forms: &[Sexpr], whole: Span, depth: usize) -> Result<ExprRef> {
    match forms {
        [] => err(whole, "missing body"),
        [body] => expr(body, depth),
        [_, extra, ..] => err(
            extra.span,
            "expected one body expression; sequences of expressions are not supported yet",
        ),
    }
}

fn expr(form: &Sexpr, depth: usize) -> Result<ExprRef> {
    if depth > MAX_EXPR_DEPTH {
        return err(form.span, "expression is nested too deeply");
    }
    let kind = match &form.kind {
        SexprKind::Int(n) => ExprKind::Int(*n),
        SexprKind::Bool(b) => ExprKind::Bool(*b),
        SexprKind::Float(_) => {
            return err(form.span, "floating-point numbers are not supported yet")
        }
        SexprKind::Str(_) => return err(form.span, "strings are not supported yet"),
        SexprKind::Char(_) => return err(form.span, "characters are not supported yet"),
        SexprKind::Symbol(name) if is_keyword(name) => {
            return err(
                form.span,
                format!("`{name}` is a keyword and cannot be used as a variable"),
            )
        }
        SexprKind::Symbol(name) => ExprKind::Var(name.clone()),
        SexprKind::List(items) => return list(form, items, depth),
    };
    Ok(Expr::new(kind, form.span))
}

fn list(form: &Sexpr, items: &[Sexpr], depth: usize) -> Result<ExprRef> {
    let Some((head, args)) = items.split_first() else {
        return err(form.span, "`()` is not an expression");
    };
    match head.as_symbol() {
        Some("if") => if_form(form, args, depth),
        Some("let") => let_form(form, args, depth),
        Some("lambda") => lambda_form(form, args, depth),
        Some("and") => and_or(form, args, depth, true),
        Some("or") => and_or(form, args, depth, false),
        Some("define") => err(form.span, "`define` is only allowed at the top level"),
        Some(name @ ("->" | "_" | "else")) => {
            err(head.span, format!("`{name}` cannot be used here"))
        }
        Some(name) if is_keyword(name) => err(head.span, format!("`{name}` is not supported yet")),
        _ => Ok(Expr::new(
            ExprKind::Call {
                callee: expr(head, depth + 1)?,
                args: args
                    .iter()
                    .map(|arg| expr(arg, depth + 1))
                    .collect::<Result<_>>()?,
            },
            form.span,
        )),
    }
}

fn if_form(form: &Sexpr, args: &[Sexpr], depth: usize) -> Result<ExprRef> {
    let [cond, then, els] = args else {
        return err(
            form.span,
            "`if` needs a condition, a then-branch and an else-branch",
        );
    };
    Ok(Expr::new(
        ExprKind::If {
            cond: expr(cond, depth + 1)?,
            then: expr(then, depth + 1)?,
            els: expr(els, depth + 1)?,
            form: IfForm::If,
        },
        form.span,
    ))
}

fn let_form(form: &Sexpr, args: &[Sexpr], depth: usize) -> Result<ExprRef> {
    let Some((bindings_form, body)) = args.split_first() else {
        return err(form.span, "`let` needs bindings and a body");
    };
    let binding_forms = match &bindings_form.kind {
        SexprKind::List(forms) => forms,
        SexprKind::Symbol(_) => return err(bindings_form.span, "named `let` is not supported yet"),
        _ => return err(bindings_form.span, "expected a list of bindings"),
    };

    let mut bindings = Vec::with_capacity(binding_forms.len());
    for binding in binding_forms {
        let Some([name, init]) = binding.as_list() else {
            return err(
                binding.span,
                "expected a binding of the form `(name value)`",
            );
        };
        bindings.push((binder(name)?, expr(init, depth + 1)?));
    }
    no_duplicates(bindings.iter().map(|(name, _)| name), "variable")?;

    Ok(Expr::new(
        ExprKind::Let {
            bindings,
            body: single_body(body, form.span, depth + 1)?,
        },
        form.span,
    ))
}

fn lambda_form(form: &Sexpr, args: &[Sexpr], depth: usize) -> Result<ExprRef> {
    let Some((params_form, body)) = args.split_first() else {
        return err(form.span, "`lambda` needs a parameter list and a body");
    };
    let Some(param_forms) = params_form.as_list() else {
        return err(params_form.span, "expected a parameter list");
    };

    let mut params = Vec::with_capacity(param_forms.len());
    for param in param_forms {
        if param.as_list().is_some() {
            return err(
                param.span,
                "`lambda` parameters take no types; their types are inferred",
            );
        }
        params.push(binder(param)?);
    }
    no_duplicates(params.iter(), "parameter")?;

    Ok(Expr::new(
        ExprKind::Lambda {
            params,
            body: single_body(body, form.span, depth + 1)?,
        },
        form.span,
    ))
}

/// Rewrites `(and a b c)` to `(if a (if b c #f) #f)` and `(or a b c)` to
/// `(if a #t (if b #t c))`.
///
/// The last operand stays in tail position, as Scheme requires. With no
/// operands, `and` is `#t` and `or` is `#f`. A single operand is wrapped in
/// an `if` whose condition is a constant, so that the type checker still
/// sees it as an operand and insists it is a boolean.
fn and_or(form: &Sexpr, operands: &[Sexpr], depth: usize, is_and: bool) -> Result<ExprRef> {
    let constant = |value| Expr::new(ExprKind::Bool(value), form.span);
    let kind = if is_and { IfForm::And } else { IfForm::Or };
    let join = |cond: ExprRef, rest: ExprRef| {
        let (then, els) = if is_and {
            (rest, constant(false))
        } else {
            (constant(true), rest)
        };
        let form_kind = ExprKind::If {
            cond,
            then,
            els,
            form: kind,
        };
        Expr::new(form_kind, form.span)
    };

    // Operand i sits about i levels down in the rewritten tree.
    let mut operands = operands
        .iter()
        .enumerate()
        .map(|(i, operand)| expr(operand, depth + 1 + i))
        .collect::<Result<Vec<_>>>()?;

    let Some(last) = operands.pop() else {
        return Ok(constant(is_and));
    };
    if operands.is_empty() {
        return Ok(join(constant(is_and), last));
    }
    Ok(operands
        .into_iter()
        .rev()
        .fold(last, |rest, cond| join(cond, rest)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    fn items(src: &str) -> Vec<Item> {
        let forms = parse(src).unwrap();
        analyze(&forms).unwrap_or_else(|e| panic!("{src:?}: {}", e.message))
    }

    fn one_expr(src: &str) -> ExprRef {
        match items(src).as_slice() {
            [Item::Expr(e)] => e.clone(),
            other => panic!("expected one expression, got {other:?}"),
        }
    }

    fn one_define(src: &str) -> FnDef {
        match items(src).as_slice() {
            [Item::Define(d)] => d.clone(),
            other => panic!("expected one define, got {other:?}"),
        }
    }

    /// The error message and the source text it points at.
    fn error(src: &str) -> (String, String) {
        let forms = parse(src).unwrap();
        let e = analyze(&forms).unwrap_err();
        (e.message, e.span.text(src).to_string())
    }

    /// A compact rendering of an expression, for assertions.
    fn show(e: &Expr) -> String {
        match &e.kind {
            ExprKind::Int(n) => n.to_string(),
            ExprKind::Bool(true) => "#t".into(),
            ExprKind::Bool(false) => "#f".into(),
            ExprKind::Var(name) => name.clone(),
            ExprKind::If {
                cond, then, els, ..
            } => {
                format!("(if {} {} {})", show(cond), show(then), show(els))
            }
            ExprKind::Let { bindings, body } => {
                let bs: Vec<_> = bindings
                    .iter()
                    .map(|(n, e)| format!("({} {})", n.name, show(e)))
                    .collect();
                format!("(let ({}) {})", bs.join(" "), show(body))
            }
            ExprKind::Lambda { params, body } => {
                let ps: Vec<_> = params.iter().map(|p| p.name.as_str()).collect();
                format!("(lambda ({}) {})", ps.join(" "), show(body))
            }
            ExprKind::Call { callee, args } => {
                let mut parts = vec![show(callee)];
                parts.extend(args.iter().map(|a| show(a)));
                format!("({})", parts.join(" "))
            }
        }
    }

    #[test]
    fn atoms() {
        assert_eq!(show(&one_expr("42")), "42");
        assert_eq!(show(&one_expr("#t")), "#t");
        assert_eq!(show(&one_expr("x")), "x");
    }

    #[test]
    fn core_forms() {
        for src in [
            "(if a 1 2)",
            "(let ((x 1) (y 2)) (+ x y))",
            "(let () 1)",
            "(lambda (x y) (+ x y))",
            "(lambda () 1)",
            "(f)",
            "(f 1 (g 2) x)",
            "((lambda (x) x) 1)",
        ] {
            assert_eq!(show(&one_expr(src)), src);
        }
    }

    #[test]
    fn function_definition() {
        let d = one_define("(define (add (x number) (y number) number) (+ x y))");
        assert_eq!(d.name.name, "add");
        let params: Vec<_> = d
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name.name, p.ty))
            .collect();
        assert_eq!(params, ["x: number", "y: number"]);
        assert_eq!(d.ret.to_string(), "number");
        assert_eq!(show(&d.body), "(+ x y)");
    }

    #[test]
    fn function_with_no_parameters() {
        let d = one_define("(define (answer number) 42)");
        assert_eq!(d.name.name, "answer");
        assert!(d.params.is_empty());
        assert_eq!(d.ret.to_string(), "number");
    }

    #[test]
    fn function_types_in_signatures() {
        let d = one_define(
            "(define (twice (f (-> number number)) (x number) (-> number)) (lambda () (f (f x))))",
        );
        assert_eq!(d.params[0].ty.to_string(), "(-> number number)");
        assert_eq!(d.ret.to_string(), "(-> number)");

        let d = one_define("(define (k (-> (-> number boolean) number number)) +)");
        assert_eq!(d.ret.to_string(), "(-> (-> number boolean) number number)");
    }

    #[test]
    fn and_becomes_nested_if() {
        assert_eq!(show(&one_expr("(and)")), "#t");
        assert_eq!(show(&one_expr("(and a)")), "(if #t a #f)");
        assert_eq!(show(&one_expr("(and a b)")), "(if a b #f)");
        assert_eq!(show(&one_expr("(and a b c)")), "(if a (if b c #f) #f)");
    }

    #[test]
    fn or_becomes_nested_if() {
        assert_eq!(show(&one_expr("(or)")), "#f");
        assert_eq!(show(&one_expr("(or a)")), "(if #f #t a)");
        assert_eq!(show(&one_expr("(or a b)")), "(if a #t b)");
        assert_eq!(show(&one_expr("(or a b c)")), "(if a #t (if b #t c))");
    }

    #[test]
    fn rewritten_forms_remember_where_they_came_from() {
        let form_of = |src: &str| match &one_expr(src).kind {
            ExprKind::If { form, .. } => *form,
            other => panic!("expected an if, got {other:?}"),
        };
        assert_eq!(form_of("(if a b c)"), IfForm::If);
        assert_eq!(form_of("(and a b)"), IfForm::And);
        assert_eq!(form_of("(or a)"), IfForm::Or);
    }

    #[test]
    fn several_top_level_forms() {
        let all = items("(define (one number) 1) (one) 2");
        assert!(matches!(
            all.as_slice(),
            [Item::Define(_), Item::Expr(_), Item::Expr(_)]
        ));
    }

    #[test]
    fn define_errors() {
        assert_eq!(error("(define)").0, "`define` needs a signature and a body");
        assert_eq!(
            error("(define x 1)"),
            (
                "defining a value is not supported yet; only functions can be defined".into(),
                "x".into()
            )
        );
        assert_eq!(error("(define 5 1)").0, "expected a function signature");
        assert_eq!(error("(define () 1)").0, "expected a function name");
        assert_eq!(error("(define ((f) number) 1)").0, "expected a name");
        assert_eq!(
            error("(define (f) 1)"),
            (
                "`f` has no return type: write `(f ... type)`".into(),
                "(f)".into()
            )
        );
        assert_eq!(error("(define (f number))").0, "missing body");
        assert_eq!(
            error("(define (f number) 1 2)"),
            (
                "expected one body expression; sequences of expressions are not supported yet"
                    .into(),
                "2".into()
            )
        );
    }

    #[test]
    fn parameter_errors() {
        assert_eq!(
            error("(define (f x number) x)"),
            (
                "parameter `x` needs a type: write `(x type)`".into(),
                "x".into()
            )
        );
        assert_eq!(
            error("(define (f (x number number) number) x)").0,
            "expected a parameter of the form `(name type)`"
        );
        assert_eq!(
            error("(define (f (x) number) x)").0,
            "expected a parameter of the form `(name type)`"
        );
        assert_eq!(
            error("(define (f (x number) (x number) number) x)"),
            ("parameter `x` appears more than once".into(), "x".into())
        );
    }

    #[test]
    fn missing_return_type_is_explained() {
        let (message, at) = error("(define (add (x number) (y number)) (+ x y))");
        assert_eq!(
            message,
            "the last element of a signature is the return type, but `(y number)` \
             looks like a parameter; add a return type after it"
        );
        assert_eq!(at, "(y number)");
    }

    #[test]
    fn type_errors_in_syntax() {
        assert_eq!(
            error("(define (f (x 5) number) x)"),
            ("`5` is not a type".into(), "5".into())
        );
        assert_eq!(
            error("(define (f (x (->)) number) x)").0,
            "a function type needs a return type"
        );
        assert_eq!(
            error("(define (f (x ->) number) x)").0,
            "`->` must be written as `(-> type ... type)`"
        );
        assert_eq!(
            error("(define (f (x (list number)) number) x)").0,
            "`(list number)` is not a type"
        );
    }

    #[test]
    fn keywords_cannot_be_names_or_variables() {
        assert_eq!(
            error("(define (if number) 1)").0,
            "`if` is a keyword and cannot be used as a name"
        );
        assert_eq!(
            error("(define (f (let number) number) 1)").0,
            "`let` is a keyword and cannot be used as a name"
        );
        assert_eq!(
            error("(lambda (define) 1)").0,
            "`define` is a keyword and cannot be used as a name"
        );
        assert_eq!(
            error("(let ((lambda 1)) 2)").0,
            "`lambda` is a keyword and cannot be used as a name"
        );
        assert_eq!(
            error("(f if)"),
            (
                "`if` is a keyword and cannot be used as a variable".into(),
                "if".into()
            )
        );
    }

    #[test]
    fn if_needs_three_parts() {
        let message = "`if` needs a condition, a then-branch and an else-branch";
        assert_eq!(error("(if)").0, message);
        assert_eq!(error("(if a 1)").0, message);
        assert_eq!(error("(if a 1 2 3)").0, message);
    }

    #[test]
    fn let_errors() {
        assert_eq!(error("(let)").0, "`let` needs bindings and a body");
        assert_eq!(
            error("(let loop ((i 0)) i)").0,
            "named `let` is not supported yet"
        );
        assert_eq!(error("(let 5 1)").0, "expected a list of bindings");
        assert_eq!(
            error("(let (x) 1)").0,
            "expected a binding of the form `(name value)`"
        );
        assert_eq!(
            error("(let ((x 1 2)) 1)").0,
            "expected a binding of the form `(name value)`"
        );
        assert_eq!(error("(let ((5 1)) 1)").0, "expected a name");
        assert_eq!(
            error("(let ((x 1) (x 2)) x)").0,
            "variable `x` appears more than once"
        );
        assert_eq!(error("(let ((x 1)))").0, "missing body");
    }

    #[test]
    fn lambda_errors() {
        assert_eq!(
            error("(lambda)").0,
            "`lambda` needs a parameter list and a body"
        );
        assert_eq!(error("(lambda args 1)").0, "expected a parameter list");
        assert_eq!(
            error("(lambda ((x number)) x)"),
            (
                "`lambda` parameters take no types; their types are inferred".into(),
                "(x number)".into()
            )
        );
        assert_eq!(
            error("(lambda (x x) x)").0,
            "parameter `x` appears more than once"
        );
        assert_eq!(error("(lambda (x))").0, "missing body");
    }

    #[test]
    fn unsupported_things_say_so() {
        assert_eq!(
            error("1.5").0,
            "floating-point numbers are not supported yet"
        );
        assert_eq!(error("\"hi\"").0, "strings are not supported yet");
        assert_eq!(error("#\\a").0, "characters are not supported yet");
        assert_eq!(error("()").0, "`()` is not an expression");
        assert_eq!(error("'x").0, "`quote` is not supported yet");
        assert_eq!(error("(begin 1 2)").0, "`begin` is not supported yet");
        assert_eq!(error("(match x)").0, "`match` is not supported yet");
        assert_eq!(error("(else 1)").0, "`else` cannot be used here");
    }

    #[test]
    fn define_must_be_at_top_level() {
        assert_eq!(
            error("(let ((x 1)) (define (f number) 1))").0,
            "`define` is only allowed at the top level"
        );
        assert_eq!(
            error("(define (f number) (define (g number) 1))").0,
            "`define` is only allowed at the top level"
        );
    }

    #[test]
    fn nesting_at_the_limit_is_accepted() {
        // A body is at depth 1 and each call adds one level.
        let depth = MAX_EXPR_DEPTH;
        let src = format!("{}x{}", "(f ".repeat(depth), ")".repeat(depth));
        items(&src);
    }

    #[test]
    fn nesting_past_the_limit_is_an_error() {
        let depth = MAX_EXPR_DEPTH + 1;
        let src = format!("{}x{}", "(f ".repeat(depth), ")".repeat(depth));
        assert_eq!(error(&src).0, "expression is nested too deeply");
    }

    #[test]
    fn long_and_chains_count_towards_the_depth_limit() {
        let ok = format!("(and {})", "x ".repeat(MAX_EXPR_DEPTH));
        items(&ok);
        let too_long = format!("(and {})", "x ".repeat(MAX_EXPR_DEPTH + 1));
        assert_eq!(error(&too_long).0, "expression is nested too deeply");
    }
}
