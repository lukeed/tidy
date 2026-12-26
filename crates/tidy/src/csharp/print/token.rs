//! `Token`: tokens, with their comments and directives.

use super::prelude::*;
use super::syntax_node_extensions::{first_comment, index_of_next_end_of_line};
use crate::csharp::syntax::token_flags;

pub(crate) fn print_without_leading_trivia<'a>(token: Token<'a>, c: &mut Context<'a>) {
  if token.is_none() {
    return c.null();
  }
  if (token.flags() & !token_flags::LEADING_NON_WS) == 0 {
    return c.text(token.text());
  }
  print_syntax_token(token, None, c, None, true, false)
}

pub(crate) fn print_without_trailing_trivia<'a>(token: Token<'a>, c: &mut Context<'a>) {
  if token.is_none() {
    return c.null();
  }
  if !c.state.next_trivia_needs_line && (token.flags() & !token_flags::TRAILING_COMMENT) == 0 {
    return c.text(token.text());
  }
  print_syntax_token(token, None, c, None, false, true)
}

pub(crate) fn print<'a>(token: Token<'a>, c: &mut Context<'a>) {
  if token.is_none() {
    return c.null();
  }
  if !c.state.next_trivia_needs_line && token.flags() == 0 {
    return c.text(token.text());
  }
  print_syntax_token(token, None, c, None, false, false)
}

pub(crate) fn print_with_suffix<'a>(token: Token<'a>, suffix: Doc<'a>, c: &mut Context<'a>) {
  if token.is_none() {
    return c.null();
  }
  if !c.state.next_trivia_needs_line && token.flags() == 0 {
    return c.concat(|c| {
      c.text(token.text());
      c.emit(suffix);
    });
  }
  print_syntax_token(token, None, c, Some(suffix), false, false)
}

/// `PrintWithSuffix(token, suffix, context, skipLeadingTrivia: true)`.
pub(crate) fn print_with_suffix_without_leading_trivia<'a>(
  token: Token<'a>,
  suffix: Doc<'a>,
  c: &mut Context<'a>,
) {
  if token.is_none() {
    return c.null();
  }
  if (token.flags() & !token_flags::LEADING_NON_WS) == 0 {
    return c.concat(|c| {
      c.text(token.text());
      c.emit(suffix);
    });
  }
  print_syntax_token(token, None, c, Some(suffix), true, false)
}

/// `Print`, to the side: a text, or a piece to place later.
pub(crate) fn doc<'a>(token: Token<'a>, c: &mut Context<'a>) -> Doc<'a> {
  if token.is_none() {
    return Doc::Null;
  }
  if !c.state.next_trivia_needs_line && token.flags() == 0 {
    return Doc::Text(token.text());
  }
  c.piece(|c| print(token, c))
}

/// `Print` of `token.WithLeadingTrivia(leading)`.
pub(crate) fn print_with_leading_trivia<'a>(
  token: Token<'a>,
  leading: TriviaList<'a>,
  c: &mut Context<'a>,
) {
  print_syntax_token(token, Some(leading), c, None, false, false)
}
/// `Token.lineSeparators`: .NET's `Split(["\r\n", "\r", "\n"])`, which keeps a last empty line.
pub(crate) fn split_lines(text: &str) -> impl Iterator<Item = &str> {
  let mut rest = Some(text);
  std::iter::from_fn(move || {
    let text = rest?;
    match memchr::memchr2(b'\r', b'\n', text.as_bytes()) {
      Some(at) => {
        let skip = if text[at..].starts_with("\r\n") { 2 } else { 1 };
        rest = Some(&text[at + skip..]);
        Some(&text[..at])
      }
      None => {
        rest = None;
        Some(text)
      }
    }
  })
}

pub(crate) fn is_multi_line_raw_string(node: Option<Node<'_>>) -> bool {
  let Some(node) = node else { return false };
  if nodes::is_literal_expression(node.kind()) {
    return LiteralExpressionSyntax(node).token().kind()
      == SyntaxKind::MultiLineRawStringLiteralToken;
  }
  if node.kind() == SyntaxKind::InterpolatedStringExpression {
    let string = InterpolatedStringExpressionSyntax(node);
    return string.string_start_token().kind()
      == SyntaxKind::InterpolatedMultiLineRawStringStartToken
      && !interpolated_string_expression::has_multi_line_interpolation(string);
  }
  false
}

