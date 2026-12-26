//! Verify local edits against the original lexer and tree. Anything we can't account for
//! goes through the full parse and tree comparison in `Formatter::verify`.

use super::Buffers;
use super::lexer::{Lexed, Lexer};
use super::members;
use crate::csharp::print::raw_string_value_lines;
use crate::csharp::syntax::{Node, SyntaxKind as K, Tree};
use crate::csharp::verify::raw_lines;
use smallvec::SmallVec;

impl Buffers {
  /// Compare long unchanged runs as bytes. Only at a difference do we need to find
  /// the two outer tokens around it. Only relex a string when an edit falls inside it.
  pub(in super::super) fn simple_edits(&mut self, tree: &Tree, output: &str) -> bool {
    let bytes = tree.text().as_bytes();
    let mut rest = output.as_bytes();
    let mut at = 0;
    let mut token = 0;
    let mut imports = tree.root().node_at(1).filter(|list| list.slot_count() > 1);
    loop {
      let mut left = &bytes[at..];
      while left.len() >= 32 && rest.len() >= 32 && left[..32] == rest[..32] {
        left = &left[32..];
        rest = &rest[32..];
      }
      let same = left.iter().zip(rest).take_while(|(a, b)| a == b).count();
      let cursor = at;
      at = bytes.len() - left.len() + same;
      rest = &rest[same..];
      if at == bytes.len() && rest.is_empty() {
        return true;
      }
      if let Some(list) = imports
        && at >= list.span_start()
      {
        imports = None;
        if cursor <= list.span_start() + 1 && at < list.span_end() {
          // We may already have matched the first byte of the 'using' token.
          let from = output.len() - rest.len() - (at - list.span_start());
          if let Some((end, new)) = output.get(from..).and_then(|s| sorted_usings(list, s)) {
            at = end;
            rest = new.as_bytes();
            continue;
          }
        }
      }

      // Edits are ordered. Skip whole blocks of tokens between distant changes,
      // then scan the last block for the token to the right of this gap.
      let tokens = &self.tokens[..self.outer];
      let mut i = token;
      while i + 16 <= tokens.len() && (tokens[i + 15].start as usize) < at {
        i += 16;
      }
      while i < tokens.len() && (tokens[i].start as usize) < at {
        i += 1;
      }
      let Some(next) = tokens.get(i) else { return false };
      let prev = i.checked_sub(1).map(|p| &tokens[p]);
      let end = prev.map_or(0, |t| (t.start + t.len) as usize);
      if end > at {
        let Some(literal) = prev.filter(|t| {
          matches!(t.kind, K::MultiLineRawStringLiteralToken | K::InterpolatedStringToken)
        }) else {
          return false;
        };
        let start = literal.start as usize;
        let from = output.len() - rest.len() - (at - start);
        let Some(tail) = self.match_string(tree, *literal, &output[from..]) else {
          return false;
        };
        rest = tail.as_bytes();
        at = end;
        token = i;
        continue;
      }
      let mut start = next.start as usize;
      let gap = &bytes[end..start];
      // Rewind the matching prefix of the gap, so both sides start at the end of the same token.
      let after = &output.as_bytes()[output.len() - rest.len() - (at - end)..];
      let tail = skip_space(after);
      if next.kind == K::CommaToken && matches!(tail.first(), Some(b'}' | b']')) {
        // Only remove the final separator. Leave comments on either side to
        // the full verifier, since removing the comma can move them.
        let close = &tokens[i + 1];
        if !allows_trailing_comma(tree, close)
          || !gap.iter().all(u8::is_ascii_whitespace)
          || !bytes[start + 1..close.start as usize].iter().all(u8::is_ascii_whitespace)
        {
          return false;
        }
        start = close.start as usize;
        rest = tail;
      } else if tail.first() == Some(&b',')
        && let Some(prev) = prev
        && !matches!(prev.kind, K::OpenBracketToken | K::OpenBraceToken | K::CommaToken)
        && allows_trailing_comma(tree, next)
      {
        let Some(tail) = match_gap(gap, &tail[1..], Some(K::CommaToken)) else {
          return false;
        };
        rest = tail;
      } else if !gap.iter().all(u8::is_ascii_whitespace) {
        let Some(tail) = match_gap(gap, after, prev.map(|t| t.kind)) else {
          return false;
        };
        rest = tail;
      } else {
        if let Some(prev) = prev
          && !same_spacing(tree, prev, next, gap, &after[..after.len() - tail.len()])
        {
          return false;
        }
        rest = tail;
      }
      // Consume the first byte of the next token as well. Never process a gap twice.
      if start == bytes.len() {
        return rest.is_empty();
      }
      if rest.first() != Some(&bytes[start]) {
        return false;
      }
      at = start + 1;
      rest = &rest[1..];
      token = i + 1;
    }
  }

