//! A C# parser that builds the tree Roslyn 5.12.0 builds, for code that Roslyn parses without errors: a port of
//! Roslyn's `Lexer`, `DirectiveParser` and `LanguageParser`, without their recovery from errors.
//!
//! The lexer reads the whole text first, with the trivia of its tokens in the tree and the structures of directives
//! in a tree of their own. The parser then builds the nodes, bottom up, adding each token as it eats it, and
//! appends the directives' structures after the text's tokens. Where Roslyn reports an error, the parse fails,
//! but in a speculative parse, which fails only if what it parsed is kept.

mod creation;
mod decls;
mod directive;
mod expressions;
mod facts;
mod interpolation;
mod lambdas;
mod lexer;
mod literals;
mod member_parts;
mod members;
mod parser;
mod patterns;
mod queries;
mod statements;
mod toplevel;
mod types;
mod unicode;

use super::syntax::{Elem, NONE, Tree};
use crate::Error;

/// Look only at leading trivia: a generated header must also protect malformed generated source.
pub(crate) fn begins_with_auto_generated_comment(text: &str, tree: &mut Tree) -> bool {
  if memchr::memmem::find(text.as_bytes(), b"<auto").is_none() {
    return false;
  }
  tree.clear();
  let mut lexer = lexer::Lexer::new(text, &[], &mut tree.trivia);
  // A later error doesn't invalidate a header already read. Without a header the ordinary parse reports it.
  let _ = lexer.lex_trivia(false, false);
  tree.trivia.iter().any(|trivia| {
    super::is_generated_comment(
      trivia.kind,
      &text[trivia.start as usize..(trivia.start + trivia.len) as usize],
    )
  })
}

/// Why the parse failed.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Fail {
  /// Where Roslyn reports an error.
  Syntax { at: u32, message: &'static str },
  /// The text nests deeper than the stack allows.
  TooDeep,
}

impl From<Fail> for Error {
  fn from(fail: Fail) -> Self {
    match fail {
      Fail::Syntax { at, message } => {
        Error::Syntax { message: message.to_owned(), at: at as usize }
      }
      Fail::TooDeep => Error::TooDeep,
    }
  }
}

/// The buffers of the lexer and the parser, which a `Formatter` keeps between parses so they don't allocate each time.
#[derive(Default)]
pub(crate) struct Buffers {
  tokens: Vec<lexer::Lexed>,
  previous: Vec<lexer::Lexed>,
  /// Tokens through EOF, before the parts of interpolated strings.
  outer: usize,
  structures: Tree,
  placed: Vec<(u32, u32)>,
  scratch: Vec<Elem>,
}

impl Buffers {
  /// Branch passes often change only a few gaps in a large file. Check the bytes up to
  /// each change, then locate its gap in the original lexer output. Interpolated strings
  /// are indivisible here. Comments, directives and disabled text must match verbatim.
  pub(super) fn spacing_only(&self, source: &str, output: &str) -> bool {
    use super::syntax::SyntaxKind as K;
    let delimiter = |kind| {
      matches!(
        kind,
        K::OpenBraceToken
          | K::CloseBraceToken
          | K::OpenParenToken
          | K::CommaToken
          | K::SemicolonToken
      )
    };
    let tokens = &self.tokens[..self.outer];
    let bytes = source.as_bytes();
    let mut rest = output.as_bytes();
    let mut at = 0;
    loop {
      let mut left = &bytes[at..];
      while left.len() >= 32 && rest.len() >= 32 && left[..32] == rest[..32] {
        left = &left[32..];
        rest = &rest[32..];
      }
      let same = left.iter().zip(rest).take_while(|(a, b)| a == b).count();
      at = bytes.len() - left.len() + same;
      rest = &rest[same..];
      if at == bytes.len() && rest.is_empty() {
        return true;
      }
      let i = tokens.partition_point(|t| (t.start as usize) < at);
      if i == 0 || i == tokens.len() {
        return false;
      }
      let (prev, next) = (&tokens[i - 1], &tokens[i]);
      let end = (prev.start + prev.len) as usize;
      let start = next.start as usize;
      if end > at || !bytes[end..start].iter().all(u8::is_ascii_whitespace) {
        return false;
      }
      let space = rest.iter().take_while(|b| b.is_ascii_whitespace()).count();
      if at == start && space == 0 {
        return false;
      }
      // Delimiters cannot merge with a neighbor. Around other tokens keep a gap on
      // both sides of the edit and preserve line breaks that the parser can observe.
      let separated = end < start && (end < at || space > 0);
      if !delimiter(prev.kind)
        && !delimiter(next.kind)
        && next.kind != K::CloseParenToken
        && (!separated || prev.kind == K::DotToken || next.kind == K::IdentifierToken)
      {
        return false;
      }
      at = start;
      rest = &rest[space..];
    }
  }
}

