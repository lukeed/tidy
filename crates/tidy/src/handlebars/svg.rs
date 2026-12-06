//! SVG layout, as the HTML printer does it: the elements of an SVG go on their own lines, because whitespace between
//! them does not render. In a `<text>`, in an element that holds text, and in a `<foreignObject>`, whitespace renders,
//! so their content prints as the rest of the template.

use super::ast::{Call, Kind, NOTHING, NodeId};
use super::printer::{Parent, Printer};

/// Where the children being printed are, for SVG.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Svg {
  #[default]
  Outside,
  /// The children of an SVG element that holds only elements, blocks and comments.
  Layout,
  /// The children of an SVG element that holds text, such as `<text>` or `<title>`.
  Content,
}

impl<'a> Printer<'a, '_> {
  /// Where the children of the element `tag` are, for SVG.
  pub(super) fn svg_of(&self, tag: &[u8], children: &[NodeId]) -> Svg {
    let layout_or_content = || if self.holds_text(children) { Svg::Content } else { Svg::Layout };
    match self.svg {
      Svg::Outside if tag.eq_ignore_ascii_case(b"svg") => layout_or_content(),
      Svg::Outside => Svg::Outside,
      Svg::Content => Svg::Content,
      Svg::Layout if tag.eq_ignore_ascii_case(b"foreignObject") => Svg::Outside,
      Svg::Layout if tag.eq_ignore_ascii_case(b"text") => Svg::Content,
      Svg::Layout => layout_or_content(),
    }
  }

  /// True if `nodes`, or the bodies of the blocks among them, have a text that isn't whitespace.
  fn holds_text(&self, nodes: &[NodeId]) -> bool {
    let mut work = vec![nodes];
    while let Some(nodes) = work.pop() {
      for &node in nodes {
        match self.tree.kind(node) {
          Kind::Text { .. } if !self.is_white_space_node(node) => return true,
          Kind::BlockStatement { program, inverse, .. }
          | Kind::Section { program, inverse, .. } => {
            let blocks = [program, inverse].into_iter().filter(|block| *block != NOTHING);
            work.extend(blocks.map(|block| self.body_of(block).0));
          }
          _ => {}
        }
      }
    }
    false
  }

  /// Enters the children of an element, and returns what to restore after them.
  pub(super) fn enter_svg(&mut self, svg: Svg) -> (Svg, bool) {
    let was = (self.svg, self.is_white_space_sensitive);
    if svg != self.svg {
      self.svg = svg;
      self.is_white_space_sensitive = svg != Svg::Layout && self.is_document_white_space_sensitive;
    }
    was
  }

  pub(super) fn leave_svg(&mut self, (svg, is_white_space_sensitive): (Svg, bool)) {
    self.svg = svg;
    self.is_white_space_sensitive = is_white_space_sensitive;
  }

  /// The children of an element in `Svg::Layout`, indented on their own lines unless they fit beside its tags. The
  /// element's group holds its start tag too, as Prettier's HTML printer does, so its children break if its tag does.
  pub(super) fn svg_element_children(&mut self, children: &'a [NodeId]) {
    self.start_indent();
    self.docs.softline();
    self.children(children, Parent::Element, None);
    self.close();
    self.docs.softline();
  }

  /// Prints `nodes` one to a line, keeping one empty line where the source has one. A lone node stays beside the
  /// tags around it, unless it holds more than text.
  pub(super) fn svg_items(
    &mut self,
    nodes: &'a [NodeId],
    parent: Parent,
    outer: Option<(Call, u8)>,
  ) {
    let mut items = (0..nodes.len()).filter(|&index| !self.is_white_space_node(nodes[index]));
    if let (Some(only), None) = (items.next(), items.next())
      && self.holds_more_than_text(nodes[only])
    {
      self.docs.break_parent();
    }
    let mut previous: Option<usize> = None;
    for index in 0..nodes.len() {
      if self.is_white_space_node(nodes[index]) {
        continue;
      }
      if let Some(previous) = previous {
        let gap = &nodes[previous + 1..index];
        let new_lines: usize = gap.iter().map(|node| self.new_lines_in(*node)).sum();
        self.hard_lines(if new_lines > 1 { 2 } else { 1 });
      }
      previous = Some(index);
      self.child(nodes, index, parent, outer);
    }
  }

  fn holds_more_than_text(&self, node: NodeId) -> bool {
    match self.tree.kind(node) {
      Kind::Element { children, .. } => {
        self.list(children).iter().any(|child| !matches!(self.tree.kind(*child), Kind::Text { .. }))
      }
      Kind::BlockStatement { .. } | Kind::Section { .. } => true,
      _ => false,
    }
  }

  fn new_lines_in(&self, node: NodeId) -> usize {
    match self.tree.kind(node) {
      Kind::Text { chars } => crate::strings::count_char(self.text(chars), b'\n'),
      _ => 0,
    }
  }
}