pub(crate) fn should_indent_raw_string(raw_string: Option<Node<'_>>) -> bool {
  let mut parent = raw_string.and_then(Node::parent);
  while let Some(node) = parent
    && matches!(
      node.kind(),
      SyntaxKind::SimpleMemberAccessExpression
        | SyntaxKind::PointerMemberAccessExpression
        | SyntaxKind::InvocationExpression
        | SyntaxKind::PostIncrementExpression
        | SyntaxKind::PostDecrementExpression
        | SyntaxKind::SuppressNullableWarningExpression
    )
  {
    parent = node.parent();
  }
  if let Some(parent) = parent {
    let kind = parent.kind();
    if kind == SyntaxKind::ExpressionElement
      || nodes::is_initializer_expression(kind)
      || kind == SyntaxKind::ParenthesizedExpression
      || (kind == SyntaxKind::AttributeArgument
        && AttributeArgumentSyntax(parent).name_equals().is_none())
    {
      return false;
    }
  }
  let argument =
    raw_string.and_then(|it| it.find_parent(|parent| parent.kind() == SyntaxKind::Argument));
  match argument {
    None => true,
    Some(argument) => nodes::is_lambda_expression(ArgumentSyntax(argument).expression().kind()),
  }
}

/// Whether an interpolated string's text token is in a verbatim string.
fn is_in_verbatim_interpolated_string(token: Token<'_>) -> bool {
  token.parent().and_then(Node::parent).is_some_and(|it| {
    it.kind() == SyntaxKind::InterpolatedStringExpression
      && InterpolatedStringExpressionSyntax(it).string_start_token().kind()
        == SyntaxKind::InterpolatedVerbatimStringStartToken
  })
}

fn is_verbatim(token: Token<'_>, kind: SyntaxKind) -> bool {
  (kind == SyntaxKind::StringLiteralToken && token.text().starts_with('@'))
    || (kind == SyntaxKind::InterpolatedStringTextToken
      && is_in_verbatim_interpolated_string(token))
}

fn print_syntax_token<'a>(
  token: Token<'a>,
  leading: Option<TriviaList<'a>>,
  c: &mut Context<'a>,
  suffix: Option<Doc<'a>>,
  skip_leading_trivia: bool,
  skip_trailing_trivia: bool,
) {
  let kind = token.kind();
  if kind == SyntaxKind::None {
    return c.null();
  }
  // Most tokens have only whitespace and line breaks around them, for which both kinds of trivia print nothing.
  if suffix.is_none()
    && (skip_leading_trivia || {
      let leading = leading.unwrap_or(token.leading_trivia());
      leading.is_empty() || (!c.state.next_trivia_needs_line && is_only_whitespace(leading))
    })
    && (skip_trailing_trivia || !has_trailing_comment(token.trailing_trivia()))
    && !has_multi_line_text(token, kind)
  {
    return c.text(token.text());
  }
  let leading_trivia = if skip_leading_trivia {
    LeadingTrivia::NULL
  } else {
    print_leading_trivia_with(token, leading.unwrap_or(token.leading_trivia()), c)
  };
  let trailing_trivia = !skip_trailing_trivia && token.has_trailing_comment();
  if suffix.is_none()
    && leading_trivia.is_null()
    && !trailing_trivia
    && !has_multi_line_text(token, kind)
  {
    return c.text(token.text());
  }

  c.concat(|c| {
    if !leading_trivia.is_null() {
      leading_trivia.emit(c);
    }
    if is_verbatim(token, kind) {
      verbatim_lines(token.text(), c);
    } else if kind == SyntaxKind::MultiLineRawStringLiteralToken {
      let text = token.text();
      let first_line = split_lines(text).next().unwrap_or_default();
      let last_line = split_lines(text).last().unwrap_or_default();
      let last_line_is_indented = last_line.starts_with(['\t', ' ']);
      c.indent_if(should_indent_raw_string(token.parent()), |c| {
        c.concat(|c| {
          c.text(first_line);
          c.emit(if last_line_is_indented { Doc::HARD_LINE_NO_TRIM } else { Doc::LITERAL_LINE });
          for line in raw_string_value_lines(text) {
            c.text(line);
            c.emit(if !last_line_is_indented {
              Doc::LITERAL_LINE
            } else if line.is_empty() {
              Doc::HARD_LINE
            } else {
              Doc::HARD_LINE_NO_TRIM
            });
          }
          c.text(last_line.trim_start_matches(crate::csharp::doc::is_dotnet_whitespace));
        })
      });
    } else if matches!(
      kind,
      SyntaxKind::InterpolatedMultiLineRawStringStartToken
        | SyntaxKind::InterpolatedRawStringEndToken
    ) {
      c.text(dotnet_trim(token.text()));
    } else {
      c.text(token.text());
    }

    if trailing_trivia {
      if let Some((comment, comma)) = c.state.trailing_comma
        && first_comment(token.trailing_trivia()) == Some(comment)
      {
        trailing_comma::emit(comma, c);
        c.state.trailing_comma = None;
      }
      print_trailing_trivia(token, c);
    }
    if let Some(suffix) = suffix {
      c.emit(suffix);
    }
  })
}

