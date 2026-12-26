//! `ArgumentListWithTrailingLambda`: arguments that end with a lambda, which can stay on the line of the call.

use super::prelude::*;
use super::syntax_node_extensions::lambda_body;

pub(crate) fn print<'a>(
  arguments: SeparatedList<'a, ArgumentSyntax<'a>>,
  last_lambda: LambdaExpressionSyntax<'a>,
  c: &mut Context<'a>,
) {
  // Share the body across layouts. Printing it once per layout doubles the work at each
  // nesting level. The heads stay separate because ForceFlat rewrites their lines.
  let body_node = lambda_body(last_lambda.0);
  let expression = body_node
    .filter(|body| body.kind() != SyntaxKind::Block)
    .map(|body| c.piece(|c| node::print(body, c)));
  let emit_expression = |c: &mut Context<'a>| c.emit(expression.unwrap_or(Doc::Null));
  let (body_is_braced, lambda_head, lambda_body, printed) = match last_lambda.kind() {
    SyntaxKind::SimpleLambdaExpression => {
      let lambda = SimpleLambdaExpressionSyntax(last_lambda.0);
      let braced = body_node.is_some_and(|it| {
        matches!(
          it.kind(),
          SyntaxKind::Block
            | SyntaxKind::ObjectCreationExpression
            | SyntaxKind::AnonymousObjectCreationExpression
        )
      });
      let body = c.piece(|c| simple_lambda_expression::print_body_with(lambda, emit_expression, c));
      let printed = c.piece(|c| {
        c.group(|c| {
          simple_lambda_expression::print_head(lambda, c);
          c.emit(body);
        })
      });
      let head = c.flat_piece(|c| simple_lambda_expression::print_head(lambda, c));
      (braced, head, body, printed)
    }
    SyntaxKind::ParenthesizedLambdaExpression => {
      let lambda = ParenthesizedLambdaExpressionSyntax(last_lambda.0);
      let body =
        c.piece(|c| parenthesized_lambda_expression::print_body_with(lambda, emit_expression, c));
      let printed = c.piece(|c| {
        c.concat(|c| {
          parenthesized_lambda_expression::print_head(lambda, c);
          c.emit(body);
        })
      });
      let head = c.flat_piece(|c| parenthesized_lambda_expression::print_head(lambda, c));
      let wrap = if let Some(expr) = expression {
        c.piece(|c| {
          c.indent(|c| {
            c.line();
            c.emit(expr);
          })
        })
      } else {
        body
      };
      (lambda.block().is_some(), head, wrap, printed)
    }
    _ => unreachable!(),
  };

  let chop = c.piece(|c| {
    c.concat(|c| {
      c.indent(|c| {
        c.soft_line();
        separated_syntax_list::print(
          arguments,
          |arg, c| {
            if arg.expression() == last_lambda.0 {
              c.concat(|c| {
                argument::print_modifiers(arg, c);
                c.emit(printed);
              });
            } else {
              argument::print(arg, c);
            }
          },
          Doc::LINE,
          c,
        );
      });
      c.soft_line();
    })
  });

  let count = arguments.len();
  let flat_parts = c.flat_piece(|c| {
    for x in 0..count - 1 {
      argument::print(arguments.get(x), c);
      token::print(arguments.separator(x), c);
      c.text(" ");
    }
    argument::print_modifiers(arguments.get(count - 1), c);
    c.emit(lambda_head);
  });

  if c.contains_break(flat_parts) {
    return c.emit(chop);
  }

  if let Some(body) = expression
    && !body_is_braced
    && !token::is_multi_line_raw_string(body_node)
    && c.contains_break(lambda_body)
  {
    let forced_wrap = c.piece(|c| {
      c.concat(|c| {
        c.force_flat(|c| c.emit(flat_parts));
        c.indent(|c| {
          c.hard_line();
          c.group(|c| c.emit(body));
        });
        c.hard_line();
      })
    });
    return c.concat(|c| {
      c.conditional_group(|c| {
        c.option(|c| c.emit(forced_wrap));
        c.option(|c| c.emit(forced_wrap));
        c.option(|c| c.emit(chop));
      });
      c.break_parent();
    });
  }

  let wrap = c.piece(|c| {
    c.concat(|c| {
      c.force_flat(|c| c.emit(flat_parts));
      c.emit(lambda_body);
      c.emit(if body_is_braced { Doc::Null } else { Doc::SOFT_LINE });
    })
  });
  c.conditional_group(|c| {
    c.option(|c| c.emit(wrap));
    c.option(|c| c.emit(wrap));
    c.option(|c| c.emit(chop));
  })
}
