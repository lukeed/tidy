//! Verify local edits against the original lexer and tree. Anything we can't account for
//! goes through the full parse and tree comparison in `Formatter::verify`.

use super::Buffers;
use super::lexer::Lexed;
use super::{member_parts, members};
use crate::csharp::syntax::{Node, SyntaxKind as K, Tree};
use smallvec::SmallVec;

impl Buffers {
  /// Compare long unchanged runs as bytes. Only at a difference do we need to find
  /// the two outer tokens around it. In particular, a string, including its holes,
  /// is indivisible here.
  pub(in super::super) fn simple_edits(&self, tree: &Tree, output: &str) -> bool {
    let tokens = &self.tokens[..self.outer];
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
          if let Some(new) = output.get(from..).and_then(|s| sorted_usings(tree, list, s)) {
            at = list.span_end();
            rest = new.as_bytes();
            continue;
          }
        }
      }

      // Edits are ordered. Skip whole blocks of tokens between distant changes,
      // then scan the last block for the token to the right of this gap.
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
        return false;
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
        let separated = !gap.is_empty() && tail.len() < after.len();
        if let Some(prev) = prev
          && !safe_spacing(tree, prev, next, tokens.get(i + 1), separated)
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
}

fn skip_space(bytes: &[u8]) -> &[u8] {
  &bytes[bytes.iter().take_while(|b| b.is_ascii_whitespace()).count()..]
}

/// Match complete line comments and pragmas verbatim. Preserve the newline before
/// each one and any space separating a slash from the start of a comment. Other
/// directives, inactive code, block comments and edits within a line fall back.
fn match_gap<'a>(mut gap: &[u8], mut output: &'a [u8], previous: Option<K>) -> Option<&'a [u8]> {
  if gap.iter().all(u8::is_ascii_whitespace) {
    return Some(skip_space(output));
  }
  loop {
    let left = skip_space(gap);
    let right = skip_space(output);
    let a = &gap[..gap.len() - left.len()];
    let b = &output[..output.len() - right.len()];
    if previous.is_some()
      && (previous == Some(K::SlashToken) && a.is_empty() != b.is_empty()
        || a.contains(&b'\n') != b.contains(&b'\n')
        || a.contains(&b'\r')
        || b.contains(&b'\r'))
    {
      return None;
    }
    if left.is_empty() {
      return Some(right);
    }
    if !left.starts_with(b"//") && !left.starts_with(b"#pragma ") {
      return None;
    }
    let end = memchr::memchr(b'\n', left)?;
    let line = &left[..end];
    if !line.is_ascii() || line.contains(&b'\r') {
      return None;
    }
    output = right.strip_prefix(line)?;
    if output.first() != Some(&b'\n') {
      return None;
    }
    gap = &left[end..];
  }
}

/// Preserve gaps that prevent tokens merging and line breaks observed by the parser
/// after a dot and between a type and a declarator.
fn safe_spacing(
  tree: &Tree,
  prev: &Lexed,
  next: &Lexed,
  following: Option<&Lexed>,
  separated: bool,
) -> bool {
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
    (K::LessThanToken, kind) => kind == K::IdentifierToken || members::is_predefined_type(kind),
    (K::GreaterThanToken, K::GreaterThanToken) => {
      token_parent(tree, prev).is_some_and(|p| p.kind() == K::TypeArgumentList)
    }
    (
      K::IdentifierToken,
      K::EqualsGreaterThanToken | K::GreaterThanToken | K::QuestionToken | K::DotToken,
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
    (K::DotToken, _) => false,
    (K::CloseBracketToken, K::QuestionToken) => true,
    (_, K::IdentifierToken) => {
      if !separated {
        return false;
      }
      // A line break after a type can affect ParseVariableDeclarator. For
      // contextual keywords rule out the same lookahead as the parser.
      let could_end_type = members::is_predefined_type(prev.kind)
        || matches!(
          prev.kind,
          K::IdentifierToken
            | K::QuestionToken
            | K::GreaterThanToken
            | K::AsteriskToken
            | K::CloseBracketToken
        );
      !could_end_type
        || following.is_some_and(|t| {
          t.kind == K::IdentifierToken
            || (next.contextual != K::IdentifierToken
              && !member_parts::continues_expression(t.kind))
        })
    }
    _ => separated,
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

/// An initial run of ordinary using directives can be permuted as complete
/// statements. Check the multiset, including duplicates, and resume after the last
/// semicolon. Preprocessor directives and comments between imports take the full path.
fn sorted_usings<'a>(tree: &Tree, list: Node<'_>, output: &'a str) -> Option<&'a str> {
  let mut before = SmallVec::<[&str; 16]>::new();
  let mut after = SmallVec::<[&str; 16]>::new();
  let mut prev = list.span_start();
  let mut rest = output;
  for item in list.child_nodes() {
    let text = item.text();
    if !text.strip_prefix("using ")?.strip_suffix(';')?.bytes().all(|b| {
      b.is_ascii_alphanumeric()
        || matches!(b, b'.' | b'_' | b':' | b' ' | b'=' | b'<' | b'>' | b',' | b'@')
    }) || !tree.text()[prev..item.span_start()].bytes().all(|b| b.is_ascii_whitespace())
    {
      return None;
    }
    before.push(text);
    rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let n = rest.find(';')? + 1;
    after.push(&rest[..n]);
    rest = &rest[n..];
    prev = item.span_end();
  }
  before.sort_unstable();
  after.sort_unstable();
  (before == after).then_some(rest)
}
