//! Turns source text into tokens.

use crate::error::{ParseError, ParseErrorKind};
use crate::sexpr::{SexprKind, CHAR_NAMES};
use crate::span::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    LParen,
    RParen,
    /// `'`
    Quote,
    /// `` ` ``
    Quasiquote,
    /// `,`
    Unquote,
    /// `,@`
    UnquoteSplicing,
    /// `#;`, which comments out the next expression.
    DatumComment,
    /// A complete atom. Never `SexprKind::List`.
    Atom(SexprKind),
}

pub struct Lexer<'a> {
    src: &'a str,
    pos: usize,
}

/// Characters that end a symbol, number or `#` token.
fn is_delimiter(c: char) -> bool {
    c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '"' | ';')
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str) -> Self {
        Lexer { src, pos: 0 }
    }

    /// All the tokens in `src`.
    pub fn tokenize(src: &'a str) -> Result<Vec<Token>, ParseError> {
        let mut lexer = Lexer::new(src);
        let mut tokens = Vec::new();
        while let Some(token) = lexer.next_token()? {
            tokens.push(token);
        }
        Ok(tokens)
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn err<T>(&self, kind: ParseErrorKind, start: usize) -> Result<T, ParseError> {
        Err(ParseError::new(kind, Span::new(start, self.pos)))
    }

    /// Skips whitespace, `;` line comments and nested `#| ... |#` comments.
    fn skip_trivia(&mut self) -> Result<(), ParseError> {
        loop {
            let rest = self.rest();
            if rest.starts_with("#|") {
                self.skip_block_comment()?;
            } else if rest.starts_with(';') {
                self.pos += rest.find('\n').unwrap_or(rest.len());
            } else if let Some(c) = rest.chars().next().filter(|c| c.is_whitespace()) {
                self.pos += c.len_utf8();
            } else {
                return Ok(());
            }
        }
    }

    fn skip_block_comment(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let mut depth = 0usize;
        loop {
            let rest = self.rest();
            if rest.starts_with("#|") {
                depth += 1;
                self.pos += 2;
            } else if rest.starts_with("|#") {
                depth -= 1;
                self.pos += 2;
                if depth == 0 {
                    return Ok(());
                }
            } else if self.bump().is_none() {
                return Err(ParseError::new(
                    ParseErrorKind::UnterminatedBlockComment,
                    Span::new(start, start + 2),
                ));
            }
        }
    }

    /// The next token, or `None` at the end of the text.
    pub fn next_token(&mut self) -> Result<Option<Token>, ParseError> {
        self.skip_trivia()?;
        let start = self.pos;
        let Some(c) = self.peek() else {
            return Ok(None);
        };

        let kind = match c {
            '(' => self.single(TokenKind::LParen),
            ')' => self.single(TokenKind::RParen),
            '\'' => self.single(TokenKind::Quote),
            '`' => self.single(TokenKind::Quasiquote),
            ',' => {
                self.bump();
                if self.peek() == Some('@') {
                    self.bump();
                    TokenKind::UnquoteSplicing
                } else {
                    TokenKind::Unquote
                }
            }
            '[' | ']' | '{' | '}' => {
                self.bump();
                return self.err(ParseErrorKind::ReservedDelimiter(c), start);
            }
            '"' => TokenKind::Atom(self.string()?),
            '#' => self.hash()?,
            _ => TokenKind::Atom(self.symbol_or_number()?),
        };
        Ok(Some(Token {
            kind,
            span: Span::new(start, self.pos),
        }))
    }

    fn single(&mut self, kind: TokenKind) -> TokenKind {
        self.bump();
        kind
    }

    /// Consumes characters up to the next delimiter and returns them.
    fn bare_token(&mut self) -> &'a str {
        let rest = self.rest();
        let len = rest.find(is_delimiter).unwrap_or(rest.len());
        self.pos += len;
        &rest[..len]
    }

    fn symbol_or_number(&mut self) -> Result<SexprKind, ParseError> {
        let start = self.pos;
        let text = self.bare_token();
        match classify(text) {
            Ok(kind) => Ok(kind),
            Err(kind) => self.err(kind, start),
        }
    }

    fn hash(&mut self) -> Result<TokenKind, ParseError> {
        let start = self.pos;
        let rest = self.rest();
        if rest.starts_with("#;") {
            self.pos += 2;
            return Ok(TokenKind::DatumComment);
        }
        if rest.starts_with("#\\") {
            self.pos += 2;
            return Ok(TokenKind::Atom(self.char_literal(start)?));
        }
        let text = self.bare_token();
        match text {
            "#t" | "#true" => Ok(TokenKind::Atom(SexprKind::Bool(true))),
            "#f" | "#false" => Ok(TokenKind::Atom(SexprKind::Bool(false))),
            _ => self.err(ParseErrorKind::UnknownHashSyntax(text.to_string()), start),
        }
    }

    /// Reads a character literal. `start` is the position of the `#`, and the
    /// `#\` has already been consumed.
    fn char_literal(&mut self, start: usize) -> Result<SexprKind, ParseError> {
        // The first character is taken as it is, so that `#\(` and `#\;` work.
        let Some(first) = self.bump() else {
            return self.err(ParseErrorKind::InvalidChar("#\\".to_string()), start);
        };
        let tail = self.bare_token();
        if tail.is_empty() {
            return Ok(SexprKind::Char(first));
        }

        let name = &self.src[start + 2..self.pos];
        if let Some((_, c)) = CHAR_NAMES.iter().find(|(n, _)| *n == name) {
            return Ok(SexprKind::Char(*c));
        }
        if first == 'x' {
            let code = u32::from_str_radix(tail, 16).ok().and_then(char::from_u32);
            if let Some(c) = code {
                return Ok(SexprKind::Char(c));
            }
        }
        let text = self.src[start..self.pos].to_string();
        self.err(ParseErrorKind::InvalidChar(text), start)
    }

    fn string(&mut self) -> Result<SexprKind, ParseError> {
        let start = self.pos;
        let unterminated = ParseError::new(
            ParseErrorKind::UnterminatedString,
            Span::new(start, start + 1),
        );
        self.bump(); // the opening quote
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err(unterminated),
                Some('"') => return Ok(SexprKind::Str(out)),
                Some('\\') => {
                    let escape_start = self.pos - 1;
                    match self.bump() {
                        None => return Err(unterminated),
                        Some('n') => out.push('\n'),
                        Some('t') => out.push('\t'),
                        Some('r') => out.push('\r'),
                        Some('0') => out.push('\0'),
                        Some('\\') => out.push('\\'),
                        Some('"') => out.push('"'),
                        Some('x') => out.push(self.hex_escape(escape_start)?),
                        // A backslash at the end of a line continues the
                        // string on the next line, minus its indentation.
                        Some('\n') => self.skip_indentation(),
                        Some('\r') if self.peek() == Some('\n') => {
                            self.bump();
                            self.skip_indentation();
                        }
                        Some(c) => {
                            return self.err(
                                ParseErrorKind::InvalidEscape(format!("\\{c}")),
                                escape_start,
                            )
                        }
                    }
                }
                Some(c) => out.push(c),
            }
        }
    }

    fn skip_indentation(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.bump();
        }
    }

    /// Reads the `41;` of a `\x41;` escape. `start` is the backslash.
    fn hex_escape(&mut self, start: usize) -> Result<char, ParseError> {
        let rest = self.rest();
        let digits_len = rest
            .find(|c: char| !c.is_ascii_hexdigit())
            .unwrap_or(rest.len());
        let digits = &rest[..digits_len];
        let closed = rest[digits_len..].starts_with(';');
        self.pos += digits_len + usize::from(closed);

        let code = u32::from_str_radix(digits, 16)
            .ok()
            .and_then(char::from_u32);
        match code {
            Some(c) if closed => Ok(c),
            _ => {
                let text = self.src[start..self.pos].to_string();
                self.err(ParseErrorKind::InvalidEscape(text), start)
            }
        }
    }
}

