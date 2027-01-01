# Virgo language decisions

Many open questions about Virgo have the same shape: do it the Rust way, the Scheme way, or some third way? This file lists them, with two or three options each, so that deciding them one by one can show the principles behind the language.

How it works:

- `Q` numbers are open questions, `D` numbers are decisions, `P` numbers are principles.
- Numbers are never reused or renumbered.
- When a question is decided, it moves to "Decided" with a new `D` number that names the `Q` it came from, and the principle it follows or creates is noted.

## Principles

Drafts only. Each is inferred from decisions already made, and none has been agreed. Confirm, reword or drop them.

| # | Principle (draft) | Inferred from |
|---|---|---|
| P1 | Code reads as Scheme. Syntax follows Scheme's shapes and naming, with no borrowed notation. | D1, D3, D4 |
| P2 | Guarantees come from Rust. What the compiler can check, it checks, as Rust would. | D2, D8, D9, D10, D13 |
| P3 | A simpler language is worth more than control over memory. | D5 |
| P4 | Everything is known at compile time. No feature may need the compiler while the program runs. | D6 |
| P5 | Scheme's way of programming must keep working. Recursion is the loop. | D7, D14 |
| P6 | Conventions become rules. Where Scheme relies on a naming convention, Virgo's compiler checks it. | D11, D12 |

## Decided

| # | Decision | Whose way |
|---|---|---|
| D1 | S-expression syntax. A parameter is `(name type)`; the return type is the last element of the signature. | Scheme-shaped |
| D2 | Static types, required on function definitions and inferred inside bodies. | Rust |
| D3 | Function types are a prefix arrow, `(-> a b)`. | Scheme-shaped |
| D4 | Lowercase names for types and constructors. | Scheme |
| D5 | Garbage collected. No ownership, borrowing or lifetimes. | Scheme |
| D6 | No `eval` and no dynamic types. | Rust |
| D7 | Tail calls are guaranteed. | Scheme |
| D8 | Rust-style enums: closed sum types whose variants carry data. | Rust |
| D9 | `match` is exhaustive. | Rust |
| D10 | Traits and generics, in a type system similar to Rust's. Details are open: Q14, Q15. | Rust |
| D11 | A function that mutates its parameters must have a name ending in `!`. The compiler enforces it. Part of Q1; the details are listed there. | Scheme's convention, enforced |
| D12 | A function whose name ends in `?` must return `boolean`. The compiler enforces it. Built. | Scheme's convention, enforced |
| D13 | Immutable by default. A mutable place is marked with a `mut` keyword in its binding, as in `(let ((mut count 0)) ...)`. From Q1, option A. | Rust |
| D14 | A body is a sequence of expressions; the value of the last one is the value of the body. From Q7. Not built yet. | Scheme |

## Open questions

"Now" says what the implementation does today. That is a placeholder, not a decision.

### Q1. Mutation

Mostly decided: see D13 (immutable by default, `mut` in the binding) and D11 (`!` on functions that mutate their parameters). The options not chosen were `mut` in the type slot and explicit cells.

Rust's model is a marker plus ownership rules. Virgo has a GC and shared references (D5), so it keeps the marker but not the guarantee that an unmarked value never changes. Mutability belongs to a place, a variable or a field, not to whoever holds a reference.

Proposed details of D13, not yet confirmed:

```scheme
(define (make-counter (-> number))
  (let ((mut count 0))
    (lambda ()
      (set! count (+ count 1))
      count)))
```

- `(mut name value)` in `let`, `(mut name type)` for a parameter, and the same prefix on enum fields once enums exist.
- `set!` assigns. Using it on a place not marked `mut` is a compile error.
- A `mut` parameter is a local variable, as in Rust: assigning to it does not affect the caller.
- A `mut` variable captured by a closure is shared with it, as in Scheme, so the counter above works. Rust would copy or move it instead.

Still open, what D11 means exactly:

- What counts as mutating a parameter. Given the point above about `mut` parameters, the rule presumably means a change the caller can observe through an argument, such as assigning to a field of a value passed in.
- Whether calling a `!` function on a parameter counts, so that the mark spreads to callers.
- Whether a name ending in `!` must mutate, or merely may.
- Closures that mutate a captured variable have no name to mark. `make-counter` is the example.
- A function-typed parameter that is given a `!` function.

