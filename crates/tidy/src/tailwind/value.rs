//! Tailwind's value parser and the helpers that read arbitrary values: `segment`, `isValidArbitrary`,
//! `decodeArbitraryValue` and `addWhitespaceAroundMathOperators`.

/// A node of a CSS value, as `ValueParser.parse` returns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
  Word(String),
  /// The name, which can be empty, and the arguments.
  Function(String, Vec<Node>),
  Separator(String),
}

impl Node {
  pub(crate) fn value(&self) -> &str {
    match self {
      Node::Word(value) | Node::Function(value, _) | Node::Separator(value) => value,
    }
  }
}

/// What JavaScript's `\\s` and `trim()` count as white space.
pub(crate) fn is_js_space(char: char) -> bool {
  matches!(
    char,
    '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
      ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
  )
}

fn text(bytes: Vec<u8>) -> String {
  String::from_utf8(bytes)
    .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

/// Splits `input` at each `separator` outside of brackets and quotes.
pub(crate) fn segment(input: &str, separator: u8) -> Vec<&str> {
  let bytes = input.as_bytes();
  let mut stack = Vec::new();
  let mut parts = Vec::new();
  let mut last = 0;
  let mut at = 0;
  while at < bytes.len() {
    let byte = bytes[at];
    if stack.is_empty() && byte == separator {
      parts.push(&input[last..at]);
      last = at + 1;
      at += 1;
      continue;
    }
    match byte {
      b'\\' => at += 1,
      b'\'' | b'"' => {
        at += 1;
        while at < bytes.len() {
          match bytes[at] {
            b'\\' => at += 1,
            it if it == byte => break,
            _ => {}
          }
          at += 1;
        }
      }
      b'(' => stack.push(b')'),
      b'[' => stack.push(b']'),
      b'{' => stack.push(b'}'),
      b')' | b']' | b'}' => {
        if stack.last() == Some(&byte) {
          stack.pop();
        }
      }
      _ => {}
    }
    at += 1;
  }
  parts.push(input.get(last..).unwrap_or_default());
  parts
}

/// True if `input` has balanced brackets, and no `;` outside of them.
pub(crate) fn is_valid_arbitrary(input: &str) -> bool {
  let bytes = input.as_bytes();
  let mut stack = Vec::new();
  let mut at = 0;
  while at < bytes.len() {
    let byte = bytes[at];
    match byte {
      b'\\' => at += 1,
      b'\'' | b'"' => {
        at += 1;
        while at < bytes.len() {
          match bytes[at] {
            b'\\' => at += 1,
            it if it == byte => break,
            _ => {}
          }
          at += 1;
        }
      }
      b'(' => stack.push(b')'),
      b'[' => stack.push(b']'),
      b')' | b']' | b'}' => {
        if stack.is_empty() {
          return false;
        }
        if stack.last() == Some(&byte) {
          stack.pop();
        } else if byte != b'}' {
          return false;
        }
      }
      b';' if stack.is_empty() => return false,
      _ => {}
    }
    at += 1;
  }
  stack.is_empty()
}

fn is_separator(byte: u8) -> bool {
  matches!(byte, b':' | b',' | b'=' | b'>' | b'<' | b'\n' | b' ' | b'\t')
}

/// `ValueParser.parse`
pub(crate) fn parse(input: &str) -> Vec<Node> {
  let input = input.replace("\r\n", "\n");
  let bytes = input.as_bytes();
  let mut ast: Vec<Node> = Vec::new();
  let mut stack: Vec<Vec<usize>> = Vec::new();
  let mut buffer: Vec<u8> = Vec::new();
  fn push(ast: &mut Vec<Node>, stack: &[Vec<usize>], node: Node) {
    match stack.last() {
      Some(path) => children(ast, path).push(node),
      None => ast.push(node),
    }
  }
  let mut at = 0;
  while at < bytes.len() {
    let byte = bytes[at];
    match byte {
      b'\\' => {
        buffer.push(byte);
        if let Some(&next) = bytes.get(at + 1) {
          buffer.push(next);
        }
        at += 1;
      }
      b'/' => {
        if !buffer.is_empty() {
          push(&mut ast, &stack, Node::Word(text(std::mem::take(&mut buffer))));
        }
        push(&mut ast, &stack, Node::Word("/".into()));
      }
      _ if is_separator(byte) => {
        if !buffer.is_empty() {
          push(&mut ast, &stack, Node::Word(text(std::mem::take(&mut buffer))));
        }
        let end = (at + 1..bytes.len()).find(|&it| !is_separator(bytes[it])).unwrap_or(bytes.len());
        push(&mut ast, &stack, Node::Separator(input[at..end].to_owned()));
        at = end - 1;
      }
      b'\'' | b'"' => {
        let start = at;
        let mut next = at + 1;
        while next < bytes.len() {
          if bytes[next] == b'\\' {
            next += 1;
          } else if bytes[next] == byte {
            at = next;
            break;
          }
          next += 1;
        }
        buffer.extend_from_slice(&bytes[start..at + 1]);
      }
      b'(' => {
        let node = Node::Function(text(std::mem::take(&mut buffer)), Vec::new());
        let path = match stack.last() {
          Some(path) => {
            let siblings = children(&mut ast, path);
            siblings.push(node);
            [&path[..], &[siblings.len() - 1]].concat()
          }
          None => {
            ast.push(node);
            vec![ast.len() - 1]
          }
        };
        stack.push(path);
      }
      b')' => {
        let tail = stack.pop();
        if !buffer.is_empty() {
          let node = Node::Word(text(std::mem::take(&mut buffer)));
          if let Some(path) = tail {
            children(&mut ast, &path).push(node);
          }
        }
      }
      _ => buffer.push(byte),
    }
    at += 1;
  }
  if !buffer.is_empty() {
    ast.push(Node::Word(text(buffer)));
  }
  ast
}

/// The arguments of the function at `path`, a list of indexes from the root.
fn children<'n>(ast: &'n mut Vec<Node>, path: &[usize]) -> &'n mut Vec<Node> {
  let mut nodes = ast;
  for &index in path {
    match &mut nodes[index] {
      Node::Function(_, arguments) => nodes = arguments,
      _ => unreachable!("a path leads through functions"),
    }
  }
  nodes
}

