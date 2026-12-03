//! Sass's indented syntax, rewritten as SCSS with the same meaning, so that the SCSS parser and printer format it. The
//! rewrite adds the braces and semicolons that indentation and line breaks stand for, and spells out the `=` and `+`
//! shorthands. What the printer needs to write the result back as Sass is kept beside the SCSS. The rules are Dart
//! Sass's, in `lib/src/parse/sass.dart` and `stylesheet.dart`.

use crate::syntax::{Message, SyntaxError};

/// How a statement is written in Sass, where SCSS has no such form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
  /// `=name`, for `@mixin name`.
  Mixin,
  /// `+name`, for `@include name`.
  Include,
  /// `\` before a selector, which makes the line a style rule.
  Backslash,
}

/// A comment over more than one line, which prints from the Sass text.
#[derive(Clone, Copy, Debug)]
pub(super) struct Comment {
  /// Its range in the Sass text, from the `//` or `/*` to the end of its last line.
  pub(super) start: u32,
  pub(super) end: u32,
}

/// The SCSS of a Sass style sheet.
pub(super) struct Scss {
  pub(super) text: Vec<u8>,
  segments: Vec<Segment>,
  forms: Vec<(u32, Form)>,
  comments: Vec<(u32, Comment)>,
  verbatim: Vec<(u32, Comment)>,
}

/// A run of the SCSS: copied from the Sass text at `src`, or inserted there.
#[derive(Clone, Copy, Debug)]
struct Segment {
  out: u32,
  src: u32,
  inserted: bool,
}

impl Scss {
  /// The form of the statement that starts at `at` in the SCSS.
  pub(super) fn form(&self, at: u32) -> Option<Form> {
    let index = self.forms.binary_search_by_key(&at, |it| it.0).ok()?;
    Some(self.forms[index].1)
  }

  /// The comment over more than one line that starts at `at` in the SCSS.
  pub(super) fn comment(&self, at: u32) -> Option<Comment> {
    let index = self.comments.binary_search_by_key(&at, |it| it.0).ok()?;
    Some(self.comments[index].1)
  }

  /// The Sass text of the head of the statement that starts at `at` in the SCSS, if it prints as written.
  pub(super) fn verbatim(&self, at: u32) -> Option<Comment> {
    let index = self.verbatim.binary_search_by_key(&at, |it| it.0).ok()?;
    Some(self.verbatim[index].1)
  }

  /// Where the SCSS's offset `out` is in the Sass text.
  pub(super) fn source(&self, out: u32) -> u32 {
    let index = self.segments.partition_point(|it| it.out <= out);
    match index.checked_sub(1).map(|it| self.segments[it]) {
      Some(segment) if segment.inserted => segment.src,
      Some(segment) => segment.src + (out - segment.out),
      None => out,
    }
  }
}

/// Rewrites the Sass `text`, whose line breaks are `\n`, as SCSS.
pub(super) fn to_scss(text: &[u8]) -> Result<Scss, SyntaxError> {
  let statements = statements(text)?;
  let blocks = blocks(text, &statements)?;
  let mut rewrite = Rewrite {
    text,
    out: Vec::with_capacity(text.len() + text.len() / 8),
    segments: Vec::new(),
    cursor: 0,
    forms: Vec::new(),
    comments: Vec::new(),
    verbatim: Vec::new(),
  };
  for (statement, block) in statements.iter().zip(&blocks) {
    match statement.kind {
      Kind::Comment { loud, lines } => rewrite.comment(statement, loud, lines),
      Kind::Code => rewrite.code(statement, block.opens),
    }
    if block.closes > 0 {
      rewrite.copy_to(statement.end);
      if statement.ends_with_line_comment(text) {
        rewrite.insert(b"\n");
      }
      for _ in 0..block.closes {
        rewrite.insert(b"}");
      }
    }
  }
  rewrite.copy_to(text.len());
  Ok(Scss {
    text: rewrite.out,
    segments: rewrite.segments,
    forms: rewrite.forms,
    comments: rewrite.comments,
    verbatim: rewrite.verbatim,
  })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
  Code,
  /// A comment on lines of its own. `loud` for `/*`, and `lines` if it continues on more indented lines.
  Comment {
    loud: bool,
    lines: bool,
  },
}

/// A statement: a line, and the lines it continues on.
#[derive(Debug)]
struct Statement {
  kind: Kind,
  /// Its first byte.
  start: usize,
  indent: u32,
  /// The end of its code, before trailing white space and a `//` comment.
  code_end: usize,
  /// The end of its last line.
  end: usize,
  /// A line before its last ends with a `//` comment, which a statement on one line can't hold.
  is_verbatim: bool,
}

