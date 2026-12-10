use quote::{ToTokens, quote};
use syn::{
    Expr, Ident, Result as SynResult, Token,
    parse::{Parse, ParseStream},
};

use super::{helpers::generate_variable_name, if_else::IfElseStatementAst};

#[derive(Debug, Clone)]
pub(crate) struct ReturnStatementParser {
    pub return_token: Token![return],
    pub expr: ReturnExpr,
    // pub _end: Token![;],
    pub generated_ident: Ident,
}

#[derive(Debug, Clone)]
pub(crate) enum ReturnExpr {
    Expr(Expr),
    // Ident(Ident),
    IfElse(IfElseStatementAst),
}

impl ToTokens for ReturnExpr {
    fn to_tokens(&self, tokens: &mut proc_macro2::TokenStream) {
        match self {
            Self::Expr(expr) => expr.to_tokens(tokens),
            Self::IfElse(if_else) => tokens.extend(quote! {
                 #if_else
            }),
        }
    }
}

impl Parse for ReturnExpr {
    fn parse(input: ParseStream) -> SynResult<Self> {
        let lookahead = input.lookahead1();
        if lookahead.peek(Token![if]) {
            Ok(Self::IfElse(input.parse()?))
        } else {
            Ok(Self::Expr(input.parse()?))
        }
    }
}

impl Parse for ReturnStatementParser {
    fn parse(input: ParseStream) -> SynResult<Self> {
        let return_token = input.parse::<Token![return]>()?;
        let expr = input.parse::<ReturnExpr>()?;
        if input.peek(Token![;]) {
            let _end = input.parse::<Token![;]>()?;
        }
        let generated_ident = generate_variable_name();

        Ok(Self {
            return_token,
            expr,
            generated_ident,
        })
    }
}
