//! The elements of an SVG that print as blocks, as the HTML printer prints them, because whitespace between them does
//! not render. In a `<text>`, in an element that holds text, and in a `<foreignObject>`, whitespace renders, so their
//! elements print as the rest of the template.

use super::ast::{ElementKind, FragmentId, Id, Kind, Tree};
use rustc_hash::FxHashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
  Outside,
  /// In an SVG element that holds only elements, blocks, tags and comments.
  Layout,
  /// In an SVG element that holds text, such as `<text>` or `<title>`.
  Content,
}

pub(crate) fn block_elements(tree: &Tree<'_>) -> FxHashSet<Id> {
  let mut blocks = FxHashSet::default();
  let mut work = vec![(tree.fragment, Place::Outside)];
  while let Some((fragment, place)) = work.pop() {
    for &id in tree.fragment(fragment) {
      let fragments: [Option<FragmentId>; 3] = match &tree[id].kind {
        Kind::Element(element) => {
          if place == Place::Layout && element.kind == ElementKind::RegularElement {
            blocks.insert(id);
          }
          work.push((element.fragment, place_in(tree, element.name, element.fragment, place)));
          continue;
        }
        Kind::IfBlock { consequent, alternate, .. } => [Some(*consequent), *alternate, None],
        Kind::EachBlock { body, fallback, .. } => [Some(*body), *fallback, None],
        Kind::AwaitBlock { pending, then, catch, .. } => [*pending, *then, *catch],
        Kind::KeyBlock { fragment, .. } => [Some(*fragment), None, None],
        Kind::SnippetBlock { body, .. } => [Some(*body), None, None],
        _ => [None; 3],
      };
      work.extend(fragments.into_iter().flatten().map(|fragment| (fragment, place)));
    }
  }
  blocks
}

/// Where the children of the element `name` are.
fn place_in(tree: &Tree<'_>, name: &[u8], fragment: FragmentId, place: Place) -> Place {
  let layout_or_content = || {
    let holds_text = tree.fragment(fragment).iter().any(|&child| {
      matches!(&tree[child].kind, Kind::Text { raw } if !raw.iter().all(u8::is_ascii_whitespace))
    });
    if holds_text { Place::Content } else { Place::Layout }
  };
  match place {
    Place::Outside if name.eq_ignore_ascii_case(b"svg") => layout_or_content(),
    Place::Outside => Place::Outside,
    Place::Content => Place::Content,
    Place::Layout if name.eq_ignore_ascii_case(b"foreignObject") => Place::Outside,
    Place::Layout if name.eq_ignore_ascii_case(b"text") => Place::Content,
    Place::Layout => layout_or_content(),
  }
}
