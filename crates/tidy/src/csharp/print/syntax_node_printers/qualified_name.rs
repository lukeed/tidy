//! `QualifiedName`: `A.B`.

use super::super::prelude::*;

pub(crate) fn print<'a>(node: QualifiedNameSyntax<'a>, c: &mut Context<'a>) {
  if print_dotted(node.0, node.left(), node.right().0, c) {
    return;
  }
  c.concat(|c| {
    node::print(node.left(), c);
    token::print(node.dot_token(), c);
    node::print(node.right().0, c);
  })
}

/// Emit adjacent identifiers and their dot as the single text run they
/// would produce. Keep the individual docs whenever their shape matters.
pub(super) fn print_dotted<'a>(
  whole: Node<'a>,
  left: Node<'a>,
  right: Node<'a>,
  c: &mut Context<'a>,
) -> bool {
  if left.kind() != SyntaxKind::IdentifierName
    || right.kind() != SyntaxKind::IdentifierName
    || c.ignores
    || c.out.tracked()
    || c.state.next_trivia_needs_line
    || c.depth & 31 == 0
  {
    return false;
  }
  let a = left.first_token_with_zero_width();
  let b = right.first_token_with_zero_width();
  if a.flags() != 0 || b.flags() != 0 || a.span_end() + 1 != b.span_start() {
    return false;
  }
  c.text(whole.text());
  true
}
