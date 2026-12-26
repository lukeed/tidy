//! `ArgumentListLike`: arguments in parentheses, of calls, `new` and tuples.

use super::prelude::*;
use super::syntax_node_extensions::{any_comment_or_directive_between, lambda_body};

pub(crate) fn print<'a>(
  open_paren_token: Token<'a>,
  arguments: SeparatedList<'a, ArgumentSyntax<'a>>,
  close_paren_token: Token<'a>,
  c: &mut Context<'a>,
) {
  // CSharpier prints the parentheses after the arguments; they print the same before them.
  c.check_order();
  if arguments.is_empty()
    && !c.out.tracked()
    && !c.state.next_trivia_needs_line
    && open_paren_token.flags() == 0
    && close_paren_token.flags() == 0
    && open_paren_token.text() == "("
    && close_paren_token.text() == ")"
  {
    return c.text("()");
  }
  c.concat(|c| {
    token::print(open_paren_token, c);
    print_arguments(open_paren_token, arguments, c);
    c.check_order();
    token::print(close_paren_token, c);
  })
}

fn print_arguments<'a>(
  open_paren_token: Token<'a>,
  arguments: SeparatedList<'a, ArgumentSyntax<'a>>,
  c: &mut Context<'a>,
) {
  let single = (arguments.len() == 1).then(|| arguments.get(0));
  if let Some(argument) = single
    && argument.expression().kind() == SyntaxKind::SimpleLambdaExpression
    && !argument.expression().leading_trivia().any_comment()
  {
    let simple_lambda = SimpleLambdaExpressionSyntax(argument.expression());
    let group_id = c.group_for("LambdaArguments");
    let braced = lambda_body(simple_lambda.0).is_some_and(|it| {
      matches!(
        it.kind(),
        SyntaxKind::Block
          | SyntaxKind::ObjectCreationExpression
          | SyntaxKind::AnonymousObjectCreationExpression
      )
    });
    c.concat(|c| {
      c.group_with_id(group_id, |c| {
        c.indent(|c| {
          c.soft_line();
          argument::print_modifiers(argument, c);
          simple_lambda_expression::print_head(simple_lambda, c);
        })
      });
      let body = c.piece(|c| simple_lambda_expression::print_body(simple_lambda, c));
      c.if_break(group_id, |c| c.indent(|c| c.group(|c| c.emit(body))), |c| c.emit(body));
      if braced {
        c.if_break(group_id, Context::soft_line, Context::null);
      } else {
        c.soft_line();
      }
    })
  } else if let Some(argument) = single
    && argument.expression().kind() == SyntaxKind::ParenthesizedLambdaExpression
    && ParenthesizedLambdaExpressionSyntax(argument.expression())
      .parameter_list()
      .parameters()
      .is_empty()
  {
    let lambda = ParenthesizedLambdaExpressionSyntax(argument.expression());
    let group_id = c.group_for("LambdaArguments");
    c.concat(|c| {
      c.group_with_id(group_id, |c| {
        c.indent(|c| {
          c.soft_line();
          argument::print_modifiers(argument, c);
          parenthesized_lambda_expression::print_head(lambda, c);
        })
      });
      c.indent_if_break(group_id, |c| parenthesized_lambda_expression::print_body(lambda, c));
      if lambda.block().is_some() {
        c.if_break(group_id, Context::soft_line, Context::null);
      } else {
        c.soft_line();
      }
    })
  } else if let Some(argument) = single
    && argument.expression().kind() == SyntaxKind::CollectionExpression
    && argument.name_colon().is_none()
  {
    separated_syntax_list::print(arguments, argument::print, Doc::LINE, c)
  } else if arguments.len() > 1
    && let Some(last) = arguments.last()
    && nodes::is_lambda_expression(last.expression().kind())
    && !arguments
      .iter()
      .take(arguments.len() - 1)
      .any(|it| nodes::is_anonymous_function_expression(it.expression().kind()))
    && !open_paren_token.parent().is_some_and(|parent| {
      any_comment_or_directive_between(
        parent,
        open_paren_token.span_start(),
        LambdaExpressionSyntax(last.expression()).arrow_token().span_start(),
      )
    })
  {
    argument_list_with_trailing_lambda::print(
      arguments,
      LambdaExpressionSyntax(last.expression()),
      c,
    )
  } else if !arguments.is_empty() {
    c.concat(|c| {
      c.indent(|c| {
        c.soft_line();
        if let Some(argument) = single
          && !argument.0.tree.has_directives
          && !c.ignores
          && arguments.separator_count() == 0
        {
          c.concat(|c| argument::print(argument, c));
        } else {
          separated_syntax_list::print(arguments, argument::print, Doc::LINE, c);
        }
      });
      c.soft_line();
    })
  } else {
    c.null()
  }
}