impl Statement {
  fn ends_with_line_comment(&self, text: &[u8]) -> bool {
    match self.kind {
      Kind::Comment { loud, .. } => {
        !loud && !matches!(self.kind, Kind::Comment { lines: true, .. })
      }
      Kind::Code => {
        self.code_end < self.end
          && text[self.code_end..self.end].trim_ascii_start().starts_with(b"//")
      }
    }
  }
}

/// Where a statement sits among the blocks.
#[derive(Clone, Copy, Debug, Default)]
struct Block {
  /// The statement has children.
  opens: bool,
  /// How many blocks end after it.
  closes: u32,
}

/// The lines of `text`: the offsets of each one's start and end, without its `\n`.
fn lines(text: &[u8], from: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
  let mut start = from;
  std::iter::from_fn(move || {
    if start > text.len() || (start == text.len() && start != from) {
      return None;
    }
    let end = memchr::memchr(b'\n', &text[start..]).map_or(text.len(), |it| start + it);
    let line = (start, end);
    start = end + 1;
    Some(line)
  })
}

/// Checks that one indentation is all tabs or all spaces, and the same kind as the document's first.
struct Indentation {
  spaces: Option<bool>,
}

impl Indentation {
  /// The width of the indentation of the line at `start`, whose end is `end`.
  fn of(&mut self, text: &[u8], start: usize, end: usize) -> Result<u32, SyntaxError> {
    let width = text[start..end].iter().take_while(|it| matches!(it, b' ' | b'\t')).count();
    let indentation = &text[start..start + width];
    let (tabs, spaces) = (indentation.contains(&b'\t'), indentation.contains(&b' '));
    let mixed = (tabs && spaces)
      || (tabs && self.spaces == Some(true))
      || (spaces && self.spaces == Some(false));
    if mixed {
      return Err(SyntaxError(Message::MixedIndent, start as u32));
    }
    if width > 0 && start + width < end {
      self.spaces.get_or_insert(spaces);
    }
    Ok(width as u32)
  }
}

/// Splits `text` into statements.
fn statements(text: &[u8]) -> Result<Vec<Statement>, SyntaxError> {
  let mut statements = Vec::new();
  let mut indentation = Indentation { spaces: None };
  let mut next = 0;
  while next < text.len() {
    let Some((start, end)) = lines(text, next).next() else { break };
    next = end + 1;
    let indent = indentation.of(text, start, end)?;
    let content = start + indent as usize;
    if content == end {
      continue;
    }
    let rest = &text[content..end];
    if rest.starts_with(b"//") || rest.starts_with(b"/*") {
      let mut last = end;
      for (start, end) in lines(text, next) {
        let width = text[start..end].iter().take_while(|it| matches!(it, b' ' | b'\t')).count();
        if start + width == end {
          continue;
        }
        if width as u32 <= indent {
          break;
        }
        indentation.of(text, start, end)?;
        last = end;
      }
      next = last + 1;
      let kind = Kind::Comment { loud: rest.starts_with(b"/*"), lines: last != end };
      statements.push(Statement {
        kind,
        start: content,
        indent,
        code_end: last,
        end: last,
        is_verbatim: false,
      });
      continue;
    }
    let mut scan = Scan::default();
    let (mut line_end, mut code_end) = (end, scan.line(text, content, end));
    let header = Header::of(&text[content..code_end]);
    let is_childless = cannot_have_children(&text[content..code_end]);
    let mut is_verbatim = false;
    loop {
      let Some((start, end)) =
        lines(text, next).find(|&(start, end)| !text[start..end].trim_ascii().is_empty())
      else {
        break;
      };
      // Since Dart Sass 1.84.0, a more indented line goes on with a statement that can't have children.
      let is_deeper = || {
        text[start..end].iter().take_while(|it| matches!(it, b' ' | b'\t')).count()
          > indent as usize
      };
      if !scan.continues(header, &text[content..code_end]) && !(is_childless && is_deeper()) {
        break;
      }
      is_verbatim |= text[code_end..line_end].trim_ascii_start().starts_with(b"//");
      next = end + 1;
      line_end = end;
      code_end = scan.line(text, start, end);
    }
    statements.push(Statement {
      kind: Kind::Code,
      start: content,
      indent,
      code_end,
      end: line_end,
      is_verbatim,
    });
  }
  Ok(statements)
}

