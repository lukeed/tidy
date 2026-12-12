//! `Modifiers`: `public static` and the like, sorted in the order of IDE0036.

use super::prelude::*;

/// `DefaultOrder.GetIndex`: the order of IDE0036.
pub(crate) fn get_index(token: Token<'_>) -> u32 {
  match token.kind() {
    SyntaxKind::PublicKeyword => 0,
    SyntaxKind::PrivateKeyword => 1,
    SyntaxKind::ProtectedKeyword => 2,
    SyntaxKind::InternalKeyword => 3,
    SyntaxKind::FileKeyword => 4,
    SyntaxKind::StaticKeyword => 5,
    SyntaxKind::ExternKeyword => 6,
    SyntaxKind::NewKeyword => 7,
    SyntaxKind::VirtualKeyword => 8,
    SyntaxKind::ClosedKeyword => 9,
    SyntaxKind::AbstractKeyword => 10,
    SyntaxKind::SealedKeyword => 11,
    SyntaxKind::OverrideKeyword => 12,
    SyntaxKind::ReadOnlyKeyword => 13,
    SyntaxKind::UnsafeKeyword => 14,
    SyntaxKind::RequiredKeyword => 15,
    SyntaxKind::VolatileKeyword => 16,
    SyntaxKind::AsyncKeyword => 17,
    _ => u32::MAX,
  }
}

pub(crate) fn print<'a>(modifiers: TokenList<'a>, c: &mut Context<'a>) {
  if modifiers.is_empty() {
    return c.null();
  }
  c.group(|c| {
    c.concat(|c| {
      for (index, modifier) in modifiers.iter().enumerate() {
        if index != 0 {
          c.text(" ");
        }
        token::print(modifier, c);
      }
    });
    c.text(" ");
  })
}

pub(crate) fn print_sorted<'a>(modifiers: TokenList<'a>, c: &mut Context<'a>) {
  if modifiers.is_empty() {
    return c.null();
  }
  let Some(sorted) = try_get_sorted_modifiers(modifiers) else { return print(modifiers, c) };
  c.group(|c| {
    c.concat(|c| {
      for (index, (modifier, leading_trivia)) in sorted.into_iter().enumerate() {
        if index != 0 {
          c.text(" ");
        }
        token::print_with_leading_trivia(modifier, leading_trivia, c);
      }
    });
    c.text(" ");
  })
}

/// The modifiers in order, each with its leading trivia, or `None` to print them as they are. The trivia of the
/// first modifier stays first.
fn try_get_sorted_modifiers(
  modifiers: TokenList<'_>,
) -> Option<SmallVec<[(Token<'_>, TriviaList<'_>); 8]>> {
  if modifiers.len() <= 1 || !can_reorder_modifiers(modifiers) || is_sorted(modifiers) {
    return None;
  }
  let mut sorted: SmallVec<[Token<'_>; 8]> = modifiers.iter().collect();
  let leading_token = sorted[0];
  dotnet_sort(&mut sorted, |a, b| get_index(a).cmp(&get_index(b)));
  if sorted.iter().copied().eq(modifiers.iter()) {
    return None;
  }
  let leading_trivia = leading_token.leading_trivia();
  let empty = TriviaList { tree: leading_trivia.tree, start: 0, end: 0 };
  let mut result: SmallVec<[(Token<'_>, TriviaList<'_>); 8]> =
    sorted.iter().map(|it| (*it, it.leading_trivia())).collect();
  let leading_token_index = sorted.iter().position(|it| *it == leading_token).unwrap_or(0);
  result[leading_token_index].1 = empty;
  result[0].1 = leading_trivia;
  Some(result)
}

/// Reordering modifiers in `#if`s can break the code.
fn can_reorder_modifiers(modifiers: TokenList<'_>) -> bool {
  if modifiers.get(0).leading_trivia().any_directive() {
    return false;
  }
  modifiers.iter().skip(1).all(|it| {
    let trivia = it.leading_trivia();
    !trivia.any_comment() && !trivia.any_directive()
  })
}

fn is_sorted(modifiers: TokenList<'_>) -> bool {
  modifiers.iter().map(get_index).is_sorted()
}

/// .NET's `Array.Sort` for up to 16 items, which is not stable: `SwapIfGreater` for two or three, an insertion sort
/// for more.
pub(crate) fn dotnet_sort<T: Copy>(keys: &mut [T], compare: impl Fn(T, T) -> std::cmp::Ordering) {
  let swap_if_greater = |keys: &mut [T], i: usize, j: usize| {
    if compare(keys[i], keys[j]).is_gt() {
      keys.swap(i, j);
    }
  };
  match keys.len() {
    0 | 1 => {}
    2 => swap_if_greater(keys, 0, 1),
    3 => {
      swap_if_greater(keys, 0, 1);
      swap_if_greater(keys, 0, 2);
      swap_if_greater(keys, 1, 2);
    }
    _ => {
      for i in 0..keys.len() - 1 {
        let t = keys[i + 1];
        let mut j = i as isize;
        while j >= 0 && compare(t, keys[j as usize]).is_lt() {
          keys[(j + 1) as usize] = keys[j as usize];
          j -= 1;
        }
        keys[(j + 1) as usize] = t;
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn sorts_as_dotnet_does() {
    // Three items swap the way .NET's introsort does, which is not stable.
    let mut keys = [(1, 'a'), (1, 'b'), (0, 'c')];
    dotnet_sort(&mut keys, |a, b| a.0.cmp(&b.0));
    assert_eq!(keys, [(0, 'c'), (1, 'b'), (1, 'a')]);
    let mut keys = [(2, 'a'), (1, 'b'), (1, 'c'), (0, 'd')];
    dotnet_sort(&mut keys, |a, b| a.0.cmp(&b.0));
    assert_eq!(keys, [(0, 'd'), (1, 'b'), (1, 'c'), (2, 'a')]);
  }
}
