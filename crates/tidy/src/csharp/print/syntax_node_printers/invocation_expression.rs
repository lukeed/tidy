//! `InvocationExpression`: calls, and the member chains of calls and accesses, after Prettier's `member-chain`.

use super::super::prelude::*;

use super::super::syntax_node_extensions::utf16_len;
use std::ops::Range;

/// What a node of a chain prints.
#[derive(Clone, Copy)]
enum Part<'a> {
  ArgumentList(ArgumentListSyntax<'a>),
  Node(Node<'a>),
  Access(MemberAccessExpressionSyntax<'a>),
  Token(Token<'a>),
}

/// A node of a chain, and its doc once printed to the side.
#[derive(Clone, Copy)]
struct PrintedNode<'a> {
  node: Node<'a>,
  part: Part<'a>,
  doc: Doc<'a>,
}

type Groups = SmallVec<[Range<usize>; 8]>;

pub(crate) fn print<'a>(node: InvocationExpressionSyntax<'a>, c: &mut Context<'a>) {
  print_member_chain(node.0, c)
}

pub(crate) fn print_member_chain<'a>(node: Node<'a>, c: &mut Context<'a>) {
  // Fast path for a single `a.b` access or `foo(x)` call without building chain vectors.
  if node.kind() == SyntaxKind::SimpleMemberAccessExpression {
    let member = MemberAccessExpressionSyntax(node);
    let expr = member.expression();
    let expr_kind = expr.kind();
    if !matches!(
      expr_kind,
      SyntaxKind::InvocationExpression
        | SyntaxKind::ElementAccessExpression
        | SyntaxKind::ConditionalAccessExpression
    ) && !nodes::is_member_access_expression(expr_kind)
      && !nodes::is_postfix_unary_expression(expr_kind)
      && !has_comment_or_directive_before(node)
    {
      return c.group(|c| c.concat(|c| print_access(member, expr, c)));
    }
  } else if node.kind() == SyntaxKind::InvocationExpression {
    let invocation = InvocationExpressionSyntax(node);
    let expr = invocation.expression();
    // For receiver.Method(args) the two groups stay on one line unless
    // the receiver is short enough to merge or a comment separates them.
    if expr.kind() == SyntaxKind::SimpleMemberAccessExpression {
      let member = MemberAccessExpressionSyntax(expr);
      let receiver = member.expression();
      if receiver.kind() == SyntaxKind::IdentifierName
        && utf16_len(IdentifierNameSyntax(receiver).identifier().text()) > 4
        && !has_comment_or_directive_before(expr)
      {
        return c.group(|c| {
          c.concat(|c| {
            print_access(member, receiver, c);
            argument_list::print(invocation.argument_list(), c);
          })
        });
      }
    }
    if matches!(
      expr.kind(),
      SyntaxKind::IdentifierName
        | SyntaxKind::GenericName
        | SyntaxKind::PredefinedType
        | SyntaxKind::ThisExpression
        | SyntaxKind::BaseExpression
    ) {
      let doc = |c: &mut Context<'a>| {
        c.concat(|c| {
          node::print(expr, c);
          argument_list::print(invocation.argument_list(), c);
        })
      };
      return if c.state.in_interpolated_string {
        c.group(doc)
      } else {
        c.concat(|c| {
          doc(c);
          c.null();
          c.null();
        })
      };
    }
  }
  print_chain(node, c)
}

