# Virgo: design brief

Handoff notes from the design discussion of 30 Dec 2026. Read this before writing code.

## What Virgo is

A statically typed, Scheme-like language that compiles to Rust source, so that rustc/LLVM produces native code for every target Rust supports (ARM, x86, WASM).

It follows the direction of Pre-Scheme and Carp, with Rust/LLVM as the host. It is a new language, not a faster Steel: existing Scheme code that relies on dynamic typing will not run.

## Goals

1. Declarative, expression-oriented style.
2. Code as data: s-expression syntax and a strong macro system, mainly to build DSLs.
3. Native speed close to hand-written Rust: no bytecode dispatch, no runtime type tags.

## Decisions made

| Area | Decision |
|---|---|
| Typing | Static. Type system similar to Rust's: algebraic types, traits, generics. |
| Enums | Rust-style: closed sum types whose variants can carry data. |
| Pattern matching | `match` is exhaustive. A missing case is a compile error. |
| Type inference | Types are required on function definitions. Inference applies inside function bodies only. |
| Memory | Garbage collected. No lifetimes or borrowing in the language. |
| `eval` | Not in the language. |
| Dynamic types | None. |
| Tail calls | Required and guaranteed. |
| REPL | Yes, for development, via an interpreter over the typed IR. |
| Shape | Standalone compiler library. Any proc macro is a thin wrapper around it. |

## Type syntax

Principle (decided): type syntax must read as idiomatic Scheme. Types are plain s-expressions, so macros can handle them as data. No TypeScript-style infix colons.

Function definitions (decided): each parameter is a `(name type)` list, and the last element of the signature list is the return type.

```scheme
(define (add (x number) (y number) number)
  (+ x y))
```

Rules that follow from this:

- Types are required on every function definition. A bare parameter name or a missing return type is a compile error.
- The return type is identified by position: it is always the last element of the signature. This matters because a return type such as `(maybe b)` has the same shape as a parameter.
- A function with no parameters has only the return type: `(define (answer number) 42)`.
- `lambda` and `let` bindings inside a body are inferred.

Function types (decided): a prefix arrow with the return type last, as in `(-> a b)`.

```scheme
(define (apply-twice (f (-> number number)) (x number) number)
  (f (f x)))
```

Naming (decided): lowercase for type names and constructors.

Proposed, not yet discussed:

```scheme
(define-type (maybe a) (just a) nothing)

(define (map-maybe (f (-> a b)) (m (maybe a)) (maybe b))
  (match m
    ((just x) (just (f x)))
    (nothing  nothing)))
```

## Enums and pattern matching

Decided:

- Virgo has Rust-style enums: a type is a closed set of variants, and each variant can carry data. All variants are declared in one place.
- `match` is exhaustive. If any variant is left unhandled, compilation fails and the error names the missing cases.

Proposed details, not yet discussed:

- No null. Absence and failure are ordinary enums, `maybe` and `result`.
- Enums can be generic, as in `(maybe a)`.
- `_` is the wildcard pattern and counts as covering every remaining case.
- Patterns nest, and exhaustiveness is checked through the nesting: `(just (just x))` alone does not cover `(maybe (maybe a))`.
- A match on integers, floats, strings or characters needs a `_` or variable arm, since their values cannot all be listed.
- An arm that can never be reached is a compile error. This also catches a misspelt constructor that has silently become a catch-all variable.
- The emitter lowers Virgo enums to Rust `enum`s and `match` to Rust `match`, so rustc checks the result a second time.

The declaration and pattern syntax is still open; see the `define-type` example above and the open questions.

## Architecture

```
source -> parser -> macro expander -> type checker -> typed IR
                                                        |-> Rust emitter   (production)
                                                        |-> interpreter    (REPL, compile-time macro execution)
```

- The front end is one Rust library shared by both back ends.
- The interpreter is needed anyway: macros more powerful than `syntax-rules` run Virgo code at compile time.
- Run one test suite through both back ends so their semantics do not drift.

## Tail calls

Do not depend on Rust's `become`. As of Dec 2026 the `explicit_tail_calls` feature is unstable and incomplete, needs matching signatures, excludes closures, and has weak WASM support. Re-check its status before relying on this note.

Lower tail calls in the emitter instead:

- Self tail call: a `loop`.
- Mutual recursion among known functions: one function with an `enum` state and `loop { match }`.
- Unknown callee (closure in tail position): trampoline, only where needed.

## Garbage collector

- Static types give the collector every layout, so tracing needs no tags.
- Root finding is the hard part: rustc provides no stack maps.
  - Shadow stack: precise, some overhead, works on WASM.
  - Conservative stack scanning: simple, awkward on WASM.

## REPL

- Redefinition with a changed type: either shadow (old callers keep the old definition, OCaml style) or re-check and reload dependents.
- Calling Rust: only pre-compiled host functions are callable. Generic Rust functions must be pre-registered as concrete instances.

## Open questions

Language questions of the form "Rust's way, Scheme's way, or another?" are tracked with numbers and options in [LANGUAGE-DECISIONS.md](LANGUAGE-DECISIONS.md), alongside the decisions made so far and draft principles. The list below is older and overlaps with it.