/// `ValueParser.toCss`
pub(crate) fn to_css(ast: &[Node]) -> String {
  let mut css = String::new();
  write_css(ast, &mut css);
  css
}

fn write_css(ast: &[Node], css: &mut String) {
  for node in ast {
    match node {
      Node::Word(value) | Node::Separator(value) => css.push_str(value),
      Node::Function(name, arguments) => {
        css.push_str(name);
        css.push('(');
        write_css(arguments, css);
        css.push(')');
      }
    }
  }
}

/// `decodeArbitraryValue`: `_` becomes a space, but in URLs and variable names, and math gets spaces around its
/// operators.
pub(crate) fn decode_arbitrary_value(input: &str) -> String {
  if !input.contains('(') {
    return underscores_to_spaces(input, false);
  }
  let mut ast = parse(input);
  decode_nodes(&mut ast);
  add_whitespace_around_math_operators(&to_css(&ast))
}

/// `decodeValidArbitraryValue`
pub(crate) fn decode_valid_arbitrary_value(raw: &str) -> Option<String> {
  is_valid_arbitrary(raw).then(|| decode_arbitrary_value(raw))
}

fn underscores_to_spaces(input: &str, keeps_underscores: bool) -> String {
  let mut output = String::with_capacity(input.len());
  let mut chars = input.chars().peekable();
  while let Some(char) = chars.next() {
    match char {
      '\\' if chars.peek() == Some(&'_') => {
        output.push('_');
        chars.next();
      }
      '_' if !keeps_underscores => output.push(' '),
      _ => output.push(char),
    }
  }
  output
}

fn decode_nodes(ast: &mut [Node]) {
  for node in ast {
    match node {
      Node::Function(name, arguments) => {
        if name == "url" || name.ends_with("_url") {
          *name = underscores_to_spaces(name, false);
          continue;
        }
        let is_variable =
          name == "var" || name.ends_with("_var") || name == "theme" || name.ends_with("_theme");
        *name = underscores_to_spaces(name, false);
        if !is_variable {
          decode_nodes(arguments);
          continue;
        }
        for (index, argument) in arguments.iter_mut().enumerate() {
          match argument {
            Node::Word(value) if index == 0 => *value = underscores_to_spaces(value, true),
            _ => decode_nodes(std::slice::from_mut(argument)),
          }
        }
      }
      Node::Word(value) | Node::Separator(value) => *value = underscores_to_spaces(value, false),
    }
  }
}

const MATH_FUNCTIONS: [&str; 19] = [
  "calc", "min", "max", "clamp", "mod", "rem", "sin", "cos", "tan", "asin", "acos", "atan",
  "atan2", "pow", "sqrt", "hypot", "log", "exp", "round",
];

