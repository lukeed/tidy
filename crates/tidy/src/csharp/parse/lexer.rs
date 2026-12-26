//! Roslyn's `Lexer`, for the whole text at once: the tokens of the text, with their trivia in the tree, and the
//! directives' structures in a tree of their own.
//!
//! An interpolated string is one token, as in Roslyn, whose parts come after the tokens of the text: its start, its
//! texts, its interpolations, each with the tokens of its expression and a token of kind `EndOfFileToken` that ends
//! them, and its end. Raw strings are checked as Roslyn's parser checks them.

use super::Fail;
use super::unicode;
use crate::csharp::syntax::{NONE, SyntaxKind, token_flags};
use crate::csharp::syntax::{TokenData, TriviaData};
use crate::stack::Stack;

/// A token as the lexer reads it. Its trivia are `trivia[leading..end]`,
/// split by [`Lexed::trailing`] at the start of the token.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lexed {
  pub(super) kind: SyntaxKind,
  /// The keyword an identifier can be, or its kind.
  pub(super) contextual: SyntaxKind,
  pub(super) start: u32,
  pub(super) len: u32,
  pub(super) leading: u32,
  pub(super) leading_count: u8,
  pub(super) end: u32,
  /// Precomputed trivia and text flags for the printer.
  pub(super) flags: u8,
  /// The parser consulted the line break before this declarator. Keep
  /// this even across speculative parses and identical branch tokens.
  pub(super) follows_type: bool,
}

impl Lexed {
  /// The token the parser commits, with a possible change of contextual kind.
  #[inline]
  pub(super) fn into_token(self, kind: SyntaxKind, parent: u32) -> TokenData {
    TokenData {
      kind,
      parent,
      start: self.start,
      len: self.len,
      leading: self.leading,
      leading_count: self.leading_count,
      end: self.end,
      flags: self.flags,
    }
  }

  pub(super) fn trailing(&self, trivia: &[TriviaData]) -> u32 {
    crate::csharp::syntax::trailing(trivia, self.start, self.leading, self.leading_count, self.end)
  }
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
  /// (End of the interpolated string, first part). Strings finish in source
  /// order even when nested, so only strings need an entry.
  strings: Vec<(u32, u32)>,
  pool: Vec<Vec<Lexed>>,
  holes: Vec<Hole>,
  pub(super) digits: String,
}

impl Scratch {
  pub(super) fn first_part(&self, token: Lexed) -> usize {
    let end = token.start + token.len;
    let index = self.strings.binary_search_by_key(&end, |&(at, _)| at).unwrap();
    self.strings[index].1 as usize
  }

  /// The parser has already taken the original parts. Reuse their storage
  /// to check one edited string, retaining the original string index.
  pub(super) fn rescan_interpolation(
    &mut self,
    text: &str,
    trivia: &mut Vec<TriviaData>,
  ) -> Option<(usize, &[Lexed])> {
    let saved = self.strings.len();
    self.parts.clear();
    self.holes.clear();
    trivia.clear();
    let mut lexer = Lexer::with_ascii(text, &[], trivia, false);
    lexer.scratch = std::mem::take(self);
    let result = lexer.scan_interpolated_string();
    *self = lexer.scratch;
    // Nested strings finish before the outer one. Discard all the temporary
    // offsets, even when a malformed string failed partway through the scan.
    let (_, first) = self.strings.drain(saved..).next_back()?;
    result.ok()?;
    Some((lexer.pos, &self.parts[first as usize..]))
  }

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
      self.strings.clear();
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
  stack: Stack,
}

/// Classify ordinary identifiers and punctuation before the less common literals
/// and operators. A dot needs a second byte to distinguish a number.
static FIRST: [SyntaxKind; 256] = {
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
  table[b'.' as usize] = K::DotToken;
  let mut byte = 0;
  while byte < 128 {
    if matches!(byte as u8, b'a'..=b'z' | b'A'..=b'Z' | b'_') {
      table[byte] = K::IdentifierToken;
    }
    byte += 1;
  }
  table
};

