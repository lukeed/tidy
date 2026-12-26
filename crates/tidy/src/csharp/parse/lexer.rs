//! Roslyn's `Lexer`, for the whole text at once: the tokens of the text, with their trivia in the tree, and the
//! directives' structures in a tree of their own.
//!
//! An interpolated string is one token, as in Roslyn, whose parts come after the tokens of the text: its start, its
//! texts, its interpolations, each with the tokens of its expression and a token of kind `EndOfFileToken` that ends
//! them, and its end. Raw strings are checked as Roslyn's parser checks them.

use super::Fail;
use super::unicode;
use crate::csharp::syntax::TriviaData;
use crate::csharp::syntax::{NONE, SyntaxKind, token_flags};
use crate::stack::Stack;

/// A token as the lexer reads it: its leading trivia are `trivia[leading..trailing]`, its trailing trivia
/// `trivia[trailing..end]`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lexed {
  pub(super) kind: SyntaxKind,
  /// The keyword an identifier can be, or its kind.
  pub(super) contextual: SyntaxKind,
  pub(super) start: u32,
  pub(super) len: u32,
  pub(super) leading: u32,
  pub(super) trailing: u32,
  pub(super) end: u32,
  /// Index into the interpolation parts, relative to the end of the outer tokens.
  pub(super) parts: u32,
  /// Precomputed `token_flags::LEADING_NON_WS` and `token_flags::TRAILING_COMMENT`.
  pub(super) flags: u8,
}

pub(super) type LResult<T> = Result<T, Fail>;

/// The kinds of interpolated and raw strings: Roslyn's `InterpolatedStringKind`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum StringKind {
  Normal,
  Verbatim,
  SingleLineRaw,
  MultiLineRaw,
}

/// The braces and colon of an interpolation, as offsets in the text.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hole {
  pub(super) open: (u32, u32),
  pub(super) colon: Option<u32>,
  pub(super) close: (u32, u32),
}

/// Reused while scanning numbers and interpolated strings.
#[derive(Default)]
pub(super) struct Scratch {
  parts: Vec<Lexed>,
  pool: Vec<Vec<Lexed>>,
  holes: Vec<Hole>,
  pub(super) digits: String,
}

impl Scratch {
  pub(super) fn clear(&mut self) {
    // The main token buffer already holds the previous string's parts.
    // Don't keep another large allocation just for interpolations.
    if self.parts.capacity() > super::RESERVE_LIMIT
      || self.holes.capacity() > super::RESERVE_LIMIT
      || self.digits.capacity() > super::RESERVE_LIMIT
    {
      *self = Self::default();
    } else {
      self.parts.clear();
      self.holes.clear();
    }
  }
}

pub(super) struct Lexer<'t> {
  pub(super) text: &'t str,
  pub(super) bytes: &'t [u8],
  pub(super) ascii: bool,
  pub(super) pos: usize,
  /// Where the text ends for the lexer: the end of an interpolation's expression, or of the text.
  pub(super) limit: usize,
  /// Where it starts: the start of an interpolation's expression, or of the text.
  floor: usize,
  pub(super) trivia: &'t mut Vec<TriviaData>,
  /// Whether directives are trivia: not in interpolations.
  directives: bool,
  pub(super) dirs: super::directive::Directives<'t>,
  /// The tokens of the text, then the parts of interpolated strings.
  pub(super) tokens: Vec<Lexed>,
  pub(super) scratch: Scratch,
  /// The end part of the last interpolated string read.
  string_end: usize,
  stack: Stack,
}

/// Punctuation whose token never depends on the following byte.
static SINGLE: [SyntaxKind; 256] = {
  use SyntaxKind as K;
  let mut table = [K::None; 256];
  table[b',' as usize] = K::CommaToken;
  table[b';' as usize] = K::SemicolonToken;
  table[b'~' as usize] = K::TildeToken;
  table[b'(' as usize] = K::OpenParenToken;
  table[b')' as usize] = K::CloseParenToken;
  table[b'{' as usize] = K::OpenBraceToken;
  table[b'}' as usize] = K::CloseBraceToken;
  table[b'[' as usize] = K::OpenBracketToken;
  table[b']' as usize] = K::CloseBracketToken;
  table
};

