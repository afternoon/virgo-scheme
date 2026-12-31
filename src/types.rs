//! Types.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    /// A 64-bit signed integer. The name follows the agreed surface syntax;
    /// other numeric types are still to be designed.
    Number,
    Boolean,
    /// A function, written `(-> param ... ret)`.
    Fn {
        params: Vec<Type>,
        ret: Box<Type>,
    },
    /// A type the checker has not worked out yet. These exist only while a
    /// definition is being checked; finished IR never contains one.
    Var(u32),
}

impl Type {
    pub fn function(params: Vec<Type>, ret: Type) -> Type {
        Type::Fn {
            params,
            ret: Box::new(ret),
        }
    }

    /// True when the type contains no [`Type::Var`].
    pub fn is_resolved(&self) -> bool {
        match self {
            Type::Number | Type::Boolean => true,
            Type::Var(_) => false,
            Type::Fn { params, ret } => params.iter().all(Type::is_resolved) && ret.is_resolved(),
        }
    }
}

/// Prints a type as it is written in source. An unknown type prints as `_`.
impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Number => f.write_str("number"),
            Type::Boolean => f.write_str("boolean"),
            Type::Var(_) => f.write_str("_"),
            Type::Fn { params, ret } => {
                f.write_str("(->")?;
                for param in params {
                    write!(f, " {param}")?;
                }
                write!(f, " {ret})")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display() {
        assert_eq!(Type::Number.to_string(), "number");
        assert_eq!(Type::Boolean.to_string(), "boolean");
        assert_eq!(
            Type::function(vec![], Type::Number).to_string(),
            "(-> number)"
        );
        let inner = Type::function(vec![Type::Number], Type::Boolean);
        assert_eq!(
            Type::function(vec![inner, Type::Var(0)], Type::Number).to_string(),
            "(-> (-> number boolean) _ number)"
        );
    }

    #[test]
    fn resolved() {
        assert!(Type::function(vec![Type::Number], Type::Boolean).is_resolved());
        assert!(!Type::function(vec![Type::Var(3)], Type::Boolean).is_resolved());
        assert!(!Type::function(vec![], Type::Var(3)).is_resolved());
    }
}