/// For each operator, the token on its own, with '=', doubled, or with '>'.
/// The parser combines consecutive '>' tokens in expressions.
static OPERATORS: [[SyntaxKind; 4]; 256] = {
  use SyntaxKind::*;
  let mut t = [[None; 4]; 256];
  t[b'/' as usize] = [SlashToken, SlashEqualsToken, None, None];
  t[b':' as usize] = [ColonToken, None, ColonColonToken, None];
  t[b'!' as usize] = [ExclamationToken, ExclamationEqualsToken, None, None];
  t[b'=' as usize] = [EqualsToken, EqualsEqualsToken, None, EqualsGreaterThanToken];
  t[b'*' as usize] = [AsteriskToken, AsteriskEqualsToken, None, None];
  t[b'?' as usize] = [QuestionToken, None, QuestionQuestionToken, None];
  t[b'+' as usize] = [PlusToken, PlusEqualsToken, PlusPlusToken, None];
  t[b'-' as usize] = [MinusToken, MinusEqualsToken, MinusMinusToken, MinusGreaterThanToken];
  t[b'%' as usize] = [PercentToken, PercentEqualsToken, None, None];
  t[b'&' as usize] = [AmpersandToken, AmpersandEqualsToken, AmpersandAmpersandToken, None];
  t[b'^' as usize] = [CaretToken, CaretEqualsToken, None, None];
  t[b'|' as usize] = [BarToken, BarEqualsToken, BarBarToken, None];
  t[b'<' as usize] = [LessThanToken, LessThanEqualsToken, LessThanLessThanToken, None];
  t[b'>' as usize] = [GreaterThanToken, GreaterThanEqualsToken, None, None];
  t
};

/// A conflict marker must start a line. It can never be trailing
/// trivia or follow indentation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TriviaStart {
  None,
  Conflict,
  Space,
  Newline,
  Other,
}

