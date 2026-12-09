use std::ops::{Add, Div, Mul, Sub};

use crate::{
    AddendLike, Field, NumberLike, Operation, Operator, SubtrahendLike, ValueLike,
    statements::LetStatement,
};

macro_rules! impl_arithmetic {
    ($lhs:ty => $($trait:ident :: $method:ident ($operator:ident, $operand:ty)),* $(,)?) => {
        $(
            impl<T: Into<$operand>> $trait<T> for $lhs {
                type Output = Operation;

                fn $method(self, rhs: T) -> Self::Output {
                    let rhs: $operand = rhs.into();
                    Operation::arithmetic(ValueLike::from(self), Operator::$operator, rhs.into())
                }
            }
        )*
    };
}

// A `LET` statement stands for its parameter; an operation on the left is parenthesized so it
// binds before the new operator. Each right operand takes the kinds SurrealDB accepts for the
// operator, as the named methods do.
macro_rules! impl_all_arithmetic {
    ($($lhs:ty),* $(,)?) => {
        $(impl_arithmetic!($lhs =>
            Add::add(Add, AddendLike),
            Sub::sub(Sub, SubtrahendLike),
            Mul::mul(Mul, NumberLike),
            Div::div(Div, NumberLike),
        );)*
    };
}

impl_all_arithmetic!(LetStatement, &LetStatement, Field, &Field, Operation);
