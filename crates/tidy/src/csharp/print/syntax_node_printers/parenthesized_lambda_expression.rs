//! `ParenthesizedLambdaExpression`: `(x, y) => x`.

use super::super::prelude::*;

use super::super::syntax_node_extensions::lambda_body;

pub(crate) fn print<'a>(node: ParenthesizedLambdaExpressionSyntax<'a>, c: &mut Context<'a>) {
  c.concat(|c| {
    print_head(node, c);
    print_body(node, c);
  })
}

pub(crate) fn print_head<'a>(node: ParenthesizedLambdaExpressionSyntax<'a>, c: &mut Context<'a>) {
  c.concat(|c| {
    attribute_lists::print(node.0, node.attribute_lists(), c);
    modifiers::print_sorted(node.modifiers(), c);
    match node.return_type() {
      Some(return_type) => c.concat(|c| {
        node::print(return_type, c);
        c.text(" ");
      }),
      None => c.null(),
    }
    parameter_list::print(node.parameter_list(), c);
    c.text(" ");
    token::print(node.arrow_token(), c);
  })
}

pub(crate) fn print_body<'a>(node: ParenthesizedLambdaExpressionSyntax<'a>, c: &mut Context<'a>) {
  print_body_with(node, |c| node::print_opt(lambda_body(node.0), c), c)
}

pub(crate) fn print_body_with<'a>(
  node: ParenthesizedLambdaExpressionSyntax<'a>,
  expression: impl FnOnce(&mut Context<'a>),
  c: &mut Context<'a>,
) {
  if let Some(block) = node.block() {
    return c.concat(|c| {
      c.emit(if block.statements().is_empty() { Doc::Text(" ") } else { Doc::HARD_LINE });
      block::print(block, c);
    });
  }
  let body_node = lambda_body(node.0);
  if token::is_multi_line_raw_string(body_node) {
    return c.concat(|c| {
      c.text(" ");
      expression(c);
    });
  }
  if node.parameter_list().parameters().is_empty()
    && node.parent().and_then(Node::parent).is_some_and(|it| {
      it.kind() == SyntaxKind::ArgumentList && ArgumentListSyntax(it).arguments().len() == 1
    })
  {
    let body = c.piece(|c| expression(c));
    let indented = |c: &mut Context<'a>| {
      c.indent(|c| {
        c.line();
        c.emit(body);
      })
    };
    return c.if_break(GroupId::NONE, indented, |c| c.group(indented));
  }
  c.group(|c| {
    c.indent(|c| {
      c.line();
      expression(c);
    })
  })
}
