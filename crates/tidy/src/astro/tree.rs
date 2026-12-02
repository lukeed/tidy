//! The template as `@astrojs/compiler-rs` has it, read from oxc's tree of its TSX and the notes.

use super::scan::{Kind, Note};
use oxc_ast::ast::*;
use oxc_span::GetSpan;
use rustc_hash::FxHashMap;

/// An element or a fragment: what has children.
#[derive(Clone, Copy)]
pub(crate) enum Container<'t, 'a> {
  Element(&'t JSXElement<'a>),
  Fragment(&'t JSXFragment<'a>),
}

impl<'t, 'a> Container<'t, 'a> {
  pub(crate) fn children(self) -> &'t [JSXChild<'a>] {
    match self {
      Container::Element(it) => &it.children,
      Container::Fragment(it) => &it.children,
    }
  }

  pub(crate) fn element(self) -> Option<&'t JSXElement<'a>> {
    match self {
      Container::Element(it) => Some(it),
      Container::Fragment(_) => None,
    }
  }

  pub(crate) fn start(self) -> u32 {
    match self {
      Container::Element(it) => it.span.start,
      Container::Fragment(it) => it.span.start,
    }
  }
}

/// A child as Astro's compiler has it: oxc's text is split where a `<` that isn't a tag starts Astro's next text.
#[derive(Clone, Copy)]
pub(crate) enum Kid<'t, 'a> {
  Text {
    start: u32,
    end: u32,
  },
  Element(&'t JSXElement<'a>),
  Fragment(&'t JSXFragment<'a>),
  /// `<!-- -->`, at `start`.
  Comment(u32),
  /// An expression, a spread or the doctype, at `start`.
  Other(u32),
}

impl<'t, 'a> Kid<'t, 'a> {
  pub(crate) fn container(self) -> Option<Container<'t, 'a>> {
    match self {
      Kid::Element(it) => Some(Container::Element(it)),
      Kid::Fragment(it) => Some(Container::Fragment(it)),
      _ => None,
    }
  }

  pub(crate) fn is_text(self) -> bool {
    matches!(self, Kid::Text { .. })
  }

  pub(crate) fn start(self) -> u32 {
    match self {
      Kid::Text { start, .. } | Kid::Comment(start) | Kid::Other(start) => start,
      Kid::Element(it) => it.span.start,
      Kid::Fragment(it) => it.span.start,
    }
  }
}

/// SVG's flags: `astroSvg`, `astroSvgText` and `astroPreserveWhitespace`.
#[derive(Clone, Copy, Default)]
pub(crate) struct Svg {
  pub(crate) text: bool,
  pub(crate) preserve: bool,
}

/// The elements with raw text, which Astro's compiler never collapses.
const RAW_TEXT: &[&str] = &[
  "pre",
  "listing",
  "iframe",
  "noembed",
  "noframes",
  "math",
  "plaintext",
  "script",
  "style",
  "textarea",
  "title",
  "xmp",
];

pub(crate) struct Tree<'t, 'a> {
  pub(crate) print: &'a str,
  /// Sorted by start.
  pub(crate) notes: &'t [Note],
  pub(crate) svg: FxHashMap<u32, Svg>,
}

pub(crate) fn is_component(name: Option<&str>) -> bool {
  name.is_none_or(|name| name.starts_with(|it: char| it.is_ascii_uppercase()) || name.contains('.'))
}

impl<'t, 'a> Tree<'t, 'a> {
  pub(crate) fn new(print: &'a str, notes: &'t [Note]) -> Self {
    Self { print, notes, svg: FxHashMap::default() }
  }