/// `hasMathFn`
pub(crate) fn has_math_fn(input: &str) -> bool {
  input.contains('(') && MATH_FUNCTIONS.iter().any(|name| input.contains(&format!("{name}(")))
}

/// `addWhitespaceAroundMathOperators`
pub(crate) fn add_whitespace_around_math_operators(input: &str) -> String {
  if !MATH_FUNCTIONS.iter().any(|name| input.contains(name)) {
    return input.to_owned();
  }
  let bytes = input.as_bytes();
  let mut result: Vec<u8> = Vec::with_capacity(bytes.len() + 8);
  let mut formattable: Vec<bool> = Vec::new();
  let (mut value_at, mut last_value_at) = (None, None);
  let is_operator = |byte: u8| matches!(byte, b'+' | b'*' | b'/' | b'-');
  for (at, &byte) in bytes.iter().enumerate() {
    if byte.is_ascii_digit() {
      value_at = Some(at);
    } else if value_at.is_some() && (byte == b'%' || byte.is_ascii_alphabetic()) {
      value_at = Some(at);
    } else {
      last_value_at = value_at;
      value_at = None;
    }
    let is_formattable = formattable.last() == Some(&true);
    match byte {
      b'(' => {
        result.push(byte);
        let start = (0..at)
          .rev()
          .take_while(|&it| bytes[it].is_ascii_digit() || bytes[it].is_ascii_lowercase())
          .last()
          .unwrap_or(at);
        let name = &input[start..at];
        formattable.push(MATH_FUNCTIONS.contains(&name) || (is_formattable && name.is_empty()));
      }
      b')' => {
        result.push(byte);
        formattable.pop();
      }
      b',' if is_formattable => result.extend_from_slice(b", "),
      b' ' if is_formattable && result.last() == Some(&b' ') => {}
      _ if is_operator(byte) && is_formattable => {
        let trimmed = std::str::from_utf8(&result).unwrap_or_default().trim_end().as_bytes();
        let previous = trimmed.last().copied();
        let before_previous = trimmed.len().checked_sub(2).map(|it| trimmed[it]);
        let next = bytes.get(at + 1).copied();
        let is_digit = |it: Option<u8>| it.is_some_and(|it| it.is_ascii_digit());
        if matches!(previous, Some(b'e' | b'E')) && is_digit(before_previous) {
          result.push(byte);
        } else if previous.is_some_and(is_operator) || matches!(previous, Some(b'(' | b',')) {
          result.push(byte);
        } else if at > 0 && bytes[at - 1] == b' ' {
          result.extend_from_slice(&[byte, b' ']);
        } else if is_digit(previous)
          || is_digit(next)
          || previous == Some(b')')
          || next == Some(b'(')
          || next.is_some_and(is_operator)
          || (last_value_at.is_some() && last_value_at == at.checked_sub(1))
        {
          result.extend_from_slice(&[b' ', byte, b' ']);
        } else {
          result.push(byte);
        }
      }
      _ => result.push(byte),
    }
  }
  text(result)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn segments_outside_of_brackets() {
    assert_eq!(segment("a:[b:c]:d", b':'), ["a", "[b:c]", "d"]);
    assert_eq!(segment("a/b'/'c", b'/'), ["a", "b'/'c"]);
  }

  #[test]
  fn decodes_arbitrary_values() {
    assert_eq!(decode_arbitrary_value("a_b"), "a b");
    assert_eq!(decode_arbitrary_value("a\\_b"), "a_b");
    assert_eq!(decode_arbitrary_value("url(a_b)"), "url(a_b)");
    assert_eq!(decode_arbitrary_value("var(--a_b,c_d)"), "var(--a_b,c d)");
    assert_eq!(decode_arbitrary_value("calc(100%-2rem)"), "calc(100% - 2rem)");
    assert_eq!(decode_arbitrary_value("calc(1e-3*2)"), "calc(1e-3 * 2)");
    assert_eq!(decode_arbitrary_value("min(1px,2px)"), "min(1px, 2px)");
  }

  #[test]
  fn checks_arbitrary_values() {
    assert!(is_valid_arbitrary("a(b[c])"));
    assert!(!is_valid_arbitrary("a;b"));
    assert!(!is_valid_arbitrary("a)"));
    assert!(!is_valid_arbitrary("{a}"));
    assert!(is_valid_arbitrary("(a})"));
  }
}
