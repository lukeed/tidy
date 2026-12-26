//! `UsingDirectives`: usings, sorted in groups, `System` first.

use super::prelude::*;
use super::syntax_node_extensions::using_name;
use std::cmp::Ordering;

struct UsingData<'a> {
  leading_trivia: Docs<'a>,
  using: Option<UsingDirectiveSyntax<'a>>,
  should_format: bool,
}

pub(crate) fn print_with_sorting<'a>(
  usings: SyntaxList<'a, UsingDirectiveSyntax<'a>>,
  c: &mut Context<'a>,
  print_extra_lines: bool,
) {
  if usings.is_empty() {
    return c.null();
  }
  let mut using_list: std::collections::VecDeque<UsingDirectiveSyntax<'a>> =
    usings.iter().collect();

  let first = usings.get(0);
  let leading_trivia = first.leading_trivia();
  // `initialComments` and `triviaWithinIf` are ranges of the first using's leading trivia.
  let mut initial_comments = (0, 0);
  let mut trivia_within_if = (0, 0);
  let mut found_if_directive = false;
  let mut keep_usings_until_end_if = false;
  for (index, trivia) in leading_trivia.iter().enumerate() {
    let kind = trivia.kind();
    if kind == SyntaxKind::DisabledTextTrivia
      && trivia
        .full_text()
        .trim_start_matches(crate::csharp::doc::is_dotnet_whitespace)
        .starts_with("extern alias")
    {
      initial_comments = (0, leading_trivia.len());
      trivia_within_if = (0, 0);
      keep_usings_until_end_if = true;
      break;
    }
    if matches!(kind, SyntaxKind::DefineDirectiveTrivia | SyntaxKind::UndefDirectiveTrivia) {
      initial_comments = (0, leading_trivia.len());
      trivia_within_if = (0, 0);
      break;
    }
    if kind == SyntaxKind::IfDirectiveTrivia && !found_if_directive {
      found_if_directive = true;
      trivia_within_if = (index, index);
    }
    if found_if_directive {
      trivia_within_if.1 = index + 1;
    } else {
      initial_comments.1 = index + 1;
    }
  }

  if token::has_leading_comment_matching(leading_trivia, csharpier_ignore::is_ignore_start) {
    initial_comments = (0, 0);
  }

  let range = |(start, end): (usize, usize)| TriviaList {
    tree: leading_trivia.tree,
    start: leading_trivia.start + start as u32,
    end: leading_trivia.start + end as u32,
  };
  c.concat(|c| {
    let initial = token::print_leading_trivia_list(range(initial_comments), c);
    token::emit_list(&initial, c);
    if keep_usings_until_end_if {
      while let Some(first_using) = using_list.pop_front() {
        if first_using.0 != first.0 {
          let trivia = token::print_leading_trivia_list(first_using.leading_trivia(), c);
          token::emit_list(&trivia, c);
        }
        using_directive::print(first_using, c, true);
        if first_using.leading_trivia().any(SyntaxKind::EndIfDirectiveTrivia) {
          break;
        }
      }
    }

    let mut is_first = true;
    let mut prev_should_format = true;
    for group in group_usings(using_list.make_contiguous(), range(trivia_within_if), c) {
      for using_data in group {
        if !is_first && (using_data.should_format || prev_should_format) {
          c.hard_line();
        }
        prev_should_format = using_data.should_format;
        if !using_data.leading_trivia.is_empty() && using_data.should_format {
          token::emit_list(&using_data.leading_trivia, c);
        }
        if let Some(using) = using_data.using {
          if using_data.should_format {
            using_directive::print(using, c, print_extra_lines);
          } else {
            let mut code = String::new();
            csharpier_ignore::print_without_formatting(using.0, c, &mut code);
            c.text(&code);
          }
        }
        is_first = false;
      }
    }
  })
}
/// `GroupUsings`: global `System` usings, global usings, global aliases, `System` usings, `alias::` usings, other
/// usings, static `System` usings, static usings, aliases, then those in `#if`s or ignored, as they are.
fn group_usings<'a>(
  usings: &[UsingDirectiveSyntax<'a>],
  trivia_on_first_using: TriviaList<'a>,
  c: &mut Context<'a>,
) -> [Vec<UsingData<'a>>; 10] {
  let mut groups: [Vec<UsingData<'a>>; 10] = Default::default();
  const GLOBAL_SYSTEM: usize = 0;
  const GLOBAL: usize = 1;
  const GLOBAL_ALIAS: usize = 2;
  const SYSTEM: usize = 3;
  const ALIAS_NAME: usize = 4;
  const REGULAR: usize = 5;
  const STATIC_SYSTEM: usize = 6;
  const STATIC: usize = 7;
  const ALIAS: usize = 8;
  const DIRECTIVE: usize = 9;
  let mut if_count = 0i32;
  let mut is_first = true;
  let mut should_format = true;

  let mut print_leading_trivia = |value: UsingDirectiveSyntax<'a>, c: &mut Context<'a>| {
    let result = if is_first {
      token::print_leading_trivia_list(trivia_on_first_using, c)
    } else {
      token::print_leading_trivia_list(value.leading_trivia(), c)
    };
    is_first = false;
    result
  };

  for &using_directive in usings {
    let mut open_if_or_ignore = if_count > 0;
    let leading_trivia = using_directive.leading_trivia();
    if token::has_leading_comment_matching(leading_trivia, csharpier_ignore::is_ignore_end) {
      open_if_or_ignore = true;
      should_format = true;
    } else if token::has_leading_comment_matching(leading_trivia, csharpier_ignore::is_ignore_start)
    {
      should_format = false;
    }

    for directive in leading_trivia.iter().filter(|it| it.is_directive()) {
      match directive.kind() {
        SyntaxKind::IfDirectiveTrivia => if_count += 1,
        SyntaxKind::EndIfDirectiveTrivia => if_count -= 1,
        _ => {}
      }
    }

    if if_count > 0 {
      let leading_trivia = print_leading_trivia(using_directive, c);
      groups[DIRECTIVE].push(UsingData {
        using: Some(using_directive),
        leading_trivia,
        should_format,
      });
      continue;
    }
    if open_if_or_ignore {
      let leading_trivia = print_leading_trivia(using_directive, c);
      groups[DIRECTIVE].push(UsingData { using: None, leading_trivia, should_format });
    }
    let using_data = UsingData {
      using: Some(using_directive),
      leading_trivia: if !open_if_or_ignore {
        print_leading_trivia(using_directive, c)
      } else {
        c.vec(0)
      },
      should_format,
    };
    let name = using_name(using_directive);
    let is_system = name.is_some_and(is_system_name);
    let group = if !should_format {
      DIRECTIVE
    } else if !using_directive.global_keyword().is_none() {
      if using_directive.alias().is_some() {
        GLOBAL_ALIAS
      } else if is_system {
        GLOBAL_SYSTEM
      } else {
        GLOBAL
      }
    } else if !using_directive.static_keyword().is_none() {
      if is_system { STATIC_SYSTEM } else { STATIC }
    } else if using_directive.alias().is_some() {
      ALIAS
    } else if name.is_some_and(|it| it.kind() == SyntaxKind::AliasQualifiedName) {
      ALIAS_NAME
    } else if is_system {
      SYSTEM
    } else {
      REGULAR
    };
    groups[group].push(using_data);
  }

  for group in &mut groups[..DIRECTIVE] {
    // `OrderBy` is stable.
    group.sort_by(|x, y| compare(x.using, y.using));
  }
  groups
}

fn is_system_name(mut value: Node<'_>) -> bool {
  while value.kind() == SyntaxKind::QualifiedName {
    value = QualifiedNameSyntax(value).left();
  }
  value.kind() == SyntaxKind::IdentifierName
    && IdentifierNameSyntax(value).identifier().text() == "System"
}

/// `DefaultOrder.Compare`.
fn compare(x: Option<UsingDirectiveSyntax<'_>>, y: Option<UsingDirectiveSyntax<'_>>) -> Ordering {
  let x_name = x.and_then(using_name);
  let y_name = y.and_then(using_name);
  if x_name.is_none() && y_name.is_some() {
    return Ordering::Less;
  }
  if y_name.is_none() && x_name.is_some() {
    return Ordering::Greater;
  }
  if let (Some(x_alias), Some(y_alias)) = (x.and_then(|it| it.alias()), y.and_then(|it| it.alias()))
  {
    return compare_ignore_case(dotnet_trim(x_alias.full_text()), dotnet_trim(y_alias.full_text()));
  }
  match (x_name, y_name) {
    (Some(x), Some(y)) => {
      compare_ignore_case(dotnet_trim(x.full_text()), dotnet_trim(y.full_text()))
    }
    _ => Ordering::Equal,
  }
}

/// `string.Compare(a, b, StringComparison.InvariantCultureIgnoreCase)`: ICU's root collation, ignoring case, for
/// the characters of names. Punctuation sorts before digits, and digits before letters.
pub(crate) fn compare_ignore_case(a: &str, b: &str) -> Ordering {
  if !a.is_ascii() || !b.is_ascii() {
    use icu_collator::{
      CollatorBorrowed,
      options::{CollatorOptions, Strength},
    };
    static ROOT: CollatorBorrowed<'static> = {
      let mut options = CollatorOptions::default();
      options.strength = Some(Strength::Secondary);
      CollatorBorrowed::new_root(options)
    };
    return ROOT.compare(&dotnet_weights(a), &dotnet_weights(b));
  }
  let weight = |b: u8| WEIGHTS[b as usize];
  a.bytes().map(weight).cmp(b.bytes().map(weight))
}

