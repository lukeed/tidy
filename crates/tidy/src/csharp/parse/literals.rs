//! The lexer's literals and identifiers: Roslyn's `ScanIdentifier`, `ScanNumericLiteral`, `Lexer_StringLiteral.cs`
//! and `Lexer_RawStringLiteral.cs`, and the checks of interpolated and raw strings in
//! `LanguageParser_InterpolatedString.cs`.

use super::facts;
use super::lexer::{
  Hole, LResult, Lexed, Lexer, StringKind, is_identifier_part, is_identifier_start,
};
use super::unicode;
use crate::csharp::syntax::SyntaxKind;

/// What an ASCII byte can be in an identifier: [`WORD_START`] for a letter or `_`, `1` for a digit, `0` for neither.
pub(super) static ASCII_WORD: [u8; 256] = {
  let mut table = [0u8; 256];
  let mut byte = 0;
  while byte < 128 {
    table[byte] = match byte as u8 {
      b'a'..=b'z' | b'A'..=b'Z' | b'_' => WORD_START,
      b'0'..=b'9' => 1,
      _ => 0,
    };
    byte += 1;
  }
  table
};

const WORD_START: u8 = 2;

impl Lexer<'_> {
  // ───────────────────────────── identifiers ─────────────────────────────

  /// Roslyn's `ScanIdentifierOrKeyword`: the kind and contextual kind of the identifier or keyword at the
  /// position, or `None` if there's none.
  pub(super) fn scan_identifier_or_keyword(&mut self) -> LResult<Option<(SyntaxKind, SyntaxKind)>> {
    let start = self.pos;
    let Some(plain) = self.scan_identifier()? else { return Ok(None) };
    if !plain {
      return Ok(Some((SyntaxKind::IdentifierToken, SyntaxKind::IdentifierToken)));
    }
    Ok(Some(facts::word_kind(&self.bytes[start..self.pos])))
  }

  /// Roslyn's `ScanIdentifier`: reads an identifier, and tells if it is plain, neither verbatim nor with escapes, or
  /// `None` if there's none.
  pub(super) fn scan_identifier(&mut self) -> LResult<Option<bool>> {
    let start = self.pos;
    let bytes = &self.bytes[..self.limit];
    if start < bytes.len() && ASCII_WORD[bytes[start] as usize] == WORD_START {
      let mut at = start + 1;
      while at < bytes.len() && ASCII_WORD[bytes[at] as usize] != 0 {
        at += 1;
      }
      if at == bytes.len() || (bytes[at] < 0x80 && bytes[at] != b'\\') {
        self.pos = at;
        return Ok(Some(true));
      }
    }
    // The slow path, for `@`, escapes and characters above ASCII.
    while self.peek(0) == b'@' && !self.at_end() {
      self.pos += 1;
    }
    let ats = self.pos - start;
    let mut escapes = false;
    let mut length = 0usize;
    loop {
      if self.at_end() {
        break;
      }
      let escape = self.peek(0) == b'\\' && matches!(self.peek(1), b'u' | b'U');
      let (char, width) = if escape {
        match self.peek_unicode_escape(self.pos) {
          Some(it) => it,
          None => break,
        }
      } else {
        self.char_at(self.pos)
      };
      escapes |= escape;
      let take = match char {
        '_' | 'a'..='z' | 'A'..='Z' => true,
        '0'..='9' => length > 0,
        _ if (char as u32) < 0x80 => false,
        _ if length == 0 => is_identifier_start(char),
        _ if is_identifier_part(char) => {
          if unicode::flags(char) & unicode::FORMAT != 0 {
            // Formatting characters are in the text, but not the value.
            self.consume_char_or_escape(escape)?;
            continue;
          }
          true
        }
        _ => false,
      };
      if !take {
        break;
      }
      let _ = width;
      self.consume_char_or_escape(escape)?;
      length += 1;
    }
    if length == 0 {
      self.pos = start;
      return Ok(None);
    }
    if ats >= 2 {
      return self.fail(start, "Unexpected sequence of '@'");
    }
    Ok(Some(ats == 0 && !escapes))
  }

  fn consume_char_or_escape(&mut self, escape: bool) -> LResult<()> {
    if escape {
      self.scan_unicode_escape()?;
    } else {
      self.pos += self.char_at(self.pos).1.max(1);
    }
    Ok(())
  }

  /// The character a `\u` or `\U` escape at `at` stands for, as Roslyn's `PeekUnicodeEscape` reads it, and its
  /// length, or `None` if it isn't one. A character above U+FFFF is a surrogate, which is in no category.
  pub(super) fn peek_unicode_escape(&self, at: usize) -> Option<(char, usize)> {
    let byte = |at: usize| if at < self.limit { self.bytes[at] } else { 0 };
    if byte(at) != b'\\' || !matches!(byte(at + 1), b'u' | b'U' | b'x') {
      return None;
    }
    let long = byte(at + 1) == b'U';
    let mut value = 0u32;
    let mut end = at + 2;
    let mut last = byte(at + 1);
    for _ in 0..if long { 8 } else { 4 } {
      let digit = byte(end);
      let Some(hex) = (digit as char).to_digit(16) else { break };
      value = (value << 4) | hex;
      last = digit;
      end += 1;
    }
    if end == at + 2 {
      return Some((byte(at + 1) as char, 2));
    }
    let char = if long {
      if value > 0x10FFFF {
        last as char
      } else if value > 0xFFFF {
        '\u{FFFF}'
      } else {
        char::from_u32(value).unwrap_or('\u{FFFF}')
      }
    } else {
      char::from_u32(value).unwrap_or('\u{FFFF}')
    };
    Some((char, end - at))
  }

  /// Roslyn's `ScanUnicodeEscape` for `\u`, `\U` and `\x`, failing as it reports errors. Returns how many UTF-16
  /// units the escape stands for.
  pub(super) fn scan_unicode_escape(&mut self) -> LResult<usize> {
    let start = self.pos;
    let letter = self.peek(1);
    self.pos += 2;
    if !self.peek(0).is_ascii_hexdigit() {
      return self.fail(start, "Unrecognized escape sequence");
    }
    let mut value = 0u32;
    let mut digits = 0;
    let most = if letter == b'U' { 8 } else { 4 };
    while digits < most && self.peek(0).is_ascii_hexdigit() {
      value = (value << 4) | (self.peek(0) as char).to_digit(16).unwrap_or(0);
      self.pos += 1;
      digits += 1;
    }
    match letter {
      b'U' if digits < 8 || value > 0x10FFFF => self.fail(start, "Unrecognized escape sequence"),
      b'U' if value > 0xFFFF => Ok(2),
      b'u' if digits < 4 => self.fail(start, "Unrecognized escape sequence"),
      _ => Ok(1),
    }
  }

  /// Roslyn's `ScanEscapeSequence`, after a `\`. Returns the units it stands for, and the character if it is one.
  pub(super) fn scan_escape(&mut self) -> LResult<(usize, char)> {
    let start = self.pos;
    match self.peek(1) {
      b'\'' | b'"' | b'\\' | b'0' | b'a' | b'b' | b'e' | b'f' | b'n' | b'r' | b't' | b'v'
        if self.pos + 1 < self.limit =>
      {
        self.pos += 2;
        Ok((1, ' '))
      }
      b'x' | b'u' | b'U' if self.pos + 1 < self.limit => {
        let char = self.peek_unicode_escape(start).map_or(' ', |it| it.0);
        let units = self.scan_unicode_escape()?;
        Ok((units, char))
      }
      _ => self.fail(start, "Unrecognized escape sequence"),
    }
  }

  // ───────────────────────────── numbers ─────────────────────────────

  /// Roslyn's `ScanNumericLiteral`, from a digit or a `.` before one.
  pub(super) fn scan_number(&mut self) -> LResult<SyntaxKind> {
    let start = self.pos;
    let bytes = &self.bytes[..self.limit];
    // Fast path for plain decimal integers that fit in u64 (<= 18 digits, no prefix/suffix/dot/underscore).
    if start < bytes.len() && bytes[start].is_ascii_digit() {
      let mut at = start + 1;
      while at < bytes.len() && bytes[at].is_ascii_digit() {
        at += 1;
      }
      if at - start <= 18
        && (at == bytes.len()
          || !matches!(
            bytes[at],
            b'_'
              | b'.'
              | b'e'
              | b'E'
              | b'f'
              | b'F'
              | b'd'
              | b'D'
              | b'm'
              | b'M'
              | b'u'
              | b'U'
              | b'l'
              | b'L'
              | b'x'
              | b'X'
              | b'b'
              | b'B'
          ))
      {
        self.pos = at;
        return Ok(SyntaxKind::NumericLiteralToken);
      }
    }
    let mut digits = std::mem::take(&mut self.scratch.digits);
    digits.clear();
    let (mut hex, mut binary) = (false, false);
    let mut wrong_underscore = false;
    let (mut has_decimal, mut has_exponent) = (false, false);
    let (mut u, mut l) = (false, false);
    #[derive(PartialEq)]
    enum Real {
      None,
      Single,
      Double,
      Decimal,
    }
    let mut real = Real::None;
    if self.peek(0) == b'0' {
      match self.peek(1) {
        b'x' | b'X' => {
          self.pos += 2;
          hex = true;
        }
        b'b' | b'B' => {
          self.pos += 2;
          binary = true;
        }
        _ => {}
      }
    }
    if hex || binary {
      self.scan_digits(&mut digits, &mut wrong_underscore, hex, binary, true);
      match self.peek(0) {
        b'L' | b'l' => {
          self.pos += 1;
          l = true;
          if matches!(self.peek(0), b'u' | b'U') {
            self.pos += 1;
            u = true;
          }
        }
        b'u' | b'U' => {
          self.pos += 1;
          u = true;
          if matches!(self.peek(0), b'L' | b'l') {
            self.pos += 1;
            l = true;
          }
        }
        _ => {}
      }
    } else {
      self.scan_digits(&mut digits, &mut wrong_underscore, false, false, false);
      if self.peek(0) == b'.' {
        if self.peek(1).is_ascii_digit() {
          has_decimal = true;
          digits.push('.');
          self.pos += 1;
          self.scan_digits(&mut digits, &mut wrong_underscore, false, false, false);
        } else if digits.is_empty() {
          self.pos = start;
          self.scratch.digits = digits;
          self.pos += 1;
          return Ok(SyntaxKind::DotToken);
        }
      }
      if matches!(self.peek(0), b'E' | b'e') {
        digits.push('e');
        self.pos += 1;
        has_exponent = true;
        if matches!(self.peek(0), b'-' | b'+') {
          digits.push(self.peek(0) as char);
          self.pos += 1;
        }
        if !(self.peek(0).is_ascii_digit() || self.peek(0) == b'_') {
          return self.fail(start, "Invalid real literal");
        }
        self.scan_digits(&mut digits, &mut wrong_underscore, false, false, false);
      }
      let next = self.peek(0);
      if has_exponent || has_decimal {
        real = match next {
          b'f' | b'F' => Real::Single,
          b'd' | b'D' => Real::Double,
          b'm' | b'M' => Real::Decimal,
          _ => Real::Double,
        };
        if matches!(next, b'f' | b'F' | b'd' | b'D' | b'm' | b'M') {
          self.pos += 1;
        }
      } else {
        match next {
          b'f' | b'F' => {
            self.pos += 1;
            real = Real::Single;
          }
          b'd' | b'D' => {
            self.pos += 1;
            real = Real::Double;
          }
          b'm' | b'M' => {
            self.pos += 1;
            real = Real::Decimal;
          }
          b'L' | b'l' => {
            self.pos += 1;
            l = true;
            if matches!(self.peek(0), b'u' | b'U') {
              self.pos += 1;
              u = true;
            }
          }
          b'u' | b'U' => {
            self.pos += 1;
            u = true;
            if matches!(self.peek(0), b'L' | b'l') {
              self.pos += 1;
              l = true;
            }
          }
          _ => {}
        }
      }
    }
    let _ = (u, l);
    let result = if wrong_underscore {
      self.fail(start, "Invalid number")
    } else {
      match real {
        Real::Single => match digits.parse::<f32>() {
          Ok(value) if value.is_finite() => Ok(()),
          _ => self.fail(start, "Floating-point constant is outside the range of type 'float'"),
        },
        Real::Double => match digits.parse::<f64>() {
          Ok(value) if value.is_finite() => Ok(()),
          _ => self.fail(start, "Floating-point constant is outside the range of type 'double'"),
        },
        Real::Decimal => match decimal_overflows(&digits) {
          false => Ok(()),
          true => {
            self.fail(start, "Floating-point constant is outside the range of type 'decimal'")
          }
        },
        Real::None if digits.is_empty() => self.fail(start, "Invalid number"),
        Real::None => {
          let radix = if hex {
            16
          } else if binary {
            2
          } else {
            10
          };
          match u64::from_str_radix(&digits, radix) {
            Ok(_) => Ok(()),
            Err(_) => self.fail(start, "Integral constant is too large"),
          }
        }
      }
    };
    self.scratch.digits = digits;
    result.map(|()| SyntaxKind::NumericLiteralToken)
  }

  /// Roslyn's `ScanNumericLiteralSingleInteger`: digits with underscores between them.
  fn scan_digits(
    &mut self,
    digits: &mut String,
    wrong_underscore: &mut bool,
    hex: bool,
    binary: bool,
    prefixed: bool,
  ) {
    if self.peek(0) == b'_' && !prefixed {
      *wrong_underscore = true;
    }
    let mut last_underscore = false;
    while !self.at_end() {
      let byte = self.peek(0);
      if byte == b'_' {
        last_underscore = true;
      } else if if hex {
        byte.is_ascii_hexdigit()
      } else if binary {
        matches!(byte, b'0' | b'1')
      } else {
        byte.is_ascii_digit()
      } {
        digits.push(byte as char);
        last_underscore = false;
      } else {
        break;
      }
      self.pos += 1;
    }
    if last_underscore {
      *wrong_underscore = true;
    }
  }

  // ───────────────────────────── strings ─────────────────────────────

  /// Roslyn's `ScanStringLiteral`, at a `'` or `"`.
  pub(super) fn scan_string_literal(&mut self, in_directive: bool) -> LResult<SyntaxKind> {
    let start = self.pos;
    let quote = self.peek(0);
    if quote == b'"' && self.peek(1) == b'"' && self.peek(2) == b'"' {
      if in_directive {
        return self.fail(start, "Raw string literals are not allowed in preprocessor directives");
      }
      return self.scan_raw_string();
    }
    self.pos += 1;
    let mut units = 0usize;
    loop {
      if quote == b'"' {
        // Only a character literal counts its characters: skip a string's plain ones.
        let bytes = &self.bytes[..self.limit];
        let rest = &bytes[self.pos..];
        let plain = if self.ascii {
          let end = memchr::memchr3(b'"', b'\\', b'\n', rest).unwrap_or(rest.len());
          memchr::memchr(b'\r', &rest[..end]).unwrap_or(end)
        } else {
          rest
            .iter()
            .position(|&byte| matches!(byte, b'"' | b'\\' | b'\r' | b'\n') || byte >= 0xC2)
            .unwrap_or(rest.len())
        };
        self.pos += plain;
      }
      if self.at_end() || self.is_newline(self.pos) {
        return self.fail(start, "Newline in constant");
      }
      let byte = self.peek(0);
      if byte == b'\\' && !in_directive {
        units += self.scan_escape()?.0;
      } else if byte == quote {
        self.pos += 1;
        break;
      } else {
        let (char, len) = self.char_at(self.pos);
        self.pos += len;
        units += char.len_utf16();
      }
    }
    if quote == b'\'' {
      return match units {
        1 => Ok(SyntaxKind::CharacterLiteralToken),
        0 => self.fail(start, "Empty character literal"),
        _ => self.fail(start, "Too many characters in character literal"),
      };
    }
    if !in_directive && self.scan_utf8_suffix() {
      return Ok(SyntaxKind::Utf8StringLiteralToken);
    }
    Ok(SyntaxKind::StringLiteralToken)
  }

  fn scan_utf8_suffix(&mut self) -> bool {
    if matches!(self.peek(0), b'u' | b'U') && self.peek(1) == b'8' {
      self.pos += 2;
      return true;
    }
    false
  }

  /// Roslyn's `ScanVerbatimStringLiteral`, at its `@`.
  pub(super) fn scan_verbatim_string(&mut self) -> LResult<SyntaxKind> {
    let start = self.pos;
    let ats = self.count_byte(b'@');
    if ats >= 2 {
      return self.fail(start, "Unexpected sequence of '@'");
    }
    self.pos += 1;
    loop {
      if self.at_end() {
        return self.fail(start, "Unterminated string literal");
      }
      if self.peek(0) == b'"' {
        self.pos += 1;
        if self.peek(0) == b'"' && !self.at_end() {
          self.pos += 1;
          continue;
        }
        break;
      }
      self.pos += 1;
    }
    if self.scan_utf8_suffix() {
      return Ok(SyntaxKind::Utf8StringLiteralToken);
    }
    Ok(SyntaxKind::StringLiteralToken)
  }

  pub(super) fn count_byte(&mut self, byte: u8) -> usize {
    let start = self.pos;
    while !self.at_end() && self.peek(0) == byte {
      self.pos += 1;
    }
    self.pos - start
  }

  /// A raw string literal, at its quotes: Roslyn's `ScanRawStringLiteral`, with the checks of `ParseRawStringToken`.
  fn scan_raw_string(&mut self) -> LResult<SyntaxKind> {
    let start = self.pos;
    let base = self.holes_len();
    let scan = self.scan_string_top(false, true)?;
    self.check_dedentation(start, &scan, base)?;
    let utf8 = self.scan_utf8_suffix();
    Ok(match (scan.kind, utf8) {
      (StringKind::MultiLineRaw, false) => SyntaxKind::MultiLineRawStringLiteralToken,
      (StringKind::MultiLineRaw, true) => SyntaxKind::Utf8MultiLineRawStringLiteralToken,
      (_, false) => SyntaxKind::SingleLineRawStringLiteralToken,
      (_, true) => SyntaxKind::Utf8SingleLineRawStringLiteralToken,
    })
  }

  /// An interpolated string, at its `$` or `@`: pushes it to `out`, and its parts to the lexer's parts.
  pub(super) fn scan_interpolated_string(&mut self, out: &mut Vec<Lexed>) -> LResult<SyntaxKind> {
    let start = self.pos;
    let base = self.holes_len();
    let scan = self.scan_string_top(true, true)?;
    self.check_dedentation(start, &scan, base)?;
    let end = self.pos;
    let mut parts = self.take_buffer();
    let empty = self.trivia.len() as u32;
    let part = |kind: SyntaxKind, start: u32, end: u32| Lexed {
      kind,
      contextual: kind,
      start,
      len: end - start,
      leading: empty,
      trailing: empty,
      end: empty,
      parts: 0,
      flags: 0,
    };
    parts.push(part(
      match scan.kind {
        StringKind::Normal => SyntaxKind::InterpolatedStringStartToken,
        StringKind::Verbatim => SyntaxKind::InterpolatedVerbatimStringStartToken,
        StringKind::SingleLineRaw => SyntaxKind::InterpolatedSingleLineRawStringStartToken,
        StringKind::MultiLineRaw => SyntaxKind::InterpolatedMultiLineRawStringStartToken,
      },
      scan.open.0,
      scan.open.1,
    ));
    let mut content = scan.open.1;
    for index in base..base + scan.holes {
      let hole = self.hole(index);
      if hole.open.0 > content {
        parts.push(part(SyntaxKind::InterpolatedStringTextToken, content, hole.open.0));
      }
      self.lex_hole(&hole, &mut parts)?;
      let empty = self.trivia.len() as u32;
      let part = |kind: SyntaxKind, start: u32, end: u32| Lexed {
        kind,
        contextual: kind,
        start,
        len: end - start,
        leading: empty,
        trailing: empty,
        end: empty,
        parts: 0,
        flags: 0,
      };
      if let Some(colon) = hole.colon {
        parts.push(part(SyntaxKind::ColonToken, colon, colon + 1));
        parts.push(part(SyntaxKind::InterpolatedStringTextToken, colon + 1, hole.close.0));
      }
      parts.push(part(SyntaxKind::CloseBraceToken, hole.close.0, hole.close.1));
      content = hole.close.1;
    }
    let empty = self.trivia.len() as u32;
    let part = |kind: SyntaxKind, start: u32, end: u32| Lexed {
      kind,
      contextual: kind,
      start,
      len: end - start,
      leading: empty,
      trailing: empty,
      end: empty,
      parts: 0,
      flags: 0,
    };
    if scan.close.0 > content {
      parts.push(part(SyntaxKind::InterpolatedStringTextToken, content, scan.close.0));
    }
    parts.push(part(
      match scan.kind {
        StringKind::Normal | StringKind::Verbatim => SyntaxKind::InterpolatedStringEndToken,
        _ => SyntaxKind::InterpolatedRawStringEndToken,
      },
      scan.close.0,
      scan.close.1,
    ));
    self.truncate_holes(base);
    self.pos = end;
    let first = self.append_parts(&mut parts);
    self.give_buffer(parts);
    out.push(Lexed {
      kind: SyntaxKind::InterpolatedStringToken,
      contextual: SyntaxKind::InterpolatedStringToken,
      start: start as u32,
      len: (end - start) as u32,
      leading: 0,
      trailing: 0,
      end: 0,
      parts: first as u32,
      flags: 0,
    });
    Ok(SyntaxKind::InterpolatedStringToken)
  }

  /// Lexes the tokens of an interpolation's expression, as Roslyn's `ParseInterpolation` does with a lexer of its
  /// own: the `{` with trailing trivia, the tokens, and an end of file with the trivia before the `:` or `}`.
  fn lex_hole(&mut self, hole: &Hole, out: &mut Vec<Lexed>) -> LResult<()> {
    let expression_end = hole.colon.unwrap_or(hole.close.0) as usize;
    let saved = self.enter(hole.open.1 as usize, expression_end);
    let leading = self.trivia.len() as u32;
    let result = (|| {
      let has_comment = self.lex_trailing_trivia()?;
      out.push(Lexed {
        kind: SyntaxKind::OpenBraceToken,
        contextual: SyntaxKind::OpenBraceToken,
        start: hole.open.0,
        len: hole.open.1 - hole.open.0,
        leading,
        trailing: leading,
        end: self.trivia.len() as u32,
        parts: 0,
        flags: if has_comment { crate::csharp::syntax::token_flags::TRAILING_COMMENT } else { 0 },
      });
      while self.lex_token(out)? != SyntaxKind::EndOfFileToken {}
      // The end of the expression, which the parser doesn't add to the tree.
      if let Some(end) = out.last_mut() {
        end.parts = u32::MAX;
      }
      Ok(())
    })();
    self.leave(saved);
    result
  }

  // ───────────────────────────── interpolated and raw strings ─────────────────────────────

  /// Roslyn's `InterpolatedOrRawStringScanner.ScanStringLiteralTop`, failing at its first error. Records the
  /// interpolations if `record`.
  pub(super) fn scan_string_top(
    &mut self,
    interpolated: bool,
    record: bool,
  ) -> LResult<StringScan> {
    let start = self.pos;
    self.check_stack()?;
    let (kind, dollars, quotes) = self.scan_open_quote(interpolated)?;
    let open = (start as u32, self.pos as u32);
    let mut holes = 0;
    self.scan_string_contents(kind, dollars, quotes, record, &mut holes)?;
    let close_start = self.pos as u32;
    match kind {
      StringKind::Normal | StringKind::Verbatim => {
        if self.peek(0) != b'"' || self.at_end() {
          return self.fail(start, "Unterminated string literal");
        }
        self.pos += 1;
      }
      StringKind::SingleLineRaw => {
        if self.peek(0) != b'"' || self.at_end() {
          return self.fail(start, "Unterminated raw string literal");
        }
        let count = self.count_byte(b'"');
        if count > quotes {
          return self.fail(self.pos - (count - quotes), "The raw string literal does not start with enough quote characters to allow this many consecutive quote characters as content");
        }
      }
      StringKind::MultiLineRaw => {
        if self.at_end() {
          return self.fail(start, "Unterminated raw string literal");
        }
        if self.peek(0) == b'"' {
          return self
            .fail(self.pos, "The raw string literal's closing quotes must be on their own line");
        }
        self.pos += self.newline_at(self.pos);
        self.skip_whitespace();
        let count = self.count_byte(b'"');
        if count > quotes {
          return self.fail(self.pos - (count - quotes), "The raw string literal does not start with enough quote characters to allow this many consecutive quote characters as content");
        }
      }
    }
    Ok(StringScan { kind, open, holes, close: (close_start, self.pos as u32) })
  }

  /// Roslyn's `ScanOpenQuote`: the kind of the string, and how many `$` and `"` it starts with.
  fn scan_open_quote(&mut self, interpolated: bool) -> LResult<(StringKind, usize, usize)> {
    let start = self.pos;
    let (a, b, c, d) = (self.peek(0), self.peek(1), self.peek(2), self.peek(3));
    if matches!((a, b, c), (b'$', b'@', b'"') | (b'@', b'$', b'"')) {
      self.pos += 3;
      return Ok((StringKind::Verbatim, 1, 1));
    }
    if a == b'$' && b == b'"' && (c != b'"' || d != b'"') {
      self.pos += 2;
      return Ok((StringKind::Normal, 1, 1));
    }
    let ats = self.count_byte(b'@');
    let dollars = self.count_byte(b'$');
    let ats = ats + self.count_byte(b'@');
    let quotes = self.count_byte(b'"');
    let _ = interpolated;
    if quotes == 0 {
      return self.fail(start, "String must start with quote character: \"");
    }
    if ats > 0 {
      return self.fail(start, "Unexpected sequence of '@'");
    }
    if quotes < 3 {
      return self.fail(start, "Not enough quotes for raw string literal");
    }
    let after = self.pos;
    self.skip_whitespace();
    let newline = self.newline_at(self.pos);
    if newline > 0 {
      self.pos += newline;
      return Ok((StringKind::MultiLineRaw, dollars, quotes));
    }
    self.pos = after;
    Ok((StringKind::SingleLineRaw, dollars, quotes))
  }

  /// Whether the scanner is at the end of the text, or of the line where it may not continue.
  fn string_at_end(&self, newlines: bool) -> bool {
    self.at_end() || (!newlines && self.is_newline(self.pos))
  }

  /// Roslyn's `ScanInterpolatedStringLiteralContents`.
  fn scan_string_contents(
    &mut self,
    kind: StringKind,
    dollars: usize,
    quotes: usize,
    record: bool,
    holes: &mut usize,
  ) -> LResult<()> {
    let interpolated = dollars > 0;
    if kind == StringKind::MultiLineRaw {
      self.skip_whitespace();
      let before = self.pos;
      let count = self.count_byte(b'"');
      if count >= quotes {
        return self.fail(
          before,
          "Multi-line raw string literals must contain at least one line of content",
        );
      }
      self.pos = before;
    }
    let newlines = matches!(kind, StringKind::Verbatim | StringKind::MultiLineRaw);
    loop {
      if self.string_at_end(newlines) {
        return Ok(());
      }
      if kind == StringKind::MultiLineRaw && self.is_newline(self.pos) {
        let at = self.pos;
        self.pos += self.newline_at(at);
        self.skip_whitespace();
        let count = self.count_byte(b'"');
        self.pos = at;
        if count >= quotes {
          return Ok(());
        }
      }
      match self.peek(0) {
        b'"' => match kind {
          StringKind::Normal => return Ok(()),
          StringKind::Verbatim => {
            if self.peek(1) != b'"' {
              return Ok(());
            }
            self.pos += 2;
          }
          _ => {
            let at = self.pos;
            if self.count_byte(b'"') >= quotes {
              self.pos = at;
              return Ok(());
            }
          }
        },
        b'}' if interpolated => {
          if matches!(kind, StringKind::Normal | StringKind::Verbatim) {
            let at = self.pos;
            self.pos += 1;
            if self.peek(0) == b'}' && !self.at_end() {
              self.pos += 1;
            } else {
              return self.fail(
                at,
                "A '}' character must be escaped (by doubling) in an interpolated string",
              );
            }
          } else {
            let count = self.count_byte(b'}');
            if count >= dollars {
              return self.fail(self.pos - count, "The interpolated raw string literal does not start with enough '$' characters to allow this many consecutive closing braces as content");
            }
          }
        }
        b'{' if interpolated => {
          if matches!(kind, StringKind::Normal | StringKind::Verbatim) {
            if self.peek(1) == b'{' {
              self.pos += 2;
            } else {
              let open = self.pos;
              self.pos += 1;
              let colon = self.scan_hole_text(kind, b'}', true)?;
              let close = self.pos;
              if self.peek(0) != b'}' || self.at_end() {
                return self.fail(open, "Expected a '}' to end the interpolation");
              }
              self.pos += 1;
              if record {
                self.push_hole(Hole {
                  open: (open as u32, open as u32 + 1),
                  colon,
                  close: (close as u32, self.pos as u32),
                });
                *holes += 1;
              }
            }
          } else {
            let before = self.pos;
            let count = self.count_byte(b'{');
            if count < dollars {
              continue;
            }
            if count >= 2 * dollars {
              return self.fail(before, "The interpolated raw string literal does not start with enough '$' characters to allow this many consecutive opening braces as content");
            }
            let after = self.pos;
            let colon = self.scan_hole_text(kind, b'}', true)?;
            let close = self.pos;
            let count = self.count_byte(b'}');
            if count == 0 {
              return self.fail(after - dollars, "Expected a '}' to end the interpolation");
            }
            if count < dollars {
              return self.fail(before, "The interpolated raw string literal does not start with enough '$' characters to allow this many consecutive closing braces as content");
            }
            self.pos = close + dollars;
            if record {
              self.push_hole(Hole {
                open: ((after - dollars) as u32, after as u32),
                colon,
                close: (close as u32, self.pos as u32),
              });
              *holes += 1;
            }
          }
        }
        b'\\' => {
          if kind == StringKind::Normal {
            let at = self.pos;
            let (_, char) = self.scan_escape()?;
            if matches!(char, '{' | '}') && self.bytes[at + 1] != b'\\' {
              return self
                .fail(at, "A '{' or '}' character may not be escaped in an interpolated string");
            }
          } else {
            self.pos += 1;
          }
        }
        _ => self.pos += self.char_at(self.pos).1.max(1),
      }
    }
  }

  /// Roslyn's `ScanInterpolatedStringLiteralHoleBalancedText`: skips the text of an interpolation up to `ending`, and
  /// returns where its format's colon is.
  fn scan_hole_text(&mut self, kind: StringKind, ending: u8, hole: bool) -> LResult<Option<u32>> {
    loop {
      if self.at_end() {
        return Ok(None);
      }
      let at = self.pos;
      match self.peek(0) {
        b'#' => return self.fail(at, "Syntax error"),
        b'$' => {
          if matches!(self.peek(1), b'$' | b'@' | b'"') {
            self.scan_string_top(true, false)?;
          } else {
            self.pos += 1;
          }
        }
        b':' if hole => {
          self.scan_format(kind)?;
          return Ok(Some(at as u32));
        }
        byte @ (b'}' | b')' | b']') => {
          if byte == ending {
            return Ok(None);
          }
          return self.fail(at, "Syntax error");
        }
        b'"' | b'\'' => {
          self.scan_string_literal(false)?;
        }
        b'@' => {
          let mut end = at;
          while end < self.limit && self.bytes[end] == b'@' {
            end += 1;
          }
          let after = if end < self.limit { self.bytes[end] } else { 0 };
          if after == b'"' {
            self.scan_verbatim_string()?;
          } else if after == b'$' {
            self.scan_string_top(true, false)?;
          } else if self.peek(1) == b'*' {
            return self.fail(at, "Unexpected character '@'");
          } else {
            self.pos += 1;
          }
        }
        b'/' => match self.peek(1) {
          b'/' => self.skip_to_end_of_line(),
          b'*' => {
            self.pos += 2;
            self.skip_block_comment(at, b'/')?;
          }
          _ => self.pos += 1,
        },
        b'{' => self.scan_hole_bracketed(kind, b'}')?,
        b'(' => self.scan_hole_bracketed(kind, b')')?,
        b'[' => self.scan_hole_bracketed(kind, b']')?,
        _ => self.pos += self.char_at(at).1.max(1),
      }
    }
  }

  fn scan_hole_bracketed(&mut self, kind: StringKind, end: u8) -> LResult<()> {
    let start = self.pos;
    self.check_stack()?;
    self.pos += 1;
    self.scan_hole_text(kind, end, false)?;
    if self.peek(0) == end && !self.at_end() {
      self.pos += 1;
      return Ok(());
    }
    self.fail(start, "Syntax error")
  }

  /// Roslyn's `ScanFormatSpecifier`, at the colon.
  fn scan_format(&mut self, kind: StringKind) -> LResult<()> {
    self.pos += 1;
    loop {
      if self.at_end() {
        return Ok(());
      }
      let at = self.pos;
      match self.peek(0) {
        b'\\' if kind == StringKind::Normal => {
          let (_, char) = self.scan_escape()?;
          if matches!(char, '{' | '}') && self.bytes[at + 1] != b'\\' {
            return self
              .fail(at, "A '{' or '}' character may not be escaped in an interpolated string");
          }
        }
        b'"' => {
          if kind == StringKind::Verbatim && self.peek(1) == b'"' {
            self.pos += 2;
          } else {
            return Ok(());
          }
        }
        b'{' => return self.fail(at, "Unexpected character '{'"),
        b'}' => return Ok(()),
        _ => self.pos += self.char_at(at).1.max(1),
      }
    }
  }

  /// The checks of the indentation of a multi-line raw string, of `ParseInterpolatedOrRawStringToken`.
  fn check_dedentation(&self, start: usize, scan: &StringScan, base: usize) -> LResult<()> {
    if scan.kind != StringKind::MultiLineRaw {
      return Ok(());
    }
    let _ = start;
    // The whitespace on the line of the closing quotes.
    let close = scan.close.0 as usize;
    let after_newline = close + self.newline_at(close);
    let mut quotes = after_newline;
    while self.whitespace_at(quotes) > 0 {
      quotes += self.whitespace_at(quotes);
    }
    let indentation = &self.bytes[after_newline..quotes];
    if indentation.is_empty() {
      return Ok(());
    }
    let mut content = scan.open.1 as usize;
    for index in base..base + scan.holes {
      let hole = self.hole(index);
      let open = hole.open.0 as usize;
      self.check_lines(content, open, indentation, index == base, false)?;
      if open > 0 && self.is_line_break_before_at(open) {
        return self.fail(open, "Line does not start with the same whitespace as the closing line of the raw string literal");
      }
      content = hole.close.1 as usize;
    }
    self.check_lines(content, close, indentation, scan.holes == 0, true)
  }

  fn is_line_break_before_at(&self, at: usize) -> bool {
    match self.bytes[at - 1] {
      b'\r' | b'\n' => true,
      0x85 => at >= 2 && self.bytes[at - 2] == 0xC2,
      0xA8 | 0xA9 => at >= 3 && self.bytes[at - 3] == 0xE2 && self.bytes[at - 2] == 0x80,
      _ => false,
    }
  }

  /// Roslyn's `makeContent`, for its errors: each line of `start..end` but the first after an interpolation must
  /// start with `indentation`, or be blank.
  fn check_lines(
    &self,
    start: usize,
    end: usize,
    indentation: &[u8],
    first: bool,
    last: bool,
  ) -> LResult<()> {
    if start == end {
      return Ok(());
    }
    let mut at = start;
    let through_newline = |mut at: usize| {
      while at < end {
        let newline = self.newline_at(at);
        if newline > 0 {
          return at + newline;
        }
        at += 1;
      }
      at
    };
    if !first {
      at = through_newline(at);
    }
    while at < end {
      let line = at;
      while at < end && self.whitespace_at(at) > 0 {
        at += self.whitespace_at(at);
      }
      let whitespace = &self.bytes[line..at];
      if !whitespace.starts_with(indentation) {
        let blank = (at == end && last) || (at < end && self.is_newline(at));
        if !(blank && indentation.starts_with(whitespace)) {
          return self.fail(line, "Line does not start with the same whitespace as the closing line of the raw string literal");
        }
      }
      at = through_newline(at.min(line + indentation.len()));
    }
    Ok(())
  }
}

