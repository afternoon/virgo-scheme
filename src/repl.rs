//! The read-eval-print loop.

use std::io::{self, BufRead, Write};

use crate::session::{Outcome, Session};

const PROMPT: &str = "virgo> ";
const CONTINUE_PROMPT: &str = "  ...> ";

/// Reads forms from `input` and writes results to `output` until the input
/// ends.
///
/// An expression that is not finished at the end of a line carries on to the
/// next line. Prompts are written only when `interactive` is true, so piped
/// input gives clean output.
pub fn run(
    session: &mut Session,
    input: impl BufRead,
    mut output: impl Write,
    interactive: bool,
) -> io::Result<()> {
    let mut pending = String::new();
    let mut lines = input.lines();

    loop {
        if interactive {
            let prompt = if pending.is_empty() {
                PROMPT
            } else {
                CONTINUE_PROMPT
            };
            write!(output, "{prompt}")?;
            output.flush()?;
        }

        let Some(line) = lines.next() else {
            if interactive {
                writeln!(output)?;
            }
            if !pending.trim().is_empty() {
                // The input ended in the middle of a form. Evaluating it
                // reports what was left open.
                evaluate(session, &pending, &mut output, false)?;
            }
            return Ok(());
        };
        pending.push_str(&line?);
        pending.push('\n');

        if evaluate(session, &pending, &mut output, true)? {
            pending.clear();
        }
    }
}

/// Evaluates `src` and prints what it produced.
///
/// Returns false, printing nothing, when `src` is unfinished and `more_input`
/// says further lines may complete it.
fn evaluate(
    session: &mut Session,
    src: &str,
    output: &mut impl Write,
    more_input: bool,
) -> io::Result<bool> {
    let mut printed: io::Result<()> = Ok(());
    let result = session.eval(src, &mut |outcome| {
        if printed.is_ok() {
            printed = match outcome {
                Outcome::Defined { name, ty } => writeln!(output, "{name} : {ty}"),
                Outcome::Value { value, .. } => writeln!(output, "{value}"),
            };
        }
    });
    printed?;

    match result {
        Ok(()) => Ok(true),
        Err(e) if more_input && e.is_incomplete() => Ok(false),
        Err(e) => {
            writeln!(output, "error: {}", e.render(src))?;
            Ok(true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transcript(input: &str) -> String {
        let mut session = Session::new();
        let mut output = Vec::new();
        run(&mut session, input.as_bytes(), &mut output, false).unwrap();
        String::from_utf8(output).unwrap()
    }

    #[test]
    fn evaluates_each_line() {
        assert_eq!(transcript("(+ 1 2)\n(* 3 4)\n"), "3\n12\n");
    }

    #[test]
    fn definitions_persist_and_are_announced() {
        let out = transcript(
            "(define (double (x number) number) (* x 2))\n\
             (double 21)\n",
        );
        assert_eq!(out, "double : (-> number number)\n42\n");
    }

    #[test]
    fn a_form_can_span_lines() {
        let out = transcript("(+ 1\n\n   2)\n(+ 3 4)\n");
        assert_eq!(out, "3\n7\n");
    }

    #[test]
    fn several_forms_on_one_line() {
        assert_eq!(transcript("1 2 (+ 1 2)\n"), "1\n2\n3\n");
    }

    #[test]
    fn blank_lines_and_comments_print_nothing() {
        assert_eq!(transcript("\n   \n; hello\n5\n"), "5\n");
    }

    #[test]
    fn errors_are_reported_and_the_session_continues() {
        let out = transcript("(+ 1 2))\n(nope)\n7\n");
        assert_eq!(
            out,
            "error: 1:8: unexpected ')'\n\
             error: 1:2: unknown variable `nope`\n\
             7\n"
        );
    }

    #[test]
    fn type_errors_are_reported_and_define_nothing() {
        let out = transcript(
            "(define (f (x number) number) (not x))\n\
             (f 1)\n\
             (+ 1 #t)\n",
        );
        assert_eq!(
            out,
            "error: 1:36: expected boolean, found number\n\
             error: 1:2: unknown variable `f`\n\
             error: 1:6: expected number, found boolean\n"
        );
    }

    #[test]
    fn error_positions_count_from_the_start_of_the_form() {
        let out = transcript("(+ 1\n   nope)\n");
        assert_eq!(out, "error: 2:4: unknown variable `nope`\n");
    }

    #[test]
    fn unfinished_input_at_the_end_is_an_error() {
        assert_eq!(transcript("(+ 1 2"), "error: 1:1: '(' has no closing ')'\n");
    }

    #[test]
    fn prompts_appear_only_when_interactive() {
        let mut session = Session::new();
        let mut output = Vec::new();
        run(&mut session, "(+ 1\n2)\n".as_bytes(), &mut output, true).unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "virgo>   ...> 3\nvirgo> \n"
        );
    }
}
