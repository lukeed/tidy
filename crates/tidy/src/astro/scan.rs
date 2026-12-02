//! Rewrites the template of an Astro file as TSX that oxc parses, with notes on what TSX can't say.

use super::map::{Edits, Mark, Mask, Texts};
use crate::Error;

const MAX_DEPTH: u32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
  /// `<!-- -->`, an empty expression container in the TSX.
  Comment,
  /// `<!doctype>`, an empty expression container in the TSX.
  Doctype,
  /// The content of `<style>` or an element with `is:raw`, blank in the TSX.
  Raw,
  /// The content of `<script>`, blank in the TSX.
  Script,
  /// A template literal as an attribute's value, in braces in the TSX.
  Backtick,
  /// `{name}` or `{expression}` as an attribute, written as `a={…}`.
  Shorthand,
  /// A `<` that isn't a tag, where Astro's text node ends and the next begins.
  Break,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Note {
  pub(crate) kind: Kind,
  pub(crate) start: u32,
  pub(crate) end: u32,
}

/// The texts of a template, and the notes, at their offsets in those texts.
pub(crate) struct Tsx {
  pub(crate) texts: Texts,
  pub(crate) notes: Vec<Note>,
}

/// Rewrites the template that starts at `body` as one TSX fragment.
pub(crate) fn rewrite(text: &str, body: usize) -> Result<Tsx, Error> {
  let mut scanner = Scanner {
    text,
    bytes: text.as_bytes(),
    pos: body,
    edits: Edits::default(),
    notes: Vec::new(),
    depth: 0,
  };
  scanner.edits.insert(body, "<>");
  scanner.children(Context::Top, false)?;
  scanner.edits.insert(text.len(), "</>");
  let texts = scanner.edits.apply(text, body);
  let mut notes = scanner.notes;
  for note in &mut notes {
    let start = texts.map.forward(note.start);
    note.end = texts.map.forward_end(note.end).max(start);
    note.start = start;
  }
  Ok(Tsx { texts, notes })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
  Top,
  Element,
  Fragment,
  Braced,
}

/// What `children` read: how many of Astro's children, and where the last that isn't white space ends.
#[derive(Default)]
struct Run {
  count: usize,
  trailing_space: bool,
  last_is_node: bool,
  end: Option<Mark>,
}

impl Run {
  fn child(&mut self, node: bool, end: Mark) {
    self.count += 1;
    self.trailing_space = false;
    self.last_is_node = node;
    self.end = Some(end);
  }

  fn text(&mut self, space: bool, end: Mark) {
    match space {
      true => {
        self.count += 1;
        self.trailing_space = true;
      }
      false => self.child(false, end),
    }
  }

  fn single_node(&self) -> bool {
    self.count - usize::from(self.trailing_space) == 1 && self.last_is_node
  }
}

struct Scanner<'t> {
  text: &'t str,
  bytes: &'t [u8],
  pos: usize,
  edits: Edits,
  notes: Vec<Note>,
  depth: u32,
}

fn error(message: &str, at: usize) -> Error {
  Error::Syntax { message: message.to_owned(), at }
}

fn is_space(byte: u8) -> bool {
  matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C')
}

