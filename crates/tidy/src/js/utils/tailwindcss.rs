//! `prettier-plugin-tailwindcss`'s `transformJavaScript`: which strings and templates hold classes, and how much of
//! the whitespace at their ends is kept. A port of bun's `src/format/js/utils/tailwindcss.rs` (MIT), under the
//! plugin's rules.
//!
//! The code being printed is in a context, the top of a stack: `JsFormatContext::tailwind_context`. A file with
//! sorting on has one for the whole file, and each template and each `${}` pushes another. The nodes around a text
//! decide if it's sorted: [`collapse_by_plugin`].

use super::string::{FormatLiteralStringToken, StringLiteralParentKind};
use crate::js::base::*;
use crate::tailwind::{Ends, Sort};
use smallvec::SmallVec;
use std::borrow::Cow;

/// What the plugin does to the texts of the template being printed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TailwindContext {
  pub(crate) preserves_whitespace: bool,
  /// Which ends of the current template can lose their whitespace, given the `+`s around it.
  outer_collapse: Collapse,
  /// The current template's texts are sorted.
  sorts_template: bool,
}

/// For the start and the end of a text, true if the whitespace there can be removed. Otherwise one space is kept.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Collapse {
  pub(crate) start: bool,
  pub(crate) end: bool,
}

impl Collapse {
  pub(crate) const ALL: Collapse = Collapse { start: true, end: true };

  /// Intersects with `start` and `end`.
  fn and(self, start: bool, end: bool) -> Collapse {
    Collapse { start: self.start && start, end: self.end && end }
  }
}

#[inline]
pub(crate) fn has_white_space(text: &[u8]) -> bool {
  text.iter().any(u8::is_ascii_whitespace)
}

fn starts_with_white_space(text: &[u8]) -> bool {
  text.first().is_some_and(u8::is_ascii_whitespace)
}

fn ends_with_white_space(text: &[u8]) -> bool {
  text.last().is_some_and(u8::is_ascii_whitespace)
}

/// `text`, which is a slice of the source, as text.
fn as_str(text: &[u8]) -> Option<&str> {
  std::str::from_utf8(text).ok()
}

impl TailwindContext {
  /// For a whole file.
  pub(crate) fn new(sort: &Sort) -> Self {
    TailwindContext {
      preserves_whitespace: sort.preserve_whitespace,
      outer_collapse: Collapse::ALL,
      sorts_template: false,
    }
  }

  /// For the template `e`.
  pub(crate) fn in_template<'a>(self, e: Expr<'a>, f: &Formatter<'a>) -> Self {
    self.in_template_at(e.span(), e.ast_parent(), f)
  }

  /// For the template at `span` in `parent`.
  pub(crate) fn in_template_at<'a>(
    self,
    span: Span,
    parent: AstNodes<'a>,
    f: &Formatter<'a>,
  ) -> Self {
    let collapse = collapse_by_plugin(span, parent, f);
    TailwindContext {
      sorts_template: collapse.is_some(),
      outer_collapse: collapse.unwrap_or(Collapse::ALL),
      ..self
    }
  }

  /// For the content of a `${}`, whose strings and templates decide for themselves.
  pub(crate) fn in_template_expression(self) -> Self {
    TailwindContext { outer_collapse: Collapse::ALL, sorts_template: false, ..self }
  }

  /// True if the line breaks in the current template are removed.
  pub(crate) fn collapses_line_breaks(self) -> bool {
    self.sorts_template && !self.preserves_whitespace
  }
}

/// `content`, printed in a context if there is one.
pub(crate) struct InTailwindContext<T>(pub(crate) Option<TailwindContext>, pub(crate) T);

impl<'a, T: Format<'a>> Format<'a> for InTailwindContext<T> {
  fn fmt(&self, f: &mut Formatter<'a>) {
    if let Some(context) = self.0 {
      f.context_mut().push_tailwind_context(context);
    }
    self.1.fmt(f);
    if self.0.is_some() {
      f.context_mut().pop_tailwind_context();
    }
  }
}

