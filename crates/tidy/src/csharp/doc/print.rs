//! `DocPrinter` and `DocFitter`.

use super::propagate::Task;
use super::*;
use std::cell::Cell;

/// The options of the printer: CSharpier's `PrinterOptions`.
#[derive(Clone, Debug)]
pub struct PrintOptions<'e> {
  pub width: usize,
  pub indent_size: usize,
  pub use_tabs: bool,
  pub end_of_line: &'e str,
  pub trim_initial_lines: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
  Flat,
  Break,
  ForceFlat,
}

/// Ops `start..end` to print in `mode`, CSharpier's `PrintCommand`.
#[derive(Clone, Copy)]
struct Command {
  start: u32,
  end: u32,
  indent: u32,
  mode: Mode,
}

struct Indent {
  value: String,
  length: usize,
  increased: Cell<u32>,
}

/// `Indenter`: indents in an arena, each made once.
struct Indents {
  list: Vec<Indent>,
  use_tabs: bool,
  size: usize,
}

impl Indents {
  fn new(use_tabs: bool, size: usize) -> Self {
    Indents {
      list: vec![Indent { value: String::new(), length: 0, increased: Cell::new(u32::MAX) }],
      use_tabs,
      size,
    }
  }

  fn increase(&mut self, at: u32) -> u32 {
    let increased = self.list[at as usize].increased.get();
    if increased != u32::MAX {
      return increased;
    }
    let indent = &self.list[at as usize];
    let mut value = indent.value.clone();
    if self.use_tabs {
      value.push('\t');
    } else {
      value.extend(std::iter::repeat_n(' ', self.size));
    }
    let length = indent.length + self.size;
    self.list.push(Indent { value, length, increased: Cell::new(u32::MAX) });
    let new = self.list.len() as u32 - 1;
    self.list[at as usize].increased.set(new);
    new
  }
}

/// The buffers of the printer, which a `Formatter` keeps between files.
#[derive(Default)]
pub(crate) struct Buffers {
  stream: Stream,
  tasks: Vec<Task>,
  groups: Vec<u32>,
  remaining: Vec<Command>,
  scratch: Vec<Command>,
  group_modes: Vec<Option<Mode>>,
  indents: Option<Indents>,
  region_indents: Vec<u32>,
}

impl Buffers {
  /// A stream to write a doc in, with the buffers of the last. `ascii` if all its texts are, which saves measuring
  /// them.
  pub(crate) fn stream(&mut self, ascii: bool) -> Stream {
    let mut stream = std::mem::take(&mut self.stream);
    stream.clear(ascii, false);
    stream
  }

  /// `DocPrinter.Print`: propagates breaks in the doc of `stream`, then prints it.
  pub(crate) fn print(&mut self, stream: Stream, options: &PrintOptions<'_>, output: &mut String) {
    self.stream = stream;
    print_stream(self, options, output);
  }
}

/// Propagates breaks in the stream of `buffers`, then prints it.
fn print_stream(buffers: &mut Buffers, options: &PrintOptions<'_>, output: &mut String) {
  buffers.stream.propagate(&mut buffers.tasks, &mut buffers.groups);
  let stream = &buffers.stream;
  let indents = match buffers.indents.take() {
    Some(indents)
      if indents.use_tabs == options.use_tabs && indents.size == options.indent_size =>
    {
      indents
    }
    _ => Indents::new(options.use_tabs, options.indent_size),
  };
  let mut remaining = std::mem::take(&mut buffers.remaining);
  remaining.clear();
  remaining.push(Command { start: 0, end: stream.ops.len() as u32, indent: 0, mode: Mode::Break });
  let mut group_modes = std::mem::take(&mut buffers.group_modes);
  group_modes.clear();
  group_modes.resize(stream.id_count as usize, None);
  buffers.region_indents.clear();
  let mut printer = Printer {
    code: stream,
    remaining,
    group_modes,
    current_width: 0,
    output,
    should_remeasure: false,
    new_line_next_string_value: false,
    skip_next_new_line: false,
    options,
    indents,
    region_indents: std::mem::take(&mut buffers.region_indents),
    scratch: std::mem::take(&mut buffers.scratch),
  };
  while let Some(command) = printer.remaining.pop() {
    printer.process(command);
  }
  buffers.remaining = printer.remaining;
  buffers.scratch = printer.scratch;
  buffers.group_modes = printer.group_modes;
  buffers.region_indents = printer.region_indents;
  buffers.indents = Some(printer.indents);
  let output = printer.output;
  let end = output.trim_end_matches(['\r', '\n']).len();
  output.truncate(end);
  output.push_str(options.end_of_line);
  if options.trim_initial_lines {
    let start = output.len() - output.trim_start_matches(['\n', '\r']).len();
    output.drain(..start);
  }
}

