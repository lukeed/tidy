//! The plugin's docs. The plugin edits them after it builds them (`trim`, `trimRight`, `childDocs.pop()`), so they
//! stay in its representation until the whole component is printed, and only then are they written to the `ir`
//! document.

use super::writer::Writer;
use crate::stack::Stack;
use bumpalo::Bump;
use bumpalo::collections::Vec as BumpVec;
use smallvec::{SmallVec, smallvec};

/// Code in another language. It's formatted when the doc is written.
#[derive(Debug, Copy, Clone)]
pub(crate) enum Code<'a> {
  /// `embed`'s result for a node with `isJS`.
  Js(Js<'a>),
  /// `textToDoc(content, { parser })`, minus trailing line breaks.
  Body { content: &'a [u8], parser: Parser },
}

/// The parsers for `<script>` and `<style>` content.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum Parser {
  TypeScript,
  BabelTs,
  Json,
  Css,
  Scss,
  Less,
  /// Sass's indented syntax, which prints at the margin.
  Sass,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum JsKind {
  /// `forceIntoExpression`
  Expression,
  /// `asStatement`
  Statement,
  /// `asFunction`: a name and parameters.
  Function,
}

/// The `{` of a tag.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum Brace {
  InMarkup,
  /// In the value of an attribute, or in a `<textarea>`.
  InValue,
}

#[derive(Debug, Copy, Clone)]
pub(crate) struct Js<'a> {
  /// `getText(node, options, true)`
  pub(crate) text: &'a [u8],
  pub(crate) kind: JsKind,
  /// `forceSingleQuote`
  pub(crate) has_single_quotes: bool,
  /// `forceSingleLine`
  pub(crate) is_on_one_line: bool,
  /// `removeParentheses`
  pub(crate) remove_parentheses: bool,
  /// Svelte resumes parsing right where the code ends and doesn't allow a comment there: `{#each a}`.
  pub(crate) forbids_trailing_comment: bool,
  /// Set if the code comes right after a `{`.
  pub(crate) follows: Option<Brace>,
}

/// Everything in it is in an arena, which frees it without visiting it, however deeply it nests.
#[derive(Debug)]
pub(crate) enum Doc<'a> {
  /// A string. Prettier doesn't look inside it.
  Text(&'a [u8]),
  Token(&'static str),
  List(&'a mut [Doc<'a>]),
  Group(&'a mut Doc<'a>),
  Indent(&'a mut Doc<'a>),
  Dedent(&'a mut Doc<'a>),
  LineSuffix(&'a mut Doc<'a>),
  Fill(&'a mut [Doc<'a>]),
  Line,
  Softline,
  Hardline,
  Literalline,
  BreakParent,
  Code(&'a Code<'a>),
}

pub(crate) type Docs<'a> = BumpVec<'a, Doc<'a>>;