// Keep the chain and its groups off the stack of ordinary calls and accesses.
fn print_chain<'a>(node: Node<'a>, c: &mut Context<'a>) {
  let parent = node.parent();
  let mut printed_nodes: SmallVec<[PrintedNode<'a>; 16]> = SmallVec::new();
  flatten_nodes(node, &mut printed_nodes);

  let groups = if printed_nodes.iter().any(|it| it.node.kind() == SyntaxKind::InvocationExpression)
  {
    group_printed_nodes_prettier_style(&printed_nodes)
  } else {
    group_printed_nodes_on_lines(&printed_nodes)
  };

  let has_comment_or_directive_between_groups = groups.iter().skip(1).any(|range| {
    printed_nodes[range.clone()].iter().any(|it| has_comment_or_directive_before(it.node))
  });
  let should_merge_first_two_groups =
    should_merge_first_two_groups(&printed_nodes, &groups, parent);
  let cutoff = if should_merge_first_two_groups { 3 } else { 2 };
  let group = |index: usize| groups[index].clone();

  let force_one_line = (groups.len() <= cutoff
    && (groups.iter().skip(if should_merge_first_two_groups { 1 } else { 0 }).any(|range| {
      let last = printed_nodes[range.end - 1].node;
      !(matches!(last.kind(), SyntaxKind::InvocationExpression | SyntaxKind::ElementAccessExpression)
        || (nodes::is_postfix_unary_expression(last.kind())
          && PostfixUnaryExpressionSyntax(last).operand().kind()
            == SyntaxKind::InvocationExpression))
    }) || {
      // A last group of just a `!` stays on the line.
      let last = &printed_nodes[group(groups.len() - 1)];
      last.len() == 1 && nodes::is_postfix_unary_expression(last[0].node.kind())
    }))
    || c.state.in_interpolated_string
    // A multiline string in a chain: conditional groups don't propagate breaks.
    || printed_nodes[group(0)].iter().any(|it| {
      let kind = it.node.kind();
      if nodes::is_literal_expression(kind) {
        let token = LiteralExpressionSyntax(it.node).token();
        token.kind() == SyntaxKind::MultiLineRawStringLiteralToken || token.text().contains('\n')
      } else {
        kind == SyntaxKind::InterpolatedStringExpression
          && InterpolatedStringExpressionSyntax(it.node).string_start_token().kind()
            == SyntaxKind::InterpolatedMultiLineRawStringStartToken
      }
    });

  if force_one_line && !has_comment_or_directive_between_groups {
    return c.group(|c| {
      c.concat(|c| {
        for printed in &printed_nodes {
          print_node(printed, c);
        }
      })
    });
  }

  let first = &printed_nodes[group(0)];
  // What decides `expandedOnly` from the syntax alone.
  let expanded_by_syntax = has_comment_or_directive_between_groups
    || first.iter().any(|it| match it.node.kind() {
      SyntaxKind::ArrayCreationExpression => true,
      SyntaxKind::ObjectCreationExpression => {
        ObjectCreationExpressionSyntax(it.node).initializer().is_some()
      }
      _ => false,
    })
    || (first[0].node.kind() == SyntaxKind::ParenthesizedExpression
      && matches!(
        ParenthesizedExpressionSyntax(first[0].node).expression().kind(),
        SyntaxKind::SwitchExpression | SyntaxKind::QueryExpression
      ))
    || parent.is_some_and(|it| {
      it.kind() == SyntaxKind::ExpressionStatement
        && ExpressionStatementSyntax(it).semicolon_token().leading_trivia().any_comment()
    })
    || groups.len() == 1;

  if expanded_by_syntax {
    // Each doc is in the expanded doc once: they print in place.
    return print_expanded(
      &printed_nodes,
      &groups,
      should_merge_first_two_groups,
      has_comment_or_directive_between_groups,
      c,
    );
  }

  // Each doc is in both options, and the docs decide which: they print to the side, as the one line option, and
  // the expanded option calls each.
  let one_line = c.piece(|c| {
    c.concat(|c| {
      let mut start = c.out.mark();
      for printed in printed_nodes.iter_mut() {
        let part = *printed;
        print_node(&part, c);
        let end = c.out.mark();
        printed.doc = Doc::Piece(c.out.part_of(start, end));
        start = end;
      }
    })
  });
  // When the only two groups merge, the expanded layout calls exactly
  // the same pieces in the same order. Keep both modes, share the range.
  let merged = should_merge_first_two_groups && groups.len() == 2 && !c.out.tracked();
  let expanded_only = printed_nodes.iter().skip(1).any(|it| c.contains_break(it.doc))
    || (printed_nodes[0].node.kind() == SyntaxKind::ParenthesizedExpression
      && c.out.indent_in_group_contains_break(printed_nodes[0].doc));
  let expanded = |c: &mut Context<'a>| {
    if merged {
      c.emit(one_line)
    } else {
      print_expanded(&printed_nodes, &groups, should_merge_first_two_groups, false, c)
    }
  };
  if expanded_only {
    expanded(c)
  } else {
    c.conditional_group(|c| {
      c.option(|c| c.emit(one_line));
      c.option(expanded);
    })
  }
}

