//! A text form of a tree, which the Roslyn oracle in `tests/oracle/csharp` writes for Roslyn's trees, so that tidy's
//! parser can be compared with Roslyn's, and tidy's printer can print Roslyn's trees. One item per line:
//!
//! ```text
//! N <kind> [<flags>]    a node; its slots follow, then E
//! L                     a list; its elements follow, then E
//! E                     the end of a node or list
//! _                     an empty slot
//! T <kind> <text>       a token; its trivia follow
//! < <kind> <text>       leading trivia of the token before, and if it is a directive, its structure on the next lines
//! > <kind> <text>       trailing trivia, the same
//! ```
//!
//! Texts are JSON strings. Flags are a directive's: see [`super::tree::flags`].

use super::SyntaxKind;
use super::tree::{Child, Elem, NONE, Node, Tree};
use std::fmt::Write;

impl Tree {
  /// The tree in the text form.
  pub fn dump(&self) -> String {
    let mut out = String::with_capacity(self.text.len() * 4);
    dump_node(self.root(), &mut out);
    out
  }

  /// Reads a tree from its text form.
  pub fn load(dump: &str) -> Result<Tree, String> {
    let mut reader = Reader {
      lines: dump.lines().enumerate().peekable(),
      tree: Tree::default(),
      structures: Vec::new(),
    };
    let root = reader.node(false)?;
    if let Some((at, line)) = reader.lines.next() {
      return Err(format!("line {}: {line:?} after the root", at + 1));
    }
    reader.tree.root = root;
    reader.place_structures();
    Ok(reader.tree)
  }
}

fn dump_node(node: Node<'_>, out: &mut String) {
  if node.flags() != 0 {
    let _ = writeln!(out, "N {} {}", node.kind().name(), node.flags());
  } else {
    let _ = writeln!(out, "N {}", node.kind().name());
  }
  for slot in 0..node.slot_count() {
    match node.child(slot) {
      None => out.push_str("_\n"),
      Some(Child::Node(child)) if child.kind() == SyntaxKind::List => {
        out.push_str("L\n");
        for at in 0..child.slot_count() {
          dump_child(child.child(at).expect("an element"), out);
        }
        out.push_str("E\n");
      }
      Some(child) => dump_child(child, out),
    }
  }
  out.push_str("E\n");
}

fn dump_child(child: Child<'_>, out: &mut String) {
  match child {
    Child::Node(node) => dump_node(node, out),
    Child::Token(token) => {
      let _ = writeln!(out, "T {} {}", token.kind().name(), json(token.text()));
      for (mark, list) in [('<', token.leading_trivia()), ('>', token.trailing_trivia())] {
        for trivia in list.iter() {
          let hash = if trivia.structure().is_some() { "#" } else { "" };
          let _ =
            writeln!(out, "{mark}{hash} {} {}", trivia.kind().name(), json(trivia.full_text()));
          if let Some(structure) = trivia.structure() {
            dump_node(structure, out);
          }
        }
      }
    }
  }
}

/// `text` as a JSON string, with only `"`, `\` and control characters escaped.
pub(crate) fn json(text: &str) -> String {
  let mut out = String::with_capacity(text.len() + 2);
  out.push('"');
  for char in text.chars() {
    match char {
      '"' => out.push_str("\\\""),
      '\\' => out.push_str("\\\\"),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      char if (char as u32) < 0x20 || char == '\u{7f}' => {
        let _ = write!(out, "\\u{:04x}", char as u32);
      }
      char => out.push(char),
    }
  }
  out.push('"');
  out
}

fn unjson(text: &str) -> Result<String, String> {
  let inner = text
    .strip_prefix('"')
    .and_then(|it| it.strip_suffix('"'))
    .ok_or_else(|| format!("not a string: {text:?}"))?;
  let mut out = String::with_capacity(inner.len());
  let mut chars = inner.chars();
  let mut pending: Option<u32> = None;
  while let Some(char) = chars.next() {
    if char != '\\' {
      out.push(char);
      continue;
    }
    let escaped = match chars.next() {
      Some('n') => '\n',
      Some('r') => '\r',
      Some('t') => '\t',
      Some('b') => '\u{8}',
      Some('f') => '\u{c}',
      Some('/') => '/',
      Some('"') => '"',
      Some('\\') => '\\',
      Some('u') => {
        let hex: String = chars.by_ref().take(4).collect();
        let unit = u32::from_str_radix(&hex, 16).map_err(|_| format!("bad escape \\u{hex}"))?;
        if (0xD800..0xDC00).contains(&unit) {
          pending = Some(unit);
          continue;
        }
        let code = match pending.take() {
          Some(high) if (0xDC00..0xE000).contains(&unit) => {
            0x10000 + ((high - 0xD800) << 10) + (unit - 0xDC00)
          }
          _ => unit,
        };
        char::from_u32(code).unwrap_or('\u{FFFD}')
      }
      other => return Err(format!("bad escape {other:?}")),
    };
    out.push(escaped);
  }
  Ok(out)
}

