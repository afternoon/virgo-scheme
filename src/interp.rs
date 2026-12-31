//! The interpreter. It runs typed [`crate::ir`], so it never sees a program
//! that has not passed the type checker.
//!
//! It keeps its own stack of pending work instead of using Rust's call stack.
//! Two things follow. A call in tail position leaves nothing pending, so it
//! uses no stack at all: tail calls are proper, as the language requires.
//! And deep recursion that is not in tail position fails with an ordinary
//! error, not a crash.

use std::collections::HashMap;
use std::rc::Rc;

use crate::error::RuntimeError;
use crate::ir::{ExprKind, ExprRef, Function, LocalId};
use crate::value::{Closure, Env, Value};

/// How much pending work the interpreter allows before it reports a stack
/// overflow.
pub const DEFAULT_MAX_STACK: usize = 200_000;

pub struct Interpreter {
    globals: HashMap<String, Rc<Function>>,
    max_stack: usize,
}

impl Default for Interpreter {
    fn default() -> Self {
        Interpreter::new()
    }
}

/// Work to come back to once a sub-expression has a value.
enum Frame {
    /// Choose a branch of the `if` at `node`.
    If { node: ExprRef, env: Env },
    /// Bind one more variable of the `let` at `node`. `inner` collects the
    /// new variables; initialisers are evaluated in `outer`.
    Let {
        node: ExprRef,
        index: usize,
        inner: Env,
        outer: Env,
    },
    /// Collect the function and arguments of the call at `node`.
    Call {
        node: ExprRef,
        values: Vec<Value>,
        env: Env,
    },
}

enum State {
    Eval(ExprRef, Env),
    Return(Value),
}

impl Interpreter {
    pub fn new() -> Self {
        Interpreter {
            globals: HashMap::new(),
            max_stack: DEFAULT_MAX_STACK,
        }
    }

    pub fn set_max_stack(&mut self, max_stack: usize) {
        self.max_stack = max_stack;
    }

    /// Adds a top-level function, replacing any earlier one of the same name.
    /// Functions find each other by name when called, so earlier callers see
    /// the replacement.
    pub fn define(&mut self, function: Rc<Function>) {
        self.globals.insert(function.name.clone(), function);
    }

