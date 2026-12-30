//! Source positions.

use std::fmt;

/// A half-open range of byte offsets into the source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        debug_assert!(start <= end);
        Span { start, end }
    }

    /// The smallest span that covers both `self` and `other`.
    pub fn to(self, other: Span) -> Span {
        Span::new(self.start.min(other.start), self.end.max(other.end))
    }

    /// The source text this span covers.
    pub fn text(self, src: &str) -> &str {
        &src[self.start..self.end]
    }

    /// The line and column where this span starts.
    pub fn line_col(self, src: &str) -> LineCol {
        LineCol::of(src, self.start)
    }
}

/// A 1-based line and column. Columns count characters, not bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineCol {
    pub line: usize,
    pub col: usize,
}

impl LineCol {
    /// The position of byte `offset` in `src`. An offset past the end of the
    /// text gives the position just after the last character.
    pub fn of(src: &str, offset: usize) -> LineCol {
        let offset = offset.min(src.len());
        let before = &src[..offset];
        let line = before.matches('\n').count() + 1;
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        let col = before[line_start..].chars().count() + 1;
        LineCol { line, col }
    }
}

impl fmt::Display for LineCol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.col)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_col_counts_from_one() {
        assert_eq!(LineCol::of("abc", 0), LineCol { line: 1, col: 1 });
        assert_eq!(LineCol::of("abc", 2), LineCol { line: 1, col: 3 });
    }

    #[test]
    fn line_col_after_newlines() {
        let src = "a\nbc\n\nd";
        assert_eq!(LineCol::of(src, 2), LineCol { line: 2, col: 1 });
        assert_eq!(LineCol::of(src, 3), LineCol { line: 2, col: 2 });
        assert_eq!(LineCol::of(src, 6), LineCol { line: 4, col: 1 });
    }

    #[test]
    fn line_col_counts_characters_not_bytes() {
        let src = "λx y";
        // 'λ' is two bytes, so 'x' is at byte 2 but column 2.
        assert_eq!(LineCol::of(src, 2), LineCol { line: 1, col: 2 });
    }

    #[test]
    fn line_col_clamps_past_the_end() {
        assert_eq!(LineCol::of("ab", 99), LineCol { line: 1, col: 3 });
    }

    #[test]
    fn span_join_and_text() {
        let src = "(foo bar)";
        let a = Span::new(1, 4);
        let b = Span::new(5, 8);
        assert_eq!(a.text(src), "foo");
        assert_eq!(a.to(b).text(src), "foo bar");
    }
}