  /// Relex only the changed literal, with the usual delimiter and indentation
  /// checks. The previous lex already has the original string's parts.
  fn match_string<'a>(&mut self, tree: &Tree, literal: Lexed, after: &'a str) -> Option<&'a str> {
    let source = tree.text();
    if literal.kind == K::MultiLineRawStringLiteralToken {
      let mut trivia = Vec::new();
      let mut lexer = Lexer::with_ascii(after, &[], &mut trivia, false);
      if !after.starts_with("\"\"\"") || lexer.scan_string_literal(false).ok()? != literal.kind {
        return None;
      }
      let (value, tail) = after.split_at(lexer.pos);
      return raw_string_value_lines(spelling(source, &literal))
        .eq(raw_string_value_lines(value))
        .then_some(tail);
    }
    if !after.starts_with('$') && !after.starts_with("@$") {
      return None;
    }
    let first = self.outer + self.lexer.first_part(literal);
    // Directive trivia has already been copied to the tree.
    let (end, parts) = self.lexer.rescan_interpolation(after, &mut self.structures.trivia)?;
    let old = self.tokens.get(first..first + parts.len())?;
    let last = old.last()?;
    if last.start + last.len != literal.start + literal.len {
      return None;
    }
    let raw = old[0].kind == K::InterpolatedMultiLineRawStringStartToken;
    let left_close = spelling(source, last);
    let right_close = spelling(after, parts.last()?);
    let mut prev = None;
    let (mut a, mut b) = (literal.start as usize, 0);
    for (x, y) in old.iter().zip(parts) {
      if x.kind != y.kind || x.contextual != y.contextual {
        return None;
      }
      // The entire expression, including nested strings and format specifiers,
      // must have the same tokens. Only whitespace between tokens can change.
      let left = &source.as_bytes()[a..x.start as usize];
      let right = &after.as_bytes()[b..y.start as usize];
      if left != right
        && (!left.iter().all(u8::is_ascii_whitespace)
          || !right.iter().all(u8::is_ascii_whitespace)
          || !same_spacing(tree, prev?, x, left, right))
      {
        return None;
      }
      let (u, v) = (spelling(source, x), spelling(after, y));
      let same = match x.kind {
        K::InterpolatedMultiLineRawStringStartToken | K::InterpolatedRawStringEndToken if raw => {
          u.trim() == v.trim()
        }
        K::InterpolatedStringTextToken if raw && prev?.kind != K::ColonToken => {
          let first = prev?.kind == K::InterpolatedMultiLineRawStringStartToken;
          raw_lines(u, left_close, first).eq(raw_lines(v, right_close, first))
        }
        _ => u == v,
      };
      if !same {
        return None;
      }
      a = (x.start + x.len) as usize;
      b = (y.start + y.len) as usize;
      prev = Some(x);
    }
    Some(&after[end..])
  }
}

fn spelling<'a>(source: &'a str, token: &Lexed) -> &'a str {
  &source[token.start as usize..(token.start + token.len) as usize]
}

fn skip_space(bytes: &[u8]) -> &[u8] {
  &bytes[bytes.iter().take_while(|b| b.is_ascii_whitespace()).count()..]
}

fn newline(bytes: &[u8]) -> bool {
  memchr::memchr2(b'\r', b'\n', bytes).is_some()
}