/// At secondary strength ICU folds width and kana too. .NET tailors these to
/// sort just after the base letter, even after a longer name starting with it.
/// U+FFFF has the highest primary weight and cannot occur in an identifier.
fn dotnet_weights(name: &str) -> std::borrow::Cow<'_, str> {
  let special =
    |c| matches!(c, 'ァ'..='ヶ' | 'ヽ' | 'ヾ' | '！'..='～' | 'ｦ'..='ｯ' | 'ｱ'..='ﾝ' | 'ﾠ'..='ￜ');
  let Some(at) = name.find(special) else { return name.into() };
  let mut text = String::with_capacity(name.len() + 4);
  text.push_str(&name[..at]);
  for c in name[at..].chars() {
    text.push(c);
    if special(c) {
      text.push('\u{ffff}');
      if matches!(c, 'ｦ'..='ｯ' | 'ｱ'..='ﾝ') {
        text.push('\u{ffff}');
      }
    }
  }
  text.into()
}

/// ASCII names need only the primary weights.
static WEIGHTS: [u16; 128] = {
  const ORDER: &[u8] =
    b"\t\n\x0B\x0C\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$0123456789abcdefghijklmnopqrstuvwxyz";
  let mut weights = [0; 128];
  let mut i = 0;
  while i < weights.len() {
    weights[i] = (ORDER.len() + i) as u16;
    i += 1;
  }
  i = 0;
  while i < ORDER.len() {
    weights[ORDER[i] as usize] = i as u16;
    weights[ORDER[i].to_ascii_uppercase() as usize] = i as u16;
    i += 1;
  }
  weights
};

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn sorts_mixed_names_stably() {
    let input =
      "using Ｚ;\nusing Zoo;\nusing Écho;\nusing E\u{301}cho;\nusing apple;\nusing Ångström;\n";
    let expected =
      "using Ångström;\nusing apple;\nusing Écho;\nusing E\u{301}cho;\nusing Zoo;\nusing Ｚ;\n";
    let options = crate::csharp::Options::default();
    assert_eq!(crate::csharp::format(input, &options).unwrap(), expected);
    assert_eq!(crate::csharp::format(expected, &options).unwrap(), expected);
  }

  #[test]
  fn collates_as_icu_ignoring_case() {
    assert_eq!(compare_ignore_case("Ångström", "Apple"), Ordering::Less);
    assert_eq!(compare_ignore_case("Écho", "e\u{301}cho"), Ordering::Equal);
    assert_eq!(compare_ignore_case("Straße", "Strasse"), Ordering::Greater);
    assert_eq!(compare_ignore_case("Zoo", "Ｚ"), Ordering::Less);
    assert_eq!(compare_ignore_case("ひ", "ヒ"), Ordering::Less);
    assert_eq!(compare_ignore_case("ヒ", "ﾋ"), Ordering::Less);
    assert_eq!(compare_ignore_case("a", "B"), Ordering::Less);
    assert_eq!(compare_ignore_case("abc", "ABC"), Ordering::Equal);
    assert_eq!(compare_ignore_case("_Foo", "Aaa"), Ordering::Less);
    assert_eq!(compare_ignore_case("A_B", "A1"), Ordering::Less);
    assert_eq!(compare_ignore_case("A9", "Aa"), Ordering::Less);
    assert_eq!(compare_ignore_case("System", "System.Linq"), Ordering::Less);
    assert_eq!(compare_ignore_case("System.Zeta", "SystemA"), Ordering::Less);
    assert_eq!(compare_ignore_case("Foo =", "Foo1 ="), Ordering::Less);
    assert_eq!(compare_ignore_case("Z\u{7f}", "z\u{80}"), Ordering::Equal);
    assert_eq!(compare_ignore_case("A\u{ffff}", "a\u{10000}"), Ordering::Greater);
  }
}