/// Parses `text`, without a byte order mark, into `tree`, with the preprocessor symbols `symbols` defined. Fails
/// where Roslyn reports an error, but for `#error` directives.
pub(crate) fn parse(
  text: &str,
  symbols: &[&str],
  tree: &mut Tree,
  buffers: &mut Buffers,
) -> Result<(), Error> {
  parse_with(text, symbols, tree, buffers, &[])
}

/// Only reuse tokens on the exact text that produced them. A spacing-only edit skips the
/// verification parse, so the preceding tokens may still refer to the unformatted text.
pub(super) fn branch(
  text: &str,
  symbols: &[&str],
  tree: &mut Tree,
  buffers: &mut Buffers,
  previous: &Tree,
) -> Result<(), Error> {
  if previous.text() != text || buffers.outer == 0 {
    return parse(text, symbols, tree, buffers);
  }
  std::mem::swap(&mut buffers.previous, &mut buffers.tokens);
  buffers.previous.truncate(buffers.outer);
  parse_with(text, symbols, tree, buffers, &previous.trivia)
}

fn parse_with(
  text: &str,
  symbols: &[&str],
  tree: &mut Tree,
  buffers: &mut Buffers,
  previous: &[super::syntax::TriviaData],
) -> Result<(), Error> {
  buffers.placed.clear();
  buffers.scratch.clear();
  tree.clear();
  tree.text.push_str(text);
  let mut lexer = lexer::Lexer::new(text, symbols, &mut tree.trivia);
  buffers.tokens.clear();
  lexer.tokens = std::mem::take(&mut buffers.tokens);
  lexer.dirs.tree = std::mem::take(&mut buffers.structures);
  lexer.dirs.tree.clear();
  lexer.dirs.placed = std::mem::take(&mut buffers.placed);
  let lexed =
    if previous.is_empty() { lexer.run() } else { lexer.branch(&buffers.previous, previous) };
  buffers.tokens = std::mem::take(&mut lexer.tokens);
  buffers.structures = std::mem::take(&mut lexer.dirs.tree);
  buffers.placed = std::mem::take(&mut lexer.dirs.placed);
  drop(lexer);
  buffers.outer = lexed?;
  let mut parser = parser::Parser::new(&buffers.tokens, tree, std::mem::take(&mut buffers.scratch));
  let root = parser.parse_compilation_unit();
  let too_deep = parser.too_deep;
  buffers.scratch = std::mem::take(&mut parser.scratch);
  if too_deep {
    return Err(Error::TooDeep);
  }
  let root = root?;
  tree.root = root.as_node().unwrap_or(NONE);
  place_structures(tree, &buffers.structures, &buffers.placed);
  Ok(())
}

/// Appends the directives' structures, built in a tree of their own, after the text's tokens, and points their
/// trivia at them.
fn place_structures(tree: &mut Tree, structures: &Tree, placed: &[(u32, u32)]) {
  if placed.is_empty() {
    return;
  }
  tree.has_directives = true;
  let (nodes, slots, tokens, trivia) = (
    tree.nodes.len() as u32,
    tree.slots.len() as u32,
    tree.tokens.len() as u32,
    tree.trivia.len() as u32,
  );
  tree.slots.extend(structures.slots.iter().map(|elem| {
    if let Some(node) = elem.as_node() {
      Elem::node(node + nodes)
    } else if let Some(token) = elem.as_token() {
      Elem::token(token + tokens)
    } else {
      *elem
    }
  }));
  tree.trivia.extend_from_slice(&structures.trivia);
  tree.tokens.extend(structures.tokens.iter().map(|token| {
    let mut token = *token;
    token.leading += trivia;
    token.trailing += trivia;
    token.end += trivia;
    if token.parent != NONE {
      token.parent += nodes;
    }
    token
  }));
  tree.nodes.extend(structures.nodes.iter().map(|node| {
    let mut node = *node;
    node.first_slot += slots;
    node.first_token += tokens;
    node.end_token += tokens;
    if node.parent != NONE {
      node.parent += nodes;
    }
    node
  }));
  for &(at, node) in placed {
    tree.trivia[at as usize].structure = node + nodes;
  }
}