/// Match a gap with line comments, or a whole block of directives and inactive
/// text. Keep the newline before a directive, and do not let a slash join a comment.
fn match_gap<'a>(mut gap: &[u8], mut output: &'a [u8], previous: Option<K>) -> Option<&'a [u8]> {
  let first = skip_space(gap);
  if first.is_empty() {
    return Some(skip_space(output));
  }
  loop {
    let left = skip_space(gap);
    let right = skip_space(output);
    let a = &gap[..gap.len() - left.len()];
    let b = &output[..output.len() - right.len()];
    if previous.is_some()
      && (previous == Some(K::SlashToken) && a.is_empty() != b.is_empty()
        || (newline(a) != newline(b)
          && !matches!(
            previous,
            Some(
              K::CommaToken
                | K::SemicolonToken
                | K::OpenBraceToken
                | K::CloseBraceToken
                | K::OpenParenToken
            )
          )))
    {
      return None;
    }
    if left.is_empty() {
      return Some(right);
    }
    if left.starts_with(b"#") {
      // Directives can follow header comments. Keep the entire block
      // byte for byte, including whitespace inside disabled branches.
      if previous.is_some() && (!newline(a) || !newline(b)) {
        return None;
      }
      let body = left.trim_ascii_end();
      let rest = right.strip_prefix(body)?;
      let tail = skip_space(rest);
      if !tail.is_empty()
        && (!newline(&left[body.len()..]) || !newline(&rest[..rest.len() - tail.len()]))
      {
        return None;
      }
      return Some(tail);
    }
    if left.starts_with(b"/*") {
      let end = memchr::memmem::find(&left[2..], b"*/")? + 4;
      output = right.strip_prefix(&left[..end])?;
      gap = &left[end..];
      if !skip_space(gap).starts_with(b"#") {
        continue;
      }
      return None;
    }
    if !left.starts_with(b"//") {
      return None;
    }
    let end = memchr::memchr2(b'\r', b'\n', left)?;
    let line = left[..end].trim_ascii_end();
    // Unicode can end a C# line too. Leave those comments to the lexer.
    if !line.is_ascii()
      && std::str::from_utf8(line).ok()?.contains(['\u{85}', '\u{2028}', '\u{2029}'])
    {
      return None;
    }
    output = right.strip_prefix(line)?;
    let after = output.iter().take_while(|&&b| matches!(b, b' ' | b'\t')).count();
    output = &output[after..];
    if !matches!(output.first(), Some(b'\n' | b'\r')) {
      return None;
    }
    gap = &left[end..];
  }
}

/// When both gaps contain whitespace, only the line break can affect
/// the parser. Otherwise rule out merging or splitting tokens as well.
fn same_spacing(tree: &Tree, prev: &Lexed, next: &Lexed, left: &[u8], right: &[u8]) -> bool {
  if !left.is_empty() && !right.is_empty() {
    return (!next.follows_type && prev.kind != K::DotToken) || newline(left) == newline(right);
  }
  if next.follows_type {
    return false;
  }
  let delimiter = |kind| {
    matches!(
      kind,
      K::OpenBraceToken
        | K::CloseBraceToken
        | K::OpenParenToken
        | K::OpenBracketToken
        | K::CommaToken
        | K::SemicolonToken
    )
  };
  if delimiter(prev.kind) || delimiter(next.kind) {
    return true;
  }
  match (prev.kind, next.kind) {
    (_, K::CloseParenToken | K::CloseBracketToken) | (K::EqualsGreaterThanToken, _) => true,
    (K::CloseParenToken, _) => {
      next.kind != K::IdentifierToken
        || token_parent(tree, prev).is_some_and(|p| p.kind() != K::TupleType)
    }
    (K::StringLiteralToken, K::DotToken | K::PlusToken)
    | (K::QuestionToken, K::GreaterThanToken) => true,
    (kind, K::GreaterThanToken) if members::is_predefined_type(kind) => true,
    (K::LessThanToken, kind) => kind == K::IdentifierToken || members::is_predefined_type(kind),
    (K::GreaterThanToken, K::GreaterThanToken) => {
      token_parent(tree, prev).is_some_and(|p| p.kind() == K::TypeArgumentList)
    }
    (
      K::IdentifierToken,
      K::EqualsGreaterThanToken
      | K::GreaterThanToken
      | K::LessThanToken
      | K::QuestionToken
      | K::DotToken,
    ) => true,
    (
      K::CloseBracketToken
      | K::GreaterThanToken
      | K::ExclamationToken
      | K::ThisKeyword
      | K::BaseKeyword
      | K::QuestionToken,
      K::DotToken,
    ) => true,
    (K::DotToken, K::IdentifierToken) => newline(left) == newline(right),
    (K::CloseBracketToken, K::QuestionToken) => true,
    _ => false,
  }
}