    /// Evaluates a type-checked expression.
    ///
    /// # Panics
    ///
    /// Panics if the expression is not well typed or refers to a function
    /// that was never passed to [`Interpreter::define`]. IR from the type
    /// checker, with its functions defined first, never does either.
    pub fn eval(&self, expr: &ExprRef) -> Result<Value, RuntimeError> {
        let mut stack: Vec<Frame> = Vec::new();
        let mut state = State::Eval(expr.clone(), Env::new());

        loop {
            state = match state {
                State::Eval(expr, env) => {
                    if stack.len() >= self.max_stack {
                        return fail(&expr, "stack overflow");
                    }
                    match &expr.kind {
                        ExprKind::Int(n) => State::Return(Value::Int(*n)),
                        ExprKind::Bool(b) => State::Return(Value::Bool(*b)),
                        ExprKind::Prim(prim) => State::Return(Value::Prim(*prim)),
                        ExprKind::Local { id, name } => {
                            let value = env
                                .lookup(*id)
                                .unwrap_or_else(|| panic!("local `{name}` is not bound"));
                            State::Return(value.clone())
                        }
                        ExprKind::Global(name) => {
                            let function = self
                                .globals
                                .get(name)
                                .unwrap_or_else(|| panic!("function `{name}` is not defined"));
                            State::Return(Value::Function(function.clone()))
                        }
                        ExprKind::Lambda { params, body } => {
                            State::Return(Value::Closure(Rc::new(Closure {
                                params: params.iter().map(|p| p.id).collect(),
                                body: body.clone(),
                                env,
                            })))
                        }
                        ExprKind::If { cond, .. } => {
                            let cond = cond.clone();
                            stack.push(Frame::If {
                                node: expr,
                                env: env.clone(),
                            });
                            State::Eval(cond, env)
                        }
                        ExprKind::Let { bindings, body } => match bindings.first() {
                            None => State::Eval(body.clone(), env),
                            Some((_, init)) => {
                                let init = init.clone();
                                stack.push(Frame::Let {
                                    node: expr,
                                    index: 0,
                                    inner: env.clone(),
                                    outer: env.clone(),
                                });
                                State::Eval(init, env)
                            }
                        },
                        ExprKind::Call { callee, args } => {
                            let callee = callee.clone();
                            let values = Vec::with_capacity(args.len() + 1);
                            stack.push(Frame::Call {
                                node: expr,
                                values,
                                env: env.clone(),
                            });
                            State::Eval(callee, env)
                        }
                    }
                }

                State::Return(value) => match stack.pop() {
                    None => return Ok(value),

                    Some(Frame::If { node, env }) => {
                        let ExprKind::If { then, els, .. } = &node.kind else {
                            unreachable!("an If frame always holds an `if`")
                        };
                        match value {
                            Value::Bool(true) => State::Eval(then.clone(), env),
                            Value::Bool(false) => State::Eval(els.clone(), env),
                            other => panic!("`if` condition evaluated to {other}"),
                        }
                    }

                    Some(Frame::Let {
                        node,
                        index,
                        inner,
                        outer,
                    }) => {
                        let ExprKind::Let { bindings, body } = &node.kind else {
                            unreachable!("a Let frame always holds a `let`")
                        };
                        let inner = inner.bind(bindings[index].0.id, value);
                        match bindings.get(index + 1) {
                            None => State::Eval(body.clone(), inner),
                            Some((_, init)) => {
                                let init = init.clone();
                                stack.push(Frame::Let {
                                    node: node.clone(),
                                    index: index + 1,
                                    inner,
                                    outer: outer.clone(),
                                });
                                State::Eval(init, outer)
                            }
                        }
                    }

                    Some(Frame::Call {
                        node,
                        mut values,
                        env,
                    }) => {
                        let ExprKind::Call { args, .. } = &node.kind else {
                            unreachable!("a Call frame always holds a call")
                        };
                        values.push(value);
                        // values[0] is the function; the rest are arguments.
                        match args.get(values.len() - 1) {
                            Some(next) => {
                                let next = next.clone();
                                stack.push(Frame::Call {
                                    node: node.clone(),
                                    values,
                                    env: env.clone(),
                                });
                                State::Eval(next, env)
                            }
                            // Everything is evaluated. Nothing is pushed for
                            // the call itself, which is what makes a tail
                            // call free.
                            None => apply(&node, &values[0], &values[1..])?,
                        }
                    }
                },
            };
        }
    }
}

fn apply(call: &ExprRef, function: &Value, args: &[Value]) -> Result<State, RuntimeError> {
    match function {
        Value::Prim(prim) => match prim.apply(args) {
            Ok(value) => Ok(State::Return(value)),
            Err(message) => fail(call, message),
        },
        Value::Function(f) => {
            let env = enter(&Env::new(), f.params.iter().map(|p| p.id), args);
            Ok(State::Eval(f.body.clone(), env))
        }
        Value::Closure(c) => {
            let env = enter(&c.env, c.params.iter().copied(), args);
            Ok(State::Eval(c.body.clone(), env))
        }
        other => panic!("cannot call {other}"),
    }
}

/// The environment for a function body: `env` plus the parameters.
fn enter(env: &Env, params: impl Iterator<Item = LocalId>, args: &[Value]) -> Env {
    let mut env = env.clone();
    for (param, arg) in params.zip(args) {
        env = env.bind(param, arg.clone());
    }
    env
}

fn fail<T>(at: &ExprRef, message: impl Into<String>) -> Result<T, RuntimeError> {
    Err(RuntimeError {
        message: message.into(),
        span: at.span,
    })
}
