//! CSharpier's preprocessor symbol sets (`PreprocessorSymbols` and `BooleanExpressionParser`): the sets of symbols
//! that turn on each branch of the `#if` directives of a text, so that the code in each branch is formatted too.

use super::syntax::{SyntaxKind, Tree};
use crate::Error;

/// The sets of symbols to parse the text of `tree` with, after it has been formatted without any: CSharpier's
/// `PreprocessorSymbols.GetSets`.
pub(crate) fn sets(tree: &Tree) -> Result<Vec<Vec<String>>, Error> {
  let mut walker = Walker { sets: Vec::new(), contexts: vec![Vec::new(), Vec::new()] };
  // Directive trivia are already in source order. A token walk visits every method body too.
  for trivia in &tree.trivia {
    if trivia.structure == super::syntax::NONE {
      continue;
    }
    let structure = tree.node(trivia.structure);
    match trivia.kind {
      SyntaxKind::IfDirectiveTrivia => {
        walker.contexts.push(Vec::new());
        walker.parse(condition(structure));
      }
      SyntaxKind::ElifDirectiveTrivia => walker.parse(condition(structure)),
      SyntaxKind::ElseDirectiveTrivia => walker.visit_else()?,
      SyntaxKind::EndIfDirectiveTrivia => walker.visit_end_if()?,
      _ => {}
    }
  }
  Ok(walker.sets)
}

/// The text of the condition of an `#if` or `#elif`, with its trivia: `Condition.ToFullString()`.
fn condition(directive: super::syntax::Node<'_>) -> String {
  directive.node_at(2).map(|it| it.full_text().to_owned()).unwrap_or_default()
}

struct Walker {
  sets: Vec<Vec<String>>,
  /// The boolean expressions of each `#if` that is open, innermost last, under a context for the root and one for
  /// its parent, as in CSharpier.
  contexts: Vec<Vec<Expression>>,
}

impl Walker {
  fn current(&mut self) -> &mut Vec<Expression> {
    self.contexts.last_mut().unwrap()
  }

  fn parse(&mut self, mut expression: String) {
    if let Some(at) = expression.find('/')
      && at > 0
    {
      expression.truncate(at);
    }
    let parsed = Expression::parse(&expression);
    self.current().push(parsed);
  }

  fn visit_else(&mut self) -> Result<(), Error> {
    let mut all: Vec<String> = Vec::new();
    for expression in self.current().iter() {
      for name in &expression.parameters {
        if !all.contains(name) {
          all.push(name.clone());
        }
      }
    }
    let current = self.current();
    if let Some(parameters) = search(&all, current, false)? {
      // An else contributes the conjunction of the symbols it needs, in assignment order.
      current.push(Expression { parameters, postfix: Vec::new(), all: true });
    }
    Ok(())
  }

  fn visit_end_if(&mut self) -> Result<(), Error> {
    let parent = &self.contexts[self.contexts.len() - 2];
    let parent_symbols = parent.last().map(symbols).transpose()?.unwrap_or_default();
    let current = self.contexts.pop().unwrap();
    for expression in &current {
      let mut set = symbols(expression)?;
      for symbol in &parent_symbols {
        if !set.contains(symbol) {
          set.push(symbol.clone());
        }
      }
      if set.is_empty() {
        continue;
      }
      if !self.sets.contains(&set) {
        self.sets.push(set);
      }
    }
    if self.contexts.len() < 2 {
      // CSharpier's root context has a parent with no expressions; an `#endif` without an `#if` leaves it there.
      self.contexts.insert(0, Vec::new());
    }
    Ok(())
  }
}

fn symbols(expression: &Expression) -> Result<Vec<String>, Error> {
  let mut names = if expression.all || matches!(expression.postfix.as_slice(), [Item::Variable(_)])
  {
    expression.parameters.clone()
  } else {
    search(&expression.parameters, std::slice::from_ref(expression), true)?.unwrap_or_default()
  };
  names.sort();
  Ok(names)
}

/// CSharpier varies the first symbol fastest. Assign from the end, false before true, and skip
/// whole subtrees as soon as a condition is decided. Never materialize the truth table.
fn search(
  names: &[String],
  expressions: &[Expression],
  want: bool,
) -> Result<Option<Vec<String>>, Error> {
  let mut values = vec![None; names.len()];
  let mut next = names.len();
  let indices: rustc_hash::FxHashMap<_, _> =
    names.iter().enumerate().map(|(i, name)| (name.as_str(), i)).collect();
  let mut stack = Vec::new();
  // Even with pruning, arbitrary boolean expressions can take exponential time.
  for _ in 0..65_536 {
    let mut decided = true;
    let matches = expressions.iter().all(|expression| {
      match expression.evaluate(&indices, &values, &mut stack) {
        Some(value) => value == want,
        None => {
          decided = false;
          true
        }
      }
    });
    if matches {
      if decided {
        return Ok(Some(
          names
            .iter()
            .zip(&values)
            .rev()
            .filter(|(_, v)| **v == Some(true))
            .map(|(name, _)| name.clone())
            .collect(),
        ));
      }
      next -= 1;
      values[next] = Some(false);
    } else {
      while values.get(next) == Some(&Some(true)) {
        values[next] = None;
        next += 1;
      }
      let Some(value) = values.get_mut(next) else { return Ok(None) };
      *value = Some(true);
    }
  }
  Err(Error::Syntax { at: 0, message: "C# preprocessor condition too complex to format".into() })
}