/// Decides whether a bare token is a number or a symbol.
fn classify(text: &str) -> Result<SexprKind, ParseErrorKind> {
    match text {
        "." => return Err(ParseErrorKind::DottedPair),
        "+inf.0" => return Ok(SexprKind::Float(f64::INFINITY)),
        "-inf.0" => return Ok(SexprKind::Float(f64::NEG_INFINITY)),
        "+nan.0" | "-nan.0" => return Ok(SexprKind::Float(f64::NAN)),
        _ => {}
    }

    // A token is a number if, after an optional sign, it starts with a digit
    // or with a '.' and then a digit. So `-`, `->`, `...` and `+` are symbols.
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    let mut chars = body.chars();
    let numeric = match chars.next() {
        Some(c) if c.is_ascii_digit() => true,
        Some('.') => chars.next().is_some_and(|c| c.is_ascii_digit()),
        _ => false,
    };
    if !numeric {
        return Ok(SexprKind::Symbol(text.to_string()));
    }

    if body.bytes().all(|b| b.is_ascii_digit()) {
        return text
            .parse::<i64>()
            .map(SexprKind::Int)
            .map_err(|_| ParseErrorKind::IntegerOutOfRange(text.to_string()));
    }

    let float_chars = |c: char| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-');
    match text.parse::<f64>() {
        Ok(x) if x.is_finite() && text.chars().all(float_chars) => Ok(SexprKind::Float(x)),
        _ => Err(ParseErrorKind::InvalidNumber(text.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SexprKind::*;
    use TokenKind::*;

    fn kinds(src: &str) -> Vec<TokenKind> {
        Lexer::tokenize(src)
            .unwrap()
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    fn atom(src: &str) -> SexprKind {
        match kinds(src).as_slice() {
            [Atom(kind)] => kind.clone(),
            other => panic!("expected one atom from {src:?}, got {other:?}"),
        }
    }

    fn error(src: &str) -> ParseError {
        Lexer::tokenize(src).unwrap_err()
    }

    fn sym(s: &str) -> SexprKind {
        Symbol(s.to_string())
    }

    #[test]
    fn empty_input() {
        assert_eq!(kinds(""), vec![]);
        assert_eq!(kinds("  \n\t "), vec![]);
    }

    #[test]
    fn punctuation() {
        assert_eq!(
            kinds("( ) ' ` , ,@ #;"),
            vec![
                LParen,
                RParen,
                Quote,
                Quasiquote,
                Unquote,
                UnquoteSplicing,
                DatumComment
            ]
        );
    }

    #[test]
    fn parens_need_no_spaces() {
        assert_eq!(
            kinds("(f(x))"),
            vec![
                LParen,
                Atom(sym("f")),
                LParen,
                Atom(sym("x")),
                RParen,
                RParen
            ]
        );
    }

    #[test]
    fn spans_are_byte_ranges() {
        let tokens = Lexer::tokenize("(λ 12)").unwrap();
        let spans: Vec<_> = tokens.iter().map(|t| (t.span.start, t.span.end)).collect();
        assert_eq!(spans, vec![(0, 1), (1, 3), (4, 6), (6, 7)]);
    }

    #[test]
    fn integers() {
        assert_eq!(atom("0"), Int(0));
        assert_eq!(atom("42"), Int(42));
        assert_eq!(atom("-7"), Int(-7));
        assert_eq!(atom("+7"), Int(7));
        assert_eq!(atom("007"), Int(7));
        assert_eq!(atom("9223372036854775807"), Int(i64::MAX));
        assert_eq!(atom("-9223372036854775808"), Int(i64::MIN));
    }

    #[test]
    fn integer_out_of_range() {
        let e = error("9223372036854775808");
        assert_eq!(
            e.kind,
            ParseErrorKind::IntegerOutOfRange("9223372036854775808".to_string())
        );
    }

    #[test]
    fn floats() {
        assert_eq!(atom("1.5"), Float(1.5));
        assert_eq!(atom("-0.25"), Float(-0.25));
        assert_eq!(atom(".5"), Float(0.5));
        assert_eq!(atom("-.5"), Float(-0.5));
        assert_eq!(atom("1."), Float(1.0));
        assert_eq!(atom("1e3"), Float(1000.0));
        assert_eq!(atom("2.5E-1"), Float(0.25));
        assert_eq!(atom("+inf.0"), Float(f64::INFINITY));
        assert_eq!(atom("-inf.0"), Float(f64::NEG_INFINITY));
        assert!(matches!(atom("+nan.0"), Float(x) if x.is_nan()));
    }

    #[test]
    fn invalid_numbers() {
        for src in ["1abc", "1/2", "1_000", "1.2.3", "1e", "1e999", "1+", "0x10"] {
            assert_eq!(
                error(src).kind,
                ParseErrorKind::InvalidNumber(src.to_string()),
                "for {src:?}"
            );
        }
    }

    #[test]
    fn symbols() {
        for src in [
            "x",
            "add",
            "map-maybe",
            "->",
            "-",
            "+",
            "...",
            "<=",
            "set!",
            "null?",
            "a.b",
            "-x",
            "+x",
            "inf",
            "nan",
            "infinity",
            "e1",
            "λ",
            "string->number",
            "*",
            "/",
            ".x",
            "a#",
        ] {
            assert_eq!(atom(src), sym(src), "for {src:?}");
        }
    }

    #[test]
    fn lone_dot_is_an_error() {
        assert_eq!(error("(a . b)").kind, ParseErrorKind::DottedPair);
        assert_eq!(error("(a . b)").span, Span::new(3, 4));
    }

    #[test]
    fn booleans() {
        assert_eq!(atom("#t"), Bool(true));
        assert_eq!(atom("#true"), Bool(true));
        assert_eq!(atom("#f"), Bool(false));
        assert_eq!(atom("#false"), Bool(false));
    }

    #[test]
    fn unknown_hash_syntax() {
        assert_eq!(
            error("#foo").kind,
            ParseErrorKind::UnknownHashSyntax("#foo".to_string())
        );
        assert_eq!(
            error("#").kind,
            ParseErrorKind::UnknownHashSyntax("#".to_string())
        );
        // Vectors are not in the language yet.
        assert_eq!(
            error("#(1 2)").kind,
            ParseErrorKind::UnknownHashSyntax("#".to_string())
        );
    }

    #[test]
    fn chars() {
        assert_eq!(atom(r"#\a"), Char('a'));
        assert_eq!(atom(r"#\A"), Char('A'));
        assert_eq!(atom(r"#\x"), Char('x'));
        assert_eq!(atom(r"#\λ"), Char('λ'));
        assert_eq!(atom(r"#\space"), Char(' '));
        assert_eq!(atom(r"#\newline"), Char('\n'));
        assert_eq!(atom(r"#\tab"), Char('\t'));
        assert_eq!(atom(r"#\return"), Char('\r'));
        assert_eq!(atom(r"#\null"), Char('\0'));
        assert_eq!(atom(r"#\x41"), Char('A'));
        assert_eq!(atom(r"#\x3bb"), Char('λ'));
    }

    #[test]
    fn chars_that_are_delimiters() {
        assert_eq!(atom(r"#\("), Char('('));
        assert_eq!(atom(r"#\)"), Char(')'));
        assert_eq!(atom(r"#\;"), Char(';'));
        assert_eq!(atom("#\\\""), Char('"'));
        assert_eq!(kinds(r"(#\a)"), vec![LParen, Atom(Char('a')), RParen]);
        assert_eq!(kinds(r"#\()"), vec![Atom(Char('(')), RParen]);
    }

    #[test]
    fn invalid_chars() {
        assert_eq!(
            error(r"#\spade").kind,
            ParseErrorKind::InvalidChar(r"#\spade".to_string())
        );
        assert_eq!(
            error(r"#\xZZ").kind,
            ParseErrorKind::InvalidChar(r"#\xZZ".to_string())
        );
        // Not a Unicode scalar value.
        assert_eq!(
            error(r"#\xD800").kind,
            ParseErrorKind::InvalidChar(r"#\xD800".to_string())
        );
        assert_eq!(
            error(r"#\").kind,
            ParseErrorKind::InvalidChar(r"#\".to_string())
        );
    }

    #[test]
    fn strings() {
        assert_eq!(atom(r#""""#), Str(String::new()));
        assert_eq!(atom(r#""hello""#), Str("hello".to_string()));
        assert_eq!(atom(r#""a (b) ; c""#), Str("a (b) ; c".to_string()));
        assert_eq!(atom("\"two\nlines\""), Str("two\nlines".to_string()));
        assert_eq!(atom(r#""héllo λ""#), Str("héllo λ".to_string()));
    }

    #[test]
    fn string_escapes() {
        assert_eq!(
            atom(r#""a\nb\tc\rd\0e\\f\"g""#),
            Str("a\nb\tc\rd\0e\\f\"g".to_string())
        );
        assert_eq!(atom(r#""\x41;\x3bb;""#), Str("Aλ".to_string()));
    }

    #[test]
    fn string_line_continuation() {
        assert_eq!(atom("\"one \\\n    two\""), Str("one two".to_string()));
        assert_eq!(atom("\"one \\\r\n\ttwo\""), Str("one two".to_string()));
    }

    #[test]
    fn invalid_string_escapes() {
        let e = error(r#""ab\qcd""#);
        assert_eq!(e.kind, ParseErrorKind::InvalidEscape(r"\q".to_string()));
        assert_eq!(e.span, Span::new(3, 5));

        // Missing the closing ';'.
        assert_eq!(
            error(r#""\x41""#).kind,
            ParseErrorKind::InvalidEscape(r"\x41".to_string())
        );
        // No digits.
        assert_eq!(
            error(r#""\x;""#).kind,
            ParseErrorKind::InvalidEscape(r"\x;".to_string())
        );
        // Not a Unicode scalar value.
        assert_eq!(
            error(r#""\xD800;""#).kind,
            ParseErrorKind::InvalidEscape(r"\xD800;".to_string())
        );
    }

    #[test]
    fn unterminated_string_points_at_the_opening_quote() {
        for src in ["(f \"abc", "(f \"abc\\", "(f \"abc\\\""] {
            let e = error(src);
            assert_eq!(e.kind, ParseErrorKind::UnterminatedString, "for {src:?}");
            assert_eq!(e.span, Span::new(3, 4), "for {src:?}");
        }
    }

    #[test]
    fn line_comments() {
        assert_eq!(kinds("; nothing here"), vec![]);
        assert_eq!(
            kinds("a ; comment (\nb"),
            vec![Atom(sym("a")), Atom(sym("b"))]
        );
        assert_eq!(kinds("a;b"), vec![Atom(sym("a"))]);
    }

    #[test]
    fn block_comments() {
        assert_eq!(
            kinds("a #| b ( \" |# c"),
            vec![Atom(sym("a")), Atom(sym("c"))]
        );
        assert_eq!(
            kinds("a #| one #| two |# still |# b"),
            vec![Atom(sym("a")), Atom(sym("b"))]
        );
        assert_eq!(kinds("#||#"), vec![]);
    }

    #[test]
    fn unterminated_block_comment_points_at_its_start() {
        let e = error("a #| b #| c |#");
        assert_eq!(e.kind, ParseErrorKind::UnterminatedBlockComment);
        assert_eq!(e.span, Span::new(2, 4));
    }

    #[test]
    fn reserved_delimiters() {
        for (src, c) in [("[a]", '['), ("a]", ']'), ("{", '{'), ("x}", '}')] {
            assert_eq!(
                error(src).kind,
                ParseErrorKind::ReservedDelimiter(c),
                "for {src:?}"
            );
        }
    }
}