/// The context of the string literal `source`, if it may be sorted. A single class isn't.
pub(crate) fn context_of_string(source: &[u8], f: &Formatter<'_>) -> Option<TailwindContext> {
  f.context().tailwind_context().filter(|_| has_white_space(source))
}

/// True if the plugin has already joined the string `e` onto one line by the time Prettier sees it.
pub(crate) fn loses_line_breaks<'a>(e: Expr<'a>, f: &Formatter<'a>) -> bool {
  (f.context().tailwind_context()).is_some_and(|it| !it.preserves_whitespace)
    && !crate::js::strings::contains(e.text(), b"{{")
    && collapse_by_plugin(e.span(), e.ast_parent(), f).is_some()
}

/// True if the value of the JSX attribute `name` holds classes.
fn is_class_attribute(name: &[u8], sort: &Sort) -> bool {
  matches!(name, b"class" | b"className")
    || (!name.contains(&b':') && as_str(name).is_some_and(|it| sort.attributes.has(it)))
}

/// True if the plugin sees `e`, which is in an optional chain, as a node kind other than a call or a member access. In
/// Babel that's every link from the `?.` on. In the other parsers it's the node wrapping the whole chain.
fn is_opaque_chain_node_to_plugin(e: Expr<'_>, f: &Formatter<'_>) -> bool {
  match f.context().has_babel_tree() {
    true => e.is_in_optional_chain(),
    false => e.is_chain_root(),
  }
}

/// True if `callee`'s arguments are classes: `cn`, `cn.a`, `cn()`. The plugin's `isSortableExpression`.
fn is_class_function(callee: Expr<'_>, sort: &Sort, f: &Formatter<'_>) -> bool {
  if sort.functions.is_empty() {
    return false;
  }
  let mut node = callee;
  loop {
    if is_opaque_chain_node_to_plugin(node, f) {
      return false;
    }
    node = match node.kind() {
      ExprKind::Call(call) => call.callee(),
      ExprKind::Dot { obj, .. } | ExprKind::Index { obj, .. } => obj,
      ExprKind::Ident(_) => return as_str(node.text()).is_some_and(|it| sort.functions.has(it)),
      _ => return false,
    };
  }
}

/// Which ends of the string or template at `leaf` in `parent` can lose their whitespace, under the plugin's rules.
/// Returns `None` if it isn't sorted. The plugin sorts all strings and templates, however deep (`sortInside`), in an
/// attribute value or a function argument that takes classes, and the template tagged by such a function.
fn collapse_by_plugin<'a>(leaf: Span, parent: AstNodes<'a>, f: &Formatter<'a>) -> Option<Collapse> {
  let sort = f.options().tailwind.as_ref()?;
  let is_in = |span: Span| span.start <= leaf.start && leaf.end <= span.end;
  let mut enclosing: SmallVec<[Expr<'a>; 4]> = SmallVec::new();
  let (mut is_sorted, mut inner) = (false, None);
  for ancestor in parent.ancestors() {
    match ancestor {
      AstNodes::BinaryExpression(e) | AstNodes::TemplateLiteral(e) => enclosing.push(e),
      AstNodes::TaggedTemplateExpression(e) if inner.is_none() => {
        is_sorted = matches!(e.kind(), ExprKind::TaggedTemplate(call) if is_class_function(call.callee(), sort, f));
      }
      // The plugin only considers the nodes between the leaf and the innermost of these.
      AstNodes::JSXAttribute(attribute)
        if matches!(inner, None | Some(AstNodes::JSXExpressionContainer(_)))
          && (attribute.key()).is_some_and(|key| {
            is_class_attribute(f.source_text().text_for(&key.span(f.file())), sort)
          }) =>
      {
        is_sorted = true;
        break;
      }
      AstNodes::CallExpression(e) => {
        if let ExprKind::Call(call) = e.kind()
          && call.args().iter().any(|it| is_in(it.span()))
          && !(f.context().has_babel_tree() && e.is_in_optional_chain())
          && is_class_function(call.callee(), sort, f)
        {
          is_sorted = true;
          break;
        }
      }
      _ => {}
    }
    inner = Some(ancestor);
  }
  if !is_sorted {
    return None;
  }
  let texts = match f.context().has_babel_tree() {
    true => Texts::Sorted,
    false => Texts::Unseen,
  };
  enclosing.reverse();
  Some(collapse_among(&enclosing, leaf, sort, (true, texts)))
}

