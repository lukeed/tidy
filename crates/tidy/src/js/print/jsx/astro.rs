//! An Astro template: prettier-plugin-astro's printer around Prettier's JSX printer, which reads what the template's
//! TSX doesn't say from [`Facts`].

use super::opening_element::FormatOpeningElement;
use super::write_jsx_closing_element;
use crate::astro::{Content, Facts, Kind};
use crate::js::base::*;
use crate::js::embed::doc::{Texts, Writer, write_string};
use crate::js::format::format_node;
use crate::js::utils::suppressed::FormatSuppressedNode;
use crate::js::{format_args, write};

/// The template's facts, if `f` prints an Astro template.
#[inline]
pub(crate) fn facts<'a>(f: &Formatter<'a>) -> Option<&'a Facts<'a>> {
  f.context().file().astro
}

/// Writes the template of an Astro component: the root fragment's children, without its tags and indent.
pub(crate) fn write_astro_template<'a>(file: &'a File<'a>, f: &mut Formatter<'a>) {
  let Some(statement) = file.body().iter().next() else { return };
  let StmtKind::Expr(e) = statement.kind() else { return };
  if let ExprKind::Jsx(jsx) = e.kind() {
    super::element::write_astro_root(e, jsx, f);
  }
}

fn write_text<'a>(text: &'a str, f: &mut Formatter<'a>) {
  write_string(text.as_bytes(), crate::doc::width(text) as u32, f);
}

/// Writes the child `e`, whose braces or tags span `span`, if the template prints it its own way: copied after
/// `<!-- prettier-ignore -->`, a comment, or the doctype.
pub(crate) fn write_child<'a>(
  e: Expr<'a>,
  span: Span,
  facts: &'a Facts<'a>,
  f: &mut Formatter<'a>,
) -> bool {
  if facts.is_ignored(span.start) {
    match e.jsx_container_span() {
      Some(_) => {
        format_node(AstNodes::JSXExpressionContainer(e), f, |f| FormatSuppressedNode(span).fmt(f))
      }
      None => format_node(e.as_ast_nodes(), f, |f| FormatSuppressedNode(span).fmt(f)),
    }
    return true;
  }
  if e.jsx_container_span().is_none() {
    return false;
  }
  match facts.note(span.start, &[Kind::Comment, Kind::Doctype]) {
    Some(note) if note.kind == Kind::Comment => {
      write_text(facts.text(note.start, note.end), f);
      true
    }
    Some(note) => {
      write_text(facts.doctype(note.start), f);
      true
    }
    None => false,
  }
}

/// Writes the element `e` if its content prints in place of its children: an embedded script or style sheet, or raw
/// text. Returns false otherwise.
pub(crate) fn write_element<'a>(
  e: Expr<'a>,
  jsx: Jsx<'a>,
  facts: &'a Facts<'a>,
  f: &mut Formatter<'a>,
) -> bool {
  let span = e.span();
  let node = e.as_ast_nodes();
  if facts.is_ignored(span.start) {
    format_node(node, f, |f| FormatSuppressedNode(span).fmt(f));
    return true;
  }
  let Some(content) = facts.content(span.start) else { return false };
  let Some(closing) = jsx.closing_span() else { return false };
  format_node(node, f, |f| write_content(e, jsx, closing, content, facts, f));
  true
}

fn write_content<'a>(
  e: Expr<'a>,
  jsx: Jsx<'a>,
  closing: Span,
  content: &'a Content<'a>,
  facts: &'a Facts<'a>,
  f: &mut Formatter<'a>,
) {
  let opening = FormatOpeningElement { expr: e, jsx };
  let format_closing = format_with(|f| {
    if let Some(name) = jsx.close_tag() {
      write_jsx_closing_element(name, f);
    }
  });
  match content {
    Content::Verbatim { group: grouped } => {
      let source = facts.text(jsx.opening_span().end, closing.start);
      let verbatim = format_with(|f| {
        write!(f, opening);
        write_text(source, f);
        write!(f, format_closing);
      });
      match grouped {
        true => write!(f, group(&verbatim)),
        false => write!(f, verbatim),
      }
    }
    _ => {
      let body = format_with(|f| match content {
        Content::Script(program) => program.write(f),
        Content::Sheet(sheet) => write_sheet(sheet, f),
        Content::Text(text) => write_lines(text, f),
        Content::Verbatim { .. } => {}
      });
      write!(
        f,
        [
          opening,
          indent(&format_args!(hard_line_break(), body)),
          hard_line_break(),
          format_closing
        ]
      );
    }
  }
}

/// Writes the lines of `text`, which another formatter printed, each at the indent.
fn write_lines<'a>(text: &'a str, f: &mut Formatter<'a>) {
  let mut lines = text.split('\n').peekable();
  let mut blank = false;
  while let Some(line) = lines.next() {
    if !line.is_empty() {
      if blank {
        write!(f, empty_line());
      }
      write_text(line, f);
    }
    blank = line.is_empty() && lines.peek().is_some();
    if !line.is_empty() && lines.peek().is_some_and(|next| !next.is_empty()) {
      write!(f, hard_line_break());
    }
  }
}

/// The texts of a style sheet, as they are.
struct Plain;

impl<'a> Texts<'a> for Plain {
  fn write(&mut self, text: &str, width: u32, f: &mut Formatter<'a>) {
    write_string(text.as_bytes(), width, f);
  }
}

/// `markAsRoot(group(replaceEndOfLine(content, dedentToRoot(hardline)), { shouldBreak: true }))`
fn write_sheet(sheet: &crate::css::Document, f: &mut Formatter<'_>) {
  let bump = bumpalo::Bump::new();
  let mut docs = crate::doc::Docs::new(&bump);
  let root = docs.align(crate::doc::Align::Mark);
  sheet.write_lines(&mut docs);
  docs.close(root);
  Writer::new(&docs, 1, true).write(1, docs.len(), &mut Plain, f);
}

/// Writes `attribute` if the template prints it its own way: `{name}` and `` name=`...` ``, and the form that
/// `astroAllowShorthand` asks for.
pub(crate) fn write_attribute<'a>(
  attribute: Prop<'a>,
  facts: &'a Facts<'a>,
  f: &mut Formatter<'a>,
) -> bool {
  let Some(value) = attribute.value() else { return false };
  let Some(braces) = value.jsx_container_span() else { return false };
  let is_identifier = matches!(value.kind(), ExprKind::Ident(_));
  if facts.note(braces.start, &[Kind::Shorthand]).is_some() {
    let name = value.text();
    match facts.shorthand != Some(false) || !is_identifier {
      true => write!(f, ["{", value, "}"]),
      false => write!(f, [text(name), "={", value, "}"]),
    }
    return true;
  }
  let Some(key) = attribute.key() else { return false };
  let name = f.source_text().text_for(&key.span(f.file()));
  if facts.note(braces.start + 1, &[Kind::Backtick]).is_some() {
    write!(f, [text(name), "=", value]);
    return true;
  }
  if facts.shorthand == Some(true) && is_identifier && value.text() == name {
    write!(f, ["{", value, "}"]);
    return true;
  }
  false
}

/// Whether the braces at `span` are a comment or the doctype, which aren't expressions to Prettier.
pub(crate) fn is_not_expression(span: Span, facts: &Facts<'_>) -> bool {
  facts.note(span.start, &[Kind::Comment, Kind::Doctype]).is_some()
}