static TRIVIA: [TriviaStart; 256] = {
  use TriviaStart::*;
  let mut table = [None; 256];
  let mut byte = 0;
  while byte < 256 {
    table[byte] = match byte as u8 {
      b'|' | b'=' | b'<' => Conflict,
      b' ' | b'\t' => Space,
      b'\n' | b'\r' => Newline,
      0x0B | 0x0C | 0x1A | b'/' | b'#' | b'@' | 0x80.. => Other,
      _ => None,
    };
    byte += 1;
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
    Self::with_ascii(text, symbols, trivia, text.is_ascii())
  }

  pub(super) fn with_ascii(
    text: &'t str,
    symbols: &'t [&'t str],
    trivia: &'t mut Vec<TriviaData>,
    ascii: bool,
  ) -> Self {
    Lexer {
      text,
      bytes: text.as_bytes(),
      ascii,
      pos: 0,
      limit: text.len(),
      floor: 0,
      trivia,
      directives: true,
      dirs: super::directive::Directives::new(symbols),
      tokens: Vec::new(),
      scratch: Scratch::default(),
      stack: Stack::new(),
    }
  }

  /// Lexes the whole text. The tokens of interpolated strings' parts follow the text's, which end with
  /// `EndOfFileToken`. Returns the number of tokens up to and including that end token.
  pub(super) fn run(&mut self) -> LResult<usize> {
    loop {
      let token = self.lex_token()?;
      self.tokens.push(token);
      if token.kind == SyntaxKind::EndOfFileToken {
        return Ok(self.finish());
      }
    }
  }

  /// Between directives the lexer has no symbol-dependent state. Resume copying at a
  /// shared token boundary, leaving directives, disabled text and interpolation parts
  /// to the ordinary lexer. Trivia indices can move even when byte offsets don't.
  pub(super) fn branch(&mut self, trivia: &[TriviaData]) -> LResult<usize> {
    let old = self.tokens.len();
    // Read ahead of the output cursor in the same buffer. If a newly
    // active section overwrites old tokens, simply lex those tokens again.
    let (mut read, mut write) = (0, 0);
    loop {
      read = read.max(write);
      while read < old && (self.tokens[read].start as usize) < self.pos {
        read += 1;
      }
      let start = read;
      let offset = self.trivia.len() as u32;
      let mut leading = 0;
      let mut end = 0;
      while read < old {
        let token = self.tokens[read];
        if token.flags & token_flags::LEADING_NON_WS != 0
          || matches!(token.kind, SyntaxKind::InterpolatedStringToken | SyntaxKind::EndOfFileToken)
        {
          break;
        }
        if read == start {
          leading = token.leading;
          let from =
            if token.leading_count == 0 { token.start } else { trivia[leading as usize].start };
          if from as usize != self.pos {
            break;
          }
        }
        end = token.end;
        if read != write || offset != leading {
          let index = |i| offset + (i - leading);
          self.tokens[write] = Lexed { leading: index(token.leading), end: index(end), ..token };
        }
        read += 1;
        write += 1;
      }
      if read > start {
        self.trivia.extend_from_slice(&trivia[leading as usize..end as usize]);
        let last = &self.tokens[write - 1];
        self.pos = if last.trailing(self.trivia) == last.end {
          last.start + last.len
        } else {
          let last = &trivia[end as usize - 1];
          last.start + last.len
        } as usize;
      }
      let token = self.lex_token()?;
      if write < old {
        self.tokens[write] = token;
      } else {
        self.tokens.push(token);
      }
      write += 1;
      if token.kind == SyntaxKind::EndOfFileToken {
        self.tokens.truncate(write);
        return Ok(self.finish());
      }
    }
  }

  fn finish(&mut self) -> usize {
    let offset = self.tokens.len();
    // Keep interpolation offsets relative to this boundary. No need to
    // revisit all the ordinary tokens to rebase a handful of interpolations.
    self.tokens.append(&mut self.scratch.parts);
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
      if TRIVIA[byte as usize] == TriviaStart::None {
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

  /// Lexes one token with its trivia.
  #[inline(always)]
  pub(super) fn lex_token(&mut self) -> LResult<Lexed> {
    let leading = self.trivia.len() as u32;
    let bytes = &self.bytes[..self.limit];
    let mut flags = 0u8;
    if let Some(&byte) = bytes.get(self.pos) {
      match TRIVIA[byte as usize] {
        TriviaStart::None => {}
        TriviaStart::Conflict if !self.is_conflict_marker() => {}
        TriviaStart::Space if self.whitespace(bytes) => {}
        _ if self.lex_trivia(self.pos > 0, false)? => flags |= token_flags::LEADING_NON_WS,
        _ => {}
      }
    }
    let trailing = self.trivia.len() as u32;
    let start = self.pos;
    let (kind, contextual) = self.scan_token(bytes, &mut flags)?;
    if kind == SyntaxKind::EndOfFileToken && self.directives {
      self.dirs.check_end(start)?;
    }
    let len = (self.pos - start) as u32;
    let trailing_start = self.trivia.len() as u32;
    if let Some(&byte) = bytes.get(self.pos) {
      match TRIVIA[byte as usize] {
        TriviaStart::None | TriviaStart::Conflict => {}
        TriviaStart::Newline => {
          let before = self.pos;
          self.pos += 1 + usize::from(byte == b'\r' && bytes.get(before + 1) == Some(&b'\n'));
          self.add_trivia(SyntaxKind::EndOfLineTrivia, before, NONE);
        }
        TriviaStart::Space if self.whitespace(bytes) => {}
        _ if self.lex_trivia(true, true)? => flags |= token_flags::TRAILING_COMMENT,
        _ => {}
      }
    }
    let end = self.trivia.len() as u32;
    if kind == SyntaxKind::InterpolatedStringToken {
      // `scan_token` wrote the string and its parts, but for the trivia of its first and last parts. The trivia of
      // the parts between come between the string's leading and trailing trivia.
      let first = self.scratch.strings.last().unwrap().1 as usize;
      let part = &mut self.scratch.parts[first];
      part.leading = leading;
      part.leading_count = (trailing - leading).min(u8::MAX as u32) as u8;
      part.end = trailing;
      part.flags |= flags & token_flags::LEADING_NON_WS;
      let part = self.scratch.parts.last_mut().unwrap();
      part.leading = trailing_start;
      part.leading_count = 0;
      part.end = end;
      part.flags |= flags & token_flags::TRAILING_COMMENT;
    }
    Ok(Lexed {
      follows_type: false,
      kind,
      contextual,
      start: start as u32,
      len,
      leading,
      leading_count: (trailing - leading).min(u8::MAX as u32) as u8,
      end,
      flags,
    })
  }

  /// Consume ordinary indentation or a horizontal separator in one pass.
  /// Hand comments, directives and mixed whitespace back to `lex_trivia`.
  #[inline(always)]
  fn whitespace(&mut self, bytes: &[u8]) -> bool {
    let start = self.pos;
    let mut at = start + 1;
    while at < bytes.len() && matches!(bytes[at], b' ' | b'\t') {
      at += 1;
    }
    if at < bytes.len()
      && !matches!(TRIVIA[bytes[at] as usize], TriviaStart::None | TriviaStart::Conflict)
    {
      return false;
    }
    self.pos = at;
    self.add_trivia(SyntaxKind::WhitespaceTrivia, start, NONE);
    true
  }

  /// Roslyn's `ScanSyntaxToken`. Interpolated strings have a separate list of parts.
  #[inline(always)]
  fn scan_token(&mut self, bytes: &[u8], flags: &mut u8) -> LResult<(SyntaxKind, SyntaxKind)> {
    use SyntaxKind as K;
    let start = self.pos;
    let Some(&byte) = bytes.get(start) else {
      return Ok((K::EndOfFileToken, K::EndOfFileToken));
    };
    match FIRST[byte as usize] {
      K::IdentifierToken => {
        let mut at = start + 1;
        while at < bytes.len() && super::literals::ASCII_WORD[bytes[at] as usize] != 0 {
          at += 1;
        }
        if at == bytes.len() || (bytes[at] < 0x80 && bytes[at] != b'\\') {
          self.pos = at;
          return Ok(super::facts::word_kind(&bytes[start..at]));
        }
        Ok(self.scan_identifier_or_keyword()?.expect("an identifier"))
      }
      K::None => {
        let [single, equals, doubled, arrow] = OPERATORS[byte as usize];
        if single == K::None {
          return self.scan_other_token(byte, flags);
        }
        let next = self.peek(1);
        let pair = if next == b'=' {
          equals
        } else if next == byte {
          doubled
        } else if next == b'>' {
          arrow
        } else {
          K::None
        };
        let (kind, len) = match pair {
          K::None => (single, 1),
          K::QuestionQuestionToken if self.peek(2) == b'=' => (K::QuestionQuestionEqualsToken, 3),
          K::LessThanLessThanToken if self.peek(2) == b'=' => (K::LessThanLessThanEqualsToken, 3),
          _ => (pair, 2),
        };
        self.pos += len;
        Ok((kind, kind))
      }
      K::DotToken if bytes.get(start + 1).is_some_and(u8::is_ascii_digit) => {
        self.scan_other_token(byte, flags)
      }
      kind => {
        self.pos += 1;
        Ok((kind, kind))
      }
    }
  }

  fn scan_other_token(&mut self, byte: u8, flags: &mut u8) -> LResult<(SyntaxKind, SyntaxKind)> {
    use SyntaxKind as K;
    let start = self.pos;
    let next = self.peek(1);
    match byte {
      b'"' | b'\'' => {
        let kind = self.scan_string_literal(false)?;
        *flags |= token_flags::text(kind, Some(byte));
        Ok((kind, kind))
      }
      b'.' if start > self.token_floor() && self.bytes[start - 1] == b'.' => {
        self.pos += 1;
        Ok((K::DotToken, K::DotToken))
      }
      b'.' | b'0'..=b'9' => self.scan_number().map(|it| (it, it)),
      b'@' => {
        let mut at = start;
        while at < self.limit && self.bytes[at] == b'@' {
          at += 1;
        }
        let after = if at < self.limit { self.bytes[at] } else { 0 };
        if after == b'"' {
          let kind = self.scan_verbatim_string()?;
          *flags |= token_flags::text(kind, Some(byte));
          return Ok((kind, kind));
        }
        if after == b'$' {
          return self.scan_interpolated_string().map(|it| (it, it));
        }
        match self.scan_identifier_or_keyword()? {
          Some(kinds) => Ok(kinds),
          None => {
            self.fail(start, "Keyword, identifier, or string expected after verbatim specifier: @")
          }
        }
      }
      b'$' if matches!(next, b'$' | b'@' | b'"') => {
        self.scan_interpolated_string().map(|it| (it, it))
      }
      b'\\' => {
        if matches!(next, b'u' | b'U')
          && let Some((char, _)) = self.peek_unicode_escape(start)
          && is_identifier_start(char)
        {
          return Ok(self.scan_identifier_or_keyword()?.expect("an identifier"));
        }
        self.fail(start, "Unexpected character '\\'")
      }
      _ => {
        let (char, _) = self.char_at(start);
        if byte >= 0x80 && is_identifier_start(char) {
          return Ok(self.scan_identifier_or_keyword()?.expect("an identifier"));
        }
        self.fail(start, "Unexpected character")
      }
    }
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

  /// Remember the offset of this string's parts for the parser.
  pub(super) fn append_parts(&mut self, parts: &mut Vec<Lexed>) {
    self.scratch.strings.push((self.pos as u32, self.scratch.parts.len() as u32));
    self.scratch.parts.append(parts);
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
