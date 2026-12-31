# Shared test programs

Every `.virgo` file here is run through both back ends by `tests/backends.rs`:
once in the interpreter, and once compiled to Rust and built with `rustc`.
Both must produce exactly the output the file declares.

- `;=> text` is one expected line of output, in order.
- `;!> message` is the runtime error the program must stop with.

A program prints the value of each top-level expression on its own line.