- **Now:** no mutation at all. **Needed for:** SICP chapter 3. **Blocked on:** Q26 (what `set!` returns). Sequencing is settled by D14.

### Q2. Numeric types

- **Rust:** many sized types (`i32`, `i64`, `f64`), with explicit conversion.
- **Scheme:** one `number` covering integers, rationals and floats, converting as needed.
- **Other:** two types, an integer and a float, with explicit conversion.
- **Now:** `number` is `i64`; no floats. **Needed for:** SICP 1.1.7 and most of 1.3.

### Q3. Integer overflow

- **Rust:** an error in debug builds, wraps in release builds.
- **Scheme:** never overflows; integers grow as large as needed.
- **Other:** always a runtime error.
- **Now:** always a runtime error.

### Q4. How many arguments arithmetic takes

- **Rust:** operators take two.
- **Scheme:** any number: `(+ 1 2 3)`, `(- x)`, `(< a b c)`.
- **Other:** two at the function level, with a macro that expands longer forms.
- **Now:** exactly two.

### Q5. Top-level values

- **Rust:** constants only, computed at compile time.
- **Scheme:** any expression, run top to bottom when the program starts.
- **Other:** any expression, computed on first use.
- **Now:** rejected. **Needed for:** `(define dx 0.00001)` in SICP 1.3.4.

### Q6. Conditions

- **Rust:** a condition must be a boolean.
- **Scheme:** anything except `#f` counts as true.
- **Now:** boolean only, including for `and` and `or`.

### Q7. Sequencing

Decided: see D14. A body holds several expressions, as in Scheme.

Details not yet confirmed:

- Which forms have a body: `define`, `lambda` and `let`, as in Scheme.
- Whether there is also a `begin` form, for places that take one expression, such as a branch of `if`.
- The earlier expressions are run for their effects, so their values are dropped. Whether dropping a value other than unit is allowed silently, as in Scheme, or flagged, as Rust does for some types. Tied to Q26.
- The last expression of a body is in tail position.

### Q8. Local definitions

- **Rust:** nested functions that cannot see the enclosing variables; closures for the rest.
- **Scheme:** `define` inside a body, which can see enclosing variables and be recursive.
- **Other:** none; use `let` and a recursive binding form.
- **Now:** none. **Needed for:** SICP's block structure, from 1.1.8 on.

### Q9. Local binding forms

- **Rust:** one `let`, sequential, with shadowing.
- **Scheme:** `let` (parallel), `let*` (sequential), `letrec` (recursive), named `let`.
- **Other:** one sequential `let` plus one recursive form.
- **Now:** parallel `let` only.

### Q10. Loops

- **Rust:** `loop`, `while`, `for` over iterators.
- **Scheme:** recursion, with named `let` and `do` as conveniences.
- **Now:** recursion only.

### Q11. Conditional forms

- **Rust:** `if`/`else if` chains and `match`.
- **Scheme:** `cond`, `case`, `when`, `unless`.
- **Other:** `if` and `match` in the core; `cond` and friends as library macros.
- **Now:** `if` only.

### Q12. Types on lambda parameters

- **Rust:** optional; inferred when left off.
- **Scheme:** never written.
- **Other:** required, as on `define`.
- **Now:** never written; an error if they cannot be inferred.

### Q13. Polymorphic local functions

- **Rust:** a closure has one type. Generic code needs a named generic function.
- **ML:** a `let`-bound function is generalised automatically, so `id` works at every type.
- **Now:** one type per variable.

### Q14. How type variables are written

Lowercase type names (D4) make this harder: `a` could be a type variable or a type named `a`.

- **Rust:** declared before use, as in `fn f<T>(x: T)`.
- **ML/Haskell:** implicit; any unknown lowercase name is a variable.
- **Other:** marked at each use, as in `?a`.
- **Now:** no generics. **Needed for:** `((double (double double)) inc)` in SICP 1.3.4, and all of chapter 2.

### Q15. How generic code is compiled

- **Rust:** a copy per type, with `dyn` when a single copy is wanted.
- **Scheme:** one copy; types are examined while the program runs.
- **Haskell:** one copy, passed a table of operations.
- **Now:** no generics. Emitting Rust generics gets the Rust way for free.