/// The lines of a verbatim string, without `\r`, joined by literal lines.
fn verbatim_lines<'a>(text: &'a str, c: &mut Context<'a>) {
  c.concat(|c| {
    for (index, line) in text.split('\n').enumerate() {
      if index != 0 {
        c.emit(Doc::LITERAL_LINE);
      }
      match line.strip_suffix('\r') {
        Some(rest) if !rest.contains('\r') => c.text(rest),
        _ if line.contains('\r') => c.text(&line.replace('\r', "")),
        _ => c.text(line),
      }
    }
  })
}
/// The lines of Roslyn's `ValueText` of a multi-line raw string literal: the lines between its quotes, without the
/// whitespace of the last line before them.
pub(crate) fn raw_string_value_lines(text: &str) -> impl Iterator<Item = &str> {
  let end = memchr::memrchr2(b'\r', b'\n', text.as_bytes());
  let (body, last) = match end {
    Some(at) => {
      let crlf = text.as_bytes()[at] == b'\n' && text[..at].ends_with('\r');
      (&text[..at - usize::from(crlf)], &text[at + 1..])
    }
    None => ("", text),
  };
  let indentation = last.len() - last.trim_start_matches(is_raw_whitespace).len();
  split_lines(body).skip(1).map(move |line| line.get(indentation..).unwrap_or_default())
}

/// Roslyn's `SyntaxFacts.IsWhitespace`.
pub(crate) fn is_raw_whitespace(char: char) -> bool {
  matches!(char, ' ' | '\t' | '\u{0B}' | '\u{0C}' | '\u{A0}' | '\u{1A}' | '\u{FEFF}')
    || (char as u32 > 0xff && char.is_whitespace() && !matches!(char, '\u{2028}' | '\u{2029}'))
}

fn has_multi_line_text(token: Token<'_>, kind: SyntaxKind) -> bool {
  is_verbatim(token, kind)
    || matches!(
      kind,
      SyntaxKind::MultiLineRawStringLiteralToken
        | SyntaxKind::InterpolatedMultiLineRawStringStartToken
        | SyntaxKind::InterpolatedRawStringEndToken
    )
}

/// The leading trivia of a token, as `PrintLeadingTrivia` makes it: the docs of the trivia, which may be in an
/// `AlwaysFits`, and for a closing brace, with the lines around them.
#[derive(Clone, Copy)]
pub(crate) struct LeadingTrivia<'a> {
  /// The docs, none of which is `Doc.Null`.
  pub docs: &'a [Doc<'a>],
  pub always_fits: bool,
  /// For a closing brace: the line before it, if there are docs or a line.
  pub close_brace: Option<Doc<'a>>,
}

impl<'a> LeadingTrivia<'a> {
  pub const NULL: LeadingTrivia<'a> =
    LeadingTrivia { docs: &[], always_fits: false, close_brace: None };

  pub fn is_null(&self) -> bool {
    self.docs.is_empty() && self.close_brace.is_none()
  }