struct Printer<'o, 'e> {
  code: &'o Stream,
  remaining: Vec<Command>,
  group_modes: Vec<Option<Mode>>,
  current_width: isize,
  output: &'o mut String,
  should_remeasure: bool,
  new_line_next_string_value: bool,
  skip_next_new_line: bool,
  options: &'o PrintOptions<'e>,
  indents: Indents,
  region_indents: Vec<u32>,
  scratch: Vec<Command>,
}

/// `TrimTrailingWhitespace`: the number of spaces and tabs it took off the end.
fn trim_trailing_whitespace(output: &mut String) -> usize {
  let end = without_trailing_whitespace(output);
  let trimmed = output.len() - end;
  output.truncate(end);
  trimmed
}

/// The length of `output` without the spaces and tabs at its end.
fn without_trailing_whitespace(output: &str) -> usize {
  let bytes = output.as_bytes();
  let mut end = bytes.len();
  while end > 0 && matches!(bytes[end - 1], b' ' | b'\t') {
    end -= 1;
  }
  end
}

fn ends_with_new_line_and_whitespace(output: &str) -> bool {
  let end = without_trailing_whitespace(output);
  end > 0 && output.as_bytes()[end - 1] == b'\n'
}

impl Printer<'_, '_> {
  fn push(&mut self, (start, end): (u32, u32), mode: Mode, indent: u32) {
    if start < end {
      self.remaining.push(Command { start, end, indent, mode });
    }
  }

  fn indent_value(&self, indent: u32) -> &str {
    &self.indents.list[indent as usize].value
  }

  fn indent_length(&self, indent: u32) -> usize {
    self.indents.list[indent as usize].length
  }

  /// The mode of the group `id` for an `IfBreak`, or `mode` if there's none. CSharpier throws when an `IfBreak`
  /// comes before the group it targets; this can't.
  fn group_mode(&self, id: u32, mode: Mode) -> Mode {
    match id {
      NONE => mode,
      id => self.group_modes[id as usize].unwrap_or(mode),
    }
  }