### Q16. Absence and failure

- **Rust:** `option` and `result` enums, `?` to pass errors up, panic for bugs.
- **Scheme:** `#f` for absence; `error`, `raise` and `guard` for failure.
- **Other:** enums as in Rust, plus exceptions for the unexpected.
- **Now:** the only failures are overflow and division by zero, which stop the program.

### Q17. Lists and pairs

- **Rust:** growable arrays; no built-in linked list.
- **Scheme:** `cons` pairs that can hold anything, with lists built from them.
- **ML:** an immutable linked list of one element type, as an ordinary enum.
- **Now:** none. **Needed for:** SICP chapter 2.

### Q18. Records

- **Rust:** `struct` with named fields, and enum variants with named fields.
- **Scheme:** `define-record-type`, which generates a constructor and accessors.
- **Other:** enums only; a record is an enum with one variant.
- **Now:** none.

### Q19. Strings and characters

- **Rust:** UTF-8 text, sliced by byte position; a character is a Unicode scalar value.
- **Scheme:** a mutable sequence of characters, indexed by position.
- **Now:** both parse and are then rejected.

### Q20. Symbols and `quote`

- **Rust:** no symbols; use enums. No quoted data.
- **Scheme:** symbols and quoted lists are everyday data.
- **Other:** `quote` only inside macros, where code is data.
- **Now:** `quote` is reserved. **Needed for:** symbolic differentiation in SICP 2.3.

### Q21. Equality

- **Rust:** one `==`, defined per type through a trait.
- **Scheme:** `eq?`, `eqv?` and `equal?`, plus `=` for numbers.
- **Other:** one structural `=` for every type that can be compared.
- **Now:** `=` on numbers only.

### Q22. Functions with a variable number of arguments

- **Rust:** not allowed; macros cover the need.
- **Scheme:** `(define (f . args))` and `apply`.
- **Now:** not allowed. Tied to Q4.

### Q23. Macros

- **Rust:** `macro_rules!` patterns, and procedural macros that are separate programs.
- **Scheme:** hygienic `syntax-rules`.
- **Other:** hygienic procedural macros written in Virgo and run at compile time.
- **Now:** none. The interpreter exists partly to run these.

### Q24. Continuations and jumping out

- **Rust:** none; `return`, `break` and `?` only.
- **Scheme:** `call/cc` and `dynamic-wind`.
- **Other:** exceptions, or delimited continuations.
- **Now:** none. `call/cc` would force a slower compilation scheme.

### Q25. Modules

- **Rust:** `mod` and `use`, with items private unless marked `pub`.
- **Scheme:** R7RS `define-library` with `import` and `export`.
- **Other:** one file is one module, with an export list.
- **Now:** a program is one file.

### Q26. Effects, output and the unit type

- **Rust:** effects anywhere; a function with no result returns `()`.
- **Scheme:** effects anywhere; such a function returns an unspecified value.
- **Other:** effects tracked in types.
- **Now:** no effects at all. **Needed for:** `display`, timing and random numbers in SICP 1.2.6.

### Q27. Where a program starts

- **Rust:** a `main` function.
- **Scheme:** top-level forms run in order.
- **Now:** the value of each top-level expression is printed. This suits tests and the REPL.

### Q28. Evaluation order of arguments

- **Rust:** left to right, guaranteed.
- **Scheme:** unspecified.
- **Now:** left to right in both back ends.

### Q29. Constructors with no fields, in patterns

Lowercase constructors (D4) make `nothing` in a pattern ambiguous: the constructor, or a new variable that matches anything.

- **Rust:** a constructor in scope wins; lints catch the mistakes.
- **ML/Haskell:** capitalised constructors, which would reverse D4.
- **Other:** parentheses mark a constructor: `(nothing)`.
- **Now:** no `match` yet. **Needed for:** milestone 5.

### Q30. Redefinition in the REPL

- **Rust:** not applicable; redefinition is an error.
- **Scheme:** anything can be redefined at any time, with any type of value.
- **ML:** a new definition shadows the old; earlier code keeps the old one.
- **Now:** allowed only with the same type; earlier code sees the new definition.
