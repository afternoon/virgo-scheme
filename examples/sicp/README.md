# Examples from SICP

Virgo versions of examples and exercises from chapters 1.1 to 1.3 of
*Structure and Interpretation of Computer Programs* (Abelson and Sussman).
The file names give the section each one follows.

The programs were written for Virgo, not copied from the book. They are also
tests: every `;=>` line is checked against both the interpreter and the
compiled Rust by `cargo test`.

## What had to change

- Every definition has parameter and return types.
- Helpers the book nests inside a procedure are top-level definitions.
- `cond` is written as nested `if`.
- `+`, `-` and `*` take exactly two arguments.
- Inputs are small enough for 64-bit integers.

## Not ported yet

| Example | Waiting for |
|---|---|
| Square roots, fixed points, Newton's method, numeric integration | Floating point |
| `(define dx 0.00001)` and other named constants | Top-level values |
| Fermat test with random trials, timed prime tests | Random numbers, a clock, output |
| `(((double (double double)) inc) 5)` | Generics |
| Everything from chapter 2 on | Lists, enums and `match`, generics, mutation |

The language questions these raise are tracked in
[LANGUAGE-DECISIONS.md](../../LANGUAGE-DECISIONS.md).