/// How much of a template's texts the plugin sees when it decides about the expressions between them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Texts {
  /// Nothing: TypeScript's tree doesn't have the positions it looks up, and in Vue it doesn't look.
  Unseen,
  /// It has already sorted them.
  Sorted,
}

/// Which ends of the string or template at `leaf` can lose their whitespace. `enclosing` is each `+` and each template
/// around it, outermost first. With `every_plus` all the `+`s count, as in the plugin's `canCollapseWhitespaceIn`.
/// Otherwise only the innermost does.
pub(crate) fn collapse_among(
  enclosing: &[Expr<'_>],
  leaf: Span,
  sort: &Sort,
  (every_plus, texts): (bool, Texts),
) -> Collapse {
  let is_in = |span: Span| span.start <= leaf.start && leaf.end <= span.end;
  // `collapse` is what the plugin removes. `free` is where nothing touches the leaf.
  let (mut collapse, mut free) = (Collapse::ALL, Collapse::ALL);
  if sort.preserve_whitespace {
    return collapse;
  }
  for e in enclosing {
    let template = match e.kind() {
      ExprKind::Binary { op: BinOp::Add, left, right } => {
        let outer = if every_plus { collapse } else { Collapse::ALL };
        collapse = outer.and(!is_in(right.span()), !is_in(left.span()));
        continue;
      }
      ExprKind::Template(template) => template,
      _ => continue,
    };
    let count = template.quasi_count();
    let mut expressions = template.exprs().iter().enumerate();
    let Some((index, expression)) = expressions.find(|it| is_in(it.1.span())) else {
      continue;
    };
    // The plugin looks at the texts after the expression, plus the one before it if nothing is between the `${` and
    // the expression. For the start it checks the start of each text.
    let touches_brace = template.quasi_span(index).end == expression.span().start;
    let seen = match texts {
      Texts::Unseen => count,
      _ => index + usize::from(!touches_brace),
    };
    let template_collapse = collapse;
    for i in seen..count {
      let raw = template.raw(i);
      let text = match (texts, as_str(raw)) {
        (Texts::Sorted, Some(raw_text)) => {
          let ends = ends_in_template(raw, (i == 0, i + 1 == count), template_collapse);
          Cow::Owned(sort.sorted_between(raw_text, ends).into_owned().into_bytes())
        }
        _ => Cow::Borrowed(raw),
      };
      collapse =
        collapse.and(starts_with_white_space(&text), i == index || ends_with_white_space(&text));
    }
    // So the plugin removes the space in `` `a${" b"}` ``, which merges `a` and `b` into one class. Here, a string
    // that touches a text keeps its space.
    let (before, following) = (template.raw(index), template.raw(index + 1));
    free = Collapse {
      start: ends_with_white_space(before) || (before.is_empty() && index == 0 && free.start),
      end: starts_with_white_space(following)
        || (following.is_empty() && index + 2 == count && free.end),
    };
  }
  collapse.and(free.start, free.end)
}

/// The arguments that the plugin's `sortTemplateLiteral` passes to `sortClasses` for `text`. `template_ends` is which
/// of the template's ends can lose their whitespace.
pub(crate) fn ends_in_template(
  text: &[u8],
  (is_first, is_last): (bool, bool),
  template_ends: Collapse,
) -> Ends {
  Ends {
    ignores_first: !is_first && !starts_with_white_space(text),
    ignores_last: !is_last && !ends_with_white_space(text),
    collapses_start: template_ends.start && is_first,
    collapses_end: template_ends.end && is_last,
  }
}

/// The output for the string literal `source`, which is at `span` in `parent`. `is_jsx` means it's an attribute's
/// value. Returns `None` if it isn't sorted.
pub(crate) fn sorted_string_literal<'a>(
  source: &'a [u8],
  is_jsx: bool,
  (span, parent): (Span, AstNodes<'a>),
  f: &Formatter<'a>,
) -> Option<Vec<u8>> {
  let collapse = collapse_by_plugin(span, parent, f)?;
  let normalized =
    FormatLiteralStringToken::new(source, is_jsx, StringLiteralParentKind::Expression)
      .clean_text(f)
      .into_text();
  let (sort, [quote, content @ .., _]) = (f.options().tailwind.as_ref()?, &*normalized) else {
    return None;
  };
  let ends = Ends { collapses_start: collapse.start, collapses_end: collapse.end, ..Ends::FREE };
  let mut printed = Vec::with_capacity(normalized.len());
  printed.push(*quote);
  printed.extend_from_slice(sort.sorted_between(as_str(content)?, ends).as_bytes());
  printed.push(*quote);
  Some(printed)
}

/// The output for `text`, one of a template's texts. `is_first` and `is_last` are its position among them. Returns
/// `None` if it isn't sorted.
pub(crate) fn sorted_template_text(
  text: &[u8],
  (is_first, is_last): (bool, bool),
  context: TailwindContext,
  sort: &Sort,
) -> Option<Vec<u8>> {
  let ends = ends_in_template(text, (is_first, is_last), context.outer_collapse);
  let text = as_str(text).filter(|_| context.sorts_template)?;
  Some(sort.sorted_between(text, ends).into_owned().into_bytes())
}

/// The language around an expression whose strings and templates hold classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(
  dead_code,
  reason = "the markup languages call `sorted_in_expression` and `sorted_in_file`"
)]
pub(crate) enum Host {
  /// A Vue binding: the plugin's `transformDynamicJsAttribute`.
  Vue,
  /// A Svelte expression: `transformSvelte`, which sorts every string and template and changes nothing else.
  Svelte,
}