pub(crate) trait Contents<'a> {
  fn into_slice(self, arena: Arena<'a>) -> &'a mut [Doc<'a>];
}

impl<'a, const N: usize> Contents<'a> for [Doc<'a>; N] {
  fn into_slice(self, arena: Arena<'a>) -> &'a mut [Doc<'a>] {
    arena.0.alloc(self)
  }
}

impl<'a> Contents<'a> for Docs<'a> {
  fn into_slice(self, _: Arena<'a>) -> &'a mut [Doc<'a>] {
    self.into_bump_slice_mut()
  }
}

#[derive(Copy, Clone)]
pub(crate) struct Arena<'a>(pub(crate) &'a Bump);

impl<'a> Arena<'a> {
  pub(crate) fn docs(self, len: usize) -> Docs<'a> {
    BumpVec::with_capacity_in(len, self.0)
  }

  pub(crate) fn docs_of<const N: usize>(self, docs: [Doc<'a>; N]) -> Docs<'a> {
    BumpVec::from_iter_in(docs, self.0)
  }

  pub(crate) fn keep(self, text: &[u8]) -> &'a [u8] {
    self.0.alloc_slice_copy(text)
  }

  pub(crate) fn list(self, contents: impl Contents<'a>) -> Doc<'a> {
    Doc::List(contents.into_slice(self))
  }

  pub(crate) fn fill(self, contents: Docs<'a>) -> Doc<'a> {
    Doc::Fill(contents.into_slice(self))
  }

  pub(crate) fn group(self, contents: impl Contents<'a>) -> Doc<'a> {
    self.group_of(self.list(contents))
  }

  pub(crate) fn group_of(self, contents: Doc<'a>) -> Doc<'a> {
    Doc::Group(self.0.alloc(contents))
  }

  pub(crate) fn indent(self, contents: impl Contents<'a>) -> Doc<'a> {
    Doc::Indent(self.0.alloc(self.list(contents)))
  }

  pub(crate) fn dedent(self, contents: Doc<'a>) -> Doc<'a> {
    Doc::Dedent(self.0.alloc(contents))
  }

  pub(crate) fn line_suffix(self, contents: impl Contents<'a>) -> Doc<'a> {
    Doc::LineSuffix(self.0.alloc(self.list(contents)))
  }

  pub(crate) fn code(self, code: Code<'a>) -> Doc<'a> {
    Doc::Code(self.0.alloc(code))
  }
}

/// What [`Doc::all`] does with a doc.
enum Check {
  Is(bool),
  /// It's up to its children.
  Children,
}

impl<'a> Doc<'a> {
  pub(crate) const EMPTY: Doc<'a> = Doc::Token("");

  fn children(&self) -> &[Doc<'a>] {
    match self {
      Doc::List(parts) | Doc::Fill(parts) => parts,
      Doc::Group(contents)
      | Doc::Indent(contents)
      | Doc::Dedent(contents)
      | Doc::LineSuffix(contents) => std::slice::from_ref(&**contents),
      _ => &[],
    }
  }

  /// True if `check` accepts this doc and all the children that it asks for.
  fn all(&self, check: impl Fn(&Doc<'a>) -> Check) -> bool {
    let mut rest: SmallVec<[std::slice::Iter<'_, Doc<'a>>; 8]> =
      smallvec![std::slice::from_ref(self).iter()];
    while let Some(docs) = rest.last_mut() {
      let Some(doc) = docs.next() else {
        rest.pop();
        continue;
      };
      match check(doc) {
        Check::Is(true) => {}
        Check::Is(false) => return false,
        Check::Children => rest.push(doc.children().iter()),
      }
    }
    true
  }

  /// Its string, if it's `Text` or `Token`.
  fn as_string(&self) -> Option<&[u8]> {
    match self {
      Doc::Text(text) => Some(text),
      Doc::Token(text) => Some(text.as_bytes()),
      _ => None,
    }
  }

  /// `isLine`
  pub(crate) fn is_line(&self) -> bool {
    self.all(|doc| match doc {
      Doc::List(_) => Check::Children,
      _ => Check::Is(matches!(doc, Doc::Line | Doc::Softline | Doc::Hardline)),
    })
  }

  /// `isEmptyDoc`
  pub(crate) fn is_empty(&self) -> bool {
    self.all(|doc| match doc {
      Doc::Text(text) => Check::Is(text.is_empty()),
      Doc::Token(text) => Check::Is(text.is_empty()),
      Doc::Line | Doc::Softline => Check::Is(true),
      Doc::List(parts) => Check::Is(parts.is_empty()),
      Doc::Hardline | Doc::Literalline | Doc::BreakParent | Doc::Code(_) => Check::Is(false),
      _ => Check::Children,
    })
  }

  /// True for the docs that the plugin trims from a fragment: a line, an all-whitespace string or `breakParent`.
  pub(crate) fn is_fragment_whitespace(&self) -> bool {
    self.is_line()
      || matches!(self, Doc::BreakParent)
      || (self.as_string())
        .is_some_and(|it| it.iter().all(|byte| matches!(byte, b'\t' | b'\n' | 0x0C | b'\r' | b' ')))
  }

  /// True if it prints nothing at all.
  fn prints_nothing(&self) -> bool {
    self.all(|doc| match doc {
      Doc::Text(text) => Check::Is(text.is_empty()),
      Doc::Token(text) => Check::Is(text.is_empty()),
      Doc::Line
      | Doc::Softline
      | Doc::Hardline
      | Doc::Literalline
      | Doc::BreakParent
      | Doc::Code(_) => Check::Is(false),
      _ => Check::Children,
    })
  }

  /// Replaces each piece of code that's only an identifier with its text. Returns false if there's any other code.
  pub(crate) fn replace_identifier_code_with_text(&mut self) -> bool {
    let mut rest: Vec<&mut Doc<'a>> = vec![self];
    while let Some(doc) = rest.pop() {
      match doc {
        Doc::List(parts) | Doc::Fill(parts) => rest.extend(parts.iter_mut()),
        Doc::Group(contents)
        | Doc::Indent(contents)
        | Doc::Dedent(contents)
        | Doc::LineSuffix(contents) => rest.push(contents),
        Doc::Code(code) => match code {
          Code::Js(js)
            if js.kind == JsKind::Expression && crate::js::strings::is_identifier(js.text) =>
          {
            *doc = Doc::Text(js.text);
          }
          _ => return false,
        },
        _ => {}
      }
    }
    true
  }

  /// `getParts`
  fn parts_mut<'d>(&'d mut self) -> Option<&'d mut &'a mut [Doc<'a>]> {
    let mut doc = self;
    loop {
      match doc {
        Doc::List(parts) | Doc::Fill(parts) => return Some(parts),
        Doc::Group(contents) => doc = contents,
        _ => return None,
      }
    }
  }
}

/// Shortens `group` to `range`. True if what that removes is all empty.
fn cut<'a>(group: &mut &'a mut [Doc<'a>], range: std::ops::Range<usize>) -> bool {
  let all = std::mem::take(group);
  let is_empty = all[..range.start].iter().chain(&all[range.end..]).all(Doc::is_empty);
  *group = &mut all[range];
  is_empty
}

/// `trimLeft`
pub(crate) fn trim_left<'a>(
  mut group: &mut &'a mut [Doc<'a>],
  is_white_space: fn(&Doc<'a>) -> bool,
) {
  loop {
    let first =
      (group.iter().position(|doc| !doc.is_empty() && !is_white_space(doc))).unwrap_or(group.len());
    if first > 0 {
      let len = group.len();
      if !cut(group, first..len) {
        return;
      }
    } else {
      match group.first_mut().and_then(Doc::parts_mut) {
        Some(parts) => group = parts,
        None => return,
      }
    }
  }
}

/// `trimRight`
pub(crate) fn trim_right<'a>(
  mut group: &mut &'a mut [Doc<'a>],
  is_white_space: fn(&Doc<'a>) -> bool,
) {
  loop {
    // One more than `lastNonWhitespace`.
    let trimmed_len = (group.iter().rposition(|doc| !doc.is_empty() && !is_white_space(doc)))
      .map_or(0, |at| at + 1);
    if trimmed_len < group.len() {
      if !cut(group, 0..trimmed_len) {
        return;
      }
    } else {
      match group.last_mut().and_then(Doc::parts_mut) {
        Some(parts) => group = parts,
        None => return,
      }
    }
  }
}

/// True if `doc` ends with a line that only breaks if its group breaks.
fn ends_with_soft_line(mut doc: &Doc<'_>) -> bool {
  loop {
    doc = match doc {
      Doc::Line | Doc::Softline => return true,
      Doc::List(parts) | Doc::Fill(parts) => {
        let mut non_empty = (parts.iter().rev()).filter(|it| it.as_string() != Some(b""));
        match non_empty.next() {
          Some(last) => last,
          None => return false,
        }
      }
      Doc::Indent(contents) | Doc::Dedent(contents) => contents,
      _ => return false,
    };
  }
}

/// Context for `write`.
pub(crate) struct Write<'w, 'a> {
  /// Writes embedded code.
  pub(crate) code: &'w mut dyn FnMut(&Code<'a>, &mut Writer<'_, '_>),
  pub(crate) stack: &'w Stack,
}

/// Writes `doc`.
pub(crate) fn write<'a>(doc: &Doc<'a>, out: &mut Writer<'_, '_>, context: &mut Write<'_, 'a>) {
  if !context.stack.has_room() {
    return;
  }
  match doc {
    Doc::Text(text) => out.string(text),
    Doc::Token(text) => {
      if !text.is_empty() {
        out.token(text);
      }
    }
    Doc::List(parts) => {
      for part in parts.iter() {
        write(part, out, context);
      }
    }
    // The writer counts any start/end pair as content, even an empty one.
    Doc::Group(contents) if contents.prints_nothing() => {}
    Doc::Group(contents) => {
      let id = ends_with_soft_line(contents).then(|| out.new_group_id());
      out.start_group_with(false, id);
      write(contents, out, context);
      out.end_group();
      if let Some(id) = id {
        out.note_line_at_end_of_group(id);
      }
    }
    Doc::Indent(contents) => {
      out.start_indent();
      write(contents, out, context);
      out.end_indent();
    }
    Doc::Dedent(contents) => {
      out.start_dedent();
      write(contents, out, context);
      out.end_dedent();
    }
    Doc::LineSuffix(contents) => {
      out.start_line_suffix();
      write(contents, out, context);
      out.end_line_suffix();
    }
    Doc::Fill(parts) => {
      out.start_fill();
      let mut is_content = true;
      for part in parts.iter() {
        // The plugin puts a line where a content belongs, which would measure every word as a separator.
        if is_content && matches!(part, Doc::Line | Doc::Softline | Doc::Hardline) {
          out.start_item();
          out.end_item();
          is_content = false;
        }
        out.start_item();
        write(part, out, context);
        out.end_item();
        is_content = !is_content;
      }
      out.end_fill();
    }
    Doc::Line => out.line_or_literal_space(),
    Doc::Softline => out.softline(),
    Doc::Hardline => out.hardline(),
    Doc::Literalline => out.text(b"\n"),
    Doc::BreakParent => out.break_parent(),
    Doc::Code(code) => {
      (context.code)(code, out);
      // A comment in the code that's deferred to the end of the line must not move past the `}`:
      // `{a[0 // b\n]}`.
      if matches!(code, Code::Js(_)) {
        out.line_suffix_boundary();
      }
    }
  }
}