fn print_access<'a>(
  member: MemberAccessExpressionSyntax<'a>,
  receiver: Node<'a>,
  c: &mut Context<'a>,
) {
  let name = member.name().0;
  if qualified_name::print_dotted(member.0, receiver, name, c) {
    return;
  }
  node::print(receiver, c);
  c.concat(|c| {
    token::print(member.operator_token(), c);
    node::print(name, c);
  })
}

/// `HasCommentOrDirectiveBefore`: a comment or directive before the `.` or `?` of an access, or a comment after the
/// token before it.
fn has_comment_or_directive_before(node: Node<'_>) -> bool {
  let kind = node.kind();
  let token = if nodes::is_member_access_expression(kind) {
    MemberAccessExpressionSyntax(node).operator_token()
  } else if kind == SyntaxKind::ConditionalAccessExpression {
    ConditionalAccessExpressionSyntax(node).operator_token()
  } else if kind == SyntaxKind::MemberBindingExpression {
    MemberBindingExpressionSyntax(node).operator_token()
  } else {
    return false;
  };
  (token.has_leading_non_ws()
    && token.leading_trivia().iter().any(|it| it.is_directive() || it.is_comment()))
    || token.previous_token().has_trailing_comment()
}

/// Writes the doc of a node of a chain: in place, or its piece.
fn print_node<'a>(printed: &PrintedNode<'a>, c: &mut Context<'a>) {
  if !printed.doc.is_null() {
    return c.emit(printed.doc);
  }
  match printed.part {
    Part::ArgumentList(list) => argument_list::print(list, c),
    Part::Node(node) => node::print(node, c),
    Part::Access(access) => c.concat(|c| {
      token::print(access.operator_token(), c);
      node::print(access.name().0, c);
    }),
    Part::Token(token) => token::print(token, c),
  }
}

/// The docs of a range of nodes: `Doc.Concat` of them.
fn docs_of<'a>(printed: &[PrintedNode<'a>], c: &mut Context<'a>) {
  c.concat(|c| {
    for it in printed {
      print_node(it, c);
    }
  })
}

/// The expanded doc of a chain.
fn print_expanded<'a>(
  printed_nodes: &[PrintedNode<'a>],
  groups: &Groups,
  should_merge_first_two_groups: bool,
  has_comment_or_directive_between_groups: bool,
  c: &mut Context<'a>,
) {
  c.concat(|c| {
    docs_of(&printed_nodes[groups[0].clone()], c);
    if should_merge_first_two_groups {
      let second = &printed_nodes[groups[1].clone()];
      let ends_with_indent = second.last().is_some_and(|it| match it.doc {
        Doc::Piece(_) => c.out.is_group_of_indent(it.doc),
        // Printed in place: an argument list in a group of an indent.
        _ => matches!(it.part, Part::ArgumentList(list) if argument_list::is_indented(list)),
      });
      c.indent_if(
        (groups.len() > 2 || has_comment_or_directive_between_groups) && !ends_with_indent,
        |c| docs_of(second, c),
      );
    } else {
      c.null();
    }
    print_indented_group(
      printed_nodes,
      &groups[if should_merge_first_two_groups { 2 } else { 1 }.min(groups.len())..],
      c,
    );
  })
}