/// Works out which statements open blocks, and how many blocks end after each.
fn blocks(text: &[u8], statements: &[Statement]) -> Result<Vec<Block>, SyntaxError> {
  struct Frame {
    indent: u32,
    child: Option<u32>,
  }
  let mut blocks = vec![Block::default(); statements.len()];
  let mut stack: Vec<Frame> = Vec::new();
  for (index, statement) in statements.iter().enumerate() {
    if index == 0 && statement.indent > 0 {
      return Err(SyntaxError(Message::IndentedDocument, statement.start as u32));
    }
    while stack.last().is_some_and(|it| statement.indent <= it.indent) {
      stack.pop();
      blocks[index - 1].closes += 1;
    }
    let expected = match stack.last_mut() {
      Some(frame) => *frame.child.get_or_insert(statement.indent),
      None => 0,
    };
    if statement.indent != expected {
      return Err(SyntaxError(Message::InconsistentIndent, statement.start as u32));
    }
    let opens = statements.get(index + 1).is_some_and(|next| next.indent > statement.indent);
    if opens {
      if statement.kind != Kind::Code
        || cannot_have_children(&text[statement.start..statement.code_end])
      {
        return Err(SyntaxError(Message::NothingMayBeIndented, statements[index + 1].start as u32));
      }
      blocks[index].opens = true;
      stack.push(Frame { indent: statement.indent, child: None });
    }
  }
  if let Some(last) = blocks.last_mut() {
    last.closes += stack.len() as u32;
  }
  Ok(blocks)
}

/// True if the statement `code` can't have children, as a variable declaration can't.
fn cannot_have_children(code: &[u8]) -> bool {
  if code.starts_with(b"$") {
    return true;
  }
  let Some(name) = code.strip_prefix(b"@") else { return false };
  let end =
    name.iter().position(|it| !(it.is_ascii_alphanumeric() || *it == b'-')).unwrap_or(name.len());
  matches!(
    &name[..end],
    b"import"
      | b"use"
      | b"forward"
      | b"extend"
      | b"debug"
      | b"warn"
      | b"error"
      | b"return"
      | b"charset"
      | b"content"
  )
}

/// The state of a statement's code across its lines.
#[derive(Default)]
struct Scan {
  /// Open parentheses, brackets and interpolations.
  depth: u32,
  in_comment: bool,
}

impl Scan {
  /// Scans the line from `start` to `end`. Returns the end of its code, before trailing white space and a `//` comment.
  fn line(&mut self, text: &[u8], start: usize, end: usize) -> usize {
    let mut code_end = end;
    let mut i = start;
    while i < end {
      let byte = text[i];
      if self.in_comment {
        if text[i..end].starts_with(b"*/") {
          self.in_comment = false;
          i += 1;
        }
        i += 1;
        continue;
      }
      match byte {
        b'"' | b'\'' => {
          i += 1;
          while i < end && text[i] != byte {
            i += if text[i] == b'\\' { 2 } else { 1 };
          }
        }
        b'/' if text.get(i + 1) == Some(&b'*') => {
          self.in_comment = true;
          i += 1;
        }
        b'/' if text.get(i + 1) == Some(&b'/') => {
          code_end = i;
          break;
        }
        b'#' if text.get(i + 1) == Some(&b'{') => {
          self.depth += 1;
          i += 1;
        }
        b'(' | b'[' | b'{' => {
          self.depth += 1;
          if is_unquoted_url(text, i, end) {
            while i < end && text[i] != b')' {
              i += if text[i] == b'\\' { 2 } else { 1 };
            }
            self.depth -= 1;
          }
        }
        b')' | b']' | b'}' => self.depth = self.depth.saturating_sub(1),
        _ => {}
      }
      i += 1;
    }
    start + text[start..code_end.min(end)].trim_ascii_end().len()
  }

  /// True if the statement whose code so far is `code` goes on after its line: inside brackets or a comment, after the
  /// comma of a selector list, or before the header of an `@each` or `@for` has its last part.
  fn continues(&self, header: Header, code: &[u8]) -> bool {
    if self.depth > 0 || self.in_comment {
      return true;
    }
    let words: Vec<&[u8]> =
      code.split(u8::is_ascii_whitespace).filter(|it| !it.is_empty()).collect();
    let after = |names: &[&[u8]]| words.iter().rposition(|it| names.contains(it));
    match header {
      Header::Selector => code.ends_with(b","),
      Header::Each => after(&[b"in"]).is_none_or(|it| it + 1 == words.len()),
      Header::For => after(&[b"through", b"to"]).is_none_or(|it| it + 1 == words.len()),
      Header::Expression(keyword) => {
        words.len() <= keyword || words.last().is_some_and(|it| OPERATORS.contains(it))
      }
      Header::Other => false,
    }
  }
}