/// Whether the digits of a real literal, `1.5e3`, are out of the range of `decimal`, whose largest value is
/// 2^96 - 1, as `decimal.TryParse` rounds them.
fn decimal_overflows(digits: &str) -> bool {
  let (mantissa, exponent) = match digits.split_once('e') {
    Some((mantissa, exponent)) => (mantissa, exponent.parse::<i64>().unwrap_or(i64::MAX / 2)),
    None => (digits, 0),
  };
  let (integer, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
  let all = integer.bytes().chain(fraction.bytes());
  let mut point = integer.len() as i64 + exponent;
  let mut significant = Vec::with_capacity(32);
  for digit in all {
    if significant.is_empty() && digit == b'0' {
      point -= 1;
      continue;
    }
    significant.push(digit);
  }
  if significant.is_empty() || point <= 0 {
    return false;
  }
  if point > 29 {
    return true;
  }
  const MAX: u128 = 79_228_162_514_264_337_593_543_950_335;
  let mut value: u128 = 0;
  for at in 0..point as usize {
    value = value * 10 + significant.get(at).map_or(0, |it| (it - b'0') as u128);
  }
  value > MAX || (value == MAX && significant.get(point as usize).is_some_and(|it| *it >= b'5'))
}

/// What `scan_string_top` read: the kind, the ranges of the open and close quotes, and how many interpolations it
/// recorded.
pub(super) struct StringScan {
  pub(super) kind: StringKind,
  pub(super) open: (u32, u32),
  pub(super) holes: usize,
  pub(super) close: (u32, u32),
}