- `call/cc`: discussed as something to drop (it forces a CPS transform and slower code). Not yet decided.
- GC root strategy: shadow stack or conservative scanning.
- REPL redefinition policy: shadow or reload.
- Macro system: `syntax-rules` only, or procedural macros as well.
- Enum declaration syntax: the `define-type` form above, or another. Also whether variants can have named fields, as Rust's struct-like variants do. Needed by milestone 5.
- Nullary constructors in `match`: with lowercase names, the pattern `nothing` could be a constructor or a new variable. Options: resolve by scope (a constructor in scope wins, as Rust does), or require parens, `(nothing)`. Needed by milestone 5.
- Generics: how type variables are introduced (implicit, as in `a` and `b` above, or declared). Needed before the type checker grows past the monomorphic core.
- Traits and trait bounds. Not needed for milestones 1 to 6.
- Annotated `lambda`: whether it may use `(name type)` parameters when inference needs help.
- Top-level values. They are left out because their initialisation order is a design question: a function may be called before a value it uses has been set. Options: constants only, as in Rust; strict top-to-bottom order with a use-before-definition check; or lazy initialisation.
- Numeric types. `number` is `i64` for now. Decide whether to have Rust's range of integer and float types, and what `number` then means.
- Overflow. Currently a runtime error. The alternatives are wrapping, or Rust's rule of checking only in debug builds.
- Arithmetic with other than two arguments, such as `(+ 1 2 3)` and `(- x)`.
- Sequencing and effects: `begin`, bodies with several expressions, and output such as `display`.
- Program entry point. Printing every top-level expression suits tests and scripts; a real program may want a `main` function.
- Rust interop: how Virgo declares and calls Rust functions and types.
- Proc-macro front door: whether to offer one at all, given it compiles one invocation at a time and makes cross-module checking awkward.

## Status

Milestones 1 to 4 are implemented. `cargo test` runs everything; the back-end tests need `rustc` on the PATH.

| Stage | Module | What it does |
|---|---|---|
| Parser | `lexer`, `parser`, `sexpr` | Text to s-expressions with source positions. |
| Syntax analysis | `syntax`, `ast` | Recognises the core forms; rewrites `and` and `or` to `if`. |
| Type checker | `check`, `types`, `ir` | Checks signatures, infers types inside bodies, resolves names, produces typed IR. |
| Interpreter | `interp`, `value` | Runs typed IR. Keeps its own stack, so all tail calls are proper. |
| Rust emitter | `emit` | Typed IR to Rust source. Self tail calls become loops. |
| Front door | `session`, `repl`, `main` | `virgo` (REPL), `virgo run FILE`, `virgo emit FILE`. |

`tests/programs/*.virgo` is the shared suite: each program states its expected output and is run through both back ends. `examples/sicp/*.virgo` holds examples from SICP chapters 1.1 to 1.3, which are run the same way.

### The core language as built

- Top level: `(define (name (param type) ... ret) body)` and expressions.
- Expressions: integers, `#t`, `#f`, variables, `if`, `let`, `lambda`, calls, `and`, `or`.
- Types: `number`, `boolean`, `(-> param ... ret)`.
- Built-ins: `+ - * quotient remainder = < > <= >= not`.

### Choices made during implementation

These were not discussed, so change them freely.

Reader:

- Integers are `i64`; floats are `f64`. No rationals, no radix prefixes.
- `[ ] { }` are reserved and rejected, so they stay free for later syntax.
- No dotted pairs and no `#( )` vectors.
- `'`, `` ` ``, `,` and `,@` read as `(quote x)`, `(quasiquote x)`, `(unquote x)` and `(unquote-splicing x)`.
- Comments: `;` to end of line, nested `#| |#`, and `#;` to drop the next expression.
- Paren nesting is limited to 512 levels, and expression depth to 200.

Language:

- `number` means a 64-bit signed integer. Floats, strings and characters parse but are rejected as "not supported yet".
- Arithmetic that overflows is a runtime error, as is division by zero. Both back ends give the same message.
- Built-ins take a fixed number of arguments: `(+ 1 2 3)` is a type error.
- `if` needs a boolean condition and both branches. There is no truthiness.
- `and` and `or` take booleans only. Their last operand is in tail position.
- A body is a single expression. There is no sequencing and no internal `define`.
- `let` is Scheme's parallel `let`. There is no `let*`, `letrec` or named `let`.
- `lambda` parameters take no annotations. Their types come from use, and a parameter whose type cannot be determined is an error.
- No generalisation: a `let`-bound lambda has one type, not a polymorphic one.
- All functions in a file are in scope throughout it, so mutual recursion and use before definition work.
- Top-level values, `(define x 5)`, are rejected. See the open questions.
- Keywords, including ones reserved for later (`match`, `cond`, `begin`, `set!` and others), cannot be used as names.
- Arguments and `let` initialisers are evaluated left to right.

Programs and tools:

- A program prints the value of each top-level expression on its own line. Functions print as `#<procedure>`.
- Source files use the extension `.virgo`.
- In the REPL, a function may be redefined only with the same type. Existing callers then pick up the new definition.

### Known limits

- In emitted Rust, only self tail calls run in constant space. Tail calls between different functions, or through a closure, are ordinary Rust calls. The interpreter has no such limit. The enum state machine and trampoline described under "Tail calls" are not built yet.
- Emitted Rust uses the native stack, so very deep recursion that is not a tail call overflows it. The interpreter reports a "stack overflow" error instead.
- Emitted Rust is not pretty-printed. Pipe it through `rustfmt` to read it.
- Function values are `Rc<dyn Fn>` and every use clones the `Rc`. This is the placeholder for the GC.

## Milestones

The order was proposed, not agreed.

1. Done. Parser and s-expression data model.
2. Done. Interpreter for a tiny core, and a REPL.
3. Done. Type checker; the interpreter runs typed IR.
4. Done. Rust emitter with self-tail-call lowering; shared test suite across both back ends.
5. Enums and `match`, including the exhaustiveness check.
6. GC and heap-allocated values (closures, lists).
7. Macro expander.

Candidates to slot in before or alongside 5: general tail calls in the emitter, and top-level values.