  /// Prints the ops of `command` up to the first container, which pushes the rest.
  fn process(&mut self, command: Command) {
    let Command { mut start, end, indent, mode } = command;
    let code = self.code;
    let ops = code.ops.as_slice();
    while start < end {
      let at = start;
      let op = ops[at as usize];
      match op {
        Op::Text(run) | Op::Padded(run) => {
          start += 1;
          self.process_run(run, indent);
        }
        Op::Line(line, _) => {
          start += 1;
          self.process_line(line, mode, indent);
        }
        Op::Plain { .. } => {
          start += 1;
          self.should_remeasure = false;
        }
        Op::Group { id: NONE, broken: false, .. }
          if matches!(mode, Mode::Flat | Mode::ForceFlat) && !self.should_remeasure =>
        {
          start += 1;
        }
        Op::AlwaysFits { .. }
        | Op::Part { .. }
        | Op::Concat { .. }
        | Op::Empty
        | Op::BreakParent
        | Op::Null
        | Op::Hidden => {
          start += 1;
        }
        Op::Detached { len } => start += len,
        Op::Directive(text) => {
          start += 1;
          self.process_string(code.text_of(text), indent);
        }
        Op::Trim => {
          start += 1;
          self.current_width -= trim_trailing_whitespace(self.output) as isize;
          self.new_line_next_string_value = false;
        }
        Op::LeadingComment(comment, kind) => {
          start += 1;
          trim_trailing_whitespace(self.output);
          if (!self.output.is_empty() && !self.output.ends_with('\n'))
            || self.new_line_next_string_value
          {
            self.output.push_str(self.options.end_of_line);
          }
          self.append_comment(code.text_of(comment), kind, indent);
          self.current_width = self.indent_length(indent) as isize;
          self.new_line_next_string_value = false;
          self.skip_next_new_line = false;
        }
        Op::TrailingComment(comment, _) => {
          start += 1;
          trim_trailing_whitespace(self.output);
          self.output.push(' ');
          self.output.push_str(code.text_of(comment));
          self.current_width = self.indent_length(indent) as isize;
          if mode != Mode::ForceFlat {
            self.new_line_next_string_value = true;
            self.skip_next_new_line = true;
          }
        }
        Op::Region(text, is_end) => {
          start += 1;
          let at = if is_end { self.region_indents.pop().unwrap_or(indent) } else { indent };
          self.output.push_str(&self.indents.list[at as usize].value);
          if !is_end {
            self.region_indents.push(indent);
          }
          self.output.push_str(code.text_of(text));
        }
        Op::Group { len, .. } | Op::Conditional { len, .. } => {
          start += len;
          self.push((start, end), mode, indent);
          self.process_group(at, op, mode, indent);
          return;
        }
        Op::Indent { len } => {
          start += len;
          self.push((start, end), mode, indent);
          let indent = self.indents.increase(indent);
          self.push((at + 1, at + len), mode, indent);
          return;
        }
        Op::IfBreak { len, flat, id } => {
          start += len;
          self.push((start, end), mode, indent);
          let contents = if self.group_mode(id, mode) == Mode::Break {
            (at + 1, at + flat)
          } else {
            (at + flat, at + len)
          };
          self.push(contents, mode, indent);
          return;
        }
        Op::IndentIfBreak { len, id } => {
          start += len;
          self.push((start, end), mode, indent);
          let indent = if self.group_mode(id, mode) == Mode::Break {
            self.indents.increase(indent)
          } else {
            indent
          };
          self.push((at + 1, at + len), mode, indent);
          return;
        }
        Op::ForceFlat { len } => {
          start += len;
          self.push((start, end), mode, indent);
          self.push((at + 1, at + len), Mode::ForceFlat, indent);
          return;
        }
        Op::Call { at: target, len } => {
          start += 1;
          self.push((start, end), mode, indent);
          self.push((target, target + len), mode, indent);
          return;
        }
      }
    }
  }

  fn append_comment(&mut self, comment: &str, kind: CommentType, indent: u32) {
    let size = self.options.indent_size;
    let mut lines = read_lines(comment).peekable();
    let mut shift: isize = 0;
    if kind == CommentType::MultiLine
      && let Some(first) = lines.peek()
    {
      let first = leading_indentation(first, size) as isize;
      let current = leading_indentation(self.indent_value(indent), size) as isize;
      shift = current - first;
    }
    while let Some(line) = lines.next() {
      if kind == CommentType::SingleLine {
        self.output.push_str(&self.indents.list[indent as usize].value);
      } else {
        let mut spaces = leading_indentation(line, size) as isize + shift;
        if self.options.use_tabs {
          let indent_length = leading_indentation(self.indent_value(indent), size) as isize;
          if spaces >= indent_length {
            self.output.push_str(&self.indents.list[indent as usize].value);
            spaces -= indent_length;
          }
          while spaces > 0 && spaces >= size as isize {
            self.output.push('\t');
            spaces -= size as isize;
          }
        }
        if spaces > 0 {
          self.output.extend(std::iter::repeat_n(' ', spaces as usize));
        }
      }
      self.output.push_str(dotnet_trim(line));
      if lines.peek().is_none() {
        return;
      }
      self.output.push_str(self.options.end_of_line);
    }
  }

