//! `ArgumentList`: the arguments of a call.

use super::super::prelude::*;

use super::super::syntax_node_extensions::utf16_len;

pub(crate) fn print<'a>(node: ArgumentListSyntax<'a>, c: &mut Context<'a>) {
  let indent = is_indented(node);
  c.group(|c| {
    c.indent_if(indent, |c| {
      argument_list_like_syntax::print(
        node.open_paren_token(),
        node.arguments(),
        node.close_paren_token(),
        c,
      )
    })
  })
}

/// Whether its doc is a group of an indent: the first argument list of a chain of calls is indented.
pub(crate) fn is_indented(node: ArgumentListSyntax<'_>) -> bool {
  node.parent().is_some_and(|parent| {
    parent.kind() == SyntaxKind::InvocationExpression
      && parent.parent().is_some_and(|grandparent| {
        grandparent.parent().is_some_and(|it| it.kind() == SyntaxKind::InvocationExpression)
          || (nodes::is_postfix_unary_expression(grandparent.kind())
            && grandparent
              .parent()
              .and_then(Node::parent)
              .is_some_and(|it| it.kind() == SyntaxKind::InvocationExpression))
      })
      && is_short_start(InvocationExpressionSyntax(parent).expression())
  })
}

fn is_short_start(expression: Node<'_>) -> bool {
  match expression.kind() {
    SyntaxKind::IdentifierName | SyntaxKind::GenericName => true,
    kind if nodes::is_member_access_expression(kind) => {
      let inner = MemberAccessExpressionSyntax(expression).expression();
      match inner.kind() {
        SyntaxKind::ThisExpression | SyntaxKind::PredefinedType => true,
        SyntaxKind::IdentifierName => {
          utf16_len(IdentifierNameSyntax(inner).identifier().text()) <= 4
        }
        _ => false,
      }
    }
    _ => false,
  }
}
