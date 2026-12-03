//! An Astro template: prettier-plugin-astro's printer around Prettier's JSX printer, which reads what the template's
//! TSX doesn't say from [`Facts`].

use super::opening_element::FormatOpeningElement;
use super::write_jsx_closing_element;
use crate::astro::{Attribute, Claimed, Content, Facts, Item, Kind, Separator};
use crate::js::base::*;
use crate::js::embed::doc::{Texts, Writer, write_string};
use crate::js::format::format_node;
use crate::js::ir::element::LineMode;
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
  if let Some(content) = facts.content(span.start)
    && let Some(closing) = jsx.closing_span()
  {
    format_node(node, f, |f| write_content(e, jsx, closing, content, facts, f));
    return true;
  }
  if jsx.is_fragment() {
    return false;
  }
  let Some(claimed) = facts.claimed(span.start) else { return false };
  format_node(node, f, |f| write_claimed_element(e, jsx, claimed, false, facts, f));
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
    Content::Margin(text) => {
      let lines = format_with(|f| write_at_margin(text, f));
      write!(f, [opening, lines, hard_line_break(), format_closing]);
    }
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
        Content::Verbatim { .. } | Content::Margin(_) => {}
      });
      match facts.is_flush(e.span().start) {
        true => write!(f, [opening, hard_line_break(), body, hard_line_break(), format_closing]),
        false => write!(
          f,
          [
            opening,
            indent(&format_args!(hard_line_break(), body)),
            hard_line_break(),
            format_closing
          ]
        ),
      }
    }
  }
}

/// Writes `text`, which another formatter or the hook printed with the indent on each line after the first.
fn write_lines<'a>(text: &'a str, f: &mut Formatter<'a>) {
  write_text(text, f);
}

/// Writes each line of `text` on a line of its own that starts at the margin, whatever the indentation around it.
fn write_at_margin<'a>(text: &'a str, f: &mut Formatter<'a>) {
  let mut after_blank = false;
  for line in text.lines() {
    if line.trim().is_empty() {
      after_blank = true;
      continue;
    }
    let line = format_with(move |f| write_text(line, f));
    match std::mem::take(&mut after_blank) {
      true => write!(f, [dedent_to_root(&format_args!(empty_line(), line))]),
      false => write!(f, [dedent_to_root(&format_args!(hard_line_break(), line))]),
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
  if let Some(value) = facts.attribute(attribute.span().start) {
    write_value(value, f);
    return true;
  }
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

/// `printChildren`'s modes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
  /// In a group with the indent and the edges.
  Default,
  /// The fill only.
  Fill,
  /// The fill only, and the last child lends its `/>`.
  FillLending,
  /// The indent and the edges, without a group.
  Loose,
}

fn separator(separator: Separator) -> Option<FormatElement> {
  match separator {
    Separator::None => None,
    Separator::Soft => Some(FormatElement::Line(LineMode::Soft)),
    Separator::Space => Some(FormatElement::Line(LineMode::SoftOrSpace)),
    Separator::Break => Some(FormatElement::Line(LineMode::Hard)),
    Separator::Blank => Some(FormatElement::Line(LineMode::Empty)),
  }
}

/// The children of `jsx` that aren't text, by where their braces or tags start.
fn nodes_of<'a>(jsx: Jsx<'a>) -> rustc_hash::FxHashMap<u32, Expr<'a>> {
  let nodes = jsx.children_with_whitespace().filter_map(|child| match child {
    JsxChild::Expr(e) => Some((e.jsx_container_span().unwrap_or_else(|| e.span()).start, e)),
    JsxChild::Whitespace(_) => None,
  });
  nodes.collect()
}