  /// Writes it, as one doc.
  pub fn emit(&self, c: &mut Context<'a>) {
    let printed = |c: &mut Context<'a>| {
      if self.docs.is_empty() {
        c.null();
      } else if self.always_fits {
        c.always_fits(|c| emit_list(self.docs, c));
      } else {
        emit_list(self.docs, c);
      }
    };
    match self.close_brace {
      Some(extra_new_lines) => c.concat(|c| {
        c.emit(extra_new_lines);
        c.indent_if(!self.docs.is_empty(), printed);
        c.hard_line();
      }),
      None => printed(c),
    }
  }
}

/// `Doc.Concat` of a list of docs.
pub(crate) fn emit_list<'a>(docs: &[Doc<'a>], c: &mut Context<'a>) {
  c.concat(|c| c.emit_all(docs));
}

pub(crate) fn print_leading_trivia<'a>(token: Token<'a>, c: &mut Context<'a>) -> LeadingTrivia<'a> {
  if token.is_none() || (!c.state.next_trivia_needs_line && !token.has_leading_non_ws()) {
    return LeadingTrivia::NULL;
  }
  print_leading_trivia_with(token, token.leading_trivia(), c)
}

fn print_leading_trivia_with<'a>(
  token: Token<'a>,
  leading_trivia: TriviaList<'a>,
  c: &mut Context<'a>,
) -> LeadingTrivia<'a> {
  let kind = token.kind();
  let is_closing_brace = kind == SyntaxKind::CloseBraceToken
    || (kind == SyntaxKind::CloseBracketToken
      && token.parent().is_some_and(|it| it.kind() == SyntaxKind::CollectionExpression));
  let docs = private_print_leading_trivia(leading_trivia, c, false, is_closing_brace);
  let has_directive = leading_trivia.any_directive();
  let printed =
    LeadingTrivia { docs: docs.into_bump_slice(), always_fits: has_directive, close_brace: None };
  if kind != SyntaxKind::CloseBraceToken {
    return printed;
  }
  let mut extra_new_lines = Doc::Null;
  if has_directive || leading_trivia.any_comment() {
    extra_new_lines = extra_new_lines::print_trivia(token.leading_trivia());
  }
  if !printed.is_null() || !extra_new_lines.is_null() {
    LeadingTrivia { close_brace: Some(extra_new_lines), ..printed }
  } else {
    printed
  }
}

/// `PrintLeadingTrivia` of a list of trivia: docs, none of which is `Doc.Null`.
pub(crate) fn print_leading_trivia_list<'a>(
  leading_trivia: TriviaList<'a>,
  c: &mut Context<'a>,
) -> Docs<'a> {
  private_print_leading_trivia(leading_trivia, c, false, false)
}

pub(crate) fn print_leading_trivia_with_new_lines<'a>(
  leading_trivia: TriviaList<'a>,
  c: &mut Context<'a>,
) -> Docs<'a> {
  private_print_leading_trivia(leading_trivia, c, true, false)
}