/// What kind of statement goes on after a line where its grammar asks for more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Header {
  /// A style rule, whose selector list goes on after a comma.
  Selector,
  Each,
  For,
  /// `@if`, `@else if`, `@while` and `@return`, whose expression follows that many words, and goes on after an operator.
  Expression(usize),
  Other,
}

/// The operators that an expression can't end with.
const OPERATORS: &[&[u8]] =
  &[b"and", b"or", b"not", b"==", b"!=", b"<", b">", b"<=", b">=", b"+", b"-", b"*", b"/", b"%"];

impl Header {
  /// The kind of the statement whose first line's code is `code`.
  fn of(code: &[u8]) -> Header {
    let name = |name: &[u8]| {
      code.strip_prefix(name).is_some_and(|rest| rest.first().is_none_or(u8::is_ascii_whitespace))
    };
    match code.first() {
      _ if name(b"@each") => Header::Each,
      _ if name(b"@for") => Header::For,
      _ if name(b"@if") || name(b"@while") || name(b"@return") => Header::Expression(1),
      _ if code.starts_with(b"@else") => {
        let words = code.split(u8::is_ascii_whitespace).filter(|it| !it.is_empty());
        match words.clone().nth(1) == Some(b"if") {
          true => Header::Expression(2),
          false => Header::Other,
        }
      }
      Some(b'@' | b'$' | b'=') => Header::Other,
      Some(b'+') if is_at_identifier(&code[1..]) => Header::Other,
      _ if code.starts_with(b"--") || !is_style_rule(code.strip_suffix(b",").unwrap_or(code)) => {
        Header::Other
      }
      _ => Header::Selector,
    }
  }
}

/// True if the `(` at `at` opens an unquoted `url(`, whose `//` isn't a comment.
fn is_unquoted_url(text: &[u8], at: usize, end: usize) -> bool {
  let is_url = at >= 3
    && text[at - 3..at].eq_ignore_ascii_case(b"url")
    && (at == 3 || !is_name_byte(text[at - 4]));
  is_url && !matches!(text[at + 1..end].trim_ascii_start().first(), Some(b'"' | b'\''))
}

fn is_name_byte(byte: u8) -> bool {
  byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') || byte >= 0x80
}

/// Dart Sass's `lookingAtIdentifier`, and an interpolation.
fn is_at_identifier(text: &[u8]) -> bool {
  let start =
    |byte: u8| byte.is_ascii_alphabetic() || byte == b'_' || byte == b'\\' || byte >= 0x80;
  match text {
    [b'#', b'{', ..] => true,
    [b'-', next, ..] => start(*next) || *next == b'-',
    [first, ..] => start(*first),
    [] => false,
  }
}

/// True if `code`, a statement without children, is a style rule, not a declaration: Dart Sass's
/// `_declarationOrStyleRule` in the indented syntax.
fn is_style_rule(code: &[u8]) -> bool {
  if code.starts_with(b"--") || !is_at_identifier(code) && !code.starts_with(b"*") {
    return !code.starts_with(b"--");
  }
  let mut depth = 0u32;
  let mut i = 0;
  while i < code.len() {
    match code[i] {
      b'"' | b'\'' => {
        let quote = code[i];
        i += 1;
        while i < code.len() && code[i] != quote {
          i += if code[i] == b'\\' { 2 } else { 1 };
        }
      }
      b'#' if code.get(i + 1) == Some(&b'{') => {
        depth += 1;
        i += 1;
      }
      b'(' | b'[' => depth += 1,
      b')' | b']' | b'}' => depth = depth.saturating_sub(1),
      b':' if depth == 0 => {
        let name = &code[..i];
        if name.iter().any(|it| {
          it.is_ascii_whitespace() || matches!(it, b'.' | b'&' | b'>' | b'~' | b'+' | b'[' | b',')
        }) {
          return true;
        }
        let after = &code[i + 1..];
        return match after.first() {
          None => false,
          Some(b':') => true,
          Some(byte) if byte.is_ascii_whitespace() => false,
          Some(_) => is_at_identifier(after),
        };
      }
      _ => {}
    }
    i += 1;
  }
  true
}

