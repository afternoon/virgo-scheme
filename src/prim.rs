//! Built-in operations.

use crate::types::Type;
use crate::value::Value;

/// The message for arithmetic that leaves the 64-bit range.
pub const OVERFLOW: &str = "integer overflow";
/// The message for `quotient` or `remainder` by zero.
pub const DIVISION_BY_ZERO: &str = "division by zero";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Prim {
    Add,
    Sub,
    Mul,
    Quotient,
    Remainder,
    Eq,
    Lt,
    Gt,
    Le,
    Ge,
    Not,
}

impl Prim {
    pub const ALL: &'static [Prim] = &[
        Prim::Add,
        Prim::Sub,
        Prim::Mul,
        Prim::Quotient,
        Prim::Remainder,
        Prim::Eq,
        Prim::Lt,
        Prim::Gt,
        Prim::Le,
        Prim::Ge,
        Prim::Not,
    ];

    /// The name this built-in has in Virgo source.
    pub fn name(self) -> &'static str {
        match self {
            Prim::Add => "+",
            Prim::Sub => "-",
            Prim::Mul => "*",
            Prim::Quotient => "quotient",
            Prim::Remainder => "remainder",
            Prim::Eq => "=",
            Prim::Lt => "<",
            Prim::Gt => ">",
            Prim::Le => "<=",
            Prim::Ge => ">=",
            Prim::Not => "not",
        }
    }

    pub fn from_name(name: &str) -> Option<Prim> {
        Prim::ALL.iter().copied().find(|p| p.name() == name)
    }

    /// The type of this built-in. Built-ins take a fixed number of
    /// arguments, so `(+ 1 2 3)` is a type error.
    pub fn ty(self) -> Type {
        use Type::{Boolean, Number};
        match self {
            Prim::Add | Prim::Sub | Prim::Mul | Prim::Quotient | Prim::Remainder => {
                Type::function(vec![Number, Number], Number)
            }
            Prim::Eq | Prim::Lt | Prim::Gt | Prim::Le | Prim::Ge => {
                Type::function(vec![Number, Number], Boolean)
            }
            Prim::Not => Type::function(vec![Boolean], Boolean),
        }
    }

    /// Applies the built-in to arguments of the types [`Prim::ty`] gives.
    /// The error is a message for the user.
    ///
    /// # Panics
    ///
    /// Panics if the arguments do not have those types. The type checker
    /// rules that out for checked programs.
    pub fn apply(self, args: &[Value]) -> Result<Value, &'static str> {
        let value = match (self, args) {
            (Prim::Not, [Value::Bool(b)]) => Value::Bool(!b),
            (_, [Value::Int(a), Value::Int(b)]) => {
                let (a, b) = (*a, *b);
                match self {
                    Prim::Add => Value::Int(a.checked_add(b).ok_or(OVERFLOW)?),
                    Prim::Sub => Value::Int(a.checked_sub(b).ok_or(OVERFLOW)?),
                    Prim::Mul => Value::Int(a.checked_mul(b).ok_or(OVERFLOW)?),
                    Prim::Quotient | Prim::Remainder if b == 0 => return Err(DIVISION_BY_ZERO),
                    // The one quotient that overflows is the most negative
                    // number divided by -1.
                    Prim::Quotient => Value::Int(a.checked_div(b).ok_or(OVERFLOW)?),
                    // The matching remainder is mathematically 0, and
                    // wrapping gives 0.
                    Prim::Remainder => Value::Int(a.wrapping_rem(b)),
                    Prim::Eq => Value::Bool(a == b),
                    Prim::Lt => Value::Bool(a < b),
                    Prim::Gt => Value::Bool(a > b),
                    Prim::Le => Value::Bool(a <= b),
                    Prim::Ge => Value::Bool(a >= b),
                    Prim::Not => unreachable!("`not` takes one boolean"),
                }
            }
            _ => unreachable!("`{}` applied to {args:?}", self.name()),
        };
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(p: Prim, a: i64, b: i64) -> Result<String, &'static str> {
        p.apply(&[Value::Int(a), Value::Int(b)])
            .map(|v| v.to_string())
    }

    #[test]
    fn names_round_trip() {
        for &p in Prim::ALL {
            assert_eq!(Prim::from_name(p.name()), Some(p));
        }
        assert_eq!(Prim::from_name("nope"), None);
    }

    #[test]
    fn arithmetic() {
        assert_eq!(call(Prim::Add, 2, 3).unwrap(), "5");
        assert_eq!(call(Prim::Sub, 2, 3).unwrap(), "-1");
        assert_eq!(call(Prim::Mul, -4, 3).unwrap(), "-12");
        assert_eq!(call(Prim::Quotient, 7, 2).unwrap(), "3");
        assert_eq!(call(Prim::Quotient, -7, 2).unwrap(), "-3");
        assert_eq!(call(Prim::Remainder, 7, 2).unwrap(), "1");
        assert_eq!(call(Prim::Remainder, -7, 2).unwrap(), "-1");
    }

    #[test]
    fn comparisons() {
        assert_eq!(call(Prim::Eq, 2, 2).unwrap(), "#t");
        assert_eq!(call(Prim::Lt, 2, 2).unwrap(), "#f");
        assert_eq!(call(Prim::Le, 2, 2).unwrap(), "#t");
        assert_eq!(call(Prim::Gt, 3, 2).unwrap(), "#t");
        assert_eq!(call(Prim::Ge, 1, 2).unwrap(), "#f");
    }

    #[test]
    fn overflow_is_an_error() {
        assert_eq!(call(Prim::Add, i64::MAX, 1).unwrap_err(), OVERFLOW);
        assert_eq!(call(Prim::Sub, i64::MIN, 1).unwrap_err(), OVERFLOW);
        assert_eq!(call(Prim::Mul, i64::MAX, 2).unwrap_err(), OVERFLOW);
        assert_eq!(call(Prim::Quotient, i64::MIN, -1).unwrap_err(), OVERFLOW);
        assert_eq!(call(Prim::Remainder, i64::MIN, -1).unwrap(), "0");
    }

    #[test]
    fn division_by_zero_is_an_error() {
        assert_eq!(call(Prim::Quotient, 1, 0).unwrap_err(), DIVISION_BY_ZERO);
        assert_eq!(call(Prim::Remainder, 1, 0).unwrap_err(), DIVISION_BY_ZERO);
    }

    #[test]
    fn types() {
        assert_eq!(Prim::Add.ty().to_string(), "(-> number number number)");
        assert_eq!(Prim::Le.ty().to_string(), "(-> number number boolean)");
        assert_eq!(Prim::Not.ty().to_string(), "(-> boolean boolean)");
    }

    #[test]
    fn not() {
        assert_eq!(
            Prim::Not.apply(&[Value::Bool(true)]).unwrap().to_string(),
            "#f"
        );
    }
}
