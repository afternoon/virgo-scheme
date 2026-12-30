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
| Memory | Garbage collected. No lifetimes or borrowing in the language. |
| `eval` | Not in the language. |
| Dynamic types | None. |
| Tail calls | Required and guaranteed. |
| REPL | Yes, for development, via an interpreter over the typed IR. |
| Shape | Standalone compiler library. Any proc macro is a thin wrapper around it. |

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
- Type inference: how much, and whether annotations are required at function boundaries.
- Rust interop: how Virgo declares and calls Rust functions and types.
- Proc-macro front door: whether to offer one at all, given it compiles one invocation at a time and makes cross-module checking awkward.

## Suggested first milestones

These were not agreed in the discussion; they are a proposed order.

1. Parser and s-expression data model, with tests.
2. Interpreter for a tiny untyped core (`define`, `lambda`, `if`, `let`, integers) to get a REPL working early.
3. Type checker for that core; interpreter then runs typed IR.
4. Rust emitter for the same core, including self-tail-call lowering. Shared test suite across both back ends.
5. Algebraic data types and pattern matching.
6. GC and heap-allocated values (closures, lists).
7. Macro expander.
