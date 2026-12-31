//! The `virgo` command.

use std::io::{self, IsTerminal};
use std::process::ExitCode;

use virgo::{repl, Outcome, Session};

const USAGE: &str = "\
Usage:
  virgo             start the REPL
  virgo run FILE    run a program, printing the value of each top-level expression
  virgo emit FILE   print the program as Rust source
  virgo help        show this message
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => start_repl(),
        ["run", path] => run_file(path),
        ["emit", path] => emit_file(path),
        ["help" | "--help" | "-h"] => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn start_repl() -> ExitCode {
    let stdin = io::stdin();
    let interactive = stdin.is_terminal();
    if interactive {
        println!("Virgo {}. Ctrl-D to exit.", env!("CARGO_PKG_VERSION"));
    }
    let mut session = Session::new();
    match repl::run(&mut session, stdin.lock(), io::stdout(), interactive) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: &str) -> Result<String, ExitCode> {
    std::fs::read_to_string(path).map_err(|e| {
        eprintln!("error: cannot read {path}: {e}");
        ExitCode::FAILURE
    })
}

fn emit_file(path: &str) -> ExitCode {
    let src = match read(path) {
        Ok(src) => src,
        Err(code) => return code,
    };
    match virgo::emit_rust(&src) {
        Ok(rust) => {
            print!("{rust}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{path}:{}", e.render(&src));
            ExitCode::FAILURE
        }
    }
}

fn run_file(path: &str) -> ExitCode {
    let src = match read(path) {
        Ok(src) => src,
        Err(code) => return code,
    };
    let mut session = Session::new();
    let result = session.eval(&src, &mut |outcome| {
        if let Outcome::Value { value, .. } = outcome {
            println!("{value}");
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{path}:{}", e.render(&src));
            ExitCode::FAILURE
        }
    }
}