  /// The texts of a run, each as `ProcessString` prints it.
  #[inline]
  fn process_run(&mut self, run: Run, indent: u32) {
    let text = &self.code.buf[run.start as usize..(run.start + run.len) as usize];
    if !self.new_line_next_string_value {
      self.output.push_str(text);
      self.current_width += run.width as isize;
      return;
    }
    if self.skip_next_new_line && text == " " {
      return;
    }
    trim_trailing_whitespace(self.output);
    self.output.push_str(self.options.end_of_line);
    self.output.push_str(&self.indents.list[indent as usize].value);
    self.current_width = self.indent_length(indent) as isize;
    self.new_line_next_string_value = false;
    self.output.push_str(text);
    self.current_width += run.width as isize;
  }

  fn process_string(&mut self, text: &str, indent: u32) {
    if text.is_empty() {
      return;
    }
    if self.new_line_next_string_value && self.skip_next_new_line && text == " " {
      return;
    }
    if self.new_line_next_string_value {
      trim_trailing_whitespace(self.output);
      self.output.push_str(self.options.end_of_line);
      self.output.push_str(&self.indents.list[indent as usize].value);
      self.current_width = self.indent_length(indent) as isize;
      self.new_line_next_string_value = false;
    }
    self.output.push_str(text);
    self.current_width += width(text) as isize;
  }

  fn process_line(&mut self, line: Line, mode: Mode, indent: u32) {
    if matches!(mode, Mode::Flat | Mode::ForceFlat) {
      match line {
        Line::Soft => return,
        Line::Line => {
          self.output.push(' ');
          self.current_width += 1;
          return;
        }
        _ => self.should_remeasure = true,
      }
    }
    if line.squash() && !self.output.is_empty() && ends_with_new_line_and_whitespace(self.output) {
      return;
    }
    if line == Line::Literal {
      if !self.output.is_empty() {
        self.output.push_str(self.options.end_of_line);
        self.current_width = 0;
      }
    } else {
      if !self.skip_next_new_line || !self.new_line_next_string_value {
        if line != Line::HardNoTrim {
          trim_trailing_whitespace(self.output);
        }
        self.output.push_str(self.options.end_of_line);
        self.output.push_str(&self.indents.list[indent as usize].value);
        self.current_width = self.indent_length(indent) as isize;
      }
      if self.skip_next_new_line {
        self.skip_next_new_line = false;
      }
    }
  }

  fn process_group(&mut self, at: u32, op: Op, mode: Mode, indent: u32) {
    let code = self.code;
    let (contents, broken, id) = match op {
      Op::Group { id, broken, .. } => (code.contents(at), broken, id),
      Op::Conditional { broken, .. } => (code.contents(at + 1), broken, NONE),
      _ => unreachable!(),
    };
    let (start, end) = contents;
    if matches!(mode, Mode::Flat | Mode::ForceFlat) && !self.should_remeasure {
      let mode = if broken { Mode::Break } else { mode };
      self.remaining.push(Command { start, end, indent, mode });
    } else {
      self.should_remeasure = false;
      let mut possible = Command { start, end, indent, mode: Mode::Flat };
      if !broken && self.fits(possible) {
        self.remaining.push(possible);
      } else if let Op::Conditional { .. } = op {
        if broken {
          let last = code.parts(at).last().unwrap();
          self.push(code.contents(last), Mode::Break, indent);
        } else {
          let mut found = false;
          for part in code.parts(at).skip(1) {
            let (start, end) = code.contents(part);
            possible = Command { start, end, indent, mode };
            if !self.fits(possible) {
              continue;
            }
            self.remaining.push(possible);
            found = true;
            break;
          }
          if !found {
            self.remaining.push(possible);
          }
        }
      } else {
        self.remaining.push(Command { start, end, indent, mode: Mode::Break });
      }
    }
    if id != NONE {
      self.group_modes[id as usize] = Some(self.remaining.last().unwrap().mode);
    }
  }