/// The tree has chains from right to left, `((a.b)()).c`; this lists them from left to right, in the order
/// CSharpier prints them.
fn flatten_nodes<'a>(expression: Node<'a>, printed_nodes: &mut SmallVec<[PrintedNode<'a>; 16]>) {
  let kind = expression.kind();
  match kind {
    SyntaxKind::InvocationExpression => {
      let invocation = InvocationExpressionSyntax(expression);
      flatten_nodes(invocation.expression(), printed_nodes);
      printed_nodes.push(PrintedNode {
        node: expression,
        part: Part::ArgumentList(invocation.argument_list()),
        doc: Doc::Null,
      });
    }
    SyntaxKind::ElementAccessExpression => {
      let element_access = ElementAccessExpressionSyntax(expression);
      flatten_nodes(element_access.expression(), printed_nodes);
      printed_nodes.push(PrintedNode {
        node: expression,
        part: Part::Node(element_access.argument_list().0),
        doc: Doc::Null,
      });
    }
    _ if nodes::is_member_access_expression(kind) => {
      let member_access = MemberAccessExpressionSyntax(expression);
      flatten_nodes(member_access.expression(), printed_nodes);
      printed_nodes.push(PrintedNode {
        node: expression,
        part: Part::Access(member_access),
        doc: Doc::Null,
      });
    }
    SyntaxKind::ConditionalAccessExpression => {
      let conditional_access = ConditionalAccessExpressionSyntax(expression);
      flatten_nodes(conditional_access.expression(), printed_nodes);
      printed_nodes.push(PrintedNode {
        node: expression,
        part: Part::Token(conditional_access.operator_token()),
        doc: Doc::Null,
      });
      flatten_nodes(conditional_access.when_not_null(), printed_nodes);
    }
    _ if nodes::is_postfix_unary_expression(kind)
      && matches!(
        PostfixUnaryExpressionSyntax(expression).operand().kind(),
        SyntaxKind::InvocationExpression
          | SyntaxKind::SimpleMemberAccessExpression
          | SyntaxKind::PointerMemberAccessExpression
          | SyntaxKind::ParenthesizedExpression
      ) =>
    {
      let postfix = PostfixUnaryExpressionSyntax(expression);
      flatten_nodes(postfix.operand(), printed_nodes);
      printed_nodes.push(PrintedNode {
        node: expression,
        part: Part::Token(postfix.operator_token()),
        doc: Doc::Null,
      });
    }
    _ => printed_nodes.push(PrintedNode {
      node: expression,
      part: Part::Node(expression),
      doc: Doc::Null,
    }),
  }
}
/// Groups `a?.b.c!.d` to print it as `a`, `?.b`, `.c!` and `.d` on lines of their own.
fn group_printed_nodes_on_lines(printed_nodes: &[PrintedNode<'_>]) -> Groups {
  let mut groups = Groups::new();
  let mut start = 0;
  for index in 1..printed_nodes.len() {
    let kind = printed_nodes[index].node.kind();
    let new_group = kind == SyntaxKind::ConditionalAccessExpression
      || ((nodes::is_member_access_expression(kind)
        || matches!(kind, SyntaxKind::MemberBindingExpression | SyntaxKind::IdentifierName))
        && printed_nodes[index - 1].node.kind() != SyntaxKind::ConditionalAccessExpression);
    if new_group {
      groups.push(start..index);
      start = index;
    }
  }
  groups.push(start..printed_nodes.len());
  groups
}

/// Groups `a().b.c().d().e` as `[a, ()]`, `[.b, .c, ()]`, `[.d, ()]`, `[.e]`, to print it as `a()`, `.b.c()`,
/// `.d()` and `.e` on lines of their own.
fn group_printed_nodes_prettier_style(printed_nodes: &[PrintedNode<'_>]) -> Groups {
  let count = printed_nodes.len();
  let kind = |index: usize| printed_nodes[index].node.kind();
  let mut groups = Groups::new();
  let mut index = 1;
  while index < count && kind(index) == SyntaxKind::InvocationExpression {
    index += 1;
  }
  if !(kind(0) == SyntaxKind::InvocationExpression || nodes::is_postfix_unary_expression(kind(0)))
    && index < count
    && (kind(index) == SyntaxKind::ElementAccessExpression
      || nodes::is_postfix_unary_expression(kind(index)))
  {
    index += 1;
  }
  groups.push(0..index);

  let mut start = index;
  let mut has_seen_node_that_requires_break = false;
  while index < count {
    let kind = kind(index);
    if has_seen_node_that_requires_break
      && (nodes::is_member_access_expression(kind)
        || kind == SyntaxKind::ConditionalAccessExpression)
    {
      groups.push(start..index);
      start = index;
      has_seen_node_that_requires_break = false;
    }
    if matches!(kind, SyntaxKind::InvocationExpression | SyntaxKind::ElementAccessExpression) {
      has_seen_node_that_requires_break = true;
    }
    index += 1;
  }
  if start < count {
    groups.push(start..count);
  }
  groups
}

fn print_indented_group<'a>(
  printed_nodes: &[PrintedNode<'a>],
  groups: &[Range<usize>],
  c: &mut Context<'a>,
) {
  if groups.is_empty() {
    return c.null();
  }
  c.indent(|c| {
    c.group(|c| {
      let mut index = 0;
      while index < groups.len() {
        if is_then_include(printed_nodes, groups, index) {
          index = print_possible_contents(printed_nodes, groups, index, c) - 1;
        } else {
          c.hard_line();
          c.group(|c| docs_of(&printed_nodes[groups[index].clone()], c));
        }
        index += 1;
      }
    })
  })
}

/// Whether the group at `index` is a `ThenInclude` call: `GetPossibleContents` isn't `Doc.Null`.
fn is_then_include(
  printed_nodes: &[PrintedNode<'_>],
  groups: &[Range<usize>],
  index: usize,
) -> bool {
  if index >= groups.len() {
    return false;
  }
  let first = printed_nodes[groups[index].start].node;
  nodes::is_member_access_expression(first.kind()) && {
    let name = MemberAccessExpressionSyntax(first).name();
    name.kind() == SyntaxKind::IdentifierName && name.identifier().text() == "ThenInclude"
  }
}

/// `GetPossibleContents`, of `ThenInclude` calls, indented under the call before them, from the group at `index`.
/// Returns the index of the group after them.
fn print_possible_contents<'a>(
  printed_nodes: &[PrintedNode<'a>],
  groups: &[Range<usize>],
  index: usize,
  c: &mut Context<'a>,
) -> usize {
  if !is_then_include(printed_nodes, groups, index) {
    c.null();
    return index;
  }
  c.indent(|c| {
    c.hard_line();
    c.group(|c| docs_of(&printed_nodes[groups[index].clone()], c));
    print_possible_contents(printed_nodes, groups, index + 1, c)
  })
}
/// Merging the first two groups looks better in some cases: `this.CallMethod()` on the first line, not `this`.
fn should_merge_first_two_groups(
  printed_nodes: &[PrintedNode<'_>],
  groups: &Groups,
  parent: Option<Node<'_>>,
) -> bool {
  if groups.len() < 2
    || groups[0].len() != 1
    || has_comment_or_directive_before(printed_nodes[groups[1].start].node)
  {
    return false;
  }
  let first_node = printed_nodes[groups[0].start].node;
  let short_first = match first_node.kind() {
    SyntaxKind::IdentifierName => {
      utf16_len(IdentifierNameSyntax(first_node).identifier().text()) <= 4
    }
    SyntaxKind::ThisExpression | SyntaxKind::PredefinedType | SyntaxKind::BaseExpression => true,
    _ => false,
  };
  if !short_first {
    return false;
  }
  groups[1].len() == 1
    || parent.is_some_and(|it| {
      matches!(
        it.kind(),
        SyntaxKind::SimpleLambdaExpression | SyntaxKind::Argument | SyntaxKind::ExpressionStatement
      ) || nodes::is_binary_expression(it.kind())
    })
    || {
      let second = printed_nodes[groups[1].start + 1].node.kind();
      matches!(second, SyntaxKind::InvocationExpression | SyntaxKind::ElementAccessExpression)
        || nodes::is_postfix_unary_expression(second)
    }
}
