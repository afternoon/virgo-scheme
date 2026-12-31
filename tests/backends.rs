//! Runs every program in `tests/programs` and `examples` through both back
//! ends and checks that each produces the output the program declares.
//!
//! The compiled half needs `rustc` on the PATH.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use virgo::{Outcome, Session};

/// What a program is declared to do.
#[derive(Debug, PartialEq)]
struct Behaviour {
    /// Lines printed, in order.
    output: Vec<String>,
    /// The runtime error the program stops with, if any.
    error: Option<String>,
}

/// Reads the `;=>` and `;!>` expectations out of a program.
fn expected(src: &str) -> Behaviour {
    let mut behaviour = Behaviour {
        output: Vec::new(),
        error: None,
    };
    for line in src.lines() {
        if let Some((_, text)) = line.split_once(";=> ") {
            assert!(
                behaviour.error.is_none(),
                "output is expected after the error"
            );
            behaviour.output.push(text.trim().to_string());
        } else if let Some((_, text)) = line.split_once(";!> ") {
            assert!(behaviour.error.is_none(), "more than one error is expected");
            behaviour.error = Some(text.trim().to_string());
        }
    }
    behaviour
}

fn interpret(src: &str) -> Behaviour {
    let mut output = Vec::new();
    let result = Session::new().eval(src, &mut |outcome| {
        if let Outcome::Value { value, .. } = outcome {
            output.push(value.to_string());
        }
    });
    let error = match result {
        Ok(()) => None,
        Err(virgo::Error::Runtime(e)) => Some(e.message),
        Err(e) => panic!("did not compile: {}", e.render(src)),
    };
    Behaviour { output, error }
}

fn compile_and_run(name: &str, src: &str, dir: &Path) -> Behaviour {
    let rust = virgo::emit_rust(src).unwrap_or_else(|e| panic!("{}", e.render(src)));
    let source_path = dir.join(format!("{name}.rs"));
    let binary_path = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    fs::write(&source_path, &rust).unwrap();

    let build = Command::new("rustc")
        .args(["--edition", "2021", "-C", "debuginfo=0", "-D", "warnings"])
        // File names such as `1.2.5-gcd` are not valid crate names.
        .args(["--crate-name", "program"])
        .arg("-o")
        .arg(&binary_path)
        .arg(&source_path)
        .output()
        .expect("rustc should be on the PATH");
    assert!(
        build.status.success(),
        "rustc rejected the code generated for {name}:\n{}\n--- generated code ---\n{rust}",
        String::from_utf8_lossy(&build.stderr)
    );

    let run = Command::new(&binary_path).output().unwrap();
    let stdout = String::from_utf8(run.stdout).unwrap();
    let stderr = String::from_utf8(run.stderr).unwrap();
    let error = match run.status.code() {
        Some(0) => {
            assert_eq!(stderr, "", "{name} wrote to stderr but succeeded");
            None
        }
        Some(1) => Some(
            stderr
                .trim_end()
                .strip_prefix("error: ")
                .unwrap_or_else(|| panic!("{name}: unexpected stderr {stderr:?}"))
                .to_string(),
        ),
        other => panic!("{name} exited with {other:?}:\n{stderr}"),
    };
    Behaviour {
        output: stdout.lines().map(str::to_string).collect(),
        error,
    }
}

/// Every `.virgo` file under `tests/programs` and `examples`.
fn programs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths = Vec::new();
    collect(&root.join("tests/programs"), &mut paths);
    collect(&root.join("examples"), &mut paths);
    paths.sort();
    assert!(!paths.is_empty(), "no test programs found");
    paths
}

fn collect(dir: &Path, paths: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, paths);
        } else if path.extension().is_some_and(|ext| ext == "virgo") {
            paths.push(path);
        }
    }
}

/// A name for a program that is unique across directories and safe to use
/// as a file name: `examples/sicp/1.2.5-gcd.virgo` is `examples-sicp-1.2.5-gcd`.
fn name_of(path: &Path) -> String {
    let relative = path
        .strip_prefix(env!("CARGO_MANIFEST_DIR"))
        .unwrap()
        .with_extension("");
    let parts: Vec<_> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("-")
}

#[test]
fn every_program_declares_what_it_should_do() {
    for path in programs() {
        let behaviour = expected(&fs::read_to_string(&path).unwrap());
        assert!(
            !behaviour.output.is_empty() || behaviour.error.is_some(),
            "{} has no `;=>` or `;!>` lines",
            path.display()
        );
    }
}

#[test]
fn interpreter_matches_expectations() {
    let mut failures = Vec::new();
    for path in programs() {
        let src = fs::read_to_string(&path).unwrap();
        let (want, got) = (expected(&src), interpret(&src));
        if want != got {
            failures.push(format!(
                "{}:\n  expected {want:?}\n  got      {got:?}",
                name_of(&path)
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn compiled_rust_matches_expectations() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("backends");
    fs::create_dir_all(&dir).unwrap();

    let mut failures = Vec::new();
    for path in programs() {
        let src = fs::read_to_string(&path).unwrap();
        let name = name_of(&path);
        let (want, got) = (expected(&src), compile_and_run(&name, &src, &dir));
        if want != got {
            failures.push(format!("{name}:\n  expected {want:?}\n  got      {got:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn expectations_are_read_from_comments() {
    let behaviour = expected("1 ;=> 1\n(f) ;=>   two words  \n(g) ;!> boom\n; plain comment\n");
    assert_eq!(
        behaviour,
        Behaviour {
            output: vec!["1".to_string(), "two words".to_string()],
            error: Some("boom".to_string()),
        }
    );
}