/// The parser may split an interpolation, combine operators or add zero-width tokens.
/// Locate the corresponding tree token by its source position, never by its lexer index.
fn token_parent<'a>(tree: &'a Tree, lexed: &Lexed) -> Option<Node<'a>> {
  let tokens = &tree.tokens[..tree.nodes[tree.root as usize].end_token as usize];
  let index = tokens.partition_point(|t| t.start < lexed.start);
  let token = tokens.get(index)?;
  if token.start != lexed.start || token.kind != lexed.kind {
    return None;
  }
  tree.token(index as u32).parent()
}

/// The brace or bracket must close a list whose grammar allows a trailing comma.
/// In particular, a block and a complex collection element do not qualify.
fn allows_trailing_comma(tree: &Tree, close: &Lexed) -> bool {
  matches!(close.kind, K::CloseBraceToken | K::CloseBracketToken)
    && token_parent(tree, close).is_some_and(|p| {
      matches!(
        p.kind(),
        K::ArrayInitializerExpression
          | K::ObjectInitializerExpression
          | K::CollectionInitializerExpression
          | K::WithInitializerExpression
          | K::CollectionExpression
          | K::AnonymousObjectCreationExpression
          | K::SwitchExpression
          | K::EnumDeclaration
      )
    })
}

/// One complete import, or one simple conditional group. A group can move
/// only as a unit. Reject comments, nested directives and anything that
/// could change which symbols apply to the rest of the file.
fn import(text: &str) -> Option<&str> {
  fn ordinary(text: &str) -> bool {
    text.strip_prefix("using ").and_then(|s| s.strip_suffix(';')).is_some_and(|s| {
      s.bytes().all(|b| {
        b.is_ascii_alphanumeric()
          || matches!(b, b'.' | b'_' | b':' | b' ' | b'=' | b'<' | b'>' | b',' | b'@')
      })
    })
  }
  if let Some(group) = text.strip_prefix("#if ") {
    let (condition, rest) = group.split_once('\n')?;
    let (body, tail) = rest.split_once("#endif")?;
    if !condition.trim_ascii().is_empty()
      && condition.bytes().all(|b| b.is_ascii_alphanumeric() || b"_!()|&= \t\r".contains(&b))
      && body.ends_with('\n')
      && body.lines().all(|line| ordinary(line.trim_ascii()))
      && tail.starts_with(['\n', '\r'])
    {
      return Some(&text[..text.len() - tail.len()]);
    }
    return None;
  }
  let statement = &text[..text.find(';')? + 1];
  ordinary(statement).then_some(statement)
}

/// Compare complete statements, including duplicates. A final conditional
/// may extend past the list's last semicolon. Stop at the last ordinary
/// statement so that its following gap is checked in the usual way.
fn sorted_usings<'a>(list: Node<'_>, output: &'a str) -> Option<(usize, &'a str)> {
  let mut before = SmallVec::<[&str; 16]>::new();
  let mut after = SmallVec::<[&str; 16]>::new();
  let mut input = list.text();
  let mut last = (0, 0);
  let mut prefix = None;
  while !input.is_empty() {
    let Some(unit) = import(input) else {
      if input.starts_with("#if ") {
        break;
      }
      return None;
    };
    if unit.starts_with('#') && prefix.is_none() {
      prefix = Some(last);
    }
    before.push(unit);
    input = &input[unit.len()..];
    if unit.ends_with(';') {
      last = (before.len(), list.span_end() - input.len());
    }
    input = input.trim_ascii_start();
  }
  let (count, mut end) = last;
  if count == 0 {
    return None;
  }
  before.truncate(count);
  let mut rest = output;
  for i in 0..count {
    let next = rest.trim_ascii_start();
    let unit = import(next)?;
    // A stationary conditional can terminate the sorted prefix. Leave
    // the rest, including that directive, to the ordinary gap checks.
    if let Some((n, pos)) = prefix
      && n == i
      && unit == before[i]
    {
      end = pos;
      before.truncate(i);
      break;
    }
    if unit.starts_with('#') && !newline(&rest.as_bytes()[..rest.len() - next.len()]) {
      return None;
    }
    after.push(unit);
    rest = &next[unit.len()..];
  }
  // The only supported move across a condition puts the group last.
  if before.iter().any(|s| s.starts_with('#')) && !after.last()?.starts_with('#') {
    return None;
  }
  before.sort_unstable();
  after.sort_unstable();
  (before == after).then_some((end, rest))
}