struct Reader<'d> {
  lines: std::iter::Peekable<std::iter::Enumerate<std::str::Lines<'d>>>,
  tree: Tree,
  /// The structures of directives, in their own trees, and the trivia they belong to: their tokens go after the
  /// text's.
  structures: Vec<(u32, Tree)>,
}

impl Reader<'_> {
  fn next(&mut self) -> Result<(usize, &str), String> {
    self.lines.next().map(|(at, line)| (at + 1, line)).ok_or_else(|| "unexpected end".to_owned())
  }

  fn kind(name: &str, at: usize) -> Result<SyntaxKind, String> {
    SyntaxKind::from_name(name).ok_or_else(|| format!("line {at}: unknown kind {name}"))
  }

  /// Reads a node, whose `N` line is next.
  fn node(&mut self, list: bool) -> Result<u32, String> {
    let (at, line) = self.next()?;
    let (kind, flags) = if list {
      (SyntaxKind::List, 0)
    } else {
      let mut parts = line
        .strip_prefix("N ")
        .ok_or_else(|| format!("line {at}: expected a node: {line:?}"))?
        .split(' ');
      let kind = Self::kind(parts.next().unwrap_or_default(), at)?;
      let flags = parts
        .next()
        .map(|it| it.parse::<u8>().map_err(|_| format!("line {at}: bad flags")))
        .transpose()?;
      (kind, flags.unwrap_or(0))
    };
    let mut slots = Vec::new();
    loop {
      let Some(&(at, line)) = self.lines.peek() else { return Err("unexpected end".to_owned()) };
      let at = at + 1;
      match line.as_bytes().first() {
        Some(b'E') => {
          self.lines.next();
          break;
        }
        Some(b'_') => {
          self.lines.next();
          slots.push(Elem::ABSENT);
        }
        Some(b'N') => slots.push(Elem::node(self.node(false)?)),
        Some(b'L') => {
          self.lines.next();
          // The list's `L` line is read: read its elements as the slots of a list node.
          slots.push(Elem::node(self.list()?));
        }
        Some(b'T') => slots.push(Elem::token(self.token()?)),
        _ => return Err(format!("line {at}: unexpected {line:?}")),
      }
    }
    Ok(self.tree.add_node(kind, &slots, flags))
  }

  fn list(&mut self) -> Result<u32, String> {
    let mut slots = Vec::new();
    loop {
      let Some(&(at, line)) = self.lines.peek() else { return Err("unexpected end".to_owned()) };
      match line.as_bytes().first() {
        Some(b'E') => {
          self.lines.next();
          break;
        }
        Some(b'N') => slots.push(Elem::node(self.node(false)?)),
        Some(b'T') => slots.push(Elem::token(self.token()?)),
        _ => return Err(format!("line {}: unexpected {line:?} in a list", at + 1)),
      }
    }
    Ok(self.tree.add_node(SyntaxKind::List, &slots, 0))
  }

  /// Reads a token and its trivia, appending their texts to the tree's text.
  fn token(&mut self) -> Result<u32, String> {
    let (at, line) = self.next()?;
    let rest = &line[2..];
    let (name, text) = rest.split_once(' ').ok_or_else(|| format!("line {at}: bad token"))?;
    let kind = Self::kind(name, at)?;
    let text = unjson(text).map_err(|error| format!("line {at}: {error}"))?;
    let leading = self.tree.trivia.len() as u32;
    self.trivia('<')?;
    let start = self.tree.text.len() as u32;
    self.tree.text.push_str(&text);
    let trailing = self.tree.trivia.len() as u32;
    self.trivia('>')?;
    let end = self.tree.trivia.len() as u32;
    Ok(self.tree.add_token(kind, start, text.len() as u32, leading, trailing, end))
  }

  fn trivia(&mut self, mark: char) -> Result<(), String> {
    while let Some(&(at, line)) = self.lines.peek() {
      if !line.starts_with(mark) {
        break;
      }
      self.lines.next();
      let at = at + 1;
      let structured = line.as_bytes().get(1) == Some(&b'#');
      let rest = &line[if structured { 3 } else { 2 }..];
      let (name, text) = rest.split_once(' ').ok_or_else(|| format!("line {at}: bad trivia"))?;
      let kind = Self::kind(name, at)?;
      let text = unjson(text).map_err(|error| format!("line {at}: {error}"))?;
      let start = self.tree.text.len() as u32;
      let trivia = self.tree.add_trivia(kind, start, text.len() as u32, NONE);
      self.tree.text.push_str(&text);
      if structured {
        // The structure's tokens have the trivia's text, from where it starts.
        let mut reader = Reader {
          lines: std::mem::replace(&mut self.lines, "".lines().enumerate().peekable()),
          tree: Tree::default(),
          structures: Vec::new(),
        };
        let root = reader.node(false);
        self.lines = reader.lines;
        reader.tree.root = root?;
        if reader.tree.text != text {
          return Err(format!(
            "line {at}: the structure's text {:?} differs from the trivia's {text:?}",
            reader.tree.text
          ));
        }
        self.structures.push((trivia, reader.tree));
      }
    }
    Ok(())
  }

  /// Appends the nodes and tokens of the structures of directives, after the text's, with their spans in the text.
  fn place_structures(&mut self) {
    for (trivia, structure) in std::mem::take(&mut self.structures) {
      let offset = self.tree.trivia[trivia as usize].start;
      let (nodes, slots, tokens, trivias) = (
        self.tree.nodes.len() as u32,
        self.tree.slots.len() as u32,
        self.tree.tokens.len() as u32,
        self.tree.trivia.len() as u32,
      );
      for elem in &structure.slots {
        self.tree.slots.push(if let Some(node) = elem.as_node() {
          Elem::node(node + nodes)
        } else if let Some(token) = elem.as_token() {
          Elem::token(token + tokens)
        } else {
          *elem
        });
      }
      for trivia in &structure.trivia {
        let mut trivia = *trivia;
        trivia.start += offset;
        self.tree.trivia.push(trivia);
      }
      for token in &structure.tokens {
        let mut token = *token;
        token.start += offset;
        token.leading += trivias;
        token.end += trivias;
        if token.parent != NONE {
          token.parent += nodes;
        }
        self.tree.tokens.push(token);
      }
      for node in &structure.nodes {
        let mut node = *node;
        node.first_slot += slots;
        node.first_token += tokens;
        node.end_token += tokens;
        if node.parent != NONE {
          node.parent += nodes;
        }
        self.tree.nodes.push(node);
      }
      self.tree.trivia[trivia as usize].structure = structure.root + nodes;
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Reads back every tree that the oracle wrote to the folder in `TIDY_CSHARP_TREES`.
  #[test]
  #[ignore]
  fn round_trip_oracle() {
    let dir = std::env::var("TIDY_CSHARP_TREES").expect("TIDY_CSHARP_TREES");
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
      let path = entry.unwrap().path();
      if path.extension().is_some_and(|it| it == "tree") {
        let dump = std::fs::read_to_string(&path).unwrap();
        let tree = Tree::load(&dump).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_eq!(tree.dump(), dump, "{}", path.display());
        count += 1;
      }
    }
    assert!(count > 0);
  }

  #[test]
  fn round_trip() {
    let dump = r##"N CompilationUnit
_
_
_
L
N ClassDeclaration
_
L
T PublicKeyword "public"
<# IfDirectiveTrivia "#if A\n"
N IfDirectiveTrivia 3
T HashToken "#"
T IfKeyword "if"
> WhitespaceTrivia " "
N IdentifierName
T IdentifierToken "A"
E
T EndOfDirectiveToken ""
> EndOfLineTrivia "\n"
E
> WhitespaceTrivia " "
E
T ClassKeyword "class"
> WhitespaceTrivia " "
T IdentifierToken "C"
_
_
_
_
T OpenBraceToken "{"
_
T CloseBraceToken "}"
_
E
E
T EndOfFileToken ""
E
"##;
    let tree = Tree::load(dump).unwrap();
    assert_eq!(tree.text(), "#if A\npublic class C{}");
    assert_eq!(tree.dump(), dump);
    let class = tree.root().child_nodes().next().unwrap();
    assert_eq!(class.kind(), SyntaxKind::ClassDeclaration);
    assert_eq!(class.text(), "public class C{}");
    let directive = class.leading_trivia().get(0);
    assert_eq!(directive.text(), "#if A");
    let structure = directive.structure().unwrap();
    assert!(structure.is_active() && structure.branch_taken());
    assert!(structure.first_token().is_in_structure());
    assert!(!class.first_token().is_in_structure());
    assert_eq!(class.first_token().next_token().text(), "class");
    assert_eq!(class.last_token().next_token().kind(), SyntaxKind::None);
  }
}