/// The docs of trivia: an empty list is `Doc.Null`, and more than one a concat of them.
fn private_print_leading_trivia<'a>(
  leading_trivia: TriviaList<'a>,
  c: &mut Context<'a>,
  include_initial_new_lines: bool,
  skip_last_hardline: bool,
) -> Docs<'a> {
  if leading_trivia.is_empty() {
    return c.vec(0);
  }
  if !include_initial_new_lines
    && !c.state.next_trivia_needs_line
    && is_only_whitespace(leading_trivia)
  {
    return c.vec(0);
  }
  let mut docs = c.vec(8);
  // New lines wait for a comment or a directive: `ExtraNewLines` prints the first ones of a node.
  let mut print_new_lines = include_initial_new_lines;
  let mut x = 0;
  while x < leading_trivia.len() {
    let trivia = leading_trivia.get(x);
    let kind = trivia.kind();
    if print_new_lines && kind == SyntaxKind::EndOfLineTrivia {
      if docs.last() == Some(&Doc::HARD_LINE_FOR_TRIVIA) {
        print_new_lines = false;
      }
      let after_single_line_comment = docs.len() > 1
        && docs[docs.len() - 1] == Doc::HARD_LINE_FOR_TRIVIA
        && matches!(docs[docs.len() - 2], Doc::LeadingComment(_, CommentType::SingleLine));
      if !after_single_line_comment {
        docs.push(Doc::HARD_LINE_FOR_TRIVIA);
      }
    }
    if !matches!(kind, SyntaxKind::EndOfLineTrivia | SyntaxKind::WhitespaceTrivia) {
      print_new_lines = true;
    }

    let previous_whitespace = (x > 0
      && leading_trivia.get(x - 1).kind() == SyntaxKind::WhitespaceTrivia)
      .then(|| leading_trivia.get(x - 1));

    if is_single_line_comment(kind) {
      docs.push(leading_comment(trivia, CommentType::SingleLine, None));
      docs.push(if kind == SyntaxKind::SingleLineDocumentationCommentTrivia {
        Doc::HARD_LINE_FOR_TRIVIA
      } else {
        Doc::Null
      });
    } else if is_multi_line_comment(kind) {
      docs.push(leading_comment(trivia, CommentType::MultiLine, previous_whitespace));
    } else if kind == SyntaxKind::DisabledTextTrivia {
      docs.push(Doc::Trim);
      docs.push(Doc::Text(trivia.text()));
    } else if is_region(kind) {
      let trivia_text = trivia.text();
      docs.push(Doc::HARD_LINE_IF_NO_PREVIOUS_LINE);
      docs.push(Doc::Trim);
      if trivia.structure().is_some_and(|it| !it.is_active()) {
        let text = match previous_whitespace {
          Some(whitespace) => with_whitespace(whitespace, trivia, c),
          None => trivia_text,
        };
        docs.push(Doc::Directive(text));
      } else {
        docs.push(Doc::Region(trivia_text, kind == SyntaxKind::EndRegionDirectiveTrivia));
      }
      docs.push(Doc::HARD_LINE);
    } else if trivia.is_directive() {
      // Two of these, for a line after a directive that follows a trailing comment.
      docs.push(Doc::HARD_LINE_IF_NO_PREVIOUS_LINE_FOR_TRIVIA);
      docs.push(Doc::HARD_LINE_IF_NO_PREVIOUS_LINE_FOR_TRIVIA);
      docs.push(Doc::Trim);
      docs.push(Doc::Directive(trivia.text()));
      docs.push(Doc::HARD_LINE_FOR_TRIVIA);
      // Keeps one line after an `#endif`, if there is at least one.
      if kind == SyntaxKind::EndIfDirectiveTrivia {
        if let Some(line_index) = index_of_next_end_of_line(leading_trivia, x) {
          x = line_index;
          docs.push(Doc::HARD_LINE_FOR_TRIVIA);
        }
        print_new_lines = false;
      }
    }
    x += 1;
  }

  while skip_last_hardline
    && let Some(last) = docs.last()
    && (last.is_hard_line() || last.is_null())
  {
    docs.pop();
  }

  if c.state.next_trivia_needs_line {
    if leading_trivia.any(SyntaxKind::IfDirectiveTrivia) {
      docs.insert(0, Doc::HARD_LINE_FOR_TRIVIA);
    } else {
      let mut index = docs.len() as isize - 1;
      while index >= 0
        && (docs[index as usize].is_hard_line()
          || matches!(docs[index as usize], Doc::LeadingComment(..) | Doc::Null))
      {
        index -= 1;
      }
      // An edge case where the line is already there, as single line comments end with lines.
      let at = (index + 1) as usize;
      if at + 1 >= docs.len() || !(docs[at].is_hard_line() && docs[at + 1].is_hard_line()) {
        docs.insert(at, Doc::HARD_LINE_FOR_TRIVIA);
      }
    }
    c.state.next_trivia_needs_line = false;
  }
  docs
}
fn leading_comment<'a>(
  trivia: Trivia<'a>,
  kind: CommentType,
  previous_whitespace: Option<Trivia<'a>>,
) -> Doc<'a> {
  let comment = trivia.full_text().trim_end_matches(['\n', '\r']);
  let comment = match previous_whitespace {
    Some(whitespace) if kind == CommentType::MultiLine => {
      let text = trivia.tree.text();
      &text[whitespace.span_start()..trivia.span_start() + comment.len()]
    }
    _ => comment,
  };
  Doc::LeadingComment(comment, kind)
}