fn is_concatenation(e: Expr<'_>) -> bool {
  matches!(e.kind(), ExprKind::Template(_) | ExprKind::Binary { op: BinOp::Add, .. })
}

/// Sorts the classes of a string or a template, a text at a time.
struct ClassSorter<'s> {
  sort: &'s Sort,
  host: Host,
  /// Replacements, as a span and its new text.
  changes: Vec<(Span, String)>,
}

impl ClassSorter<'_> {
  /// `texts` are the texts of the template or the string at `whole`, each with its span. `enclosing` is each `+` and
  /// template around it, outermost first.
  fn sort<'t>(
    &mut self,
    enclosing: &[Expr<'_>],
    whole: Span,
    texts: impl ExactSizeIterator<Item = (&'t [u8], Span)>,
  ) {
    let (collapse, tidies) = match self.host {
      Host::Vue => {
        (collapse_among(enclosing, whole, self.sort, (false, Texts::Unseen)), self.sort.tidies())
      }
      Host::Svelte => {
        let tidies =
          crate::tailwind::Tidies { collapses_white_space: false, removes_duplicates: false };
        (Collapse::ALL, tidies)
      }
    };
    let count = texts.len();
    for (index, (text, span)) in texts.enumerate() {
      let Some(content) = as_str(text) else { continue };
      let ends = ends_in_template(text, (index == 0, index + 1 == count), collapse);
      let sorted = self.sort.sorted_with(content, ends, tidies);
      if sorted != content {
        self.changes.push((span, sorted.into_owned()));
      }
    }
  }

  /// `span` covers a string with its quotes, or a template without substitutions.
  fn sort_literal(&mut self, file: &File<'_>, enclosing: &[Expr<'_>], span: Span) {
    if let [b'"' | b'\'' | b'`', content @ .., _] = file.slice(span) {
      let inner = Span::new(span.start + 1, span.end - 1);
      self.sort(enclosing, span, std::iter::once((content, inner)));
    }
  }
}

/// Each `+` and template around the node `id`, outermost first.
fn enclosing_of<'a>(file: &'a File<'a>, id: u32) -> Vec<Expr<'a>> {
  let mut enclosing = Vec::new();
  let mut at = id;
  loop {
    let parent = file.parent_id(at);
    if parent == at || parent >= file.node_count() {
      break;
    }
    at = parent;
    if let Some(Node::Expr(e)) = Node::of(file, at)
      && is_concatenation(e)
    {
      enclosing.push(e);
    }
  }
  enclosing.reverse();
  enclosing
}

