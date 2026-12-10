use crate::helpers::get_crate_name;
use crate::kind::{kind_marker_tokens, kind_tokens};
use crate::surql;
use proc_macro::TokenStream;
use proc_macro2::TokenTree;
use quote::{format_ident, quote, quote_spanned};
use surrealdb_types::Kind;
use syn::{
    self, Ident, Token,
    parse::{Parse, ParseStream},
};

use super::if_else::Body;

#[derive(Clone, Debug)]
struct FieldTypeParser(Kind);

impl Parse for FieldTypeParser {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let span = input.span();
        let type_string = parse_until_top_level_comma(input)?;
        surql::parse_kind(&type_string, span).map(FieldTypeParser)
    }
}

fn parse_until_top_level_comma(input: ParseStream) -> syn::Result<String> {
    let mut depth = 0;
    let mut type_string = String::new();

    while !input.is_empty() {
        if input.peek(Token![<]) {
            depth += 1;
            type_string.push('<');
            input.parse::<Token![<]>()?;
        } else if input.peek(Token![>]) && depth > 0 {
            depth -= 1;
            type_string.push('>');
            input.parse::<Token![>]>()?;
        } else if depth == 0 && input.peek(Token![,]) {
            break;
        } else {
            let ch = input.parse::<TokenTree>()?;
            type_string.push_str(&ch.to_string());
        }
    }

    Ok(type_string)
}

impl FieldTypeParser {
    fn is_option(&self) -> bool {
        // `option<T>` is `none | T`.
        matches!(&self.0, Kind::Either(variants) if variants.contains(&Kind::None))
    }