/// The text of a directive with the whitespace before it.
fn with_whitespace<'a>(whitespace: Trivia<'a>, trivia: Trivia<'a>, c: &Context<'a>) -> &'a str {
  let text = trivia.text();
  let start = trivia.structure().map_or(trivia.span_start(), Node::span_start);
  if whitespace.span_end() == start {
    return &trivia.tree.text()[whitespace.span_start()..start + text.len()];
  }
  let mut joined = bumpalo::collections::String::with_capacity_in(
    whitespace.full_text().len() + text.len(),
    c.bump,
  );
  joined.push_str(whitespace.full_text());
  joined.push_str(text);
  joined.into_bump_str()
}

fn is_only_whitespace(leading_trivia: TriviaList<'_>) -> bool {
  leading_trivia
    .iter()
    .all(|it| matches!(it.kind(), SyntaxKind::WhitespaceTrivia | SyntaxKind::EndOfLineTrivia))
}

fn is_single_line_comment(kind: SyntaxKind) -> bool {
  matches!(
    kind,
    SyntaxKind::SingleLineDocumentationCommentTrivia | SyntaxKind::SingleLineCommentTrivia
  )
}

fn is_multi_line_comment(kind: SyntaxKind) -> bool {
  matches!(
    kind,
    SyntaxKind::MultiLineCommentTrivia | SyntaxKind::MultiLineDocumentationCommentTrivia
  )
}

fn is_region(kind: SyntaxKind) -> bool {
  matches!(kind, SyntaxKind::RegionDirectiveTrivia | SyntaxKind::EndRegionDirectiveTrivia)
}

/// The trailing comments of a token, as one doc.
pub(crate) fn print_trailing_trivia<'a>(token: Token<'a>, c: &mut Context<'a>) {
  if !token.has_trailing_comment() {
    return c.null();
  }
  c.concat(|c| {
    for trivia in token.trailing_trivia().iter() {
      match trivia.kind() {
        SyntaxKind::SingleLineCommentTrivia => {
          c.emit(Doc::TrailingComment(trivia.text(), CommentType::SingleLine));
        }
        SyntaxKind::MultiLineCommentTrivia => {
          c.text(" ");
          c.emit(Doc::TrailingComment(trivia.text(), CommentType::MultiLine));
        }
        _ => {}
      }
    }
  })
}
fn has_trailing_comment(trailing_trivia: TriviaList<'_>) -> bool {
  trailing_trivia.iter().any(|it| {
    matches!(it.kind(), SyntaxKind::SingleLineCommentTrivia | SyntaxKind::MultiLineCommentTrivia)
  })
}

/// `HasComments`: whether the token has trivia other than whitespace and line breaks.
pub(crate) fn has_comments(token: Token<'_>) -> bool {
  let other = |it: Trivia<'_>| {
    !matches!(it.kind(), SyntaxKind::WhitespaceTrivia | SyntaxKind::EndOfLineTrivia)
  };
  token.leading_trivia().iter().any(other) || token.trailing_trivia().iter().any(other)
}

/// `HasLeadingCommentMatching`: whether a single line comment in `leading_trivia` matches `pattern`.
pub(crate) fn has_leading_comment_matching(
  leading_trivia: TriviaList<'_>,
  pattern: fn(&str) -> bool,
) -> bool {
  leading_trivia
    .iter()
    .any(|it| it.kind() == SyntaxKind::SingleLineCommentTrivia && pattern(it.text()))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn splits_lines_as_dotnet_does() {
    let lines: Vec<&str> = split_lines("a\r\nb\rc\n").collect();
    assert_eq!(lines, ["a", "b", "c", ""]);
    assert_eq!(split_lines("").collect::<Vec<_>>(), [""]);
  }

  #[test]
  fn takes_the_value_of_raw_strings() {
    let text = "\"\"\"\n    a\n      b\n\n      \n    \"\"\"";
    let lines: Vec<&str> = raw_string_value_lines(text).collect();
    // Whitespace past the indentation stays, as Roslyn's `ValueText` keeps it.
    assert_eq!(lines, ["a", "  b", "", "  "]);
    let lines: Vec<&str> = raw_string_value_lines("\"\"\"\r\n\tx\r\n\t\"\"\"").collect();
    assert_eq!(lines, ["x"]);
  }
}