/// Writes the children of `jsx` as the plugin's `printChildren` does, with `suffix` after the last.
fn write_children<'a>(
  jsx: Jsx<'a>,
  claimed: &'a Claimed,
  mode: Mode,
  suffix: Option<&'a [u8]>,
  facts: &'a Facts<'a>,
  f: &mut Formatter<'a>,
) {
  if claimed.items.is_empty() {
    if claimed.space {
      write!(f, " ");
    }
    return;
  }
  let last = claimed.items.len() - 1;
  let lends = |position: usize| {
    claimed.lenders.get(position + 1).copied().unwrap_or(false)
      || (mode == Mode::FillLending && position == last)
  };
  let nodes = nodes_of(jsx);
  let body = format_with(|f| {
    f.write_element(FormatElement::Tag(Tag::StartFill));
    f.write_element(FormatElement::Tag(Tag::StartEntry));
    let separate = |line: Option<FormatElement>, f: &mut Formatter<'a>| {
      if let Some(line) = line {
        f.write_element(FormatElement::Tag(Tag::EndEntry));
        f.write_element(FormatElement::Tag(Tag::StartEntry));
        f.write_element(line);
        f.write_element(FormatElement::Tag(Tag::EndEntry));
        f.write_element(FormatElement::Tag(Tag::StartEntry));
      }
    };
    for (position, item) in claimed.items.iter().enumerate() {
      if position > 0 {
        match claimed.lenders[position] {
          true => {
            separate(Some(FormatElement::Line(LineMode::Soft)), f);
            write!(f, ">");
          }
          false => separate(separator(claimed.separators[position]), f),
        }
      }
      match *item {
        Item::Words(start, end) => {
          let text = facts.text(start, end);
          let words = text.split(['\t', '\n', '\x0C', '\r', ' ']);
          for (index, word) in words.filter(|it| !it.is_empty()).enumerate() {
            if index > 0 {
              separate(Some(FormatElement::Line(LineMode::SoftOrSpace)), f);
            }
            write_text(word, f);
          }
        }
        Item::Node(start) => {
          let Some(&child) = nodes.get(&start) else { continue };
          match lends(position) {
            true => write_lending(child, facts, f),
            false => write!(f, super::FormatJsxChild(child)),
          }
        }
      }
    }
    if let Some(suffix) = suffix {
      write!(f, ["</", text(suffix)]);
    }
    f.write_element(FormatElement::Tag(Tag::EndEntry));
    f.write_element(FormatElement::Tag(Tag::EndFill));
  });
  if claimed.is_root || matches!(mode, Mode::Fill | Mode::FillLending) {
    return write!(f, body);
  }
  let edges = claimed.separators.len() - 1;
  let (first, end) = (separator(claimed.separators[0]), separator(claimed.separators[edges]));
  let content = format_with(|f| {
    let inner = format_with(|f| {
      if let Some(line) = first {
        f.write_element(line);
      }
      write!(f, body);
    });
    write!(f, indent(&inner));
    if let Some(line) = end {
      f.write_element(line);
    }
  });
  match mode {
    Mode::Loose => write!(f, content),
    _ => write!(f, group(&content).should_expand(claimed.forces_break)),
  }
}

/// Writes a child that holds back its closing `>`, or its `/>`, for the next to carry.
fn write_lending<'a>(e: Expr<'a>, facts: &'a Facts<'a>, f: &mut Formatter<'a>) {
  let ExprKind::Jsx(jsx) = e.kind() else { return write!(f, super::FormatJsxChild(e)) };
  if jsx.is_self_closing() {
    return write_opening(e, jsx, End::Head, f);
  }
  match facts.claimed(e.span().start) {
    Some(claimed) => {
      format_node(e.as_ast_nodes(), f, |f| write_claimed_element(e, jsx, claimed, true, facts, f));
    }
    None => write!(f, super::FormatJsxChild(e)),
  }
}

/// The name in the closing tag, as written: `jsxNameOf`.
fn closing_name<'a>(jsx: Jsx<'a>) -> Option<&'a [u8]> {
  jsx.close_tag().map(|name| name.text())
}