#[derive(Clone, Debug)]
enum Item {
  Variable(String),
  True,
  False,
  And,
  Or,
  Not,
  Equals,
  NotEquals,
  LeftParen,
  RightParen,
}

/// `BooleanExpression`: its symbols in the order they first appear, and the expression in postfix.
#[derive(Clone, Debug)]
struct Expression {
  parameters: Vec<String>,
  postfix: Vec<Item>,
  /// Made by an `#else`: true if all its symbols are.
  all: bool,
}

impl Expression {
  /// `BooleanExpressionParser.Parse`: every operator has the same precedence, as in CSharpier.
  fn parse(input: &str) -> Expression {
    let is_value = |char: char| char.is_alphanumeric() || char == '_';
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut x = 0;
    while x < chars.len() {
      let char = chars[x];
      if super::doc::is_dotnet_whitespace(char) {
        x += 1;
        continue;
      }
      if is_value(char) {
        let start = x;
        while x < chars.len() && is_value(chars[x]) {
          x += 1;
        }
        let value: String = chars[start..x].iter().collect();
        tokens.push(match value.as_str() {
          "true" => Item::True,
          "false" => Item::False,
          _ => Item::Variable(value),
        });
        continue;
      }
      match char {
        '(' => tokens.push(Item::LeftParen),
        ')' => tokens.push(Item::RightParen),
        '&' => {
          x += 1;
          tokens.push(Item::And);
        }
        '|' => {
          x += 1;
          tokens.push(Item::Or);
        }
        '=' => {
          x += 1;
          tokens.push(Item::Equals);
        }
        '!' if chars.get(x + 1) == Some(&'=') => {
          x += 1;
          tokens.push(Item::NotEquals);
        }
        '!' => tokens.push(Item::Not),
        _ => {}
      }
      x += 1;
    }

    let mut postfix = Vec::new();
    let mut operators: Vec<Item> = Vec::new();
    for token in tokens {
      match token {
        Item::Variable(_) | Item::True | Item::False => postfix.push(token),
        Item::And | Item::Or | Item::Equals | Item::NotEquals => {
          while operators.last().is_some_and(|it| !matches!(it, Item::LeftParen)) {
            postfix.push(operators.pop().unwrap());
          }
          operators.push(token);
        }
        Item::Not | Item::LeftParen => operators.push(token),
        Item::RightParen => {
          while operators.last().is_some_and(|it| !matches!(it, Item::LeftParen)) {
            postfix.push(operators.pop().unwrap());
          }
          operators.pop();
        }
      }
    }
    while let Some(operator) = operators.pop() {
      postfix.push(operator);
    }

    let mut parameters: Vec<String> = Vec::new();
    for item in &postfix {
      if let Item::Variable(name) = item
        && !parameters.contains(name)
      {
        parameters.push(name.clone());
      }
    }
    Expression { parameters, postfix, all: false }
  }

  fn evaluate(
    &self,
    indices: &rustc_hash::FxHashMap<&str, usize>,
    values: &[Option<bool>],
    stack: &mut Vec<Option<bool>>,
  ) -> Option<bool> {
    stack.clear();
    for item in &self.postfix {
      let result = match item {
        Item::Variable(name) => values[indices[name.as_str()]],
        Item::True => Some(true),
        Item::False => Some(false),
        Item::Not => stack.pop().unwrap_or(Some(false)).map(|v| !v),
        Item::And | Item::Or | Item::Equals | Item::NotEquals => {
          let right = stack.pop().unwrap_or(Some(false));
          let left = stack.pop().unwrap_or(Some(false));
          match item {
            Item::And if left == Some(false) || right == Some(false) => Some(false),
            Item::Or if left == Some(true) || right == Some(true) => Some(true),
            Item::And | Item::Or => left.and(right),
            Item::Equals => left.zip(right).map(|(a, b)| a == b),
            _ => left.zip(right).map(|(a, b)| a != b),
          }
        }
        Item::LeftParen | Item::RightParen => continue,
      };
      stack.push(result);
    }
    stack.pop().unwrap_or(Some(false))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn first_true(input: &str) -> Vec<String> {
    symbols(&Expression::parse(input)).unwrap()
  }

  #[test]
  fn stops_an_exhaustive_search() {
    let names: Vec<_> = (0..16).map(|i| format!("A{i}")).collect();
    let terms = names.iter().map(|name| format!("({name} != {name})")).collect::<Vec<_>>();
    assert!(symbols(&Expression::parse(&terms.join(" || "))).is_err());
  }

  #[test]
  fn finds_the_symbols_that_make_a_condition_true() {
    assert_eq!(first_true("DEBUG"), ["DEBUG"]);
    assert_eq!(first_true("!DEBUG"), Vec::<String>::new());
    assert_eq!(first_true("A && B"), ["A", "B"]);
    assert_eq!(first_true("A || B"), ["A"]);
    assert_eq!(first_true("(A || B) && !C"), ["A"]);
    assert_eq!(first_true("A == false"), Vec::<String>::new());
  }
}
