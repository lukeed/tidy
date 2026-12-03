//! The document writer of the Svelte printer: Prettier's `document/builders`, emitting `js::ir` elements. bun's
//! `html/writer.rs`, as far as the Svelte printer uses it.
//!
//! Prettier prints every line break, so two in a row make an empty line. The `ir` printer skips a line break when the
//! current line is empty. So this tracks whether anything has been written since the last line break, and emits an
//! explicit empty line where Prettier would print one.

use crate::js::base::*;
use crate::js::ir::element::{
  Condition, DedentMode, Group, GroupMode, LineMode, PrintMode, TextWidth,
};

/// Tracks whether the next element is printed on an empty line.
#[derive(Copy, Clone, PartialEq, Eq)]
enum EmptyLine {
  No,
  /// Only if the preceding `line` breaks, which depends on the enclosing group.
  IfGroupBreaks,
  /// Only if the preceding `line` broke, which depends on a group that has already ended.
  IfGroupHasBroken(GroupId),
  Yes,
}

pub(crate) struct Writer<'w, 'f> {
  pub(crate) f: &'w mut Formatter<'f>,
  /// Consecutive line breaks that haven't been written yet: their combined mode and their count.
  pending_line: Option<(LineMode, u32)>,
  /// How many of them must each print a space when they don't break. See [`Writer::line_or_literal_space`].
  pending_spaces: u32,
  empty_line: EmptyLine,
  /// Number of enclosing `indent`s, or `None` if something else also affects where lines start.
  indent_level: Option<u32>,
}

impl<'w, 'f> Writer<'w, 'f> {
  /// `indent_level` is the number of enclosing `indent`s, if known. `is_at_start` means nothing has been written yet.
  pub(crate) fn new(
    f: &'w mut Formatter<'f>,
    indent_level: Option<u32>,
    is_at_start: bool,
  ) -> Self {
    Writer {
      f,
      pending_line: None,
      pending_spaces: 0,
      empty_line: if is_at_start { EmptyLine::Yes } else { EmptyLine::No },
      indent_level,
    }
  }

  pub(crate) fn new_group_id(&mut self) -> GroupId {
    self.f.group_id("html")
  }

  pub(crate) fn indent_level(&self) -> Option<u32> {
    self.indent_level
  }

  // ───────────────────────────── line breaks ─────────────────────────────

  fn add_line(&mut self, mode: LineMode) {
    self.pending_line = Some(match self.pending_line {
      None => (mode, 1),
      Some((LineMode::Hard, count)) => (LineMode::Hard, count + 1),
      Some((LineMode::SoftOrSpace, count)) if mode == LineMode::Soft => {
        (LineMode::SoftOrSpace, count + 1)
      }
      Some((_, count)) => (mode, count + 1),
    });
  }

  /// Writes the pending line breaks.
  fn flush(&mut self) {
    let Some((mode, count)) = self.pending_line.take() else {
      return;
    };
    // `SoftOrSpace` prints the first space, except where the line may be empty, because the `ir` printer drops a
    // space there. The remaining spaces are written as text.
    let (mode, extra_spaces) = match (mode, std::mem::take(&mut self.pending_spaces)) {
      (LineMode::SoftOrSpace, extra_spaces @ 1..) if self.empty_line != EmptyLine::No => {
        (LineMode::Soft, extra_spaces)
      }
      (LineMode::SoftOrSpace, extra_spaces @ 1..) => (mode, extra_spaces - 1),
      _ => (mode, 0),
    };
    match self.empty_line {
      EmptyLine::IfGroupHasBroken(id) => {
        for (group_mode, is_line_empty) in [(PrintMode::Expanded, true), (PrintMode::Flat, false)] {
          self.f.write_element(FormatElement::Tag(Tag::StartConditionalContent(
            Condition::new(group_mode).with_group_id(Some(id)),
          )));
          self.write_lines(mode, count, is_line_empty);
          self.f.write_element(FormatElement::Tag(Tag::EndConditionalContent));
        }
      }
      empty_line => self.write_lines(mode, count, empty_line != EmptyLine::No),
    }
    if extra_spaces > 0 {
      let condition = Condition::new(PrintMode::Flat);
      self.f.write_element(FormatElement::Tag(Tag::StartConditionalContent(condition)));
      for _ in 0..extra_spaces {
        self.f.write_token(" ");
      }
      self.f.write_element(FormatElement::Tag(Tag::EndConditionalContent));
    }
    self.empty_line =
      if mode == LineMode::Hard { EmptyLine::Yes } else { EmptyLine::IfGroupBreaks };
  }

  /// `is_line_empty` means the current line is empty, so the `ir` printer will skip the first line break.
  fn write_lines(&mut self, mode: LineMode, count: u32, is_line_empty: bool) {
    let breaks_printed_by_mode = if is_line_empty { 0 } else { 1 };
    if mode == LineMode::Hard && is_line_empty {
      // The first `Hard` only resets the pending indentation, so it isn't printed on the empty lines.
      self.f.write_element(FormatElement::Tag(Tag::StartDedent(DedentMode::Root)));
      self.f.write_element(FormatElement::Line(LineMode::Hard));
      self.f.write_text(&b"\n".repeat(count as usize), Some(TextWidth::multiline(0)));
      self.f.write_element(FormatElement::Tag(Tag::EndDedent(DedentMode::Root)));
      self.f.write_element(FormatElement::Line(LineMode::Hard));
    } else if mode == LineMode::Hard && count > 2 {
      // The first one ends the current line and trims its trailing whitespace.
      self.f.write_element(FormatElement::Line(LineMode::Hard));
      self.write_lines(mode, count - 1, true);
    } else {
      let with_empty_line = count > breaks_printed_by_mode;
      self.f.write_element(FormatElement::Line(match (mode, with_empty_line) {
        (mode, false) => mode,
        (LineMode::Soft, true) => LineMode::SoftEmpty,
        (LineMode::SoftOrSpace, true) => LineMode::SoftOrSpaceEmpty,
        (_, true) => LineMode::Empty,
      }));
    }
  }