/// Writes an element whose children the plugin prints.
fn write_claimed_element<'a>(
  e: Expr<'a>,
  jsx: Jsx<'a>,
  claimed: &'a Claimed,
  lending: bool,
  facts: &'a Facts<'a>,
  f: &mut Formatter<'a>,
) {
  let tag = closing_name(jsx);
  let head = format_with(|f| write_opening(e, jsx, End::Head, f));
  match (claimed.dangling, tag) {
    (Some(true), Some(tag)) => {
      let body = format_with(|f| write_children(jsx, claimed, Mode::FillLending, None, facts, f));
      let inner = format_args!(soft_line_break(), ">", body);
      let content = format_with(|f| {
        write!(f, [head, indent(&inner), soft_line_break_or_space(), "/>", "</", text(tag)]);
        if !lending {
          write!(f, ">");
        }
      });
      write!(f, group(&content).should_expand(claimed.forces_break));
    }
    (Some(false), Some(tag)) => {
      let body = format_with(|f| write_children(jsx, claimed, Mode::Fill, Some(tag), facts, f));
      let inner = format_args!(soft_line_break(), ">", body);
      let content = format_with(|f| {
        write!(f, [head, indent(&inner)]);
        if !lending {
          write!(f, [soft_line_break(), ">"]);
        }
      });
      write!(f, group(&content).should_expand(claimed.forces_break));
    }
    _ => {
      let content = format_with(|f| {
        write_opening(e, jsx, End::Full, f);
        write_children(jsx, claimed, Mode::Loose, None, facts, f);
        match (lending, tag) {
          (true, Some(tag)) => write!(f, ["</", text(tag)]),
          _ => {
            if let Some(name) = jsx.close_tag() {
              write_jsx_closing_element(name, f);
            }
          }
        }
      });
      write!(f, group(&content).should_expand(claimed.forces_break));
    }
  }
}

/// What an opening tag ends with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
  /// `>` or `/>`, as Prettier prints them.
  Full,
  /// Nothing: the tag up to its last attribute.
  Head,
}

/// The one attribute of an element, if it's a string on one line: `printBreakableOpeningTag`'s case.
fn breakable_attribute<'a>(jsx: Jsx<'a>) -> Option<Prop<'a>> {
  let attributes = jsx.attrs();
  if attributes.len() != 1 {
    return None;
  }
  let attribute = attributes.first()?;
  let value = attribute.value()?;
  let is_string = attribute.kind() != PropKind::Spread
    && value.jsx_container_span().is_none()
    && matches!(value.kind(), ExprKind::String(_));
  (is_string && !value.text().contains(&b'\n')).then_some(attribute)
}

/// Writes an opening tag the plugin's way, for `compressHTML` but `"jsx"`, if it isn't Prettier's: one with a single
/// string attribute, which breaks before the attribute.
pub(crate) fn write_breakable_opening<'a>(
  e: Expr<'a>,
  jsx: Jsx<'a>,
  f: &mut Formatter<'a>,
) -> bool {
  let Some(facts) = facts(f) else { return false };
  if facts.settings.mode == crate::astro::Compress::Jsx || breakable_attribute(jsx).is_none() {
    return false;
  }
  write_opening(e, jsx, End::Full, f);
  true
}