  /// `DocFitter.Fits`.
  fn fits(&mut self, next: Command) -> bool {
    let code = self.code;
    let ops = code.ops.as_slice();
    let mut remaining_width = self.options.width as isize - self.current_width;
    self.scratch.clear();
    let mut output_length: isize = 0;
    let mut trailing_whitespace: isize = 0;
    let mut return_false_if_more_strings_found = false;
    let mut cur = next;
    let mut x = 0;
    loop {
      if cur.start >= cur.end {
        if let Some(popped) = self.scratch.pop() {
          cur = popped;
          continue;
        }
        if x < self.remaining.len() {
          x += 1;
          cur = self.remaining[self.remaining.len() - x];
          continue;
        }
        break remaining_width > 0;
      }
      let at = cur.start;
      let op = ops[at as usize];
      match op {
        Op::Plain { .. }
        | Op::Indent { .. }
        | Op::IndentIfBreak { .. }
        | Op::Part { .. }
        | Op::Concat { .. }
        | Op::Empty
        | Op::BreakParent
        | Op::Null
        | Op::Hidden
        | Op::Group { id: NONE, broken: false, .. } => {
          cur.start = at + 1;
          continue;
        }
        Op::ForceFlat { .. } if cur.mode == Mode::ForceFlat => {
          cur.start = at + 1;
          continue;
        }
        Op::AlwaysFits { len } | Op::Detached { len } => {
          cur.start = at + len;
          continue;
        }
        Op::Text(run) | Op::Padded(run) => {
          if remaining_width < 0 || return_false_if_more_strings_found {
            break false;
          }
          cur.start = at + 1;
          output_length += run.len as isize;
          trailing_whitespace = if matches!(op, Op::Padded(_)) {
            let bytes = &code.buf.as_bytes()[run.start as usize..(run.start + run.len) as usize];
            let count = bytes.iter().rev().take_while(|&&b| matches!(b, b' ' | b'\t')).count();
            if count == bytes.len() { trailing_whitespace + count as isize } else { count as isize }
          } else {
            0
          };
          remaining_width -= run.width as isize;
          continue;
        }
        _ => {}
      }
      if remaining_width < 0 {
        break false;
      }
      cur.start = at + op.len();
      let mode = cur.mode;
      match op {
        Op::Directive(_) => {}
        Op::Line(line, _) => {
          if matches!(mode, Mode::Flat | Mode::ForceFlat) {
            if line.is_for_trivia() {
              return_false_if_more_strings_found = false;
            } else if line.is_hard() {
              break true;
            }
            if line != Line::Soft {
              output_length += 1;
              trailing_whitespace += 1;
              remaining_width -= 1;
            }
          } else {
            break true;
          }
        }
        Op::Group { len, id, broken, .. } => {
          let group_mode = if broken { Mode::Break } else { mode };
          if id != NONE {
            self.group_modes[id as usize] = Some(group_mode);
          }
          if cur.start < cur.end {
            self.scratch.push(cur);
          }
          cur = Command { start: at + 1, end: at + len, indent: 0, mode: group_mode };
        }
        Op::Conditional { broken, .. } => {
          let group_mode = if broken { Mode::Break } else { mode };
          let part = match group_mode {
            Mode::Break => code.parts(at).last().unwrap(),
            _ => at + 1,
          };
          let (start, end) = code.contents(part);
          if cur.start < cur.end {
            self.scratch.push(cur);
          }
          cur = Command { start, end, indent: 0, mode: group_mode };
        }
        Op::IfBreak { len, flat, id } => {
          let (start, end) = if self.group_mode(id, mode) == Mode::Break {
            (at + 1, at + flat)
          } else {
            (at + flat, at + len)
          };
          if cur.start < cur.end {
            self.scratch.push(cur);
          }
          cur = Command { start, end, indent: 0, mode };
        }
        Op::Call { at: target, len } => {
          if cur.start < cur.end {
            self.scratch.push(cur);
          }
          cur = Command { start: target, end: target + len, indent: 0, mode };
        }
        Op::Trim => {
          output_length -= trailing_whitespace;
          remaining_width += trailing_whitespace;
          trailing_whitespace = 0;
        }
        Op::LeadingComment(..) | Op::TrailingComment(..) => {
          if output_length > 0 && mode != Mode::ForceFlat {
            return_false_if_more_strings_found = true;
          }
        }
        Op::Region(..) => break false,
        Op::ForceFlat { len } => {
          if cur.start < cur.end {
            self.scratch.push(cur);
          }
          cur = Command { start: at + 1, end: at + len, indent: 0, mode: Mode::ForceFlat };
        }
        _ => unreachable!(),
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn print_doc(write: impl Fn(&mut Stream), width: usize) -> String {
    let mut buffers = Buffers::default();
    let mut stream = buffers.stream(true);
    write(&mut stream);
    let mut out = String::new();
    let options = PrintOptions {
      width,
      indent_size: 4,
      use_tabs: false,
      end_of_line: "\n",
      trim_initial_lines: true,
    };
    buffers.print(stream, &options, &mut out);
    out
  }

  #[test]
  fn groups_break_when_too_wide() {
    let call = |s: &mut Stream| {
      let group = s.open_group(GroupId::NONE);
      s.text("call(");
      let indent = s.open_indent();
      s.line(Line::Soft);
      s.text("first,");
      s.line(Line::Line);
      s.text("second");
      s.close_indent(indent);
      s.line(Line::Soft);
      s.text(")");
      s.close_group(group);
    };
    assert_eq!(print_doc(call, 100), "call(first, second)\n");
    assert_eq!(print_doc(call, 10), "call(\n    first,\n    second\n)\n");
  }

  #[test]
  fn hard_lines_break_groups() {
    let doc = |s: &mut Stream| {
      let group = s.open_group(GroupId::NONE);
      s.text("a");
      s.line(Line::Line);
      s.text("b");
      s.line(Line::Hard);
      s.text("c");
      s.close_group(group);
    };
    assert_eq!(print_doc(doc, 100), "a\nb\nc\n");
  }

  #[test]
  fn trailing_comments_move_the_next_text_down() {
    let doc = |s: &mut Stream| {
      s.text("a");
      s.trailing_comment("// c", CommentType::SingleLine);
      s.text(" ");
      s.text("b");
    };
    assert_eq!(print_doc(doc, 100), "a // c\nb\n");
  }

  #[test]
  fn removes_a_second_hard_line_at_the_start() {
    let doc = |s: &mut Stream| {
      s.text("x");
      let scan = s.begin_scan(false);
      let indent = s.open_indent();
      s.line(Line::Hard);
      let concat = s.open_concat(Kind::Concat);
      s.line(Line::Hard);
      s.text("a");
      s.close_concat(concat);
      s.close_indent(indent);
      s.end_scan(scan);
      s.line(Line::Hard);
      s.text("b");
    };
    assert_eq!(print_doc(doc, 100), "x\n    a\nb\n");
    let kept = |s: &mut Stream| {
      s.text("x");
      let scan = s.begin_scan(false);
      let indent = s.open_indent();
      let concat = s.open_concat(Kind::Concat);
      s.line(Line::Hard);
      s.null();
      s.close_concat(concat);
      s.line(Line::Hard);
      s.text("a");
      s.close_indent(indent);
      s.end_scan(scan);
    };
    assert_eq!(print_doc(kept, 100), "x\n\n    a\n");
  }
}