  pub(crate) fn text(&self, start: u32, end: u32) -> &'a str {
    &self.print[start as usize..end as usize]
  }

  /// The note that starts at `start`, of one of `kinds`.
  pub(crate) fn note(&self, start: u32, kinds: &[Kind]) -> Option<Note> {
    let first = self.notes.partition_point(|it| it.start < start);
    self.notes[first..]
      .iter()
      .take_while(|it| it.start == start)
      .find(|it| kinds.contains(&it.kind))
      .copied()
  }

  /// The places in `start..end` where a text splits.
  pub(crate) fn breaks(&self, start: u32, end: u32) -> impl Iterator<Item = u32> + '_ {
    let first = self.notes.partition_point(|it| it.start <= start);
    self.notes[first..]
      .iter()
      .take_while(move |it| it.start < end)
      .filter(|it| it.kind == Kind::Break)
      .map(|it| it.start)
  }

  /// `tagNameOf`: the name of an element, unless it has dots.
  pub(crate) fn tag(&self, element: &JSXElement<'a>) -> Option<&'a str> {
    match &element.opening_element.name {
      JSXElementName::Identifier(_)
      | JSXElementName::IdentifierReference(_)
      | JSXElementName::ThisExpression(_) => {
        let span = element.opening_element.name.span();
        Some(self.text(span.start, span.end))
      }
      _ => None,
    }
  }

  /// `jsxNameOf`: the name of an element, with dots.
  pub(crate) fn name(&self, element: &JSXElement<'a>) -> &'a str {
    let span = element.opening_element.name.span();
    self.text(span.start, span.end)
  }

  pub(crate) fn attribute_name(&self, attribute: &JSXAttribute<'a>) -> &'a str {
    let span = attribute.name.span();
    self.text(span.start, span.end)
  }

  pub(crate) fn attribute<'e>(
    &self,
    element: &'e JSXElement<'a>,
    name: &str,
  ) -> Option<&'e JSXAttribute<'a>> {
    element.opening_element.attributes.iter().find_map(|item| match item {
      JSXAttributeItem::Attribute(it) if self.attribute_name(it) == name => Some(&**it),
      _ => None,
    })
  }

  pub(crate) fn has_attribute(&self, element: &JSXElement<'a>, name: &str) -> bool {
    self.attribute(element, name).is_some()
  }

  /// The text of a string value, without its quotes.
  pub(crate) fn string(&self, attribute: &JSXAttribute<'a>) -> Option<&'a str> {
    match &attribute.value {
      Some(JSXAttributeValue::StringLiteral(it)) => {
        Some(self.text(it.span.start + 1, it.span.end.saturating_sub(1).max(it.span.start + 1)))
      }
      _ => None,
    }
  }

  pub(crate) fn string_attribute(&self, element: &JSXElement<'a>, name: &str) -> Option<&'a str> {
    self.attribute(element, name).and_then(|it| self.string(it))
  }

  /// `hasSetDirective`
  pub(crate) fn has_set_directive(&self, element: &JSXElement<'a>) -> bool {
    self.has_attribute(element, "set:html") || self.has_attribute(element, "set:text")
  }

  /// The children of `container` as Astro's compiler has them.
  pub(crate) fn kids<'c>(&self, container: Container<'c, 'a>) -> Vec<Kid<'c, 'a>> {
    let mut kids = Vec::with_capacity(container.children().len());
    for child in container.children() {
      match child {
        JSXChild::Text(text) => {
          let mut start = text.span.start;
          for at in self.breaks(text.span.start, text.span.end) {
            kids.push(Kid::Text { start, end: at });
            start = at;
          }
          kids.push(Kid::Text { start, end: text.span.end });
        }
        JSXChild::Element(it) => kids.push(Kid::Element(it)),
        JSXChild::Fragment(it) => kids.push(Kid::Fragment(it)),
        JSXChild::ExpressionContainer(it)
          if self.note(it.span.start, &[Kind::Comment]).is_some() =>
        {
          kids.push(Kid::Comment(it.span.start))
        }
        JSXChild::ExpressionContainer(it) => kids.push(Kid::Other(it.span.start)),
        JSXChild::Spread(it) => kids.push(Kid::Other(it.span.start)),
      }
    }
    kids
  }

  /// `opensRawSubtree`
  pub(crate) fn opens_raw_subtree(&self, element: &JSXElement<'a>) -> bool {
    if self.svg.get(&element.span.start).is_some_and(|it| it.preserve)
      || self.has_attribute(element, "is:raw")
    {
      return true;
    }
    let tag = self.tag(element);
    !is_component(tag) && tag.is_some_and(|tag| RAW_TEXT.contains(&tag))
  }

  /// Marks the elements of SVG as `markSvgNamespace` does.
  pub(crate) fn mark_svg(&mut self, root: &JSXFragment<'a>) {
    let mut marker = Marker { tree: self, svg: FxHashMap::default() };
    oxc_ast_visit::Visit::visit_jsx_fragment(&mut marker, root);
    self.svg = marker.svg;
  }
}

struct Marker<'r, 't, 'a> {
  tree: &'r Tree<'t, 'a>,
  svg: FxHashMap<u32, Svg>,
}

impl<'a> Marker<'_, '_, 'a> {
  fn mark(&mut self, element: &JSXElement<'a>, in_text: bool, inherited: bool) {
    let text = in_text || matches!(self.tree.tag(element), Some("text" | "textPath" | "tspan"));
    let space = self.tree.string_attribute(element, "xml:space");
    let preserve = space == Some("preserve") || (inherited && space != Some("default"));
    let flags = self.svg.entry(element.span.start).or_default();
    flags.text |= text;
    flags.preserve |= text && preserve;
    for child in &element.children {
      if let JSXChild::Element(child) = child
        && self.tree.tag(child) != Some("foreignObject")
      {
        self.mark(child, text, preserve);
      }
    }
  }
}

impl<'a> oxc_ast_visit::Visit<'a> for Marker<'_, '_, 'a> {
  fn visit_jsx_element(&mut self, it: &JSXElement<'a>) {
    if self.tree.tag(it) == Some("svg") {
      self.mark(it, false, false);
    }
    oxc_ast_visit::walk::walk_jsx_element(self, it);
  }
}
