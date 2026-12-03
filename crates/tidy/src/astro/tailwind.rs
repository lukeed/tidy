//! `prettier-plugin-tailwindcss`'s `transformAstro`: the classes of quoted class attributes, and those in the strings of
//! `class:list={…}` and `className={…}`.

use super::Kind;
use super::tree::{Container, Kid, Tree};
use crate::tailwind::Sort;
use crate::tailwind::expression::{Rules, sorted_in_expression};
use crate::tailwind::matcher::{Host, Matcher};
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};

/// The quoted value of the attribute `name` with its classes sorted, or `None` if it isn't a class attribute.
pub(super) fn sorted_static(sort: &Sort, name: &str, value: &str) -> Option<String> {
  Matcher::new(sort, Host::Astro).has_static(name).then(|| sort.sorted(value).into_owned())
}

/// Finds the expressions of the class attributes, outside of the nodes that the ignore directive keeps as written.
struct Finder<'r, 't, 'a> {
  tree: &'r Tree<'t, 'a>,
  matcher: &'r Matcher<'r>,
  ignore: &'r str,
  /// The spans of the ignored nodes.
  ignored: Vec<(u32, u32)>,
  /// The `{`…`}` of each expression, in the TSX.
  found: Vec<(u32, u32)>,
}

impl Finder<'_, '_, '_> {
  fn ignore_in(&mut self, container: Container<'_, '_>) {
    let kids = self.tree.kids(container);
    for (index, kid) in kids.iter().enumerate() {
      let Kid::Comment(start) = *kid else { continue };
      let Some(note) = self.tree.note(start, &[Kind::Comment]) else { continue };
      let value = self.tree.text(note.start + 4, note.end - 3);
      if crate::strings::trim_js_whitespace(value.as_bytes()) != self.ignore.as_bytes() {
        continue;
      }
      let span = kids[index + 1..].iter().find_map(|it| match it {
        Kid::Element(element) => Some(element.span),
        Kid::Fragment(fragment) => Some(fragment.span),
        Kid::Other(start) => Some(Span::new(*start, *start + 1)),
        Kid::Text { .. } | Kid::Comment(_) => None,
      });
      self.ignored.extend(span.map(|it| (it.start, it.end)));
    }
  }

  fn is_ignored(&self, at: u32) -> bool {
    self.ignored.iter().any(|(start, end)| *start <= at && at < *end)
  }
}

impl<'a> Visit<'a> for Finder<'_, '_, 'a> {
  fn visit_jsx_element(&mut self, element: &JSXElement<'a>) {
    self.ignore_in(Container::Element(element));
    if !self.is_ignored(element.span.start) {
      for item in &element.opening_element.attributes {
        let JSXAttributeItem::Attribute(attribute) = item else { continue };
        let Some(JSXAttributeValue::ExpressionContainer(container)) = &attribute.value else {
          continue;
        };
        if self.matcher.has_dynamic(self.tree.attribute_name(attribute)) {
          self.found.push((container.span.start, container.span.end));
        }
      }
    }
    walk::walk_jsx_element(self, element);
  }

  fn visit_jsx_fragment(&mut self, fragment: &JSXFragment<'a>) {
    self.ignore_in(Container::Fragment(fragment));
    walk::walk_jsx_fragment(self, fragment);
  }
}

/// `text` with the classes in the strings of its class expressions sorted, or `None` if nothing changes. The template
/// starts at `body`.
pub(super) fn with_sorted_expressions(
  text: &str,
  body: usize,
  sort: &Sort,
  ignore: &str,
) -> Option<String> {
  let allocator = oxc_allocator::Allocator::default();
  let template = super::parse_template(&allocator, text, body).ok()?;
  let tree = Tree::new(template.print, &template.notes);
  let matcher = Matcher::new(sort, Host::Astro);
  let mut finder =
    Finder { tree: &tree, matcher: &matcher, ignore, ignored: Vec::new(), found: Vec::new() };
  finder.visit_program(&template.program);
  let mut changes = Vec::new();
  for (start, end) in finder.found {
    let (open, close) = (template.map.start(start) as usize, template.map.start(end - 1) as usize);
    if text.as_bytes().get(open) != Some(&b'{') || text.as_bytes().get(close) != Some(&b'}') {
      continue;
    }
    let code = text.get(open + 1..close)?;
    if crate::strings::index_of_any(code.as_bytes(), b"`'\"").is_none() {
      continue;
    }
    if let Some(sorted) = sorted_in_expression(code, sort, Rules::Dynamic) {
      changes.push((open + 1, close, sorted));
    }
  }
  if changes.is_empty() {
    return None;
  }
  changes.sort_by_key(|it| it.0);
  let (mut sorted, mut from) = (String::with_capacity(text.len()), 0);
  for (start, end, code) in changes {
    sorted.push_str(text.get(from..start)?);
    sorted.push_str(&code);
    from = end;
  }
  sorted.push_str(text.get(from..)?);
  Some(sorted)
}
