//! Tailwind's CSS parser, which reads the style sheets that define a design system.

use super::ast::{Declaration, Node, Rule, parse_at_rule, rule};

fn text(bytes: &[u8]) -> String {
  String::from_utf8_lossy(bytes).into_owned()
}

/// Where a value of a custom property ends: past its last character that isn't white space.
fn is_space(byte: u8) -> bool {
  matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

/// `parse`
pub(crate) fn parse(input: &str) -> Result<Vec<Node>, String> {
  let owned;
  let input = match input.strip_prefix('\u{feff}') {
    Some(rest) => {
      owned = format!(" {rest}");
      owned.as_bytes()
    }
    None => input.as_bytes(),
  };
  let mut ast: Vec<Node> = Vec::new();
  let mut licenses: Vec<Node> = Vec::new();
  let mut stack: Vec<Option<Rule>> = Vec::new();
  let mut parent: Option<Rule> = None;
  let mut buffer: Vec<u8> = Vec::new();
  let mut closing: Vec<u8> = Vec::new();
  let push = |parent: &mut Option<Rule>, ast: &mut Vec<Node>, node: Node| match parent {
    Some(parent) => parent.nodes.push(node),
    None => ast.push(node),
  };
  let at = |index: usize| input.get(index).copied().unwrap_or(0);
  let mut i = 0;
  while i < input.len() {
    let char = input[i];
    if char == b'\r' && at(i + 1) == b'\n' {
      i += 1;
      continue;
    }
    if char == b'\\' {
      buffer.extend_from_slice(&input[i..(i + 2).min(input.len())]);
      i += 1;
    } else if char == b'/' && at(i + 1) == b'*' {
      let start = i;
      if let Some(end) = (i + 2..input.len()).find(|&j| input[j] == b'*' && at(j + 1) == b'/') {
        i = end + 1;
      }
      let comment = &input[start..(i + 1).min(input.len())];
      if comment.get(2) == Some(&b'!') && comment.len() >= 4 {
        licenses.push(Node::Comment(text(&comment[2..comment.len() - 2])));
      }
    } else if char == b'\'' || char == b'"' {
      let end = parse_string(input, i, char)?;
      buffer.extend_from_slice(&input[i..end + 1]);
      i = end;
    } else if matches!(char, b' ' | b'\n' | b'\t')
      && (matches!(at(i + 1), b' ' | b'\n' | b'\t') || (at(i + 1) == b'\r' && at(i + 2) == b'\n'))
    {
    } else if char == b'\n' {
      if !buffer.is_empty() && !matches!(buffer.last(), Some(b' ' | b'\n' | b'\t')) {
        buffer.push(b' ');
      }
    } else if parent.is_none()
      && buffer.is_empty()
      && ((char == b'-' && at(i + 1) == b'-' && at(i + 2) == b'>')
        || (char == b'<' && at(i + 1) == b'!' && at(i + 2) == b'-' && at(i + 3) == b'-'))
    {
      i += if char == b'-' { 2 } else { 3 };
    } else if char == b'-' && at(i + 1) == b'-' && buffer.is_empty() {
      let mut closing: Vec<u8> = Vec::new();
      let start = i;
      let mut colon = None;
      let mut value_end = 0;
      let mut j = i + 2;
      while j < input.len() {
        let peek = input[j];
        if peek == b'\\' {
          j += 1;
        } else if peek == b'\'' || peek == b'"' {
          j = parse_string(input, j, peek)?;
        } else if peek == b'/' && at(j + 1) == b'*' {
          if let Some(end) = (j + 2..input.len()).find(|&k| input[k] == b'*' && at(k + 1) == b'/') {
            j = end + 1;
          }
          j += 1;
          continue;
        } else if colon.is_none() && peek == b':' {
          colon = Some(j - start);
        } else if peek == b';' && closing.is_empty() {
          buffer.extend_from_slice(&input[start..j]);
          i = j;
          break;
        } else if peek == b'(' {
          closing.push(b')');
        } else if peek == b'[' {
          closing.push(b']');
        } else if peek == b'{' {
          closing.push(b'}');
        } else if peek == b'}' && closing.is_empty() {
          i = j - 1;
          buffer.extend_from_slice(&input[start..j]);
          break;
        } else if matches!(peek, b')' | b']' | b'}') && closing.last() == Some(&peek) {
          closing.pop();
        }
        if !is_space(peek) {
          value_end = j + 1 - start;
        }
        j += 1;
      }
      if buffer.is_empty() {
        buffer.extend_from_slice(&input[start..]);
        i = input.len();
      }
      let buffer_text = text(&buffer);
      let Some(declaration) =
        parse_declaration(&buffer_text, colon.or(Some(usize::MAX)), Some(value_end))
      else {
        return Err("Invalid custom property, expected a value".into());
      };
      push(&mut parent, &mut ast, Node::Declaration(declaration));
      buffer.clear();
    } else if char == b';' && buffer.first() == Some(&b'@') {
      let node = parse_at_rule(&text(&buffer), Vec::new());
      push(&mut parent, &mut ast, Node::Rule(node));
      buffer.clear();
    } else if char == b';' && closing.last() != Some(&b')') {
      let buffer_text = text(&buffer);
      match parse_declaration(&buffer_text, None, None) {
        Some(declaration) => push(&mut parent, &mut ast, Node::Declaration(declaration)),
        None if buffer.is_empty() => {
          i += 1;
          continue;
        }
        None => return Err(format!("Invalid declaration: `{}`", buffer_text.trim())),
      }
      buffer.clear();
    } else if char == b'{' && closing.last() != Some(&b')') {
      closing.push(b'}');
      let node = rule(text(&buffer).trim_matches(super::value::is_js_space), Vec::new());
      stack.push(parent.take());
      parent = Some(node);
      buffer.clear();
    } else if char == b'}' && closing.last() != Some(&b')') {
      if closing.is_empty() {
        return Err("Missing opening {".into());
      }
      closing.pop();
      if !buffer.is_empty() {
        let buffer_text = text(&buffer);
        if buffer.first() == Some(&b'@') {
          push(&mut parent, &mut ast, Node::Rule(parse_at_rule(&buffer_text, Vec::new())));
        } else if let Some(parent) = &mut parent {
          let colon = buffer_text.find(':');
          let Some(declaration) = parse_declaration(&buffer_text, colon.or(Some(usize::MAX)), None)
          else {
            return Err(format!("Invalid declaration: `{}`", buffer_text.trim()));
          };
          parent.nodes.push(Node::Declaration(declaration));
        }
      }
      let grand_parent = stack.pop().flatten();
      let finished = parent.take();
      match (grand_parent, finished) {
        (Some(mut grand_parent), Some(finished)) => {
          grand_parent.nodes.push(Node::Rule(finished));
          parent = Some(grand_parent);
        }
        (None, Some(finished)) => ast.push(Node::Rule(finished)),
        (grand_parent, None) => parent = grand_parent,
      }
      buffer.clear();
    } else if char == b'(' {
      closing.push(b')');
      buffer.push(b'(');
    } else if char == b')' {
      if closing.last() != Some(&b')') {
        return Err("Missing opening (".into());
      }
      closing.pop();
      buffer.push(b')');
    } else if !(buffer.is_empty() && matches!(char, b' ' | b'\n' | b'\t')) {
      buffer.push(char);
    }
    i += 1;
  }
  if buffer.first() == Some(&b'@') {
    ast.push(Node::Rule(parse_at_rule(&text(&buffer), Vec::new())));
  } else if !buffer.is_empty()
    && closing.is_empty()
    && let Some(declaration) = parse_declaration(&text(&buffer), None, None)
  {
    push(&mut parent, &mut ast, Node::Declaration(declaration));
  }
  if !closing.is_empty()
    && let Some(parent) = &parent
  {
    return Err(match &parent.kind {
      super::ast::RuleKind::Style(selector) => format!("Missing closing }} at {selector}"),
      super::ast::RuleKind::At(name, params) => format!("Missing closing }} at {name} {params}"),
    });
  }
  licenses.extend(ast);
  Ok(licenses)
}

/// `parseDeclaration`. A `colon` of `usize::MAX` stands for `indexOf` finding none.
fn parse_declaration(
  buffer: &str,
  colon: Option<usize>,
  value_end: Option<usize>,
) -> Option<Declaration> {
  let colon = match colon {
    Some(usize::MAX) => return None,
    Some(colon) => colon,
    None => buffer.find(':')?,
  };
  let property = buffer[..colon].trim().to_owned();
  let value_end = value_end.unwrap_or(buffer.len()).clamp(colon + 1, buffer.len());
  let value = trim_value(&buffer[colon + 1..value_end]);
  let bang = value.len().saturating_sub("!important".len());
  if value.ends_with("!important") && !is_escaped(value.as_bytes(), bang) {
    let value = trim_value(&value[..bang]);
    return Some(Declaration { property, value: Some(value), important: true });
  }
  Some(Declaration { property, value: Some(trim_value(&buffer[colon + 1..])), important: false })
}

/// `trimValue`: trims white space, but not an escaped one at the end.
fn trim_value(value: &str) -> String {
  let value = value.trim_start_matches(super::value::is_js_space);
  let trimmed = value.trim_end_matches(super::value::is_js_space);
  if trimmed.len() < value.len() && is_escaped(value.as_bytes(), trimmed.len()) {
    let end = trimmed.len() + value[trimmed.len()..].chars().next().map_or(0, char::len_utf8);
    return value[..end].to_owned();
  }
  trimmed.to_owned()
}

/// True if the character at `index` follows an odd number of backslashes.
fn is_escaped(value: &[u8], index: usize) -> bool {
  let backslashes =
    value[..index.min(value.len())].iter().rev().take_while(|it| **it == b'\\').count();
  backslashes % 2 == 1
}

/// `parseString`: the index of the closing quote.
fn parse_string(input: &[u8], start: usize, quote: u8) -> Result<usize, String> {
  let at = |index: usize| input.get(index).copied().unwrap_or(0);
  let mut i = start + 1;
  while i < input.len() {
    let peek = input[i];
    if peek == b'\\' {
      i += 1;
    } else if peek == quote {
      return Ok(i);
    } else if peek == b';' && (at(i + 1) == b'\n' || (at(i + 1) == b'\r' && at(i + 2) == b'\n')) {
      return Err(format!("Unterminated string: {}{}", text(&input[start..i + 1]), quote as char));
    } else if peek == b'\n' || (peek == b'\r' && at(i + 1) == b'\n') {
      return Err(format!("Unterminated string: {}{}", text(&input[start..i]), quote as char));
    }
    i += 1;
  }
  Ok(start)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn declaration(node: &Node) -> (&str, Option<&str>) {
    match node {
      Node::Declaration(it) => (&it.property, it.value.as_deref()),
      _ => panic!("not a declaration: {node:?}"),
    }
  }

  #[test]
  fn reads_a_theme() {
    let ast = parse("@theme default {\n  --color-red: oklch(1 2 3); /* a */\n  --a: 1px\n}\n@utility tab-4 { tab-size: 4; }").unwrap();
    let Node::Rule(theme) = &ast[0] else { panic!() };
    assert_eq!(theme.name(), Some("@theme"));
    assert_eq!(theme.params(), Some("default"));
    assert_eq!(declaration(&theme.nodes[0]), ("--color-red", Some("oklch(1 2 3)")));
    assert_eq!(declaration(&theme.nodes[1]), ("--a", Some("1px")));
    let Node::Rule(utility) = &ast[1] else { panic!() };
    assert_eq!(utility.params(), Some("tab-4"));
    assert_eq!(declaration(&utility.nodes[0]), ("tab-size", Some("4")));
  }

  #[test]
  fn reads_imports_and_important() {
    let ast = parse("@import \"tailwindcss\" prefix(tw);\n.a { color: red !important }").unwrap();
    let Node::Rule(import) = &ast[0] else { panic!() };
    assert_eq!(
      (import.name(), import.params()),
      (Some("@import"), Some("\"tailwindcss\" prefix(tw)"))
    );
    let Node::Rule(rule) = &ast[1] else { panic!() };
    let Node::Declaration(color) = &rule.nodes[0] else { panic!() };
    assert_eq!((color.value.as_deref(), color.important), (Some("red"), true));
  }

  #[test]
  fn rejects_unbalanced_braces() {
    assert!(parse("a { b: c").is_err());
    assert!(parse("}").is_err());
  }
}