    /// The argument type the generated call helper accepts.
    pub(crate) fn to_lib_type(&self) -> proc_macro2::TokenStream {
        let crate_name = get_crate_name();
        if self.is_option() {
            return quote!(::std::option::Option<#crate_name::ValueLike>);
        }
        match &self.0 {
            Kind::Bool => quote!(#crate_name::BoolLike),
            Kind::Datetime => quote!(#crate_name::DatetimeLike),
            Kind::String => quote!(#crate_name::StrandLike),
            Kind::Number | Kind::Int | Kind::Float | Kind::Decimal => {
                quote!(#crate_name::NumberLike)
            }
            Kind::Duration => quote!(#crate_name::DurationLike),
            Kind::Object => quote!(#crate_name::ObjectLike),
            Kind::Record(_) => quote!(#crate_name::RecordIdLike),
            Kind::Array(..) => quote!(#crate_name::ArrayLike),
            Kind::Set(..) => quote!(#crate_name::SetLike),
            Kind::Bytes => quote!(#crate_name::BytesLike),
            Kind::Geometry(_) => quote!(#crate_name::GeometryLike),
            Kind::Table(_) => quote!(#crate_name::TableLike),
            _ => quote!(#crate_name::ValueLike),
        }
    }
}

#[derive(Clone, Debug)]
struct Argument {
    name: Ident,
    type_: FieldTypeParser,
}

impl Parse for Argument {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name: Ident = input.parse()?;
        let _ = input.parse::<Token![:]>()?; // Parsing the colon
        let type_ = input.parse::<FieldTypeParser>()?;

        Ok(Self {
            name,
            type_,
        })
    }
}

struct DefineFunctionStatementParser {
    /// The visibility of `<name>_statement` and `<name>_fn`, written before the name.
    vis: syn::Visibility,
    function_name: Ident,
    args: Vec<Argument>,
    /// `-> kind`, the kind the function returns.
    returns: Option<FieldTypeParser>,
    body: Body,
}

/// The return kind and the body after `->`. The body is the last token, a brace group; the
/// tokens before it are the kind, which may hold braces of its own, such as the object literal
/// in `{ age: int } | string`.
fn parse_kind_and_body(input: ParseStream) -> syn::Result<(FieldTypeParser, Body)> {
    let span = input.span();
    let mut tokens = vec![];
    while !input.is_empty() {
        tokens.push(input.parse::<TokenTree>()?);
    }
    let body = match tokens.pop() {
        Some(TokenTree::Group(group)) if group.delimiter() == proc_macro2::Delimiter::Brace => {
            syn::parse2::<Body>(TokenTree::Group(group).into())?
        }
        _ => {
            return Err(syn::Error::new(
                span,
                "expected a return kind, then the body in braces",
            ));
        }
    };
    if tokens.is_empty() {
        return Err(syn::Error::new(span, "expected a return kind after `->`"));
    }
    let type_string = tokens.iter().map(ToString::to_string).collect::<String>();
    let kind = surql::parse_kind(&type_string, span).map(FieldTypeParser)?;
    Ok((kind, body))
}

impl Parse for DefineFunctionStatementParser {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let vis = input.parse::<syn::Visibility>()?;
        let function_name = input.parse::<Ident>()?;

        let args_content;
        let _ = syn::parenthesized!(args_content in input);
        let parsed_args = args_content.parse_terminated(Argument::parse, Token![,])?;

        let (returns, body) = if input.peek(Token![->]) {
            input.parse::<Token![->]>()?;
            let (kind, body) = parse_kind_and_body(input)?;
            (Some(kind), body)
        } else {
            (None, input.parse::<Body>()?)
        };

        Ok(Self {
            vis,
            function_name,
            args: parsed_args.into_iter().collect::<Vec<_>>(),
            returns,
            body,
        })
    }
}

impl DefineFunctionStatementParser {
    #[expect(clippy::too_many_lines, reason = "the statement, the call function and the call macro are generated together")]
    pub(crate) fn tokenize(&self) -> TokenStream {
        let Self {
            vis,
            function_name,
            args,
            returns,
            body,
        } = self;
        let crate_name = get_crate_name();

        // The declared return kind, on the definition and as the type of the call's result.
        let (returns_set, result_kind) = match returns {
            Some(FieldTypeParser(kind)) => {
                let kind_value = kind_tokens(kind, &crate_name);
                (
                    quote!(.returns(#kind_value)),
                    kind_marker_tokens(kind, &crate_name),
                )
            }
            None => (quote!(), quote!(#crate_name::kinds::Any)),
        };

        // Each argument is a parameter named by the caller: an invalid name, including one using
        // the prefix reserved for bound values, fails compilation at the name.
        let params_checked = args.iter().map(|param| {
            let name = &param.name;
            quote_spanned!(name.span()=>
                const _: () = #crate_name::Param::assert_valid(stringify!(#name));
            )
        });

        let params_rendered = args.iter().map(|param| {
            let name = &param.name;
            quote!(
                let #name = &#crate_name::Param::new(stringify!(#name));
            )
        });

        let args_used = args
            .iter()
            .map(|param| {
                let name = &param.name;
                let type_ = kind_tokens(&param.type_.0, &crate_name);
                quote!(
                    #crate_name::statements::FunctionArgument {
                         name: #crate_name::Param::new(stringify!(#name)),
                         type_: #type_,
                    }
                )
            })
            .collect::<Vec<_>>();

        let function_stmt_name = format_ident!("{function_name}_statement");
        let statement_doc = format!("The `DEFINE FUNCTION fn::{function_name}` statement.");

        let define_function_statement: proc_macro2::TokenStream = quote!(
            #( #params_checked )*

            #[doc = #statement_doc]
            #vis fn #function_stmt_name() -> #crate_name::statements::DefineFunctionStatement{
                #( #params_rendered )*

                #crate_name::statements::define_function(stringify!(#function_name))
                .arguments(::std::vec![#(#args_used),*])
                #returns_set
                .body(#body)
            }
        );

        let function_params = args.iter().map(|param| {
            let name = &param.name;
            let type_ = &param.type_.to_lib_type();
            quote!(
                #name: impl ::std::convert::Into<#type_>
            )
        });

        // Each argument as an `Option`: `None` for an optional argument left out.
        let args_converted = args.iter().map(|param| {
            let name = &param.name;
            let type_ = &param.type_.to_lib_type();
            if param.type_.is_option() {
                quote!(::std::convert::Into::<#type_>::into(#name))
            } else {
                quote!(::std::option::Option::Some(#crate_name::ValueLike::from(
                    ::std::convert::Into::<#type_>::into(#name)
                )))
            }
        });
        let call_args = proc_macro2::Ident::new("call_args", proc_macro2::Span::mixed_site());

        let exported_function_name = format_ident!("{function_name}_fn");
        let call_doc = format!("A call to `fn::{function_name}`.");
        // Declared again inside each arm of the call macro, so the macro works where `_fn` is
        // not in scope; that copy is private to the arm's block.
        let generated_function_def = quote!(
            fn #exported_function_name(#( #function_params ), *)
                -> #crate_name::Function<#result_kind>
            {
                let mut #call_args: ::std::vec::Vec<::std::option::Option<#crate_name::ValueLike>> =
                    ::std::vec![#( #args_converted ),*];
                // Trailing optional arguments left out are not passed; one left out before an
                // argument that is given is passed as `NONE`, keeping the positions.
                while #call_args.pop_if(|arg| arg.is_none()).is_some() {}
                #crate_name::Function::__custom(
                    stringify!(#function_name),
                    #call_args
                        .into_iter()
                        .map(|arg| arg.unwrap_or_else(|| #crate_name::ValueLike::from(#crate_name::NONE)))
                        .collect(),
                )
                .typed::<#result_kind>()
            }
        );

        // One arm per arity, from the last required argument to every argument: the optional
        // arguments after the given ones are left out.
        let required = args
            .iter()
            .rposition(|param| !param.type_.is_option())
            .map_or(0, |index| index + 1);
        let arms = (required..=args.len()).map(|given| {
            let metavars = (0..given)
                .map(|index| format_ident!("__arg{index}"))
                .collect::<Vec<_>>();
            let omitted = (given..args.len())
                .map(|_| quote!(::std::option::Option::None::<#crate_name::ValueLike>));
            quote!(
                (#( $#metavars:expr ),* $(,)?) => {
                    {
                        #generated_function_def
                        #exported_function_name(#( $#metavars, )* #( #omitted ),*)
                    }
                };
            )
        });

        let generated_func_macro = quote!(
                #[macro_use]
                macro_rules! #function_name {
                    #( #arms )*
                }
        );
        quote!(
            #define_function_statement
            #[doc = #call_doc]
            #[allow(dead_code, reason = "the call macro declares its own copy, so this one may go unused")]
            #vis #generated_function_def
            #generated_func_macro
        )
        .into()
    }
}

pub(crate) fn define_function(input: TokenStream) -> TokenStream {
    let function = syn::parse_macro_input!(input as DefineFunctionStatementParser);
    function.tokenize()
}
