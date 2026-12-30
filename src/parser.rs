//! Turns tokens into s-expressions.

use crate::lexer::{Lexer, Token, TokenKind};
use crate::sexpr::{Sexpr, SexprKind};
use crate::span::Span;

pub use crate::error::{ParseError, ParseErrorKind};

/// The deepest nesting the parser accepts. Each `(` and each quote prefix
/// counts as one level. The limit keeps later, recursive compiler passes from
/// overflowing the stack on hostile input.
pub const MAX_DEPTH: usize = 512;

/// Something the parser has opened and not yet finished.
enum Frame {
    /// A list. `open` is the span of its `(`.
    List { open: Span, items: Vec<Sexpr> },
    /// A prefix such as `'`, waiting for the expression it wraps into
    /// `(name expr)`.
    Prefix {
        span: Span,
        name: &'static str,
        text: &'static str,
    },
    /// A `#;`, waiting for the expression it throws away.
    Discard { span: Span },
}

/// Parses every expression in `src`.
///
/// The parser keeps its own stack rather than recursing, so deep nesting
/// gives a [`ParseErrorKind::TooDeep`] error and never a stack overflow.
pub fn parse(src: &str) -> Result<Vec<Sexpr>, ParseError> {
    let mut lexer = Lexer::new(src);
    let mut top_level = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();

    while let Some(Token { kind, span }) = lexer.next_token()? {
        let frame = match kind {
            TokenKind::Atom(atom) => {
                finish(Sexpr::new(atom, span), &mut stack, &mut top_level);
                continue;
            }
            TokenKind::RParen => {
                match stack.pop() {
                    Some(Frame::List { open, items }) => {
                        let list = Sexpr::new(SexprKind::List(items), open.to(span));
                        finish(list, &mut stack, &mut top_level);
                    }
                    Some(Frame::Prefix { text, .. }) => {
                        return Err(ParseError::new(ParseErrorKind::MissingDatum(text), span))
                    }
                    Some(Frame::Discard { .. }) => {
                        return Err(ParseError::new(ParseErrorKind::MissingDatum("#;"), span))
                    }
                    None => {
                        return Err(ParseError::new(ParseErrorKind::UnexpectedCloseParen, span))
                    }
                }
                continue;
            }
            TokenKind::LParen => Frame::List {
                open: span,
                items: Vec::new(),
            },
            TokenKind::Quote => prefix(span, "quote", "'"),
            TokenKind::Quasiquote => prefix(span, "quasiquote", "`"),
            TokenKind::Unquote => prefix(span, "unquote", ","),
            TokenKind::UnquoteSplicing => prefix(span, "unquote-splicing", ",@"),
            TokenKind::DatumComment => Frame::Discard { span },
        };
        if stack.len() >= MAX_DEPTH {
            return Err(ParseError::new(ParseErrorKind::TooDeep, span));
        }
        stack.push(frame);
    }

    // Report the innermost thing left open: it is the closest to the mistake.
    match stack.pop() {
        None => Ok(top_level),
        Some(Frame::List { open, .. }) => Err(ParseError::new(ParseErrorKind::UnclosedList, open)),
        Some(Frame::Prefix { span, text, .. }) => {
            Err(ParseError::new(ParseErrorKind::MissingDatum(text), span))
        }
        Some(Frame::Discard { span }) => {
            Err(ParseError::new(ParseErrorKind::MissingDatum("#;"), span))
        }
    }
}

/// Parses `src` as exactly one expression.
pub fn parse_one(src: &str) -> Result<Sexpr, ParseError> {
    let mut forms = parse(src)?.into_iter();
    match (forms.next(), forms.next()) {
        (Some(form), None) => Ok(form),
        (Some(_), Some(extra)) => Err(ParseError::new(ParseErrorKind::TrailingInput, extra.span)),
        (None, _) => Err(ParseError::new(
            ParseErrorKind::Empty,
            Span::new(src.len(), src.len()),
        )),
    }
}

fn prefix(span: Span, name: &'static str, text: &'static str) -> Frame {
    Frame::Prefix { span, name, text }
}