#[cfg(test)]
mod tests {
  use super::lexer::{Lexed, Lexer};
  use super::*;
  use crate::csharp::syntax::SyntaxKind;
  use crate::csharp::syntax::TriviaData;

  #[test]
  fn reuses_only_shared_tokens_across_branches() {
    let text = r#"class A {
    int x = 0;
#if X
    string s = $"value {x + 1}"; // trailing
#elif Y
    int y;
#else
    // comment
    int z;
#endif
    string t = $"value {x}";
#if X
#if Y
    int w;
#endif
#endif
    int end;
}"#;
    let mut buffers = Buffers::default();
    let mut previous = Tree::default();
    let mut tree = Tree::default();
    parse(text, &[], &mut previous, &mut buffers).unwrap();
    for symbols in [&["X"][..], &["Y"], &["X", "Y"], &[]] {
      branch(text, symbols, &mut tree, &mut buffers, &previous).unwrap();
      let mut fresh = Tree::default();
      parse(text, symbols, &mut fresh, &mut Buffers::default()).unwrap();
      assert_eq!(tree.dump(), fresh.dump());
      std::mem::swap(&mut previous, &mut tree);
    }
    let changed = text.replace("int x", "int  x");
    branch(&changed, &[], &mut tree, &mut buffers, &previous).unwrap();
    assert_eq!(tree.root().full_text(), changed);
  }

  #[test]
  fn checks_spacing_only_between_outer_tokens() {
    let mut tree = Tree::default();
    let mut buffers = Buffers::default();
    for (before, after, expected) in [
      ("class A{void M(){F(x,y);}}", "class A\n{\n    void M() { F(x, y); }\n}\n", true),
      ("F(  x,\r\n   y );", "F(x,y);", true),
      ("F(a && b);", "F(a\n    && b);", true),
      ("F(a,b);", "F(a, c);", false),
      ("F(a + +b);", "F(a ++b);", false),
      ("F(a.b);", "F(a.\nb);", false),
      ("class C { int x; }", "class C { int\nx; }", false),
      ("F(a,b);", "F(a, b); G();", false),
      ("F(a,b);", "F(a, b)", false),
      ("F(a + +b);", "F(a++b);", false),
      ("F(a >> b);", "F(a > > b);", false),
      ("F(a..b);", "F(a. .b);", false),
      ("F(\"( x )\");", "F(\"(x)\");", false),
      ("F($\"{x} ( y )\");", "F($\"{x} (y)\");", false),
      ("F(/* ( x ) */y);", "F(/* (x) */y);", false),
      ("#if X\nF( x );\n#endif\nG();", "#if X\nF(x);\n#endif\nG();", false),
    ] {
      parse(before, &[], &mut tree, &mut buffers).unwrap();
      assert_eq!(buffers.spacing_only(before, after), expected, "{before} -> {after}");
      if expected {
        let mut checked = Tree::default();
        parse(after, &[], &mut checked, &mut buffers).unwrap();
        assert!(super::super::verify::equivalent(&tree, &checked, &mut Vec::new()));
      }
    }
  }

  #[test]
  fn finds_directives_only_after_a_line_break_and_indentation() {
    for eol in ["\r", "\n", "\r\n", "\u{85}", "\u{2028}", "\u{2029}"] {
      let text = format!("#if X{eol}a #endif{eol}λ #else{eol}\t\u{a0}#endif{eol}class A {{}}");
      let mut tree = Tree::default();
      parse(&text, &[], &mut tree, &mut Buffers::default()).unwrap();
      let disabled = tree.trivia.iter().find(|t| t.kind == SyntaxKind::DisabledTextTrivia).unwrap();
      assert_eq!(
        &text[disabled.start as usize..(disabled.start + disabled.len) as usize],
        format!("a #endif{eol}λ #else{eol}")
      );
    }
  }

  /// The tree of `text`, in the text form of `syntax::dump`.
  fn dump(text: &str, symbols: &[&str]) -> String {
    let mut tree = Tree::default();
    parse(text, symbols, &mut tree, &mut Buffers::default())
      .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    tree.dump()
  }

  /// The tree of a statement in a method, in the text form.
  fn statement(text: &str) -> String {
    dump(&format!("class C {{ void M() {{ {text} }} }}"), &[])
  }

  fn has_node(dump: &str, kind: &str) -> bool {
    dump
      .lines()
      .any(|line| line.strip_prefix("N ").is_some_and(|it| it.split(' ').next() == Some(kind)))
  }

  #[test]
  fn decides_ambiguities_as_roslyn() {
    assert!(has_node(&statement("F(G<A, B>(7));"), "GenericName"));
    assert!(!has_node(&statement("F(a < b, c > d);"), "GenericName"));
    let cast = statement("x = (A)b;");
    assert!(has_node(&cast, "CastExpression"));
    let subtraction = statement("x = (A)-b;");
    assert!(
      !has_node(&subtraction, "CastExpression") && has_node(&subtraction, "SubtractExpression")
    );
    let is = statement("x = o is A.B;");
    assert!(has_node(&is, "IsExpression") && has_node(&is, "QualifiedName"));
    assert!(has_node(&statement("x = a ? b?[c] : d;"), "ConditionalAccessExpression"));
    let collections = statement("x = a ? [1] : [2];");
    assert!(has_node(&collections, "CollectionExpression"));
    assert!(!has_node(&collections, "ConditionalAccessExpression"));
    assert!(has_node(&statement("F(x => x);"), "SimpleLambdaExpression"));
    assert!(has_node(&statement("F((int a) => a);"), "ParenthesizedLambdaExpression"));
    assert!(has_node(&statement("var (a, b) = t;"), "ParenthesizedVariableDesignation"));
    let shift = statement("x = a >> b;");
    assert!(
      has_node(&shift, "RightShiftExpression")
        && shift.contains("T GreaterThanGreaterThanToken \">>\"")
    );
    assert!(!has_node(&statement("List<List<int>> x;"), "RightShiftExpression"));
    assert!(has_node(&statement("Foo.\nBar x;"), "LocalDeclarationStatement"));
  }

  #[test]
  fn rejects_what_roslyn_rejects() {
    for text in [
      "class C { void M() { int x = 1 } }",
      "class C {",
      "#if A\nclass C { }\n",
      "class C { }\n#define X\n",
      "class C { string s = \"\\q\"; }",
      "class C { char c = 'ab'; }",
      "class C { long x = 18446744073709551616; }",
      "class C { void M() { var x = a...b; } }",
      "class C { string s = $\"{\"; }",
      "class C { void M() { try { } } }",
      "class C { void M() { var x = (1,); } }",
      "class C { }\n#:package X\n",
      "class C {\n<<<<<<< HEAD\n}\n",
    ] {
      assert!(parse(text, &[], &mut Tree::default(), &mut Buffers::default()).is_err(), "{text}");
    }
    // Roslyn reports `#error`, but CSharpier formats the file anyway.
    assert!(
      parse("#error stop\nclass C { }\n", &[], &mut Tree::default(), &mut Buffers::default())
        .is_ok()
    );
  }

  #[test]
  fn defines_symbols() {
    let text = "#if A && !B\nclass Yes { }\n#else\nclass No { }\n#endif\n";
    assert!(dump(text, &["A"]).contains("\"Yes\""));
    assert!(dump(text, &["A", "B"]).contains("\"No\""));
    assert!(dump(&format!("#undef A\n{text}"), &["A"]).contains("\"No\""));
  }

  #[test]
  fn gives_up_on_deep_nesting() {
    let text = format!("class C {{ int x = {}1{}; }}", "(".repeat(5000), ")".repeat(5000));
    assert!(matches!(
      parse(&text, &[], &mut Tree::default(), &mut Buffers::default()),
      Err(Error::TooDeep)
    ));
    let text =
      format!("class C {{ string x = $\"{{{}1{}}}\"; }}", "(".repeat(100_000), ")".repeat(100_000));
    assert!(matches!(
      parse(&text, &[], &mut Tree::default(), &mut Buffers::default()),
      Err(Error::TooDeep)
    ));
  }

  #[test]
  fn keeps_interpolations_trivia_and_directives_in_place() {
    let text =
      "#region R\nclass C { string s = $\"a{ x , 3 :N2}b\" + $@\"{\n  y }\"; }\n#endregion\n";
    let dumped = dump(text, &[]);
    assert!(dumped.contains("N InterpolationAlignmentClause"));
    assert!(dumped.contains("N InterpolationFormatClause"));
    // What reads a dump back must find the same tree: the structures of directives follow the text's tokens.
    let tree = Tree::load(&dumped).unwrap();
    assert_eq!(tree.dump(), dumped);
    assert_eq!(tree.text(), text);
  }

  fn show(
    text: &str,
    trivia: &[TriviaData],
    range: std::ops::Range<u32>,
    mark: char,
    out: &mut String,
  ) {
    for at in range {
      let it = trivia[at as usize];
      let content = &text[it.start as usize..(it.start + it.len) as usize];
      out.push_str(&format!(" {mark}{}:{content:?}", it.kind.name()));
    }
  }

  /// The tokens of the text as the parser adds them, with their trivia.
  fn flatten(text: &str, trivia: &[TriviaData], tokens: &[Lexed]) -> Vec<String> {
    fn walk(
      tokens: &[Lexed],
      at: usize,
      text: &str,
      trivia: &[TriviaData],
      out: &mut Vec<String>,
      pending: &mut Option<std::ops::Range<u32>>,
    ) {
      let token = tokens[at];
      if token.kind == SyntaxKind::InterpolatedStringToken {
        let mut part = token.parts as usize;
        loop {
          let kind = tokens[part].kind;
          walk(tokens, part, text, trivia, out, pending);
          part += 1;
          if matches!(
            kind,
            SyntaxKind::InterpolatedStringEndToken | SyntaxKind::InterpolatedRawStringEndToken
          ) {
            return;
          }
        }
      }
      if token.kind == SyntaxKind::EndOfFileToken && token.parts == u32::MAX {
        *pending = Some(token.leading..token.trailing);
        return;
      }
      let mut line = format!(
        "{} {:?}",
        token.kind.name(),
        &text[token.start as usize..(token.start + token.len) as usize]
      );
      let leading = pending.take().unwrap_or(token.leading..token.trailing);
      show(text, trivia, leading, '<', &mut line);
      show(text, trivia, token.trailing..token.end, '>', &mut line);
      out.push(line);
    }
    let mut out = Vec::new();
    let mut pending = None;
    for at in 0.. {
      walk(tokens, at, text, trivia, &mut out, &mut pending);
      if tokens[at].kind == SyntaxKind::EndOfFileToken {
        break;
      }
    }
    out
  }

  /// Compares the trees of the sources in `TIDY_CSHARP_SOURCES`, parsed with the preprocessor symbols in
  /// `TIDY_CSHARP_SYMBOLS` (separated by commas), with the trees that the oracle wrote to `TIDY_CSHARP_TREES` with
  /// the same symbols, and checks that the sources Roslyn rejects fail.
  #[test]
  #[ignore]
  fn parses_as_roslyn() {
    let trees =
      std::path::PathBuf::from(std::env::var("TIDY_CSHARP_TREES").expect("TIDY_CSHARP_TREES"));
    let sources =
      std::path::PathBuf::from(std::env::var("TIDY_CSHARP_SOURCES").expect("TIDY_CSHARP_SOURCES"));
    let symbols = std::env::var("TIDY_CSHARP_SYMBOLS").unwrap_or_default();
    let symbols: Vec<&str> = symbols.split(',').filter(|it| !it.is_empty()).collect();
    let mut stack = vec![trees.clone()];
    let (mut passed, mut failed) = (0, 0);
    let mut tree = Tree::default();
    while let Some(dir) = stack.pop() {
      for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
          stack.push(path);
          continue;
        }
        let relative = path.strip_prefix(&trees).unwrap().to_string_lossy().to_string();
        let (source, error) = if let Some(it) = relative.strip_suffix(".tree") {
          (it.to_owned(), false)
        } else if let Some(it) = relative.strip_suffix(".error") {
          (it.to_owned(), true)
        } else {
          continue;
        };
        let Ok(text) = std::fs::read_to_string(sources.join(&source)) else { continue };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned();
        let result = parse(&text, &symbols, &mut tree, &mut Buffers::default());
        let ok = match (error, result) {
          (true, result) => result.is_err(),
          (false, Err(error)) => {
            eprintln!("{source}: {error:?}");
            false
          }
          (false, Ok(())) => {
            let expected = std::fs::read_to_string(&path).unwrap();
            let actual = tree.dump();
            let same = expected == actual;
            if !same {
              let at = expected.lines().zip(actual.lines()).position(|(a, b)| a != b).unwrap_or(0);
              eprintln!("{source}: line {}", at + 1);
            }
            same
          }
        };
        if ok {
          passed += 1;
        } else {
          failed += 1;
        }
      }
    }
    eprintln!("parser: {passed} pass, {failed} fail");
    assert_eq!(failed, 0);
  }

  /// Compares the lexer's tokens with the tokens of the trees that the oracle wrote to `TIDY_CSHARP_TREES`, for the
  /// sources in `TIDY_CSHARP_SOURCES`.
  #[test]
  #[ignore]
  fn lexes_as_roslyn() {
    let trees =
      std::path::PathBuf::from(std::env::var("TIDY_CSHARP_TREES").expect("TIDY_CSHARP_TREES"));
    let sources =
      std::path::PathBuf::from(std::env::var("TIDY_CSHARP_SOURCES").expect("TIDY_CSHARP_SOURCES"));
    let mut stack = vec![trees.clone()];
    let (mut passed, mut failed, mut rejected) = (0, 0, 0);
    while let Some(dir) = stack.pop() {
      for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
          stack.push(path);
          continue;
        }
        let relative = path.strip_prefix(&trees).unwrap().to_string_lossy().to_string();
        let (source, error) = if let Some(it) = relative.strip_suffix(".tree") {
          (it.to_owned(), false)
        } else if let Some(it) = relative.strip_suffix(".error") {
          (it.to_owned(), true)
        } else {
          continue;
        };
        let Ok(text) = std::fs::read_to_string(sources.join(&source)) else { continue };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned();
        let mut trivia = Vec::new();
        let mut lexer = Lexer::new(&text, &[], &mut trivia);
        let result = lexer.run();
        let tokens = std::mem::take(&mut lexer.tokens);
        drop(lexer);
        if error {
          rejected += result.is_err() as usize;
          continue;
        }
        if let Err(fail) = result {
          failed += 1;
          if failed < 10 {
            eprintln!("{source}: {fail:?}");
          }
          continue;
        }
        let tree = Tree::load(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let expected: Vec<String> = tree
          .root()
          .tokens()
          .map(|token| {
            let mut line = format!("{} {:?}", token.kind().name(), token.text());
            for it in token.leading_trivia().iter() {
              line.push_str(&format!(" <{}:{:?}", it.kind().name(), it.full_text()));
            }
            for it in token.trailing_trivia().iter() {
              line.push_str(&format!(" >{}:{:?}", it.kind().name(), it.full_text()));
            }
            line
          })
          .collect();
        let actual = flatten(&text, &trivia, &tokens);
        let (mut i, mut j) = (0, 0);
        let mut ok = true;
        while i < expected.len() && j < actual.len() {
          let (e, a) = (&expected[i], &actual[j]);
          if e.starts_with("Omitted") {
            i += 1;
            continue;
          }
          // The parser decides contextual keywords, `>>` and `..`.
          let e_rest = e.split_once(' ').map_or("", |it| it.1);
          let a_rest = a.split_once(' ').map_or("", |it| it.1);
          if e == a || e_rest == a_rest {
            i += 1;
            j += 1;
            continue;
          }
          let merged = ["GreaterThanGreaterThan", "DotDotToken"].iter().any(|it| e.starts_with(it));
          if merged {
            let parts = if e.starts_with("GreaterThanGreaterThanGreaterThan") { 3 } else { 2 };
            i += 1;
            j += parts;
            continue;
          }
          ok = false;
          if failed < 10 {
            eprintln!("{source}\n  expected {e}\n  actual   {a}");
          }
          break;
        }
        if ok {
          passed += 1;
        } else {
          failed += 1;
        }
      }
    }
    eprintln!("lexer: {passed} pass, {failed} fail, {rejected} rejected of the errors");
    assert_eq!(failed, 0);
  }
}
