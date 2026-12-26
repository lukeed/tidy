//! `BinaryExpression`: `a + b`, with operators of the same precedence in one group, after Prettier's `binaryish`.

use super::super::prelude::*;
use crate::csharp::doc::Kind;

pub(crate) fn print<'a>(node: BinaryExpressionSyntax<'a>, c: &mut Context<'a>) {
  let parent = node.parent();
  if parent.is_some_and(|it| it.kind() == SyntaxKind::IfStatement) {
    // Without a group, the `IfBreak`s of the `if` know when this breaks.
    return c.concat(|c| print_parts(node.0, c, &mut None));
  }
  let should_not_indent = parent.is_some_and(|parent| match parent.kind() {
    SyntaxKind::ArrowExpressionClause
    | SyntaxKind::CatchFilterClause
    | SyntaxKind::CheckedExpression
    | SyntaxKind::UncheckedExpression
    | SyntaxKind::DoStatement
    | SyntaxKind::EqualsValueClause
    | SyntaxKind::ParenthesizedExpression
    | SyntaxKind::ParenthesizedLambdaExpression
    | SyntaxKind::SimpleLambdaExpression
    | SyntaxKind::SwitchExpression
    | SyntaxKind::SwitchStatement
    | SyntaxKind::WhereClause
    | SyntaxKind::WhileStatement => true,
    kind if nodes::is_assignment_expression(kind) => true,
    SyntaxKind::ReturnStatement => !is_coalesce_with_non_binary_left(node.0),
    SyntaxKind::ConditionalExpression => {
      let conditional = ConditionalExpressionSyntax(parent);
      conditional.when_true() != node.0 && conditional.when_false() != node.0
    }
    _ => false,
  });
  if should_not_indent {
    c.group(|c| c.concat(|c| print_parts(node.0, c, &mut None)))
  } else {
    c.group(|c| {
      let mut rest = Rest::indent();
      print_parts(node.0, c, &mut Some(&mut rest));
      rest.finish(c);
    })
  }
}

pub(crate) fn is_coalesce_with_non_binary_left(node: Node<'_>) -> bool {
  node.kind() == SyntaxKind::CoalesceExpression
    && !nodes::is_binary_expression(BinaryExpressionSyntax(node).left().kind())
    && !node.leading_trivia().any_comment()
}

/// What follows the first part of `print_parts`: `Doc.Concat` of the rest, in an indent or to the side.
pub(crate) struct Rest {
  piece: bool,
  indent: Option<(u32, bool)>,
  concat: bool,
  side: Option<(u32, bool, u32)>,
}

impl Rest {
  /// `Doc.Indent(Doc.Concat(rest))`.
  pub(crate) fn indent() -> Self {
    Rest { piece: false, indent: None, concat: false, side: None }
  }

  /// `Doc.Concat(rest)`, as a piece.
  pub(crate) fn piece() -> Self {
    Rest { piece: true, indent: None, concat: false, side: None }
  }

  /// After the first part.
  fn begin(&mut self, c: &mut Context<'_>) {
    if self.piece {
      self.side = Some(c.out.open_piece());
    } else {
      self.indent = Some(c.out.open_indent());
      self.concat = c.out.open_concat(Kind::Concat);
    }
  }

  /// After the last part: the piece of the rest, or `Doc.Null`.
  pub(crate) fn finish<'a>(self, c: &mut Context<'a>) -> Doc<'a> {
    if let Some(side) = self.side {
      return Doc::Piece(c.out.close_piece(side));
    }
    if let Some(indent) = self.indent {
      c.out.close_concat(self.concat);
      c.out.close_indent(indent);
    }
    Doc::Null
  }
}

/// After the first part, `first` begins the rest, once.
fn first_done(first: &mut Option<&mut Rest>, c: &mut Context<'_>) {
  if let Some(rest) = first.take() {
    rest.begin(c);
  }
}

