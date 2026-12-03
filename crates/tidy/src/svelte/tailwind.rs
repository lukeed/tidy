//! `prettier-plugin-tailwindcss`'s `transformSvelte`. It sorts the classes in `class` and the other class attributes
//! before anything is printed.

use super::ast::{Id, Kind, Span, Tree};
use crate::tailwind::expression::{Rules, sorted_in_expression};
use crate::tailwind::matcher::{Host, Matcher};
use crate::tailwind::{Ends, Sort, Tidies};
use crate::{strings, text};
use std::borrow::Cow;

/// The parts of each class attribute's value.
fn values(tree: &Tree<'_>, matcher: &Matcher) -> Vec<Vec<Id>> {
  let mut values = Vec::new();
  for (id, node) in tree.nodes.iter().enumerate() {
    let Kind::Element(element) = &node.kind else { continue };
    if tree.options == Some(id as Id) {
      continue;
    }
    for &attribute in &element.attributes {
      if let Kind::Attribute { name, value } = &tree[attribute].kind
        && std::str::from_utf8(name).is_ok_and(|it| matcher.has_static(it))
      {
        values.push(value.parts().to_vec());
      }
    }
  }
  values
}

/// Sorts the text parts of the class attributes in `tree`. Also returns `text` with the classes in the strings of
/// their expressions sorted, if that changes anything. Offsets stay valid, because white space and duplicates are
/// kept there.
pub(super) fn sort(tree: &mut Tree<'_>, text: &str, sort: &Sort) -> Option<String> {
  let matcher = Matcher::new(sort, Host::Svelte);
  let mut changes: Vec<(Span, String)> = Vec::new();
  for parts in values(tree, &matcher) {
    for (index, &part) in parts.iter().enumerate() {
      match &tree[part].kind {
        Kind::Text { raw } => {
          let Ok(raw) = std::str::from_utf8(raw) else { continue };
          let ends = Ends {
            ignores_first: index > 0 && !text::starts_with_white_space(raw.as_bytes()),
            ignores_last: index + 1 < parts.len()
              && strings::trim_js_whitespace_end(raw.as_bytes()).len() == raw.len(),
            collapses_start: false,
            collapses_end: false,
          };
          let tidies = Tidies { collapses_white_space: false, ..sort.tidies() };
          let sorted = sort.sorted_with(raw, ends, tidies).into_owned();
          tree[part].kind = Kind::Text { raw: Cow::Owned(sorted.into_bytes()) };
        }
        Kind::ExpressionTag(expression) => {
          let span = expression.span;
          let Some(code) = text.get(span.start as usize..span.end as usize) else { continue };
          if let Some(sorted) = sorted_in_expression(code, sort, Rules::Svelte) {
            changes.push((span, sorted));
          }
        }
        _ => {}
      }
    }
  }
  if changes.is_empty() {
    return None;
  }
  let mut sorted = text.to_owned();
  for (at, classes) in &changes {
    let range = at.start as usize..at.end as usize;
    if sorted.get(range.clone()).is_some_and(|it| it.len() == classes.len()) {
      sorted.replace_range(range, classes);
    }
  }
  Some(sorted)
}