/// Places a completed expression where it belongs: inside the innermost open
/// list, or at the top level. Any prefixes waiting on it are applied first.
fn finish(mut expr: Sexpr, stack: &mut Vec<Frame>, top_level: &mut Vec<Sexpr>) {
    loop {
        match stack.last_mut() {
            Some(Frame::List { items, .. }) => return items.push(expr),
            None => return top_level.push(expr),
            Some(Frame::Discard { .. }) => {
                stack.pop();
                return;
            }
            Some(Frame::Prefix { span, name, .. }) => {
                let head = Sexpr::new(SexprKind::Symbol((*name).to_string()), *span);
                let whole = span.to(expr.span);
                expr = Sexpr::new(SexprKind::List(vec![head, expr]), whole);
                stack.pop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses `src` and prints each form back out.
    fn printed(src: &str) -> Vec<String> {
        parse(src)
            .unwrap_or_else(|e| panic!("{src:?} failed: {}", e.render(src)))
            .iter()
            .map(Sexpr::to_string)
            .collect()
    }

    fn error(src: &str) -> ParseError {
        parse(src).unwrap_err()
    }

    #[test]
    fn empty_input_has_no_forms() {
        assert_eq!(parse("").unwrap(), vec![]);
        assert_eq!(parse(" ; just a comment\n").unwrap(), vec![]);
    }

    #[test]
    fn atoms_at_top_level() {
        assert_eq!(
            printed("x 42 1.5 \"s\" #\\a #t"),
            ["x", "42", "1.5", "\"s\"", "#\\a", "#t"]
        );
    }

    #[test]
    fn lists() {
        assert_eq!(printed("()"), ["()"]);
        assert_eq!(printed("(+ 1 2)"), ["(+ 1 2)"]);
        assert_eq!(printed("(a (b (c)) () d)"), ["(a (b (c)) () d)"]);
        assert_eq!(printed("(a)(b)"), ["(a)", "(b)"]);
    }

    #[test]
    fn whitespace_and_comments_do_not_matter() {
        let src = "
            ; add two numbers
            (define (add (x number)   ; first
                         (y number)   #| second |#
                         number)
              (+ x y))
        ";
        assert_eq!(
            printed(src),
            ["(define (add (x number) (y number) number) (+ x y))"]
        );
    }

    #[test]
    fn list_span_covers_both_parens() {
        let src = "  (a (b c))  ";
        let form = parse_one(src).unwrap();
        assert_eq!(form.span.text(src), "(a (b c))");
        let inner = &form.as_list().unwrap()[1];
        assert_eq!(inner.span.text(src), "(b c)");
        assert_eq!(inner.as_list().unwrap()[1].span.text(src), "c");
    }

    #[test]
    fn quote_forms_expand_to_lists() {
        assert_eq!(printed("'x"), ["(quote x)"]);
        assert_eq!(printed("'(a b)"), ["(quote (a b))"]);
        assert_eq!(
            printed("`(a ,b ,@c)"),
            ["(quasiquote (a (unquote b) (unquote-splicing c)))"]
        );
        assert_eq!(printed("''x"), ["(quote (quote x))"]);
        assert_eq!(printed("(f 'a 'b)"), ["(f (quote a) (quote b))"]);
        assert_eq!(printed("' x"), ["(quote x)"]);
    }

    #[test]
    fn quote_span_runs_from_prefix_to_end_of_datum() {
        let src = "(f '(a b) c)";
        let form = parse_one(src).unwrap();
        let quoted = &form.as_list().unwrap()[1];
        assert_eq!(quoted.span.text(src), "'(a b)");
        assert_eq!(quoted.as_list().unwrap()[0].span.text(src), "'");
    }

    #[test]
    fn datum_comment_drops_the_next_form() {
        assert_eq!(printed("(a #;b c)"), ["(a c)"]);
        assert_eq!(printed("(a #;(b (c)) d)"), ["(a d)"]);
        assert_eq!(printed("#;(whole form) x"), ["x"]);
        assert_eq!(printed("(a #; #;b c d)"), ["(a d)"]);
        assert_eq!(printed("(a #;'b c)"), ["(a c)"]);
        assert_eq!(printed("'#;a b"), ["(quote b)"]);
        assert_eq!(printed("(a #;b)"), ["(a)"]);
    }

    #[test]
    fn unexpected_close_paren() {
        let e = error("(a))");
        assert_eq!(e.kind, ParseErrorKind::UnexpectedCloseParen);
        assert_eq!(e.span, Span::new(3, 4));
    }

    #[test]
    fn unclosed_list_points_at_the_innermost_open_paren() {
        let e = error("(a (b c)\n  (d (e");
        assert_eq!(e.kind, ParseErrorKind::UnclosedList);
        assert_eq!(e.span, Span::new(14, 15));
        assert_eq!(e.render("(a (b c)\n  (d (e"), "2:6: '(' has no closing ')'");
    }

    #[test]
    fn prefix_with_nothing_after_it() {
        assert_eq!(error("'").kind, ParseErrorKind::MissingDatum("'"));
        assert_eq!(error("(a ')").kind, ParseErrorKind::MissingDatum("'"));
        assert_eq!(error("(a ,@)").kind, ParseErrorKind::MissingDatum(",@"));
        assert_eq!(error("(a #;)").kind, ParseErrorKind::MissingDatum("#;"));
        assert_eq!(error("x #;").kind, ParseErrorKind::MissingDatum("#;"));
    }

    #[test]
    fn lexer_errors_pass_through() {
        assert_eq!(error("(a \"b").kind, ParseErrorKind::UnterminatedString);
        assert_eq!(
            error("(a [b])").kind,
            ParseErrorKind::ReservedDelimiter('[')
        );
    }

    #[test]
    fn nesting_up_to_the_limit_is_accepted() {
        let src = format!("{}{}", "(".repeat(MAX_DEPTH), ")".repeat(MAX_DEPTH));
        assert_eq!(parse(&src).unwrap().len(), 1);
    }

    #[test]
    fn nesting_past_the_limit_is_an_error() {
        let src = format!("{}{}", "(".repeat(MAX_DEPTH + 1), ")".repeat(MAX_DEPTH + 1));
        let e = error(&src);
        assert_eq!(e.kind, ParseErrorKind::TooDeep);
        assert_eq!(e.span, Span::new(MAX_DEPTH, MAX_DEPTH + 1));
    }

    #[test]
    fn very_deep_input_does_not_overflow_the_stack() {
        assert_eq!(error(&"(".repeat(1_000_000)).kind, ParseErrorKind::TooDeep);
        assert_eq!(error(&"'".repeat(1_000_000)).kind, ParseErrorKind::TooDeep);
    }

    #[test]
    fn parse_one_wants_exactly_one_form() {
        assert_eq!(parse_one("(a b)").unwrap().to_string(), "(a b)");

        let e = parse_one("  ; nothing\n").unwrap_err();
        assert_eq!(e.kind, ParseErrorKind::Empty);

        let e = parse_one("a (b)").unwrap_err();
        assert_eq!(e.kind, ParseErrorKind::TrailingInput);
        assert_eq!(e.span, Span::new(2, 5));
    }
}