/// Groups operators of the same precedence, so all of them break or none: `a != b && c != d` breaks at `&&` first.
/// Writes the parts, each a doc of the list around them.
pub(crate) fn print_parts<'a>(node: Node<'a>, c: &mut Context<'a>, first: &mut Option<&mut Rest>) {
  if !nodes::is_binary_expression(node.kind()) {
    c.group(|c| node::print(node, c));
    return first_done(first, c);
  }
  if !c.enter_node() {
    c.null();
    return first_done(first, c);
  }
  print_parts_inner(BinaryExpressionSyntax(node), c, first);
  c.depth -= 1;
}

fn print_parts_inner<'a>(
  node: BinaryExpressionSyntax<'a>,
  c: &mut Context<'a>,
  first: &mut Option<&mut Rest>,
) {
  let kind = node.kind();
  let parent = node.parent();
  // This group keeps `== 0` and the like from ending up on a line of their own.
  let should_group = (kind != SyntaxKind::CoalesceExpression
    || should_group_null_coalescing_syntax(node))
    && parent.is_none_or(|it| it.kind() != kind)
    && Some(get_precedence(node.0)) != parent.map(get_precedence)
    && !nodes::is_binary_expression(node.left().kind())
    && !nodes::is_binary_expression(node.right().kind())
    && node.left().kind() != SyntaxKind::IsPatternExpression;

  // Nested `??` are on the right, the rest on the left.
  if kind == SyntaxKind::CoalesceExpression {
    node::print(node.left(), c);
    first_done(first, c);
    let rest = |c: &mut Context<'a>| {
      c.line();
      token::print(node.operator_token(), c);
      c.text(" ");
      let right = node.right();
      if nodes::is_binary_expression(right.kind())
        && should_flatten(node.operator_token(), BinaryExpressionSyntax(right).operator_token())
      {
        print_parts(right, c, &mut None);
      } else {
        node::print(right, c);
      }
    };
    return if should_group { c.group(|c| c.concat(rest)) } else { rest(c) };
  }

  // `1 + 2 - 3` parses as `(1 + 2) - 3`, so the rest of an expression of one precedence is on the left. A binary
  // expression on the right has another precedence, and is a group of its own.
  let left = node.left();
  if nodes::is_binary_expression(left.kind())
    && should_flatten(node.operator_token(), BinaryExpressionSyntax(left).operator_token())
  {
    print_parts(left, c, first);
  } else {
    node::print(left, c);
    first_done(first, c);
  }

  let right = |c: &mut Context<'a>| {
    c.concat(|c| {
      c.line();
      token::print(node.operator_token(), c);
      c.text(" ");
      node::print(node.right(), c);
    })
  };
  if should_group { c.group(right) } else { right(c) }
}
fn should_group_null_coalescing_syntax(node: BinaryExpressionSyntax<'_>) -> bool {
  if node.kind() != SyntaxKind::CoalesceExpression {
    return false;
  }
  let left = node.left();
  is_terminal_invocation(left)
    || left.kind() == SyntaxKind::ParenthesizedExpression
    || (left.kind() == SyntaxKind::CastExpression
      && CastExpressionSyntax(left).expression().kind() == SyntaxKind::ParenthesizedExpression)
    || left.kind() == SyntaxKind::SwitchExpression
}

fn is_terminal_invocation(expression: Node<'_>) -> bool {
  match expression.kind() {
    SyntaxKind::InvocationExpression => !has_invocation_excluding_leftmost_parenthesized(
      InvocationExpressionSyntax(expression).expression(),
    ),
    SyntaxKind::ConditionalAccessExpression => {
      let conditional_access = ConditionalAccessExpressionSyntax(expression);
      is_terminal_invocation_in_when_not_null(conditional_access.when_not_null())
        && !has_invocation_excluding_leftmost_parenthesized(conditional_access.expression())
    }
    SyntaxKind::AwaitExpression => {
      is_terminal_invocation(AwaitExpressionSyntax(expression).expression())
    }
    _ => false,
  }
}