/// The bytes that may start trivia: whitespace, line breaks, comments, directives, conflict markers, and characters
/// above ASCII, which may be whitespace or line breaks.
static MAY_START_TRIVIA: [bool; 256] = {
  let mut table = [false; 256];
  let mut byte = 0x80;
  while byte < 256 {
    table[byte] = true;
    byte += 1;
  }
  let starts = *b" \t\x0B\x0C\x1A\r\n/#@|=<";
  let mut at = 0;
  while at < starts.len() {
    table[starts[at] as usize] = true;
    at += 1;
  }
  table
};

/// Roslyn's `SyntaxFacts.IsWhitespace`, for a character above ASCII.
fn is_unicode_whitespace(char: char) -> bool {
  matches!(char, '\u{A0}' | '\u{FEFF}') || unicode::flags(char) & unicode::SPACE != 0
}

impl<'t> Lexer<'t> {
  pub(super) fn new(
    text: &'t str,
    symbols: &'t [&'t str],
    trivia: &'t mut Vec<TriviaData>,
  ) -> Self {
    Lexer {
      text,
      bytes: text.as_bytes(),
      ascii: text.is_ascii(),
      pos: 0,
      limit: text.len(),
      floor: 0,
      trivia,
      directives: true,
      dirs: super::directive::Directives::new(symbols),
      tokens: Vec::new(),
      scratch: Scratch::default(),
      string_end: 0,
      stack: Stack::new(),
    }
  }

  /// Lexes the whole text. The tokens of interpolated strings' parts follow the text's, which end with
  /// `EndOfFileToken`. Returns the number of tokens up to and including that end token.
  pub(super) fn run(&mut self) -> LResult<usize> {
    let mut out = std::mem::take(&mut self.tokens);
    loop {
      match self.lex_token(&mut out) {
        Ok(SyntaxKind::EndOfFileToken) => break,
        Ok(_) => {}
        Err(error) => {
          self.tokens = out;
          return Err(error);
        }
      }
    }
    Ok(self.finish(out))
  }

  /// Between directives the lexer has no symbol-dependent state. Resume copying at a
  /// shared token boundary, leaving directives, disabled text and interpolation parts
  /// to the ordinary lexer. Trivia indices can move even when byte offsets don't.
  pub(super) fn branch(&mut self, tokens: &[Lexed], trivia: &[TriviaData]) -> LResult<usize> {
    let mut out = std::mem::take(&mut self.tokens);
    let mut at = 0;
    loop {
      while at < tokens.len() && (tokens[at].start as usize) < self.pos {
        at += 1;
      }
      let first = at;
      let offset = self.trivia.len() as u32;
      while let Some(token) = tokens.get(at) {
        if token.flags & token_flags::LEADING_NON_WS != 0
          || matches!(token.kind, SyntaxKind::InterpolatedStringToken | SyntaxKind::EndOfFileToken)
        {
          break;
        }
        if at == first {
          let start = if token.leading == token.trailing {
            token.start
          } else {
            trivia[token.leading as usize].start
          };
          if start as usize != self.pos {
            break;
          }
        }
        let index = |i| offset + (i - tokens[first].leading);
        out.push(Lexed {
          leading: index(token.leading),
          trailing: index(token.trailing),
          end: index(token.end),
          ..*token
        });
        at += 1;
      }
      if at > first {
        let last = &tokens[at - 1];
        self.trivia.extend_from_slice(&trivia[tokens[first].leading as usize..last.end as usize]);
        self.pos = if last.trailing == last.end {
          last.start + last.len
        } else {
          let end = &trivia[last.end as usize - 1];
          end.start + end.len
        } as usize;
      }
      if self.lex_token(&mut out)? == SyntaxKind::EndOfFileToken {
        return Ok(self.finish(out));
      }
    }
  }

  fn finish(&mut self, mut out: Vec<Lexed>) -> usize {
    let offset = out.len();
    // Keep interpolation offsets relative to this boundary. No need to
    // revisit all the ordinary tokens to rebase a handful of interpolations.
    out.append(&mut self.scratch.parts);
    self.tokens = out;
    offset
  }

  /// Fails if the lexer, in strings in interpolations or in a directive's parentheses, has used too much of the
  /// stack.
  pub(super) fn check_stack(&self) -> LResult<()> {
    if !self.stack.has_room() {
      return Err(Fail::TooDeep);
    }
    Ok(())
  }

  pub(super) fn fail<T>(&self, at: usize, message: &'static str) -> LResult<T> {
    Err(Fail::Syntax { at: at as u32, message })
  }

  // ───────────────────────────── characters ─────────────────────────────

  #[inline]
  pub(super) fn peek(&self, n: usize) -> u8 {
    let at = self.pos + n;
    if at < self.limit { self.bytes[at] } else { 0 }
  }

  #[inline]
  pub(super) fn at_end(&self) -> bool {
    self.pos >= self.limit
  }

  /// The character at `at`, and its length in bytes.
  #[inline]
  pub(super) fn char_at(&self, at: usize) -> (char, usize) {
    if at >= self.limit {
      return ('\0', 0);
    }
    let byte = self.bytes[at];
    if byte < 0x80 {
      return (byte as char, 1);
    }
    let char = self.text[at..].chars().next().unwrap_or('\0');
    (char, char.len_utf8())
  }

  /// The length of the line break at `at`: Roslyn's `SyntaxFacts.IsNewLine`, with `\r\n` as one.
  #[inline]
  pub(super) fn newline_at(&self, at: usize) -> usize {
    if at >= self.limit {
      return 0;
    }
    match self.bytes[at] {
      b'\r' => {
        if at + 1 < self.limit && self.bytes[at + 1] == b'\n' {
          2
        } else {
          1
        }
      }
      b'\n' => 1,
      0xC2 if at + 1 < self.limit && self.bytes[at + 1] == 0x85 => 2,
      0xE2
        if at + 2 < self.limit
          && self.bytes[at + 1] == 0x80
          && matches!(self.bytes[at + 2], 0xA8 | 0xA9) =>
      {
        3
      }
      _ => 0,
    }
  }

  /// Whether the character at `at` is a line break: Roslyn's `SyntaxFacts.IsNewLine`.
  pub(super) fn is_newline(&self, at: usize) -> bool {
    self.newline_at(at) > 0
  }

  /// The length of the whitespace character at `at`, or 0: Roslyn's `SyntaxFacts.IsWhitespace`.
  #[inline]
  pub(super) fn whitespace_at(&self, at: usize) -> usize {
    if at >= self.limit {
      return 0;
    }
    match self.bytes[at] {
      b' ' | b'\t' | 0x0B | 0x0C | 0x1A => 1,
      byte if byte >= 0x80 => {
        let (char, len) = self.char_at(at);
        if is_unicode_whitespace(char) { len } else { 0 }
      }
      _ => 0,
    }
  }

  pub(super) fn skip_whitespace(&mut self) {
    let bytes = &self.bytes[..self.limit];
    let mut pos = self.pos;
    if self.ascii {
      while pos < bytes.len() {
        while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
          pos += 1;
        }
        if pos < bytes.len() && matches!(bytes[pos], 0x0B | 0x0C | 0x1A) {
          pos += 1;
        } else {
          break;
        }
      }
      self.pos = pos;
      return;
    }
    loop {
      while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
        pos += 1;
      }
      let len = self.whitespace_at(pos);
      if len == 0 {
        break;
      }
      pos += len;
    }
    self.pos = pos;
  }

  pub(super) fn add_trivia(&mut self, kind: SyntaxKind, start: usize, structure: u32) {
    self.trivia.push(TriviaData {
      kind,
      start: start as u32,
      len: (self.pos - start) as u32,
      structure,
    });
  }

  // ───────────────────────────── trivia ─────────────────────────────

  /// Roslyn's `LexSyntaxTrivia`. Returns whether any non-whitespace/non-EOL trivia was added.
  pub(super) fn lex_trivia(&mut self, following: bool, trailing: bool) -> LResult<bool> {
    let mut only_whitespace_on_line = !trailing;
    let mut has_non_ws = false;
    loop {
      let start = self.pos;
      if start >= self.limit {
        return Ok(has_non_ws);
      }
      let mut byte = self.bytes[start];
      if !MAY_START_TRIVIA[byte as usize] {
        return Ok(has_non_ws);
      }
      if !self.ascii && byte >= 0x80 {
        if self.whitespace_at(start) > 0 {
          byte = b' ';
        } else if self.is_newline(start) {
          byte = b'\n';
        }
      }
      match byte {
        b' ' | b'\t' | 0x0B | 0x0C | 0x1A => {
          self.skip_whitespace();
          self.add_trivia(SyntaxKind::WhitespaceTrivia, start, NONE);
        }
        b'/' => match self.peek(1) {
          b'/' => {
            if self.peek(2) == b'/' && self.peek(3) != b'/' {
              if trailing {
                return Ok(has_non_ws);
              }
              self.lex_single_line_doc_comment();
              self.add_trivia(SyntaxKind::SingleLineDocumentationCommentTrivia, start, NONE);
              has_non_ws = true;
            } else {
              self.skip_to_end_of_line();
              self.add_trivia(SyntaxKind::SingleLineCommentTrivia, start, NONE);
              only_whitespace_on_line = false;
              has_non_ws = true;
            }
          }
          b'*' => {
            if self.peek(2) == b'*' && self.peek(3) != b'*' && self.peek(3) != b'/' {
              if trailing {
                return Ok(has_non_ws);
              }
              self.pos += 3;
              self.skip_block_comment(start, b'/')?;
              self.add_trivia(SyntaxKind::MultiLineDocumentationCommentTrivia, start, NONE);
              has_non_ws = true;
            } else {
              self.pos += 2;
              self.skip_block_comment(start, b'/')?;
              self.add_trivia(SyntaxKind::MultiLineCommentTrivia, start, NONE);
              only_whitespace_on_line = false;
              has_non_ws = true;
            }
          }
          _ => return Ok(has_non_ws),
        },
        b'@' if self.peek(1) == b'*' => return self.fail(start, "Unexpected character '@'"),
        b'\r' | b'\n' => {
          self.pos += self.newline_at(start);
          self.add_trivia(SyntaxKind::EndOfLineTrivia, start, NONE);
          if trailing {
            return Ok(has_non_ws);
          }
          only_whitespace_on_line = true;
        }
        b'#' if self.directives => {
          if trailing || !only_whitespace_on_line {
            return self.fail(
              start,
              "Preprocessor directives must appear as the first non-whitespace character on a line",
            );
          }
          self.lex_directive_and_excluded(following)?;
          only_whitespace_on_line = true;
          has_non_ws = true;
        }
        b'|' | b'=' | b'<' if !trailing && self.is_conflict_marker() => {
          return self.fail(start, "Merge conflict marker encountered");
        }
        _ => return Ok(has_non_ws),
      }
    }
  }

  /// Roslyn's `IsConflictMarkerTrivia`.
  fn is_conflict_marker(&self) -> bool {
    let at = self.pos;
    if at != 0 && !self.is_line_break_before(at) {
      return false;
    }
    let first = self.bytes[at];
    if at + 7 > self.limit || self.bytes[at..at + 7].iter().any(|&it| it != first) {
      return false;
    }
    matches!(first, b'|' | b'=') || (at + 7 < self.limit && self.bytes[at + 7] == b' ')
  }

  /// Whether the character before `at` is a line break.
  pub(super) fn is_line_break_before(&self, at: usize) -> bool {
    match self.bytes[at - 1] {
      b'\r' | b'\n' => true,
      0x85 => at >= 2 && self.bytes[at - 2] == 0xC2,
      0xA8 | 0xA9 => at >= 3 && self.bytes[at - 3] == 0xE2 && self.bytes[at - 2] == 0x80,
      _ => false,
    }
  }

  pub(super) fn skip_to_end_of_line(&mut self) {
    let bytes = &self.bytes[..self.limit];
    let mut pos = self.pos;
    if self.ascii {
      match memchr::memchr2(b'\n', b'\r', &bytes[pos..]) {
        Some(skip) => self.pos = pos + skip,
        None => self.pos = bytes.len(),
      }
      return;
    }
    loop {
      let Some(skip) =
        bytes[pos..].iter().position(|&byte| byte == b'\n' || byte == b'\r' || byte >= 0xC2)
      else {
        pos = bytes.len();
        break;
      };
      pos += skip;
      // Above ASCII, only U+0085, U+2028 and U+2029 break lines.
      if bytes[pos] < 0xC2 || self.is_newline(pos) {
        break;
      }
      pos += 1;
    }
    self.pos = pos;
  }

  /// Skips a `/* */` comment whose `/*` is read, or Razor's `@* *@`.
  pub(super) fn skip_block_comment(&mut self, start: usize, delimiter: u8) -> LResult<()> {
    let bytes = &self.bytes[..self.limit];
    let mut pos = self.pos;
    while let Some(offset) = memchr::memchr(b'*', &bytes[pos..]) {
      pos += offset;
      if pos + 1 < bytes.len() && bytes[pos + 1] == delimiter {
        self.pos = pos + 2;
        return Ok(());
      }
      pos += 1;
    }
    self.pos = bytes.len();
    self.fail(start, "End-of-file found, '*/' expected")
  }

  /// Reads a documentation comment of `///` lines, through the line break of its last line, as Roslyn's
  /// `DocumentationCommentParser` does.
  fn lex_single_line_doc_comment(&mut self) {
    loop {
      self.skip_to_end_of_line();
      let newline = self.newline_at(self.pos);
      if newline == 0 {
        return;
      }
      self.pos += newline;
      let line = self.pos;
      // Doc comments only skip these spaces before `///`.
      loop {
        match self.peek(0) {
          b' ' | b'\t' | 0x0B | 0x0C if !self.at_end() => self.pos += 1,
          byte if byte >= 0x80 && self.whitespace_at(self.pos) > 0 => {
            self.pos += self.whitespace_at(self.pos)
          }
          _ => break,
        }
      }
      if !(self.peek(0) == b'/'
        && self.peek(1) == b'/'
        && self.peek(2) == b'/'
        && self.peek(3) != b'/')
      {
        self.pos = line;
        return;
      }
    }
  }

  // ───────────────────────────── tokens ─────────────────────────────

  /// Lexes a token with its trivia into `out`, and returns its kind.
  pub(super) fn lex_token(&mut self, out: &mut Vec<Lexed>) -> LResult<SyntaxKind> {
    let leading = self.trivia.len() as u32;
    let following = self.pos > 0;
    let bytes = &self.bytes[..self.limit];
    let mut flags = 0u8;
    if self.pos < bytes.len() && MAY_START_TRIVIA[bytes[self.pos] as usize] {
      let b = bytes[self.pos];
      if b == b' ' || b == b'\t' {
        let mut at = self.pos + 1;
        while at < bytes.len() && (bytes[at] == b' ' || bytes[at] == b'\t') {
          at += 1;
        }
        if at == bytes.len() || !MAY_START_TRIVIA[bytes[at] as usize] {
          let start = self.pos;
          self.pos = at;
          self.add_trivia(SyntaxKind::WhitespaceTrivia, start, NONE);
        } else if self.lex_trivia(following, false)? {
          flags |= token_flags::LEADING_NON_WS;
        }
      } else if self.lex_trivia(following, false)? {
        flags |= token_flags::LEADING_NON_WS;
      }
    }
    let trailing = self.trivia.len() as u32;
    let start = self.pos;
    let at = out.len();
    let (kind, contextual) = self.scan_token(out)?;
    if kind == SyntaxKind::EndOfFileToken && self.directives {
      self.dirs.check_end(start)?;
    }
    let len = (self.pos - start) as u32;
    let trailing_start = self.trivia.len() as u32;
    if self.pos < bytes.len() && MAY_START_TRIVIA[bytes[self.pos] as usize] {
      let b = bytes[self.pos];
      if b == b'\n' {
        let nl_start = self.pos;
        self.pos += 1;
        self.add_trivia(SyntaxKind::EndOfLineTrivia, nl_start, NONE);
      } else if b == b'\r' {
        let nl_start = self.pos;
        self.pos += if nl_start + 1 < bytes.len() && bytes[nl_start + 1] == b'\n' { 2 } else { 1 };
        self.add_trivia(SyntaxKind::EndOfLineTrivia, nl_start, NONE);
      } else if b == b' ' || b == b'\t' {
        let ws_start = self.pos;
        let mut p = ws_start + 1;
        while p < bytes.len() && (bytes[p] == b' ' || bytes[p] == b'\t') {
          p += 1;
        }
        if p == bytes.len() || !MAY_START_TRIVIA[bytes[p] as usize] {
          self.pos = p;
          self.add_trivia(SyntaxKind::WhitespaceTrivia, ws_start, NONE);
        } else if bytes[p] == b'\n' {
          self.pos = p;
          self.add_trivia(SyntaxKind::WhitespaceTrivia, ws_start, NONE);
          self.pos = p + 1;
          self.add_trivia(SyntaxKind::EndOfLineTrivia, p, NONE);
        } else if bytes[p] == b'\r' {
          self.pos = p;
          self.add_trivia(SyntaxKind::WhitespaceTrivia, ws_start, NONE);
          self.pos = p + if p + 1 < bytes.len() && bytes[p + 1] == b'\n' { 2 } else { 1 };
          self.add_trivia(SyntaxKind::EndOfLineTrivia, p, NONE);
        } else if self.lex_trivia(true, true)? {
          flags |= token_flags::TRAILING_COMMENT;
        }
      } else if self.lex_trivia(true, true)? {
        flags |= token_flags::TRAILING_COMMENT;
      }
    }
    let end = self.trivia.len() as u32;
    if kind == SyntaxKind::InterpolatedStringToken {
      // `scan_token` wrote the string and its parts, but for the trivia of its first and last parts. The trivia of
      // the parts between come between the string's leading and trailing trivia.
      let (first, last) = (out[at].parts as usize, self.string_end);
      let part = &mut self.scratch.parts[first];
      part.leading = leading;
      part.trailing = trailing;
      part.end = trailing;
      part.flags |= flags & token_flags::LEADING_NON_WS;
      let part = &mut self.scratch.parts[last];
      part.leading = trailing_start;
      part.trailing = trailing_start;
      part.end = end;
      part.flags |= flags & token_flags::TRAILING_COMMENT;
      let token = &mut out[at];
      token.start = start as u32;
      token.len = len;
      token.leading = leading;
      token.trailing = trailing_start;
      token.end = end;
      token.flags = flags;
    } else {
      out.push(Lexed {
        kind,
        contextual,
        start: start as u32,
        len,
        leading,
        trailing,
        end,
        parts: 0,
        flags,
      });
    }
    Ok(kind)
  }

  /// Roslyn's `ScanSyntaxToken`. Interpolated strings are pushed to `out`, as a token whose parts are lexed.
  fn scan_token(&mut self, out: &mut Vec<Lexed>) -> LResult<(SyntaxKind, SyntaxKind)> {
    use SyntaxKind as K;
    let start = self.pos;
    if self.at_end() {
      return Ok((K::EndOfFileToken, K::EndOfFileToken));
    }
    let byte = self.bytes[start];
    let single = SINGLE[byte as usize];
    if single != K::None {
      self.pos += 1;
      return Ok((single, single));
    }
    let next = self.peek(1);
    let mut advance = 1;
    let kind = match byte {
      b'"' | b'\'' => return self.scan_string_literal(false).map(|it| (it, it)),
      b'/' => {
        if next == b'=' {
          advance = 2;
          K::SlashEqualsToken
        } else {
          K::SlashToken
        }
      }
      b'.' => {
        if next.is_ascii_digit() {
          if start >= 1 && self.bytes[start - 1] == b'.' && start > self.token_floor() {
            self.pos += 1;
            return Ok((K::DotToken, K::DotToken));
          }
          return self.scan_number().map(|it| (it, it));
        }
        K::DotToken
      }
      b':' => {
        if next == b':' {
          advance = 2;
          K::ColonColonToken
        } else {
          K::ColonToken
        }
      }
      b'!' => {
        if next == b'=' {
          advance = 2;
          K::ExclamationEqualsToken
        } else {
          K::ExclamationToken
        }
      }
      b'=' => match next {
        b'=' => {
          advance = 2;
          K::EqualsEqualsToken
        }
        b'>' => {
          advance = 2;
          K::EqualsGreaterThanToken
        }
        _ => K::EqualsToken,
      },
      b'*' => {
        if next == b'=' {
          advance = 2;
          K::AsteriskEqualsToken
        } else {
          K::AsteriskToken
        }
      }
      b'?' => {
        if next == b'?' {
          if self.peek(2) == b'=' {
            advance = 3;
            K::QuestionQuestionEqualsToken
          } else {
            advance = 2;
            K::QuestionQuestionToken
          }
        } else {
          K::QuestionToken
        }
      }
      b'+' => match next {
        b'=' => {
          advance = 2;
          K::PlusEqualsToken
        }
        b'+' => {
          advance = 2;
          K::PlusPlusToken
        }
        _ => K::PlusToken,
      },
      b'-' => match next {
        b'=' => {
          advance = 2;
          K::MinusEqualsToken
        }
        b'-' => {
          advance = 2;
          K::MinusMinusToken
        }
        b'>' => {
          advance = 2;
          K::MinusGreaterThanToken
        }
        _ => K::MinusToken,
      },
      b'%' => {
        if next == b'=' {
          advance = 2;
          K::PercentEqualsToken
        } else {
          K::PercentToken
        }
      }
      b'&' => match next {
        b'=' => {
          advance = 2;
          K::AmpersandEqualsToken
        }
        b'&' => {
          advance = 2;
          K::AmpersandAmpersandToken
        }
        _ => K::AmpersandToken,
      },
      b'^' => {
        if next == b'=' {
          advance = 2;
          K::CaretEqualsToken
        } else {
          K::CaretToken
        }
      }
      b'|' => match next {
        b'=' => {
          advance = 2;
          K::BarEqualsToken
        }
        b'|' => {
          advance = 2;
          K::BarBarToken
        }
        _ => K::BarToken,
      },
      b'<' => match next {
        b'=' => {
          advance = 2;
          K::LessThanEqualsToken
        }
        b'<' => {
          if self.peek(2) == b'=' {
            advance = 3;
            K::LessThanLessThanEqualsToken
          } else {
            advance = 2;
            K::LessThanLessThanToken
          }
        }
        _ => K::LessThanToken,
      },
      b'>' => {
        if next == b'=' {
          advance = 2;
          K::GreaterThanEqualsToken
        } else {
          K::GreaterThanToken
        }
      }
      b'@' => {
        let mut at = start;
        while at < self.limit && self.bytes[at] == b'@' {
          at += 1;
        }
        let after = if at < self.limit { self.bytes[at] } else { 0 };
        if after == b'"' {
          return self.scan_verbatim_string().map(|it| (it, it));
        }
        if after == b'$' {
          return self.scan_interpolated_string(out).map(|it| (it, it));
        }
        return match self.scan_identifier_or_keyword()? {
          Some(kinds) => Ok(kinds),
          None => {
            self.fail(start, "Keyword, identifier, or string expected after verbatim specifier: @")
          }
        };
      }
      b'$' if matches!(next, b'$' | b'@' | b'"') => {
        return self.scan_interpolated_string(out).map(|it| (it, it));
      }
      b'_' | b'a'..=b'z' | b'A'..=b'Z' => {
        let bytes = &self.bytes[..self.limit];
        let mut at = start + 1;
        while at < bytes.len() && super::literals::ASCII_WORD[bytes[at] as usize] != 0 {
          at += 1;
        }
        if at == bytes.len() || (bytes[at] < 0x80 && bytes[at] != b'\\') {
          self.pos = at;
          return Ok(super::facts::word_kind(&bytes[start..at]));
        }
        return Ok(self.scan_identifier_or_keyword()?.expect("an identifier"));
      }
      b'0'..=b'9' => return self.scan_number().map(|it| (it, it)),
      b'\\' => {
        if matches!(next, b'u' | b'U')
          && let Some((char, _)) = self.peek_unicode_escape(start)
          && is_identifier_start(char)
        {
          return Ok(self.scan_identifier_or_keyword()?.expect("an identifier"));
        }
        return self.fail(start, "Unexpected character '\\'");
      }
      _ => {
        let (char, _) = self.char_at(start);
        if byte >= 0x80 && is_identifier_start(char) {
          return Ok(self.scan_identifier_or_keyword()?.expect("an identifier"));
        }
        return self.fail(start, "Unexpected character");
      }
    };
    self.pos += advance;
    Ok((kind, kind))
  }

  /// Where the text of the current lexer starts: an interpolation's lexer starts at its expression.
  fn token_floor(&self) -> usize {
    self.floor
  }

  /// Roslyn's `LexSyntaxTrailingTrivia`.
  pub(super) fn lex_trailing_trivia(&mut self) -> LResult<bool> {
    self.lex_trivia(true, true)
  }

  /// Lexes `start..end` on its own, as Roslyn lexes an interpolation's expression: returns what to restore.
  pub(super) fn enter(&mut self, start: usize, end: usize) -> (usize, usize, usize, bool) {
    let saved = (self.pos, self.limit, self.floor, self.directives);
    self.pos = start;
    self.limit = end;
    self.floor = start;
    self.directives = false;
    saved
  }

  pub(super) fn leave(&mut self, saved: (usize, usize, usize, bool)) {
    (self.pos, self.limit, self.floor, self.directives) = saved;
  }

  pub(super) fn holes_len(&self) -> usize {
    self.scratch.holes.len()
  }

  pub(super) fn push_hole(&mut self, hole: Hole) {
    self.scratch.holes.push(hole);
  }

  pub(super) fn hole(&self, index: usize) -> Hole {
    self.scratch.holes[index]
  }

  pub(super) fn truncate_holes(&mut self, len: usize) {
    self.scratch.holes.truncate(len);
  }

  pub(super) fn take_buffer(&mut self) -> Vec<Lexed> {
    self.scratch.pool.pop().unwrap_or_default()
  }

  pub(super) fn give_buffer(&mut self, mut buffer: Vec<Lexed>) {
    buffer.clear();
    self.scratch.pool.push(buffer);
  }

  /// Appends the parts of an interpolated string, and returns where they start.
  pub(super) fn append_parts(&mut self, parts: &mut Vec<Lexed>) -> usize {
    let first = self.scratch.parts.len();
    self.scratch.parts.append(parts);
    self.string_end = self.scratch.parts.len() - 1;
    first
  }
}

/// Roslyn's `SyntaxFacts.IsIdentifierStartCharacter`.
pub(super) fn is_identifier_start(char: char) -> bool {
  unicode::flags(char) & unicode::START != 0
}

/// Roslyn's `SyntaxFacts.IsIdentifierPartCharacter`.
pub(super) fn is_identifier_part(char: char) -> bool {
  unicode::flags(char) & unicode::PART != 0
}
