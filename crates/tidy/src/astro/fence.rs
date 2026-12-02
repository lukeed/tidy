//! Finds the front matter's fences as Astro's compiler does: the first `---` before any `<`, `{` or `}`, then the next in code.

use std::ops::Range;

pub(crate) struct Fences {
  /// The code between the fences.
  pub(crate) code: Range<usize>,
  /// Where the template starts: after the closing fence and one line break.
  pub(crate) body: usize,
}

pub(crate) fn find(text: &str) -> Option<Fences> {
  let bytes = text.as_bytes();
  let open = opening(bytes)?;
  let start = open + 3;
  let end = start + closing(&bytes[start..])?;
  let after = end + 3;
  let body = match &bytes[after..] {
    [b'\n', ..] => after + 1,
    [b'\r', b'\n', ..] => after + 2,
    _ => after,
  };
  Some(Fences { code: start..end, body })
}

fn opening(bytes: &[u8]) -> Option<usize> {
  let mut dashes = 0;
  for (i, &byte) in bytes.iter().enumerate() {
    match byte {
      b'-' => {
        dashes += 1;
        if dashes == 3 {
          return Some(i - 2);
        }
        continue;
      }
      b'<' | b'{' | b'}' => return None,
      _ => {}
    }
    dashes = 0;
  }
  None
}

/// The bytes that code outside a template literal can't skip: they may start a fence, a string or a comment.
static CODE_STOPS: [bool; 256] = {
  let mut table = [false; 256];
  let mut i = 0;
  while i < 5 {
    table[b"-'\"`/"[i] as usize] = true;
    i += 1;
  }
  table
};

#[derive(Clone, Copy, PartialEq)]
enum State {
  Code,
  Single,
  Double,
  Template,
  Interpolation,
  Line,
  Block,
  Regex,
  Class,
}

fn closing(bytes: &[u8]) -> Option<usize> {
  let mut state = State::Code;
  let mut resume = State::Code;
  let mut templates: Vec<u32> = Vec::new();
  let mut regex = true;
  let mut i = 0;
  let at = |i: usize| bytes.get(i).copied();
  while i < bytes.len() {
    if state == State::Code {
      let run =
        bytes[i..].iter().position(|&it| CODE_STOPS[it as usize]).unwrap_or(bytes.len() - i);
      if let Some(&last) = bytes[i..i + run].iter().rev().find(|&&it| it != b' ' && it != b'\t') {
        regex = !(last.is_ascii_alphanumeric() || matches!(last, b'_' | b'$' | b')' | b']'));
      }
      i += run;
      if i == bytes.len() {
        break;
      }
    } else if let State::Single | State::Double | State::Template = state {
      let stop = match state {
        State::Single => memchr::memchr3(b'\'', b'\\', b'\n', &bytes[i..]),
        State::Double => memchr::memchr3(b'"', b'\\', b'\n', &bytes[i..]),
        _ => memchr::memchr3(b'`', b'\\', b'$', &bytes[i..]),
      };
      i = stop.map_or(bytes.len(), |it| i + it);
      if i == bytes.len() {
        break;
      }
    }
    let byte = bytes[i];
    match state {
      State::Code | State::Interpolation => {
        let code = state;
        if code == State::Code && bytes[i..].starts_with(b"---") {
          return Some(i);
        }
        match byte {
          b'\'' | b'"' => {
            resume = code;
            state = if byte == b'\'' { State::Single } else { State::Double };
            regex = true;
          }
          b'`' => {
            templates.push(0);
            state = State::Template;
            regex = true;
          }
          b'/' if at(i + 1) == Some(b'/') => {
            resume = code;
            state = State::Line;
            i += 1;
          }
          b'/' if at(i + 1) == Some(b'*') => {
            resume = code;
            state = State::Block;
            i += 1;
          }
          b'/' if regex => {
            resume = code;
            state = State::Regex;
          }
          b'{' if code == State::Interpolation => {
            *templates.last_mut()? += 1;
            regex = true;
          }
          b'}' if code == State::Interpolation => {
            let depth = templates.last_mut()?;
            *depth -= 1;
            if *depth == 0 {
              state = State::Template;
            }
            regex = false;
          }
          b')' | b']' => regex = false,
          b' ' | b'\t' => {}
          _ if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' => regex = false,
          _ => regex = true,
        }
      }
      State::Single | State::Double => {
        let quote = if state == State::Single { b'\'' } else { b'"' };
        if byte == b'\\' {
          i += 1;
        } else if byte == quote {
          state = resume;
          regex = false;
        } else if byte == b'\n' || byte == b'\r' {
          state = resume;
          regex = true;
        }
      }
      State::Template => {
        if byte == b'\\' {
          i += 1;
        } else if byte == b'$' && at(i + 1) == Some(b'{') {
          *templates.last_mut()? = 1;
          state = State::Interpolation;
          regex = true;
          i += 1;
        } else if byte == b'`' {
          templates.pop();
          state = if templates.is_empty() { State::Code } else { State::Interpolation };
          regex = false;
        }
      }
      State::Line => {
        if byte == b'\n' {
          state = resume;
          regex = true;
        }
      }
      State::Block => {
        if byte == b'*' && at(i + 1) == Some(b'/') {
          state = resume;
          i += 1;
        }
      }
      State::Regex | State::Class => {
        if byte == b'\\' {
          i += 1;
        } else if byte == b'\n' || byte == b'\r' {
          state = resume;
          regex = true;
        } else if state == State::Class {
          if byte == b']' {
            state = State::Regex;
          }
        } else if byte == b'[' {
          state = State::Class;
        } else if byte == b'/' {
          state = resume;
          regex = false;
          while at(i + 1).is_some_and(|it| it.is_ascii_alphabetic()) {
            i += 1;
          }
        }
      }
    }
    i += 1;
  }
  None
}

#[cfg(test)]
mod tests {
  use super::find;

  fn code(text: &str) -> Option<&str> {
    find(text).map(|it| &text[it.code])
  }

  #[test]
  fn finds_the_code_between_fences() {
    assert_eq!(code("---\nconst a = 1;\n---\n<p/>"), Some("\nconst a = 1;\n"));
    assert_eq!(code("  ---const a = 1---"), Some("const a = 1"));
  }

  #[test]
  fn has_none_after_markup() {
    assert_eq!(code("<p>---</p>\n---"), None);
    assert_eq!(code("{a}\n---\n---"), None);
  }

  #[test]
  fn skips_fences_inside_code() {
    assert_eq!(code("---\nlet a = `---${'---'}`;\n---"), Some("\nlet a = `---${'---'}`;\n"));
    assert_eq!(
      code("---\n// ---\n/* --- */\nlet b = /---/;\n---"),
      Some("\n// ---\n/* --- */\nlet b = /---/;\n")
    );
    assert_eq!(code("---\nlet c = `${`${'---'}`}`;\n---"), Some("\nlet c = `${`${'---'}`}`;\n"));
  }

  #[test]
  fn starts_the_body_after_one_line_break() {
    let text = "---\n---\r\n\n<p/>";
    assert_eq!(&text[find(text).map(|it| it.body).unwrap_or_default()..], "\n<p/>");
  }
}