/// Writes an opening tag as Prettier's `printJsxOpeningElement` lays it out, and the plugin's
/// `printBreakableOpeningTag`: the name and attributes in a group with the end, or without it.
fn write_opening<'a>(e: Expr<'a>, jsx: Jsx<'a>, end: End, f: &mut Formatter<'a>) {
  let attributes = jsx.attrs();
  let is_self_closing = jsx.is_self_closing();
  let open = format_args!(
    "<",
    jsx.tag().map(super::FormatJsxName),
    crate::js::print::type_parameters::type_arguments(jsx.type_args(), Node::Expr(e))
  );
  if attributes.is_empty() && is_self_closing {
    return match end {
      End::Full => write!(f, [open, " />"]),
      End::Head => write!(f, open),
    };
  }
  let bracket_same_line = f.options().bracket_same_line.value();
  let breakable = breakable_attribute(jsx).is_some();
  let line = match f.options().attribute_position {
    AttributePosition::Multiline if attributes.len() > 1 => FormatElement::Line(LineMode::Hard),
    _ => FormatElement::Line(LineMode::SoftOrSpace),
  };
  let multiline_string = attributes.iter().any(|attribute| {
    attribute.value().is_some_and(|value| {
      value.jsx_container_span().is_none()
        && matches!(value.kind(), ExprKind::String(_))
        && value.text().contains(&b'\n')
    })
  });
  let content = format_with(|f| {
    write!(f, open);
    let list = format_with(|f| {
      let mut previous: Option<Prop<'a>> = None;
      for attribute in attributes {
        match previous.replace(attribute) {
          Some(previous)
            if crate::js::text::is_next_line_empty(
              f.source_text().as_bytes(),
              previous.span().end as usize,
            ) =>
          {
            write!(f, empty_line());
          }
          _ => f.write_element(line),
        }
        write!(f, attribute);
      }
    });
    write!(f, indent(&list));
    if end == End::Head {
      return;
    }
    match (is_self_closing, breakable) {
      (true, true) if bracket_same_line => write!(f, " />"),
      (true, _) => write!(f, [soft_line_break_or_space(), "/>"]),
      (false, _) if attributes.is_empty() => write!(f, ">"),
      (false, _) if bracket_same_line => write!(f, ">"),
      (false, _) => write!(f, [soft_line_break(), ">"]),
    }
  });
  write!(f, group(&content).should_expand(multiline_string && !breakable));
}

/// Writes the children of the fragment `jsx` if the plugin prints them. Returns false otherwise.
pub(crate) fn write_fragment_children<'a>(
  e: Expr<'a>,
  jsx: Jsx<'a>,
  f: &mut Formatter<'a>,
) -> bool {
  let Some(facts) = facts(f) else { return false };
  let Some(claimed) = facts.claimed(e.span().start) else { return false };
  write_children(jsx, claimed, Mode::Default, None, facts, f);
  true
}

/// Writes a `srcset` or a `style` as the plugin formats them.
fn write_value<'a>(value: &'a Attribute, f: &mut Formatter<'a>) {
  match value {
    Attribute::Srcset(Some(entries), _) => {
      let list = format_with(|f| {
        for (index, (url, descriptor, padding)) in entries.iter().enumerate() {
          if index > 0 {
            write!(f, [",", soft_line_break_or_space()]);
          }
          write_text(url, f);
          if !descriptor.is_empty() {
            let spaces =
              format_with(|f| f.write_built_text(|out| out.resize(out.len() + *padding, b' ')));
            write!(f, [if_group_breaks(&spaces), if_group_fits_on_line(&" ")]);
            write_text(descriptor, f);
          }
        }
      });
      let inner = format_args!(soft_line_break(), list);
      write!(f, ["srcset=\"", group(&format_args!(indent(&inner), soft_line_break())), "\""]);
    }
    Attribute::Srcset(None, raw) => {
      write!(f, "srcset=\"");
      write_text(raw, f);
      write!(f, "\"");
    }
    Attribute::Style(sheet) => {
      let declarations = format_with(|f| {
        let bump = bumpalo::Bump::new();
        let mut docs = crate::doc::Docs::new(&bump);
        sheet.write(&mut docs);
        Writer::new(&docs, 0, false).write(1, docs.len(), &mut Escaped, f);
      });
      let inner = format_args!(soft_line_break(), declarations);
      write!(f, ["style=\"", group(&format_args!(indent(&inner), soft_line_break())), "\""]);
    }
  }
}

/// The texts of a `style`'s declarations, with `&quot;` for each `"`: `escapeQuotes`.
struct Escaped;

impl<'a> Texts<'a> for Escaped {
  fn write(&mut self, text: &str, width: u32, f: &mut Formatter<'a>) {
    let quotes = text.matches('"').count() as u32;
    write_string(text.replace('"', "&quot;").as_bytes(), width + 5 * quotes, f);
  }
}
