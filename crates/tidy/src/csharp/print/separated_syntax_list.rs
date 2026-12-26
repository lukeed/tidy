//! `SeparatedSyntaxList`: lists with separators, such as arguments, with what follows each separator.

use super::prelude::*;
use super::syntax_node_extensions::first_comment;

pub(crate) fn print<'a, T: Typed<'a> + Into<Node<'a>> + 'a>(
  list: SeparatedList<'a, T>,
  print_func: impl FnMut(T, &mut Context<'a>),
  after_separator: Doc<'a>,
  c: &mut Context<'a>,
) {
  print_impl(list, print_func, after_separator, c, 0, None)
}

/// `Print` with a `startingIndex`.
pub(crate) fn print_from<'a, T: Typed<'a> + Into<Node<'a>> + 'a>(
  list: SeparatedList<'a, T>,
  print_func: impl FnMut(T, &mut Context<'a>),
  after_separator: Doc<'a>,
  c: &mut Context<'a>,
  starting_index: usize,
) {
  print_impl(list, print_func, after_separator, c, starting_index, None)
}

/// `PrintWithTrailingComma`: without a closing token, it adds no trailing comma where there is none.
pub(crate) fn print_with_trailing_comma<'a, T: Typed<'a> + Into<Node<'a>> + 'a>(
  list: SeparatedList<'a, T>,
  print_func: impl FnMut(T, &mut Context<'a>),
  after_separator: Doc<'a>,
  c: &mut Context<'a>,
  closing_token: Option<Token<'a>>,
) {
  print_impl(list, print_func, after_separator, c, 0, closing_token)
}

fn print_impl<'a, T: Typed<'a> + Into<Node<'a>> + 'a>(
  list: SeparatedList<'a, T>,
  mut print_func: impl FnMut(T, &mut Context<'a>),
  after_separator: Doc<'a>,
  c: &mut Context<'a>,
  starting_index: usize,
  closing_token: Option<Token<'a>>,
) {
  c.concat(|c| {
    let count = list.len();
    let separator_count = list.separator_count();
    if has_directive_between_items(list, starting_index) {
      c.break_parent();
    }
    // Ordinary lists need neither range-ignore handling nor trailing-comma decisions.
    if !c.ignores && closing_token.is_none() && separator_count < count {
      for (x, member) in list.iter().enumerate().skip(starting_index) {
        if x > starting_index {
          token::print(list.separator(x - 1), c);
          c.emit(after_separator);
        }
        print_func(member, c);
      }
      return;
    }
    let mut unformatted_code: Option<String> = None;
    let mut print_unformatted = false;
    for x in starting_index..count {
      let member = list.get(x);
      let member_node: Node<'a> = member.into();
      let leading_trivia = member_node.leading_trivia();
      if c.ignores
        && token::has_leading_comment_matching(leading_trivia, csharpier_ignore::is_ignore_end)
      {
        c.text(dotnet_trim(unformatted_code.as_deref().unwrap_or_default()));
        if let Some(code) = &mut unformatted_code {
          code.clear();
        }
        print_unformatted = false;
      } else if c.ignores
        && token::has_leading_comment_matching(leading_trivia, csharpier_ignore::is_ignore_start)
      {
        if !print_unformatted && x > 0 {
          c.hard_line();
        }
        print_unformatted = true;
      }

      if print_unformatted {
        let code = unformatted_code.get_or_insert_with(String::new);
        csharpier_ignore::print_without_formatting(member_node, c, code);
        if x < separator_count {
          code.push_str(dotnet_trim(list.separator(x).full_text()));
          code.push_str(c.line_ending);
        }
        continue;
      }

      let last_has_no_separator = x >= separator_count;
      let mut first_trailing_comment = None;
      // A trailing comma goes before a trailing comment: the token's printer puts it there.
      if last_has_no_separator && let Some(closing_token) = closing_token {
        first_trailing_comment = first_comment(member_node.trailing_trivia());
        if let Some(comment) = first_trailing_comment {
          let comma = trailing_comma::print(closing_token, true, c);
          c.state.trailing_comma = Some((comment, comma));
        }
      }

      print_func(member, c);

      if last_has_no_separator {
        if let Some(closing_token) = closing_token
          && first_trailing_comment.is_none()
        {
          let comma = trailing_comma::print(closing_token, false, c);
          trailing_comma::emit(comma, c);
        }
        continue;
      }

      if x == count - 1 {
        let trailing_separator = list.separator(x);
        // With a trailing comment, or a directive before the closing token, the comma stays as it is.
        if trailing_separator.trailing_trivia().any_comment()
          || closing_token.is_some_and(|it| it.leading_trivia().any_directive())
        {
          token::print(trailing_separator, c);
        } else if let Some(closing_token) = closing_token {
          let comma = trailing_comma::print(closing_token, false, c);
          trailing_comma::emit(comma, c);
        } else {
          c.if_break(GroupId::NONE, |c| token::print(trailing_separator, c), Context::null);
        }
      } else {
        token::print(list.separator(x), c);
        c.emit(after_separator);
      }
    }
    if let Some(code) = unformatted_code
      && !code.is_empty()
    {
      c.text(dotnet_trim(&code));
    }
  })
}

/// `HasDirectiveBetweenItems`: a directive before an item, a separator, or the token that closes the list, from
/// `starting_index` on. Base lists don't count.
fn has_directive_between_items<'a, T: Typed<'a> + Into<Node<'a>> + 'a>(
  list: SeparatedList<'a, T>,
  starting_index: usize,
) -> bool {
  let count = list.len();
  if count == 0 {
    return false;
  }
  let first: Node<'a> = list.get(0).into();
  if !first.tree.has_directives
    || first.parent().is_some_and(|it| it.kind() == SyntaxKind::BaseList)
  {
    return false;
  }
  if (starting_index..count).any(|x| list.get(x).into().leading_trivia().any_directive()) {
    return true;
  }
  let separator_count = list.separator_count();
  if (starting_index..separator_count).any(|x| list.separator(x).leading_trivia().any_directive()) {
    return true;
  }
  let last_token = if separator_count == count {
    list.separator(separator_count - 1)
  } else {
    list.get(count - 1).into().last_token()
  };
  let closing_token = last_token.next_token();
  matches!(
    closing_token.kind(),
    SyntaxKind::CloseParenToken
      | SyntaxKind::CloseBracketToken
      | SyntaxKind::CloseBraceToken
      | SyntaxKind::GreaterThanToken
  ) && closing_token.leading_trivia().any_directive()
}