/// Replacements that sort the classes in the strings and templates of `file`, as `prettier-plugin-tailwindcss` does
/// in `host`: each a span of `file` and its new text, in source order. Nothing if the file has errors.
pub(crate) fn sorted_in_file<'a>(
  file: &'a File<'a>,
  sort: &Sort,
  host: Host,
) -> Vec<(Span, String)> {
  let mut sorter = ClassSorter { sort, host, changes: Vec::new() };
  if file.has_parse_errors() {
    return sorter.changes;
  }
  for id in 0..file.node_count() {
    match Node::of(file, id) {
      Some(Node::Expr(e)) => match e.kind() {
        ExprKind::String(_) if !e.is_jsx_text() => {
          sorter.sort_literal(file, &enclosing_of(file, id), e.span())
        }
        ExprKind::Template(template) => {
          let count = template.quasi_count();
          let text = |index: usize| {
            let span = template.quasi_span(index);
            let end = span.end - if index + 1 == count { 1 } else { 2 };
            (template.raw(index), Span::new(span.start + 1, end))
          };
          sorter.sort(&enclosing_of(file, id), e.span(), (0..count).map(text));
        }
        _ => {}
      },
      Some(Node::Prop(property)) => {
        if let Some(key) = property.key()
          && matches!(key.kind(), KeyKind::String(_) | KeyKind::ComputedString(_))
        {
          sorter.sort_literal(file, &enclosing_of(file, id), key.inner_span(file));
        }
      }
      _ => {}
    }
  }
  sorter.changes.sort_by_key(|it| it.0.start);
  sorter.changes
}

/// Does what `prettier-plugin-tailwindcss` does to `code`, an expression in markup: in a Vue binding, its
/// `transformDynamicJsAttribute`. Returns `None` if nothing changes or it doesn't parse.
#[allow(dead_code, reason = "the markup languages call it")]
pub(crate) fn sorted_in_expression(code: &str, sort: &Sort, host: Host) -> Option<String> {
  use crate::js::template::{SourceType, Syntax, parse, paths_of};
  const BEFORE: &str = "let __prettier_temp__ = ";
  let source = format!("{BEFORE}{code}");
  let allocator = oxc_allocator::Allocator::default();
  let changes = paths_of(Syntax::BabelTs, code).iter().find_map(|path| {
    let (file, _) = parse(&allocator, &source, path, false, SourceType::Module, true)?;
    let file = &file;
    (!file.has_parse_errors()).then(|| sorted_in_file(file, sort, host))
  })?;
  if changes.is_empty() {
    return None;
  }
  let (mut sorted, mut from) = (String::with_capacity(code.len()), BEFORE.len());
  for (span, text) in changes {
    sorted.push_str(source.get(from..span.start as usize)?);
    sorted.push_str(&text);
    from = span.end as usize;
  }
  sorted.push_str(source.get(from..)?);
  Some(sorted)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::tailwind::Tailwind;
  use std::sync::Arc;

  fn sorted(code: &str, host: Host) -> Option<String> {
    sorted_in_expression(code, &Sort::new(Arc::new(Tailwind::default())), host)
  }

  #[test]
  fn sorts_the_strings_of_a_vue_binding() {
    assert_eq!(
      sorted("['p-4 m-2', { 'flex block': a }]", Host::Vue).as_deref(),
      Some("['m-2 p-4', { 'block flex': a }]")
    );
    assert_eq!(sorted("`p-4 m-2 ${a} flex`", Host::Vue).as_deref(), Some("`m-2 p-4 ${a} flex`"));
    assert_eq!(sorted("'p-4 ' + a + ' m-2 flex'", Host::Vue), None);
    assert_eq!(
      sorted("a ? '  p-4  m-2 ' : 'flex block'", Host::Vue).as_deref(),
      Some("a ? 'm-2 p-4' : 'block flex'")
    );
    assert_eq!(sorted("a(", Host::Vue), None);
  }

  #[test]
  fn keeps_the_white_space_of_a_svelte_expression() {
    assert_eq!(sorted("'p-4  m-2 m-2'", Host::Svelte).as_deref(), Some("'m-2  m-2 p-4'"));
  }
}