  /// Call this right after the group `id` ends if the last thing in it is a line break.
  pub(crate) fn note_line_at_end_of_group(&mut self, id: GroupId) {
    self.empty_line = EmptyLine::IfGroupHasBroken(id);
  }

  /// Writes the start or end tag of a construct that decides for itself whether its line breaks break.
  fn tag(&mut self, tag: Tag) {
    self.flush();
    // `IfGroupBreaks` survives entering a nested group, because a line break in there only breaks if the enclosing
    // group's do too.
    if self.empty_line == EmptyLine::IfGroupBreaks
      && !matches!(tag, Tag::StartGroup(_) | Tag::StartFill | Tag::StartEntry)
    {
      self.empty_line = EmptyLine::No;
    }
    self.f.write_element(FormatElement::Tag(tag));
  }

  /// Writes a start or end tag that only changes indentation.
  fn indent_tag(&mut self, tag: Tag) {
    self.flush();
    self.f.write_element(FormatElement::Tag(tag));
  }

  pub(crate) fn softline(&mut self) {
    self.add_line(LineMode::Soft);
  }

  pub(crate) fn hardline(&mut self) {
    self.add_line(LineMode::Hard);
  }

  pub(crate) fn break_parent(&mut self) {
    self.flush();
    self.f.write_element(FormatElement::ExpandParent);
  }

  // ───────────────────────────── strings ─────────────────────────────

  fn note_text(&mut self, text: &[u8]) {
    self.empty_line = if text.ends_with(b"\n") { EmptyLine::Yes } else { EmptyLine::No };
  }

  /// A keyword or punctuator.
  pub(crate) fn token(&mut self, text: &'static str) {
    self.flush();
    self.empty_line = EmptyLine::No;
    self.f.write_token(text);
  }

  /// `replaceEndOfLine(text)`: each line break in it becomes a `literalline`.
  pub(crate) fn text(&mut self, text: &[u8]) {
    if text.is_empty() {
      return;
    }
    self.flush();
    self.note_text(text);
    self.f.write_text(text, None);
  }

  /// A string that Prettier prints as is, so a line break in it is just a zero-width character.
  pub(crate) fn string(&mut self, text: &[u8]) {
    if text.is_empty() {
      return;
    }
    self.flush();
    self.note_text(text);
    super::embed::write_string(text, self.f);
  }

  // ───────────────────────────── containers ─────────────────────────────

  pub(crate) fn start_group_with(&mut self, should_break: bool, id: Option<GroupId>) {
    let mode = if should_break { GroupMode::Expand } else { GroupMode::Flat };
    self.tag(Tag::StartGroup(Group::new().with_id(id).with_mode(mode)));
  }

  pub(crate) fn end_group(&mut self) {
    self.tag(Tag::EndGroup);
  }

  pub(crate) fn start_indent(&mut self) {
    self.indent_tag(Tag::StartIndent);
    self.indent_level = self.indent_level.map(|level| level + 1);
  }

  pub(crate) fn end_indent(&mut self) {
    self.indent_tag(Tag::EndIndent);
    self.indent_level = self.indent_level.map(|level| level.saturating_sub(1));
  }

  /// `dedent(..)`
  pub(crate) fn start_dedent(&mut self) {
    self.indent_tag(Tag::StartDedent(DedentMode::Level));
    self.indent_level = self.indent_level.map(|level| level.saturating_sub(1));
  }

  pub(crate) fn end_dedent(&mut self) {
    self.indent_tag(Tag::EndDedent(DedentMode::Level));
    self.indent_level = self.indent_level.map(|level| level + 1);
  }

  /// Prettier's `line`, exactly. When it doesn't break it prints a space, even at the start of a line or after
  /// another space, where the `ir` printer would drop it. [`Writer::line`] is enough for HTML, which never has two in
  /// a row or one at the start of a line.
  pub(crate) fn line_or_literal_space(&mut self) {
    self.add_line(LineMode::SoftOrSpace);
    self.pending_spaces += 1;
  }

  /// `lineSuffix(..)`
  pub(crate) fn start_line_suffix(&mut self) {
    self.tag(Tag::StartLineSuffix);
  }

  pub(crate) fn end_line_suffix(&mut self) {
    self.tag(Tag::EndLineSuffix);
  }

  /// `lineSuffixBoundary`
  pub(crate) fn line_suffix_boundary(&mut self) {
    self.flush();
    self.f.write_element(FormatElement::LineSuffixBoundary);
  }

  pub(crate) fn start_fill(&mut self) {
    self.tag(Tag::StartFill);
  }

  pub(crate) fn end_fill(&mut self) {
    self.tag(Tag::EndFill);
  }

  pub(crate) fn start_item(&mut self) {
    self.tag(Tag::StartEntry);
  }

  pub(crate) fn end_item(&mut self) {
    self.tag(Tag::EndEntry);
  }

  // ───────────────────────────── content from other writers ─────────────────────────────

  /// Calls `write` to write content that neither starts nor ends with a line break.
  pub(crate) fn foreign<R>(&mut self, write: impl FnOnce(&mut Formatter<'f>) -> R) -> R {
    self.flush();
    let start = self.f.elements().len();
    let result = write(self.f);
    if self.f.elements().len() > start {
      self.empty_line = EmptyLine::No;
    }
    result
  }

  /// Writes any pending line breaks.
  pub(crate) fn finish(mut self) {
    self.flush();
  }
}
