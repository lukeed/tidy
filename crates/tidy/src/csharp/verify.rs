//! Compare the syntax of a changed pass before its output can become the next pass's input.

use super::print;
use super::syntax::{Node, SyntaxKind, Token, Tree};
use smallvec::SmallVec;

pub(super) fn equivalent(before: &Tree, after: &Tree, pending: &mut Vec<(u32, u32)>) -> bool {
  if (before.has_directives || after.has_directives)
    && !directives(before).eq(directives(after))
    && groups(before) != groups(after)
  {
    return false;
  }
  // An ignored expression can be much deeper than the printer ever descends.
  pending.clear();
  pending.push((before.root, after.root));
  while let Some((a, b)) = pending.pop() {
    if !same_node(before.node(a), after.node(b), pending) {
      return false;
    }
  }
  true
}

// Directives and inactive branches live outside the slots of the compilation unit.
fn directives(tree: &Tree) -> impl Iterator<Item = (SyntaxKind, &str)> {
  tree.trivia.iter().filter_map(|it| {
    if it.kind != SyntaxKind::DisabledTextTrivia && it.structure == super::syntax::NONE {
      return None;
    }
    let text = &tree.text()[it.start as usize..(it.start + it.len) as usize];
    Some((it.kind, text.trim_end()))
  })
}

// Conditional using groups can move as a unit when usings are sorted. Keep each condition
// with its imports and compare every other directive and inactive branch in source order.
fn groups(tree: &Tree) -> (Vec<&str>, Vec<Vec<&str>>) {
  let mut fixed = Vec::new();
  let mut imports = Vec::new();
  let mut start = None;
  for it in &tree.trivia {
    if it.kind != SyntaxKind::DisabledTextTrivia && it.structure == super::syntax::NONE {
      continue;
    }
    let at = it.start as usize;
    let end = at + it.len as usize;
    if it.kind == SyntaxKind::IfDirectiveTrivia {
      start = Some((at, fixed.len()));
    }
    if it.kind == SyntaxKind::EndIfDirectiveTrivia
      && let Some((from, index)) = start.take()
    {
      let lines: Vec<_> =
        tree.text()[from..end].lines().map(str::trim).filter(|s| !s.is_empty()).collect();
      if lines.iter().any(|s| s.starts_with("using "))
        && lines.iter().all(|s| s.starts_with("using ") || s.starts_with('#'))
      {
        imports.push(lines);
        fixed.truncate(index);
        continue;
      }
    }
    fixed.push(tree.text()[at..end].trim_end());
  }
  imports.sort_unstable();
  (fixed, imports)
}

fn same_node(a: Node<'_>, b: Node<'_>, pending: &mut Vec<(u32, u32)>) -> bool {
  if a.kind() != b.kind() {
    return a.kind() == SyntaxKind::ConstructorDeclaration
      && b.kind() == SyntaxKind::MethodDeclaration
      && sorted_async(a, b);
  }
  let mut count = a.slot_count();
  if a.kind() == SyntaxKind::List {
    if a.node_at(0).is_some_and(|it| it.kind() == SyntaxKind::UsingDirective) {
      return same_usings(a, b);
    }
    count = list_len(a);
    if count != list_len(b) {
      return false;
    }
  } else if count != b.slot_count() {
    return false;
  }
  let left = &a.tree.slots[a.tree.slot_range(a.id)][..count];
  let right = &b.tree.slots[b.tree.slot_range(b.id)][..count];
  for (i, (&left, &right)) in left.iter().zip(right).enumerate() {
    if left.is_absent() && right.is_absent() {
      continue;
    }
    if let (Some(x), Some(y)) = (left.as_node(), right.as_node()) {
      pending.push((x, y));
    } else if !same_token(a.token_at(i), b.token_at(i))
      || left.as_node().is_some()
      || right.as_node().is_some()
    {
      if a.kind() == SyntaxKind::List
        && (print::modifier_index(a.token_at(i)) != u32::MAX
          || print::modifier_index(b.token_at(i)) != u32::MAX)
      {
        return modifiers(a) == modifiers(b);
      }
      return false;
    }
  }
  true
}

// Sorting an invalid async constructor can make Roslyn read async as a return type
// (CSharpier's Modifiers_Sort). Only accept the exact modifier sort and an unchanged tail.
fn sorted_async(a: Node<'_>, b: Node<'_>) -> bool {
  let mut prefix: SmallVec<[_; 8]> =
    a.tokens().take_while(|t| print::modifier_index(*t) != u32::MAX).collect();
  if !prefix.iter().any(|t| t.kind() == SyntaxKind::AsyncKeyword) {
    return false;
  }
  prefix.sort_by_key(|t| print::modifier_index(*t));
  prefix
    .iter()
    .copied()
    .chain(a.tokens().skip(prefix.len()))
    .map(|t| t.text())
    .eq(b.tokens().map(|t| t.text()))
}