fn is_word(byte: u8) -> bool {
  byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

fn is_name(byte: u8) -> bool {
  is_word(byte) || byte == b'-' || byte == b'.'
}

const VOID: &[&str] = &[
  "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
  "track", "wbr",
];

/// The words after which an expression starts, so that `/` is a regular expression and `<` a tag.
const BEFORE_EXPRESSION: &[&str] = &[
  "return",
  "typeof",
  "instanceof",
  "in",
  "of",
  "new",
  "delete",
  "void",
  "throw",
  "case",
  "do",
  "else",
  "yield",
  "await",
];

/// The reserved words that can't stand as an expression, which shorthand attributes may still name.
const RESERVED: &[&str] = &[
  "break",
  "case",
  "catch",
  "class",
  "const",
  "continue",
  "debugger",
  "default",
  "delete",
  "do",
  "else",
  "enum",
  "export",
  "extends",
  "finally",
  "for",
  "function",
  "if",
  "import",
  "in",
  "instanceof",
  "new",
  "return",
  "switch",
  "throw",
  "try",
  "typeof",
  "var",
  "void",
  "while",
  "with",
];

impl Scanner<'_> {
  fn at(&self, i: usize) -> Option<u8> {
    self.bytes.get(i).copied()
  }

  fn skip(&mut self, to: usize) {
    self.edits.skip(self.pos, to);
    self.pos = to;
  }

  fn insert(&mut self, text: &'static str) {
    self.edits.insert(self.pos, text);
  }

  fn mark(&self) -> Mark {
    self.edits.mark(self.pos)
  }

  fn note(&mut self, kind: Kind, start: usize, end: usize) {
    self.notes.push(Note { kind, start: start as u32, end: end as u32 });
  }

  fn skip_space(&self, mut i: usize) -> usize {
    while self.at(i).is_some_and(is_space) {
      i += 1;
    }
    i
  }

  fn skip_trivia(&self, mut i: usize) -> usize {
    loop {
      i = self.skip_space(i);
      match (self.at(i), self.at(i + 1)) {
        (Some(b'/'), Some(b'/')) => {
          i = memchr::memchr(b'\n', &self.bytes[i..]).map_or(self.bytes.len(), |it| i + it);
        }
        (Some(b'/'), Some(b'*')) => match memchr::memmem::find(&self.bytes[i + 2..], b"*/") {
          Some(end) => i += end + 4,
          None => return self.bytes.len(),
        },
        _ => return i,
      }
    }
  }

  fn word_end(&self, mut i: usize) -> usize {
    while self.at(i).is_some_and(is_word) {
      i += 1;
    }
    i
  }

  fn name_end(&self, mut i: usize) -> usize {
    while self.at(i).is_some_and(is_name) {
      i += 1;
    }
    i
  }

  /// Whether the `<` at `i` starts a tag, by HTML's rule.
  fn tag_start(&self, i: usize) -> bool {
    self.at(i + 1).is_none_or(|it| it.is_ascii_alphabetic() || matches!(it, b'/' | b'>' | b'!'))
  }

  fn comment_end(&self, i: usize) -> Option<usize> {
    if !self.bytes[i..].starts_with(b"<!--") {
      return None;
    }
    memchr::memmem::find(&self.bytes[i + 4..], b"-->").map(|it| i + 4 + it + 3)
  }

  fn enter(&mut self) -> Result<(), Error> {
    self.depth += 1;
    match self.depth > MAX_DEPTH {
      true => Err(Error::TooDeep),
      false => Ok(()),
    }
  }

  fn children(&mut self, context: Context, foreign: bool) -> Result<Run, Error> {
    self.enter()?;
    let mut run = Run::default();
    loop {
      let Some(byte) = self.at(self.pos) else {
        return match context {
          Context::Top => Ok(run),
          _ => Err(error("Expected a closing tag", self.pos)),
        };
      };
      match byte {
        b'<' if self.tag_start(self.pos) => match self.at(self.pos + 1) {
          Some(b'/') => {
            return match context {
              Context::Element | Context::Fragment => {
                self.depth -= 1;
                Ok(run)
              }
              _ => Err(error("Unexpected closing tag", self.pos)),
            };
          }
          Some(b'!') => {
            self.bang(context)?;
            run.child(false, self.mark());
          }
          _ => {
            self.node()?;
            run.child(true, self.mark());
          }
        },
        b'{' if !foreign => {
          self.container()?;
          run.child(false, self.mark());
        }
        b'}' if !foreign => match context {
          Context::Top => self.skip(self.pos + 1),
          Context::Braced => {
            self.depth -= 1;
            return Ok(run);
          }
          _ => return Err(error("Unexpected token `}`", self.pos)),
        },
        _ => self.text(&mut run, foreign),
      }
    }
  }

  fn text(&mut self, run: &mut Run, foreign: bool) {
    let start = self.pos;
    let mut i = self.stop(start, foreign);
    let mut from = start;
    if self.at(i) == Some(b'<') && !self.tag_start(i) {
      if i > start {
        self.note(Kind::Break, i, i);
        self.copy_text(start, i, foreign);
        run.text(self.space(start, i), self.mark());
        from = i;
      }
      i = self.stop(i + 1, foreign);
      while self.at(i) == Some(b'<') && !self.tag_start(i) {
        i = self.stop(i + 1, foreign);
      }
    }
    self.copy_text(from, i, foreign);
    self.pos = i;
    run.text(self.space(from, i), self.mark());
  }

  /// Where the text from `i` stops: at `<`, or at `{` and `}` but in `<math>`.
  fn stop(&self, i: usize, foreign: bool) -> usize {
    let rest = &self.bytes[i..];
    let found = match foreign {
      true => memchr::memchr(b'<', rest),
      false => memchr::memchr3(b'<', b'{', b'}', rest),
    };
    found.map_or(self.bytes.len(), |it| i + it)
  }

  /// Masks the text from `from` to `to`, which only has `>`, a leading `<`, or braces in `<math>`, to mask.
  fn copy_text(&mut self, from: usize, to: usize, foreign: bool) {
    let rest = &self.bytes[from..to];
    let masks = rest.first() == Some(&b'<')
      || memchr::memchr(b'>', rest).is_some()
      || (foreign && memchr::memchr2(b'{', b'}', rest).is_some());
    if masks {
      self.edits.mask(from, to, Mask::Text);
    }
  }

  fn space(&self, start: usize, end: usize) -> bool {
    self.bytes[start..end].iter().all(|&it| is_space(it))
  }

  /// `<!-- -->` anywhere, `<!doctype>` at the top.
  fn bang(&mut self, context: Context) -> Result<(), Error> {
    let start = self.pos;
    let (kind, end) = match self.comment_end(start) {
      Some(end) => (Kind::Comment, end),
      None if context == Context::Top && !self.bytes[start..].starts_with(b"<!--") => {
        let end = memchr::memchr(b'>', &self.bytes[start..])
          .ok_or_else(|| error("Unterminated doctype", start))?;
        (Kind::Doctype, start + end + 1)
      }
      None => return Err(error("Unterminated comment", start)),
    };
    self.note(kind, start, end);
    self.edits.mask(start, end, Mask::Braces);
    self.pos = end;
    Ok(())
  }

  fn node(&mut self) -> Result<(), Error> {
    match self.at(self.pos + 1) {
      Some(b'>') => self.fragment(),
      _ => self.element(),
    }
  }

  fn fragment(&mut self) -> Result<(), Error> {
    self.pos = self.pos + 2;
    self.children(Context::Fragment, false)?;
    let close = self.skip_space(self.pos + 2);
    if self.at(close) != Some(b'>') {
      return Err(error("Expected `</>`", self.pos));
    }
    self.pos = close + 1;
    Ok(())
  }

  fn element(&mut self) -> Result<(), Error> {
    let start = self.pos;
    let end = self.name_end(start + 1);
    let name = &self.text[start + 1..end];
    if name == "script" {
      return self.script(end);
    }
    self.pos = end;
    let raw = self.attributes()? || name == "style";
    match self.at(self.pos) {
      Some(b'/') => {
        let close = self.skip_space(self.pos + 1);
        if self.at(close) != Some(b'>') {
          return Err(error("Expected `>`", close));
        }
        self.pos = close + 1;
        Ok(())
      }
      Some(b'>') if VOID.contains(&name) => {
        self.insert("/");
        self.pos = self.pos + 1;
        Ok(())
      }
      Some(b'>') => {
        self.pos = self.pos + 1;
        match raw {
          true => self.raw(name)?,
          false => {
            self.children(Context::Element, name == "math")?;
          }
        }
        self.closing(name)
      }
      _ => Err(error("Expected `>`", self.pos)),
    }
  }

  fn closing(&mut self, name: &str) -> Result<(), Error> {
    let start = self.skip_space(self.pos + 2);
    let end = self.name_end(start);
    if &self.text[start..end] != name {
      return Err(error(&format!("Expected corresponding closing tag for `{name}`"), self.pos));
    }
    let close = self.skip_space(end);
    if self.at(close) != Some(b'>') {
      return Err(error("Expected `>`", close));
    }
    self.pos = close + 1;
    Ok(())
  }

  fn raw(&mut self, name: &str) -> Result<(), Error> {
    let start = self.pos;
    let closing = format!("</{name}");
    let end = memchr::memmem::find(&self.bytes[start..], closing.as_bytes())
      .map(|it| start + it)
      .ok_or_else(|| error(&format!("Expected `</{name}>`"), start))?;
    if end > start {
      self.note(Kind::Raw, start, end);
      self.edits.mask(start, end, Mask::Blank);
    }
    self.pos = end;
    Ok(())
  }

  fn script(&mut self, end: usize) -> Result<(), Error> {
    self.pos = end;
    self.attributes()?;
    if self.at(self.pos) == Some(b'/') {
      let close = self.skip_space(self.pos + 1);
      if self.at(close) != Some(b'>') {
        return Err(error("Expected `>`", close));
      }
      self.pos = close + 1;
      return Ok(());
    }
    self.pos = self.pos + 1;
    let start = self.pos;
    let end = memchr::memmem::find(&self.bytes[start..], b"</script")
      .map(|it| start + it)
      .ok_or_else(|| error("Expected `</script>`", start))?;
    if end > start {
      self.note(Kind::Script, start, end);
      self.edits.mask(start, end, Mask::Blank);
    }
    self.pos = end;
    let close = self.skip_space(end + 8);
    match self.at(close) {
      Some(b'>') => self.pos = close + 1,
      _ => {
        self.pos = end + 8;
        self.insert(">");
      }
    }
    Ok(())
  }

  /// Reads the attributes up to `/` or `>`, and tells if one is `is:raw`.
  fn attributes(&mut self) -> Result<bool, Error> {
    let mut raw = false;
    loop {
      let next = self.skip_trivia(self.pos);
      self.pos = next;
      match self.at(next) {
        Some(b'>' | b'/') => return Ok(raw),
        None | Some(b'<') => return Err(error("Expected `>`", next)),
        Some(b'{') => self.brace_attribute()?,
        Some(_) => raw |= self.named_attribute()?,
      }
    }
  }

  fn named_attribute(&mut self) -> Result<bool, Error> {
    let start = self.pos;
    let mut end = start;
    while self.at(end).is_some_and(|it| {
      !matches!(it, b'=' | b'>' | b'/' | b'{' | b'}' | b'<')
        && !matches!(it, b' ' | b'\t' | b'\n' | b'\r')
    }) {
      end += 1;
    }
    if end == start {
      end += self.text[start..].chars().next().map_or(1, char::len_utf8);
    }
    let raw = &self.text[start..end] == "is:raw";
    if Mask::Name.changes(&self.bytes[start..end]) {
      self.edits.mask(start, end, Mask::Name);
    }
    self.pos = end;
    let equals = self.skip_trivia(end);
    if self.at(equals) == Some(b'=') {
      self.pos = equals + 1;
      self.value()?;
    }
    Ok(raw)
  }

  fn value(&mut self) -> Result<(), Error> {
    let start = self.skip_space(self.pos);
    match self.at(start) {
      Some(quote @ (b'"' | b'\'')) => {
        let end = memchr::memchr(quote, &self.bytes[start + 1..])
          .ok_or_else(|| error("Unterminated string", start))?;
        self.pos = start + 1 + end + 1;
      }
      Some(b'{') => {
        self.pos = start + 1;
        if self.at(self.skip_trivia(self.pos)) == Some(b'}') {
          return Err(error("Empty attribute expression", start));
        }
        self.js()?;
        self.pos = self.pos + 1;
      }
      Some(b'`') => {
        self.pos = start;
        self.insert("{");
        self.template()?;
        self.note(Kind::Backtick, start, self.pos);
        self.insert("}");
      }
      Some(b'<') => {
        self.pos = start;
        self.node()?;
      }
      None | Some(b'>' | b'}') => return Err(error("Expected an attribute value", start)),
      Some(_) => {
        let mut end = start;
        while self
          .at(end)
          .is_some_and(|it| !matches!(it, b'>' | b'{' | b'}' | b'<') && !is_space(it))
        {
          end += 1;
        }
        self.pos = start;
        self.insert("\"");
        if memchr::memchr(b'"', &self.bytes[start..end]).is_some() {
          self.edits.mask(start, end, Mask::Quote);
        }
        self.pos = end;
        self.insert("\"");
      }
    }
    Ok(())
  }

  fn brace_attribute(&mut self) -> Result<(), Error> {
    let start = self.pos;
    let inner = self.skip_trivia(start + 1);
    if self.at(inner) == Some(b'}') {
      self.skip(inner + 1);
      return Ok(());
    }
    if self.bytes[inner..].starts_with(b"...") {
      self.pos = start + 1;
      self.js()?;
      self.pos = self.pos + 1;
      return Ok(());
    }
    self.insert("a=");
    let word = self.word_end(inner);
    let close = self.skip_trivia(word);
    if word > inner && self.at(close) == Some(b'}') {
      let name = &self.text[inner..word];
      self.pos = inner;
      if RESERVED.contains(&name) {
        self.edits.mask(inner, word, Mask::All);
      }
      self.pos = close + 1;
    } else {
      self.pos = start + 1;
      self.js()?;
      self.pos = self.pos + 1;
    }
    self.note(Kind::Shorthand, start, self.pos);
    Ok(())
  }

  /// `{…}` as a child: an expression, a spread, or children of its own.
  fn container(&mut self) -> Result<(), Error> {
    let start = self.pos;
    let inner = self.skip_trivia(start + 1);
    if self.at(inner) != Some(b'<') {
      self.pos = start + 1;
      self.js()?;
      self.pos = self.pos + 1;
      return Ok(());
    }
    self.pos = inner;
    let first = self.mark();
    let run = self.children(Context::Braced, false)?;
    if !run.single_node() {
      self.edits.insert_at(run.end.unwrap_or(first), "</>");
      self.edits.insert_at(first, "<>");
    }
    self.pos = self.pos + 1;
    Ok(())
  }

  /// Reads code up to the `}` that closes it.
  fn js(&mut self) -> Result<(), Error> {
    self.enter()?;
    let mut depth = 0u32;
    let mut operand = true;
    loop {
      let Some(byte) = self.at(self.pos) else {
        return Err(error("Expected `}`", self.pos));
      };
      match byte {
        b'}' if depth == 0 => {
          self.depth -= 1;
          return Ok(());
        }
        b'}' => {
          depth -= 1;
          operand = false;
          self.pos += 1;
        }
        b'{' => {
          depth += 1;
          operand = true;
          self.pos += 1;
        }
        b'\'' | b'"' => {
          self.pos = self.string_end(self.pos);
          operand = false;
        }
        b'`' => {
          self.template()?;
          operand = false;
        }
        b'/' if matches!(self.at(self.pos + 1), Some(b'/' | b'*')) => {
          self.pos = self.skip_trivia(self.pos);
        }
        b'/' if operand => {
          self.pos = self.regex_end(self.pos);
          operand = false;
        }
        b'<' if operand && self.jsx_start(self.pos) => {
          self.jsx_run()?;
          operand = false;
        }
        b')' | b']' => {
          operand = false;
          self.pos += 1;
        }
        b'=' if self.at(self.pos + 1) == Some(b'>') => {
          operand = true;
          self.pos += 2;
        }
        _ if is_space(byte) => self.pos += 1,
        _ if is_word(byte)
          || (byte == b'.' && self.at(self.pos + 1).is_some_and(|it| it.is_ascii_digit())) =>
        {
          let end = self.word_end(self.pos + 1);
          operand = BEFORE_EXPRESSION.contains(&&self.text[self.pos..end]);
          self.pos = end;
        }
        _ => {
          operand = true;
          self.pos += 1;
        }
      }
    }
  }

  fn string_end(&self, start: usize) -> usize {
    let quote = self.bytes[start];
    let mut i = start + 1;
    while let Some(at) =
      self.bytes.get(i..).and_then(|rest| memchr::memchr3(quote, b'\\', b'\n', rest))
    {
      i += at;
      match self.bytes[i] {
        b'\\' => i += 2,
        b'\n' => return i,
        _ => return i + 1,
      }
    }
    self.bytes.len()
  }

  fn regex_end(&self, start: usize) -> usize {
    let mut i = start + 1;
    let mut class = false;
    while let Some(byte) = self.at(i) {
      match byte {
        b'\\' => i += 1,
        b'\n' => return i,
        b'[' => class = true,
        b']' => class = false,
        b'/' if !class => return self.word_end(i + 1),
        _ => {}
      }
      i += 1;
    }
    self.bytes.len()
  }

  /// Reads a template literal, with the code of its substitutions.
  fn template(&mut self) -> Result<(), Error> {
    let start = self.pos;
    self.pos += 1;
    loop {
      let at = (self.bytes.get(self.pos..))
        .and_then(|rest| memchr::memchr3(b'`', b'\\', b'$', rest))
        .ok_or_else(|| error("Unterminated template", start))?;
      self.pos += at;
      match self.bytes[self.pos] {
        b'\\' => self.pos += 2,
        b'`' => {
          self.pos += 1;
          return Ok(());
        }
        _ if self.at(self.pos + 1) == Some(b'{') => {
          self.pos += 2;
          self.js()?;
          self.pos += 1;
        }
        _ => self.pos += 1,
      }
    }
  }

  /// Whether the `<` at `i`, where an expression starts, opens a tag rather than type parameters.
  fn jsx_start(&self, i: usize) -> bool {
    match self.at(i + 1) {
      Some(b'>') => true,
      Some(byte) if byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$' => {
        let after = self.skip_space(self.name_end(i + 1));
        let generic = self.at(after) == Some(b',')
          || (self.bytes[after..].starts_with(b"extends")
            && self.at(after + 7).is_some_and(is_space));
        !generic
      }
      _ => false,
    }
  }

  /// Reads a tag in code, and the tags right after it, which Astro takes as one fragment.
  fn jsx_run(&mut self) -> Result<(), Error> {
    let first = self.mark();
    self.node()?;
    let mut run = false;
    loop {
      let gap = self.skip_trivia(self.pos);
      let sibling = self.at(gap) == Some(b'<')
        && (self.comment_end(gap).is_some() || {
          let next = self.skip_space(gap + 1);
          self
            .at(next)
            .is_some_and(|it| it.is_ascii_alphabetic() || matches!(it, b'_' | b'$' | b'>'))
        });
      if !sibling {
        break;
      }
      run = true;
      self.pos = gap;
      match self.comment_end(gap) {
        Some(_) => self.bang(Context::Fragment)?,
        None => self.node()?,
      }
    }
    if run {
      self.insert("</>");
      self.edits.insert_at(first, "<>");
    }
    Ok(())
  }
}