/// True if `value` is one bracketed expression: a map or list in parentheses or brackets, or a call, which a line can
/// break inside of and still read well. Flags such as `!default` can follow it.
pub(super) fn is_bracketed(value: &[u8]) -> bool {
  let mut value = value.trim_ascii();
  while let Some(bang) = value.iter().rposition(|&it| it == b'!')
    && value[bang + 1..].iter().all(|it| it.is_ascii_alphabetic())
  {
    value = value[..bang].trim_ascii_end();
  }
  let open = value.iter().position(|it| matches!(it, b'(' | b'['));
  let Some(open) = open.filter(|&it| value[..it].iter().all(|&it| is_name_byte(it) || it == b'.'))
  else {
    return false;
  };
  let mut depth = 0u32;
  let mut i = open;
  while i < value.len() {
    match value[i] {
      b'"' | b'\'' => {
        let quote = value[i];
        i += 1;
        while i < value.len() && value[i] != quote {
          i += if value[i] == b'\\' { 2 } else { 1 };
        }
      }
      b'(' | b'[' => depth += 1,
      b')' | b']' => {
        depth = depth.saturating_sub(1);
        if depth == 0 {
          return i + 1 == value.len();
        }
      }
      _ => {}
    }
    i += 1;
  }
  false
}

/// Writes the SCSS, and the map back to the Sass text.
struct Rewrite<'t> {
  text: &'t [u8],
  out: Vec<u8>,
  segments: Vec<Segment>,
  cursor: usize,
  forms: Vec<(u32, Form)>,
  comments: Vec<(u32, Comment)>,
  verbatim: Vec<(u32, Comment)>,
}

