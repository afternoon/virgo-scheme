//! The s-expression data model: what the parser produces and what macros
//! will later consume and build.

use std::fmt;

use crate::span::Span;

/// One s-expression together with where it came from in the source.
#[derive(Debug, Clone, PartialEq)]
pub struct Sexpr {
    pub kind: SexprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SexprKind {
    Symbol(String),
    Int(i64),
    Float(f64),
    Str(String),
    Char(char),
    Bool(bool),
    List(Vec<Sexpr>),
}

impl Sexpr {
    pub fn new(kind: SexprKind, span: Span) -> Self {
        Sexpr { kind, span }
    }

    pub fn as_symbol(&self) -> Option<&str> {
        match &self.kind {
            SexprKind::Symbol(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Sexpr]> {
        match &self.kind {
            SexprKind::List(items) => Some(items),
            _ => None,
        }
    }

    pub fn is_symbol(&self, name: &str) -> bool {
        self.as_symbol() == Some(name)
    }

    /// For a list whose first element is a symbol, that symbol: `define` for
    /// `(define ...)`.
    pub fn head(&self) -> Option<&str> {
        self.as_list()?.first()?.as_symbol()
    }

    /// Structural equality that ignores source positions.
    pub fn same_shape(&self, other: &Sexpr) -> bool {
        use SexprKind::*;
        match (&self.kind, &other.kind) {
            (List(a), List(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same_shape(y))
            }
            // Compare floats by bits so that this stays an equivalence relation.
            (Float(a), Float(b)) => a.to_bits() == b.to_bits(),
            (List(_), _) | (_, List(_)) | (Float(_), _) | (_, Float(_)) => false,
            (a, b) => a == b,
        }
    }
}

/// Named characters, used by both the lexer and the printer.
pub(crate) const CHAR_NAMES: &[(&str, char)] = &[
    ("space", ' '),
    ("newline", '\n'),
    ("tab", '\t'),
    ("return", '\r'),
    ("null", '\0'),
];

/// Prints an s-expression as source text that parses back to the same shape.
///
/// Nesting is unbounded, so this walks the tree with an explicit stack rather
/// than recursion.
impl fmt::Display for Sexpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        enum Step<'a> {
            Expr(&'a Sexpr),
            Text(&'static str),
        }

        let mut stack = vec![Step::Expr(self)];
        while let Some(step) = stack.pop() {
            match step {
                Step::Text(s) => f.write_str(s)?,
                Step::Expr(e) => match &e.kind {
                    SexprKind::List(items) => {
                        f.write_str("(")?;
                        stack.push(Step::Text(")"));
                        for (i, item) in items.iter().enumerate().rev() {
                            stack.push(Step::Expr(item));
                            if i > 0 {
                                stack.push(Step::Text(" "));
                            }
                        }
                    }
                    atom => write_atom(f, atom)?,
                },
            }
        }
        Ok(())
    }
}

fn write_atom(f: &mut fmt::Formatter<'_>, kind: &SexprKind) -> fmt::Result {
    match kind {
        SexprKind::Symbol(s) => f.write_str(s),
        SexprKind::Int(n) => write!(f, "{n}"),
        SexprKind::Float(x) => write_float(f, *x),
        SexprKind::Bool(true) => f.write_str("#t"),
        SexprKind::Bool(false) => f.write_str("#f"),
        SexprKind::Char(c) => write_char(f, *c),
        SexprKind::Str(s) => write_string(f, s),
        SexprKind::List(_) => unreachable!("lists are handled by the caller"),
    }
}

fn write_float(f: &mut fmt::Formatter<'_>, x: f64) -> fmt::Result {
    if x.is_nan() {
        f.write_str("+nan.0")
    } else if x.is_infinite() {
        f.write_str(if x > 0.0 { "+inf.0" } else { "-inf.0" })
    } else {
        // `{:?}` always keeps a decimal point or exponent, so 1.0 does not
        // print as the integer 1.
        write!(f, "{x:?}")
    }
}

fn write_char(f: &mut fmt::Formatter<'_>, c: char) -> fmt::Result {
    if let Some((name, _)) = CHAR_NAMES.iter().find(|(_, ch)| *ch == c) {
        write!(f, "#\\{name}")
    } else if c.is_control() || c.is_whitespace() {
        write!(f, "#\\x{:x}", c as u32)
    } else {
        write!(f, "#\\{c}")
    }
}

fn write_string(f: &mut fmt::Formatter<'_>, s: &str) -> fmt::Result {
    f.write_str("\"")?;
    for c in s.chars() {
        match c {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\t' => f.write_str("\\t")?,
            '\r' => f.write_str("\\r")?,
            '\0' => f.write_str("\\0")?,
            c if c.is_control() => write!(f, "\\x{:x};", c as u32)?,
            c => write!(f, "{c}")?,
        }
    }
    f.write_str("\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(kind: SexprKind) -> Sexpr {
        Sexpr::new(kind, Span::new(0, 0))
    }

    fn sym(s: &str) -> Sexpr {
        at(SexprKind::Symbol(s.to_string()))
    }

    fn list(items: Vec<Sexpr>) -> Sexpr {
        at(SexprKind::List(items))
    }

    #[test]
    fn prints_atoms() {
        assert_eq!(sym("->").to_string(), "->");
        assert_eq!(at(SexprKind::Int(-42)).to_string(), "-42");
        assert_eq!(at(SexprKind::Float(1.0)).to_string(), "1.0");
        assert_eq!(at(SexprKind::Float(-0.5)).to_string(), "-0.5");
        assert_eq!(at(SexprKind::Bool(true)).to_string(), "#t");
        assert_eq!(at(SexprKind::Bool(false)).to_string(), "#f");
    }

    #[test]
    fn prints_chars() {
        assert_eq!(at(SexprKind::Char('a')).to_string(), "#\\a");
        assert_eq!(at(SexprKind::Char(' ')).to_string(), "#\\space");
        assert_eq!(at(SexprKind::Char('\n')).to_string(), "#\\newline");
        assert_eq!(at(SexprKind::Char('\u{7}')).to_string(), "#\\x7");
        assert_eq!(at(SexprKind::Char('(')).to_string(), "#\\(");
    }

    #[test]
    fn prints_strings_with_escapes() {
        let s = at(SexprKind::Str("a \"b\"\n\\ \u{1}".to_string()));
        assert_eq!(s.to_string(), r#""a \"b\"\n\\ \x1;""#);
    }

    #[test]
    fn prints_lists() {
        assert_eq!(list(vec![]).to_string(), "()");
        let e = list(vec![sym("f"), list(vec![sym("g"), sym("x")]), sym("y")]);
        assert_eq!(e.to_string(), "(f (g x) y)");
    }

    #[test]
    fn accessors() {
        let e = list(vec![sym("define"), sym("x")]);
        assert_eq!(e.head(), Some("define"));
        assert_eq!(e.as_list().map(<[Sexpr]>::len), Some(2));
        assert!(e.as_list().unwrap()[1].is_symbol("x"));
        assert_eq!(sym("x").head(), None);
        assert_eq!(list(vec![]).head(), None);
    }

    #[test]
    fn same_shape_ignores_spans() {
        let a = Sexpr::new(SexprKind::Int(1), Span::new(0, 1));
        let b = Sexpr::new(SexprKind::Int(1), Span::new(5, 6));
        assert_ne!(a, b);
        assert!(a.same_shape(&b));
        assert!(!a.same_shape(&at(SexprKind::Int(2))));
        assert!(!a.same_shape(&at(SexprKind::Float(1.0))));
        assert!(!list(vec![a.clone()]).same_shape(&list(vec![a, b])));
    }
}