fn is_terminal_invocation_in_when_not_null(when_not_null: Node<'_>) -> bool {
  let rightmost = get_rightmost_expression(when_not_null);
  if rightmost.kind() != SyntaxKind::InvocationExpression {
    return false;
  }
  !std::iter::once(when_not_null)
    .chain(when_not_null.descendants())
    .any(|it| it.kind() == SyntaxKind::InvocationExpression && it != rightmost)
}

fn get_rightmost_expression(expression: Node<'_>) -> Node<'_> {
  match expression.kind() {
    SyntaxKind::InvocationExpression => expression,
    SyntaxKind::ConditionalAccessExpression => {
      get_rightmost_expression(ConditionalAccessExpressionSyntax(expression).when_not_null())
    }
    kind if nodes::is_member_access_expression(kind) => {
      get_rightmost_expression(MemberAccessExpressionSyntax(expression).expression())
    }
    _ => expression,
  }
}

fn has_invocation_excluding_leftmost_parenthesized(expression: Node<'_>) -> bool {
  let leftmost = get_leftmost_expression(expression);
  let excluded = (leftmost.kind() == SyntaxKind::ParenthesizedExpression).then_some(leftmost);
  // `DescendantNodesAndSelf(o => o != excluded)`: doesn't go into the excluded node.
  let mut stack: SmallVec<[Node<'_>; 16]> = smallvec::smallvec![expression];
  while let Some(node) = stack.pop() {
    if Some(node) != excluded
      && matches!(
        node.kind(),
        SyntaxKind::InvocationExpression | SyntaxKind::ConditionalAccessExpression
      )
    {
      return true;
    }
    if Some(node) != excluded {
      stack.extend(node.child_nodes().rev());
    }
  }
  false
}

fn get_leftmost_expression(expression: Node<'_>) -> Node<'_> {
  match expression.kind() {
    kind if nodes::is_member_access_expression(kind) => {
      get_leftmost_expression(MemberAccessExpressionSyntax(expression).expression())
    }
    SyntaxKind::InvocationExpression => {
      get_leftmost_expression(InvocationExpressionSyntax(expression).expression())
    }
    SyntaxKind::ConditionalAccessExpression => {
      get_leftmost_expression(ConditionalAccessExpressionSyntax(expression).expression())
    }
    SyntaxKind::AwaitExpression => {
      get_leftmost_expression(AwaitExpressionSyntax(expression).expression())
    }
    _ => expression,
  }
}

fn should_flatten(parent_token: Token<'_>, node_token: Token<'_>) -> bool {
  get_precedence_of_token(parent_token) == get_precedence_of_token(node_token)
}

fn get_precedence(node: Node<'_>) -> i32 {
  if nodes::is_binary_expression(node.kind()) {
    get_precedence_of_token(BinaryExpressionSyntax(node).operator_token())
  } else {
    -1
  }
}

fn get_precedence_of_token(token: Token<'_>) -> i32 {
  match token.kind() {
    SyntaxKind::QuestionQuestionToken => 1,
    SyntaxKind::BarBarToken => 2,
    SyntaxKind::AmpersandAmpersandToken => 3,
    SyntaxKind::BarToken => 4,
    SyntaxKind::CaretToken => 5,
    SyntaxKind::AmpersandToken => 6,
    SyntaxKind::ExclamationEqualsToken => 7,
    SyntaxKind::EqualsEqualsToken => 8,
    SyntaxKind::LessThanToken
    | SyntaxKind::LessThanEqualsToken
    | SyntaxKind::GreaterThanToken
    | SyntaxKind::GreaterThanEqualsToken
    | SyntaxKind::IsKeyword
    | SyntaxKind::AsKeyword => 9,
    SyntaxKind::LessThanLessThanToken
    | SyntaxKind::GreaterThanGreaterThanToken
    | SyntaxKind::GreaterThanGreaterThanGreaterThanToken => 10,
    SyntaxKind::MinusToken | SyntaxKind::PlusToken => 11,
    SyntaxKind::AsteriskToken | SyntaxKind::SlashToken | SyntaxKind::PercentToken => 12,
    _ => 0,
  }
}