impl Rewrite<'_> {
  fn copy_to(&mut self, at: usize) {
    if at > self.cursor {
      self.segment(false);
      self.out.extend_from_slice(&self.text[self.cursor..at]);
      self.cursor = at;
    }
  }

  fn insert(&mut self, text: &[u8]) {
    self.segment(true);
    self.out.extend_from_slice(text);
  }

  /// Writes `with` for the Sass text up to `to`.
  fn replace(&mut self, to: usize, with: &[u8]) {
    self.insert(with);
    self.cursor = to;
  }

  /// Writes `with` for as many bytes of the Sass text, which keeps the offsets of what follows.
  fn overwrite(&mut self, with: &[u8]) {
    self.segment(false);
    self.out.extend_from_slice(with);
    self.cursor += with.len();
  }

  fn segment(&mut self, inserted: bool) {
    self.segments.push(Segment { out: self.out.len() as u32, src: self.cursor as u32, inserted });
  }

  fn code(&mut self, statement: &Statement, opens: bool) {
    let text = self.text;
    self.copy_to(statement.start);
    let start = self.out.len() as u32;
    if statement.is_verbatim {
      let head = Comment { start: statement.start as u32, end: statement.code_end as u32 };
      self.verbatim.push((start, head));
    }
    let rest = &text[statement.start..statement.code_end];
    match rest {
      [b'=', after, ..] => {
        self.forms.push((start, Form::Mixin));
        let space: &[u8] = if after.is_ascii_whitespace() { b"" } else { b" " };
        self.replace(statement.start + 1, &[b"@mixin".as_slice(), space].concat());
      }
      [b'+', after @ ..] if is_at_identifier(after) => {
        self.forms.push((start, Form::Include));
        self.replace(statement.start + 1, b"@include ");
      }
      [b'\\', ..] => {
        self.forms.push((start, Form::Backslash));
        self.replace(statement.start + 1, b"");
      }
      _ => {}
    }
    self.copy_to(statement.code_end);
    let code = &text[statement.start..statement.code_end];
    let has_form = self.forms.last().is_some_and(|it| it.0 == start);
    if opens {
      self.insert(b" {");
    } else if !code.ends_with(b";") {
      let is_rule = !has_form && !matches!(code.first(), Some(b'@' | b'$')) && is_style_rule(code);
      self.insert(if is_rule { b" {}" } else { b";" });
    }
  }

  fn comment(&mut self, statement: &Statement, loud: bool, lines: bool) {
    let text = self.text;
    let (start, end) = (statement.start, statement.end);
    let body = &text[start + 2..end];
    let closed_at = memchr::memmem::find(body, b"*/").map(|it| start + 2 + it);
    if !lines {
      if loud && closed_at.is_none() {
        self.copy_to(end);
        self.insert(b" */");
      }
      return;
    }
    self.copy_to(start);
    self.comments.push((self.out.len() as u32, Comment { start: start as u32, end: end as u32 }));
    match loud {
      true => self.copy_to(start + 2),
      false => self.overwrite(b"/*"),
    }
    let keeps_end = loud && text[..end].trim_ascii_end().ends_with(b"*/");
    let last = if keeps_end { start + text[start..end].trim_ascii_end().len() - 2 } else { end };
    for at in memchr::memmem::find_iter(&text[start + 2..last], b"*/") {
      self.copy_to(start + 2 + at);
      self.overwrite(b"* ");
    }
    self.copy_to(end);
    if !keeps_end {
      self.insert(b" */");
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn scss(sass: &str) -> String {
    String::from_utf8(to_scss(sass.as_bytes()).unwrap().text).unwrap()
  }

  #[test]
  fn adds_braces_and_semicolons() {
    assert_eq!(
      scss(".a\n  color: red\n  .b\n    top: 0\n\n.c\n  x: y\n"),
      ".a {\n  color: red;\n  .b {\n    top: 0;}}\n\n.c {\n  x: y;}\n"
    );
  }

  #[test]
  fn spells_out_shorthands() {
    let scss = to_scss(b"=m($a)\n  x: $a\n.a\n  +m(1)\n  + .b\n    y: z\n").unwrap();
    let text = String::from_utf8(scss.text.clone()).unwrap();
    assert_eq!(text, "@mixin m($a) {\n  x: $a;}\n.a {\n  @include m(1);\n  + .b {\n    y: z;}}\n");
    assert_eq!(scss.form(0), Some(Form::Mixin));
    assert_eq!(scss.form(text.find("@include").unwrap() as u32), Some(Form::Include));
  }

  #[test]
  fn tells_rules_from_declarations() {
    assert_eq!(
      scss(".a\n  b:hover\n  c: d\n  e:1px\n  &\n"),
      ".a {\n  b:hover {}\n  c: d;\n  e:1px;\n  & {}}\n"
    );
  }

  #[test]
  fn continues_lines_in_brackets_and_after_commas() {
    assert_eq!(scss(".a,\n.b\n  x: f(1,\n    2)\n"), ".a,\n.b {\n  x: f(1,\n    2);}\n");
  }

  #[test]
  fn continues_only_what_dart_sass_does() {
    assert_eq!(scss("g\n  @extend a,\n  d\n"), "g {\n  @extend a,;\n  d {}}\n");
    assert_eq!(scss("@each $a\n  in b,\n c\n  x: $a\n"), "@each $a\n  in b, {\n c {\n  x: $a;}}\n");
    assert_eq!(scss("@for $i from 1\n  to 3\n  x: $i\n"), "@for $i from 1\n  to 3 {\n  x: $i;}\n");
  }

  #[test]
  fn continues_what_dart_sass_1_84_does() {
    assert_eq!(scss("$a:\n  b\n"), "$a:\n  b;\n");
    assert_eq!(
      scss("a\n  @if\n    $a == b and\n    $c\n    e: f\n"),
      "a {\n  @if\n    $a == b and\n    $c {\n    e: f;}}\n"
    );
    assert_eq!(scss("d\n  + a\n"), "d {\n  + a {}}\n");
  }

  #[test]
  fn closes_comments() {
    assert_eq!(scss("// a\n  b */\n.c\n  x: y // z\n"), "/* a\n  b *  */\n.c {\n  x: y; // z\n}\n");
  }

  #[test]
  fn maps_back_to_the_sass() {
    let scss = to_scss(b"=m\n  x: y\n").unwrap();
    let text = String::from_utf8(scss.text.clone()).unwrap();
    assert_eq!(scss.source(text.find("x:").unwrap() as u32), 5);
  }

  #[test]
  fn finds_bracketed_values() {
    assert!(is_bracketed(b"(a: 1, b: 2) !default"));
    assert!(is_bracketed(b"map.merge($a, (b: c))"));
    assert!(is_bracketed(b"button($a, $b)"));
    assert!(!is_bracketed(b"0 1px rgba($a, 0.2), 0 2px rgba($b, 0.1)"));
    assert!(!is_bracketed(b"(a) + (b)"));
    assert!(!is_bracketed(b"red"));
  }

  #[test]
  fn rejects_bad_indentation() {
    assert!(to_scss(b"  .a\n").is_err());
    assert!(to_scss(b".a\n    x: y\n  z: w\n").is_err());
    assert!(to_scss(b".a\n\tx: y\n.b\n  z: w\n").is_err());
    assert!(to_scss(b"@media a\n  $b: 1\n    c: d\n").is_ok());
  }
}
