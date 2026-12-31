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

- `call/cc`: discussed as something to drop (it forces a CPS transform and slower code). Not yet decided.
- GC root strategy: shadow stack or conservative scanning.
- REPL redefinition policy: shadow or reload.
- Macro system: `syntax-rules` only, or procedural macros as well.
- Enum declaration syntax: the `define-type` form above, or another. Also whether variants can have named fields, as Rust's struct-like variants do. Needed by milestone 5.
- Nullary constructors in `match`: with lowercase names, the pattern `nothing` could be a constructor or a new variable. Options: resolve by scope (a constructor in scope wins, as Rust does), or require parens, `(nothing)`. Needed by milestone 5.
- Generics: how type variables are introduced (implicit, as in `a` and `b` above, or declared). Needed before the type checker grows past the monomorphic core.
- Traits and trait bounds. Not needed for milestones 1 to 6.
- Annotated `lambda`: whether it may use `(name type)` parameters when inference needs help.
- Rust interop: how Virgo declares and calls Rust functions and types.
- Proc-macro front door: whether to offer one at all, given it compiles one invocation at a time and makes cross-module checking awkward.

## Status

Milestone 1 (parser and s-expression data model) is implemented in `src/`: `span`, `sexpr`, `lexer`, `parser`, `error`. Run `cargo test`.

Reader choices made during implementation. These were not discussed, so change them freely:

- Integers are `i64`; floats are `f64`. No rationals, no radix prefixes.
- `[ ] { }` are reserved and rejected, so they stay free for later syntax.
- No dotted pairs and no `#( )` vectors.
- `'`, `` ` ``, `,` and `,@` read as `(quote x)`, `(quasiquote x)`, `(unquote x)` and `(unquote-splicing x)`.
- Comments: `;` to end of line, nested `#| |#`, and `#;` to drop the next expression.
- Nesting is limited to 512 levels (`parser::MAX_DEPTH`).

## Suggested first milestones

These were not agreed in the discussion; they are a proposed order.

1. Parser and s-expression data model, with tests.
2. Interpreter for a tiny untyped core (`define`, `lambda`, `if`, `let`, integers) to get a REPL working early.
3. Type checker for that core; interpreter then runs typed IR.
4. Rust emitter for the same core, including self-tail-call lowering. Shared test suite across both back ends.
5. Enums and `match`, including the exhaustiveness check.
6. GC and heap-allocated values (closures, lists).
7. Macro expander.