fn list_len(node: Node<'_>) -> usize {
  let n = node.slot_count();
  n - usize::from(n > 0 && node.token_at(n - 1).kind() == SyntaxKind::CommaToken)
}

fn modifiers(node: Node<'_>) -> SmallVec<[&str; 8]> {
  let mut names: SmallVec<[_; 8]> = node.tokens().map(|t| t.text()).collect();
  names.sort_unstable();
  names
}

fn same_usings(a: Node<'_>, b: Node<'_>) -> bool {
  fn sorted(node: Node<'_>) -> Vec<Node<'_>> {
    let mut names: Vec<_> = node.child_nodes().collect();
    names.sort_unstable_by(|a, b| a.tokens().map(|t| t.text()).cmp(b.tokens().map(|t| t.text())));
    names
  }
  if a.slot_count() != b.slot_count() {
    return false;
  }
  if a.tokens().map(|t| t.text()).eq(b.tokens().map(|t| t.text())) {
    return true;
  }
  sorted(a)
    .into_iter()
    .zip(sorted(b))
    .all(|(x, y)| x.tokens().map(|t| t.text()).eq(y.tokens().map(|t| t.text())))
}

fn same_token(a: Token<'_>, b: Token<'_>) -> bool {
  if a.kind() != b.kind() {
    return false;
  }
  let (x, y) = (a.text(), b.text());
  if x == y && a.kind() != SyntaxKind::InterpolatedStringTextToken {
    return true;
  }
  match a.kind() {
    SyntaxKind::MultiLineRawStringLiteralToken => {
      print::raw_string_value_lines(x).eq(print::raw_string_value_lines(y))
    }
    SyntaxKind::InterpolatedRawStringEndToken
    | SyntaxKind::InterpolatedMultiLineRawStringStartToken => x.trim() == y.trim(),
    SyntaxKind::InterpolatedStringTextToken => match (raw_text(a), raw_text(b)) {
      (Some(left), Some(right)) => left.eq(right),
      (None, None) => x == y,
      _ => false,
    },
    _ => false,
  }
}

fn raw_text(token: Token<'_>) -> Option<impl Iterator<Item = &str>> {
  let string = token.parent()?.parent()?;
  if string.first_token_with_zero_width().kind()
    != SyntaxKind::InterpolatedMultiLineRawStringStartToken
  {
    return None;
  }
  let first = token.previous_token() == string.first_token_with_zero_width();
  Some(raw_lines(token.text(), string.last_token().text(), first))
}

pub(super) fn raw_lines<'a>(
  text: &'a str,
  close: &str,
  first: bool,
) -> impl Iterator<Item = &'a str> + use<'a> {
  let last = print::split_lines(close).last().unwrap_or_default();
  let indent = last.len() - last.trim_start_matches(print::is_raw_whitespace).len();
  print::split_lines(text).enumerate().map(move |(i, line)| {
    if i == 0 && !first { line } else { line.get(indent..).unwrap_or_default() }
  })
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::csharp::parse;

  fn tree(text: &str) -> Tree {
    let mut tree = Tree::default();
    parse::parse(text, &[], &mut tree, &mut parse::Buffers::default()).unwrap();
    tree
  }

  #[test]
  fn keeps_conditions_with_their_usings() {
    let a = tree("#if A\nusing X;\n#endif\n#if B\nusing Y;\n#endif");
    let b = tree("#if B\nusing Y;\n#endif\n#if A\nusing X;\n#endif");
    let c = tree("#if B\nusing X;\n#endif\n#if A\nusing Y;\n#endif");
    assert!(equivalent(&a, &b, &mut Vec::new()));
    assert!(!equivalent(&a, &c, &mut Vec::new()));
  }

  #[test]
  fn rejects_valid_but_different_output() {
    for (a, b) in [
      ("int x = 1;", "int x = 2;"),
      ("F(a, b);", "F(b, a);"),
      ("return a + b;", "return a - b;"),
      ("using A; using B;", "using B; using B;"),
      ("static public class A {}", "public class A {}"),
      ("#if A\nF();\n#endif", "#if B\nF();\n#endif"),
      ("#if A\nF();\n#endif", "#if A\nG();\n#endif"),
      ("var a = $\" a{x}\";", "var a = $\"a{x}\";"),
    ] {
      assert!(!equivalent(&tree(a), &tree(b), &mut Vec::new()), "{a} -> {b}");
    }
  }
}
