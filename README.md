# Virgo

A statically typed, Scheme-like language that compiles to Rust.

```scheme
(define (gcd (a number) (b number) number)
  (if (= b 0)
      a
      (gcd b (remainder a b))))

(gcd 48 18)
```

Types are required on function definitions and inferred inside bodies. Tail
calls are guaranteed. See [VIRGO-DESIGN.md](VIRGO-DESIGN.md) for the design,
what is built so far, and what is still open, and
[LANGUAGE-DECISIONS.md](LANGUAGE-DECISIONS.md) for the numbered list of language
questions and decisions. [examples/sicp](examples/sicp) has programs to read.

## Try it

```sh
cargo run                       # REPL
cargo run -- run prog.virgo     # interpret a program
cargo run -- emit prog.virgo    # print it as Rust source
```

To build a native binary:

```sh
cargo run -- emit prog.virgo > prog.rs
rustc -O prog.rs
./prog
```

A program prints the value of each top-level expression.

## Tests

```sh
cargo test
```

`tests/programs` and `examples` hold programs that are run through both the
interpreter and the Rust emitter; the two must agree. Those tests need `rustc` on the PATH.
