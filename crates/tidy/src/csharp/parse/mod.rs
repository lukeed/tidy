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
mod edits;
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

use super::RESERVE_LIMIT;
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
  lexer: lexer::Scratch,
  /// Tokens through EOF, before the parts of interpolated strings.
  outer: usize,
  structures: Tree,
  placed: Vec<(u32, u32)>,
  scratch: Vec<Elem>,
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

/// Only reuse tokens on the exact text that produced them. When we could verify
/// edits without reparsing, the preceding tokens still refer to the original text.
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
  buffers.tokens.truncate(buffers.outer);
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
  if text.len() > 8 * RESERVE_LIMIT && tree.text.capacity() < text.len() {
    tree.text.reserve_exact(text.len().next_multiple_of(4 * RESERVE_LIMIT));
  }
  tree.text.push_str(text);
  // Round the input size into buckets. For every ten bytes budget about
  // one and a half tokens (including string parts) and half a trivia.
  let estimate = (text.len() / 10).min(RESERVE_LIMIT).next_power_of_two();
  tree.trivia.reserve(estimate / 2);
  let mut lexer = lexer::Lexer::new(text, symbols, &mut tree.trivia);
  if previous.is_empty() {
    buffers.tokens.clear();
    buffers.tokens.reserve(estimate + estimate / 2);
  }
  lexer.tokens = std::mem::take(&mut buffers.tokens);
  buffers.lexer.clear();
  lexer.scratch = std::mem::take(&mut buffers.lexer);
  lexer.dirs.tree = std::mem::take(&mut buffers.structures);
  lexer.dirs.tree.clear();
  lexer.dirs.placed = std::mem::take(&mut buffers.placed);
  let lexed = if previous.is_empty() { lexer.run() } else { lexer.branch(previous) };
  buffers.tokens = std::mem::take(&mut lexer.tokens);
  buffers.lexer = std::mem::take(&mut lexer.scratch);
  buffers.structures = std::mem::take(&mut lexer.dirs.tree);
  buffers.placed = std::mem::take(&mut lexer.dirs.placed);
  drop(lexer);
  buffers.outer = lexed?;

  // Now we know the outer token count. Budget for the syntax tree in
  // multiples of the initial reservation for larger files, where doubling
  // every worker's token buffer can leave megabytes of unused capacity.
  if tree.tokens.capacity() < buffers.outer {
    let count = buffers.outer.min(RESERVE_LIMIT).next_power_of_two();
    tree.tokens.reserve_exact(if buffers.outer > RESERVE_LIMIT {
      (buffers.tokens.len() + buffers.structures.tokens.len()).next_multiple_of(RESERVE_LIMIT)
    } else {
      count
    });
    tree.nodes.reserve(count);
    tree.slots.reserve(2 * count);
  }
  let mut parser = parser::Parser::new(
    &mut buffers.tokens,
    buffers.outer,
    &buffers.lexer,
    tree,
    std::mem::take(&mut buffers.scratch),
  );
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
  fn reads_compound_operators_without_joining_angle_brackets() {
    use SyntaxKind as K;
    for (text, kind) in [
      ("/=", K::SlashEqualsToken),
      ("::", K::ColonColonToken),
      ("!=", K::ExclamationEqualsToken),
      ("==", K::EqualsEqualsToken),
      ("=>", K::EqualsGreaterThanToken),
      ("*=", K::AsteriskEqualsToken),
      ("??", K::QuestionQuestionToken),
      ("??=", K::QuestionQuestionEqualsToken),
      ("+=", K::PlusEqualsToken),
      ("++", K::PlusPlusToken),
      ("-=", K::MinusEqualsToken),
      ("--", K::MinusMinusToken),
      ("->", K::MinusGreaterThanToken),
      ("%=", K::PercentEqualsToken),
      ("&=", K::AmpersandEqualsToken),
      ("&&", K::AmpersandAmpersandToken),
      ("^=", K::CaretEqualsToken),
      ("|=", K::BarEqualsToken),
      ("||", K::BarBarToken),
      ("<=", K::LessThanEqualsToken),
      ("<<", K::LessThanLessThanToken),
      ("<<=", K::LessThanLessThanEqualsToken),
      (">=", K::GreaterThanEqualsToken),
    ] {
      let mut trivia = Vec::new();
      let mut lexer = Lexer::new(text, &[], &mut trivia);
      assert_eq!(lexer.run().unwrap(), 2, "{text}");
      assert_eq!(lexer.tokens[0].kind, kind, "{text}");
      assert_eq!(lexer.tokens[0].len as usize, text.len());
    }
    let mut trivia = Vec::new();
    let mut lexer = Lexer::new(">>=", &[], &mut trivia);
    assert_eq!(lexer.run().unwrap(), 3);
    assert_eq!(lexer.tokens[0].kind, K::GreaterThanToken);
    assert_eq!(lexer.tokens[1].kind, K::GreaterThanEqualsToken);
  }

  #[test]
  fn keeps_conditional_imports_intact_in_each_branch() {
    let before = "using A;\n#if X\nusing B;\n#endif\nusing C;\nclass D {}";
    let after = "using A;\nusing C;\n#if X\nusing B;\n#endif\nclass D {}";
    for symbols in [&["X"][..], &[]] {
      let mut tree = Tree::default();
      let mut buffers = Buffers::default();
      parse(before, symbols, &mut tree, &mut buffers).unwrap();
      assert!(buffers.simple_edits(&tree, after));
      let mut checked = Tree::default();
      parse(after, symbols, &mut checked, &mut Buffers::default()).unwrap();
      assert!(super::super::verify::equivalent(&tree, &checked, &mut Vec::new()));
      for bad in [
        after.replace("#if X", "#if Y"),
        after.replace("using B;", "using C;"),
        after.replace("#endif\n", "#endif "),
        after.replace(";\n#if", "; #if"),
        after.replace("using B;", "using B;\n#else\nusing E;"),
      ] {
        assert!(!buffers.simple_edits(&tree, &bad), "{bad}");
      }
    }
  }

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
  fn replaces_longer_and_shorter_branches_in_place() {
    let statements = "F(1, 2, 3);\n".repeat(256);
    let text =
      format!("#if BIG\n{statements}#else\nF();\n#endif\nG($\"a {{$\"b {{1}}\"}}\"); // end\n");
    let mut buffers = Buffers::default();
    let mut before = Tree::default();
    let mut after = Tree::default();
    parse(&text, &[], &mut before, &mut buffers).unwrap();
    for symbols in [&["BIG"][..], &[], &["BIG"]] {
      branch(&text, symbols, &mut after, &mut buffers, &before).unwrap();
      assert_eq!(after.dump(), dump(&text, symbols));
      std::mem::swap(&mut before, &mut after);
    }
  }

  #[test]
  fn rescans_multiple_interpolations_without_losing_the_original_offsets() {
    let mut tree = Tree::default();
    let mut buffers = Buffers::default();
    let input = r#"F($"first {G(1,2)}", $"second {H($"nested {x}",3)}", $"third {G(4,5)}");"#;
    let output = r#"F($"first {G(1, 2)}", $"second {H($"nested {x}", 3)}", $"third {G(4, 5)}");"#;
    parse(input, &[], &mut tree, &mut buffers).unwrap();
    assert!(buffers.simple_edits(&tree, output));
    assert!(!buffers.simple_edits(&tree, &output.replace("4, 5", "4, 6")));
    assert!(!buffers.simple_edits(&tree, &output.replace(", 3)}", ", 3)")));
    assert!(buffers.simple_edits(&tree, output));
  }

  #[test]
  fn counts_long_lists_and_leading_trivia() {
    let mut tree = Tree::default();
    let mut buffers = Buffers::default();
    for count in [254, 255, 256, 1024] {
      let source = format!(
        "{}using /* keep */ A;\n{}class C {{}}",
        "\n".repeat(count),
        "using B;\n".repeat(count - 1)
      );
      parse(&source, &[], &mut tree, &mut buffers).unwrap();
      let list = tree.root().node_at(1).unwrap();
      assert_eq!(list.slot_count(), count);
      assert_eq!(tree.root().list_at(1).len(), count);
      assert_eq!(list.node_at(count - 1).unwrap().text(), "using B;");
      assert!(list.slot(count).is_absent());
      let first = tree.root().first_token();
      assert_eq!(first.leading_trivia().len(), count);
      assert!(first.trailing_trivia().any_comment());
      assert_eq!(buffers.tokens[0].trailing(&tree.trivia) as usize, count);
    }
  }

  #[test]
  fn clears_interpolation_scratch_after_a_lexer_error() {
    let mut tree = Tree::default();
    let mut buffers = Buffers::default();
    let invalid = r#"F($"value {x}", "unterminated);"#;
    assert!(parse(invalid, &[], &mut tree, &mut buffers).is_err());
    let text = r#"F($"outer {$"inner {42}"}", $"{x + 1}");"#;
    parse(text, &[], &mut tree, &mut buffers).unwrap();
    let mut fresh = Tree::default();
    parse(text, &[], &mut fresh, &mut Buffers::default()).unwrap();
    assert_eq!(tree.dump(), fresh.dump());
  }

  #[test]
  fn checks_edits_without_changing_the_tree() {
    let mut tree = Tree::default();
    let mut buffers = Buffers::default();
    for (before, after) in [
      ("class A{void M(){F(x,y);}}", "class A\n{\n    void M() { F(x, y); }\n}\n"),
      ("var s = \"\"\"\n  a\n  \"\"\";", "var s = \"\"\"\r\n    a\r\n    \"\"\";"),
      (
        "F($\"\"\"\n  a {x}\n  {y} b\n  \"\"\");",
        "F($\"\"\"\r\n    a {x}\r\n    {y} b\r\n    \"\"\");",
      ),
      ("F($\"a {G(1,2):X}\");", "F($\"a {G(\n    1, 2\n):X}\");"),
      ("F($$\"\"\"\n  {{G(1,2)}}\n  \"\"\");", "F($$\"\"\"\n    {{G(1, 2)}}\n    \"\"\");"),
      ("F(/* keep */x);", "F( /* keep */\n    x);"),
      ("F(x ? a : b);", "F(x\n    ?\n        a\n    : b);"),
      (
        "using Z;\nusing A;\n#if X\nusing B;\n#endif\nusing C;",
        "using A;\nusing Z;\n#if X\nusing B;\n#endif\nusing C;",
      ),
      ("F(); // café — keep  \nG();", "F(); // café — keep\r\n    G();"),
      (
        "// Header\n#pragma warning disable CS0168\nF();",
        "// Header\n\n#pragma warning disable CS0168\n\nF();",
      ),
      ("#if X\nF();\n#endif\n", "  #if X\nF();\n#endif"),
      ("F(a. b);", "F(a.b);"),
      ("class C { void\nM(A\na) {} }", "class C { void M(A a) {} }"),
      ("F(  x,\r\n   y );", "F(x,y);"),
      ("F(a && b);", "F(a\n    && b);"),
      ("var x = new[] { 1, 2 };", "var x = new[] { 1, 2, };"),
      ("var x = new C { A = 1 };", "var x = new C { A = 1, };"),
      ("var x = new C { 1, 2 };", "var x = new C { 1, 2, };"),
      ("var x = new { A = 1 };", "var x = new { A = 1, };"),
      ("var x = a with { A = 1 };", "var x = a with { A = 1, };"),
      ("int[] x = [1, 2];", "int[] x = [1,\n    2,\n];"),
      ("var x = i switch { _ => 1 };", "var x = i switch { _ => 1, };"),
      ("enum E { A, B }", "enum E { A, B, }"),
      ("using Z;\nusing A;\nusing A;", "using A;\nusing A;\nusing Z;"),
      ("F(x); // keep\n G(y);", "F(x);  // keep\n    G(y);"),
      (
        "F();\n#pragma warning disable CS0168\nG();",
        "F();\n\n#pragma warning disable CS0168\nG();",
      ),
      ("using Z = A.B;\nusing A;", "using A;\nusing Z = A.B;"),
      ("F(a ? b : c);", "F(a\n    ? b\n    : c);"),
      ("F(a.b);", "F(a\n    .b);"),
      ("C<A<B> > x;", "C<A<B>> x;"),
      ("F($\"{1}\", 2);", "F($\"{1}\",\n    2);"),
    ] {
      for (left, right) in [(before, after), (after, before)] {
        parse(left, &[], &mut tree, &mut buffers).unwrap();
        assert!(buffers.simple_edits(&tree, right), "{left} -> {right}");
        let mut checked = Tree::default();
        parse(right, &[], &mut checked, &mut Buffers::default()).unwrap();
        assert!(
          super::super::verify::equivalent(&tree, &checked, &mut Vec::new()),
          "{left} -> {right}"
        );
      }
    }
  }

  #[test]
  fn leaves_uncertain_edits_to_full_verification() {
    let mut tree = Tree::default();
    let mut buffers = Buffers::default();
    for (before, after) in [
      ("F($\"\"\"\n  a {x}\n  \"\"\");", "F($\"\"\"\n a {y}\n \"\"\");"),
      ("F($\"\"\"\n  a {x}\n  \"\"\");", "F($\"\"\"\n b {x}\n \"\"\");"),
      ("F(\"\"\"\n  a\n  \"\"\");", "F(\"\"\"\n a\n   \"\"\");"),
      ("F(\"\"\"\n  a\n  \"\"\");", "F(\"\"\"\n a\n \"\"\"u8);"),
      ("#if X\nF();\n#endif\n", "#if X\nG();\n#endif\n"),
      ("F();\n#if X\n#endif\nG();", "F(); #if X\n#endif\nG();"),
      ("F(); // keep\u{2028}G();", "F(); // keep G();"),
      ("F($\"{G(1,2):X}\");", "F($\"{G(1, 2):Y}\");"),
      ("F($\"{a >> b}\");", "F($\"{a > > b}\");"),
      ("F($\"{G(1,2)}\");", "F($\"{G(1, 2, 3)}\");"),
      ("F($\"{G(1, 2)}\");", "F($\"{G(1)}\");"),
      (r#"F($"{$"inner {x}"}");"#, r#"F($"{$"inner {y}"}");"#),
      ("F( /* keep */ a);", "F( /* edit */ a);"),
      ("F(a / /* keep */ b);", "F(a //* keep */ b);"),
      ("class C { int? x, y; }", "class C { int?\nx, y; }"),
      ("F(a,b);", "F(a, c);"),
      ("F(a + +b);", "F(a ++b);"),
      ("F(a.b);", "F(a.\nb);"),
      ("class C { int x; }", "class C { int\nx; }"),
      ("F(a,b);", "F(a, b); G();"),
      ("F(a,b);", "F(a, b)"),
      ("F(a + +b);", "F(a++b);"),
      ("F(a >> b);", "F(a > > b);"),
      ("F(a..b);", "F(a. .b);"),
      ("F(\"( x )\");", "F(\"(x)\");"),
      ("F($\"{x} ( y )\");", "F($\"{x} (y)\");"),
      ("F(/* ( x ) */y);", "F(/* (x) */y);"),
      ("#if X\nF( x );\n#endif\nG();", "#if X\nF(x);\n#endif\nG();"),
      ("class C {}", "class C {,}"),
      ("if (x) { M(); }", "if (x) { M();, }"),
      ("var x = new C { };", "var x = new C {, };"),
      ("int[] x = [1, 2];", "int[] x = [1, 2,,];"),
      ("int[] x = [1, 2];", "int[] x = [1, 3,];"),
      ("var d = new D { {1, 2} };", "var d = new D { {1, 2,} };"),
      ("F(x);", "F(x,);"),
      ("using Z;\nusing A;\nusing A;", "using A;\nusing Z;\nusing Z;"),
      ("using Z;\n// keep\nusing A;", "using A;\n// keep\nusing Z;"),
      (
        "using Z;\n#if X\nusing T;\n#endif\nusing A;",
        "using A;\n#if X\nusing T;\n#endif\nusing Z;",
      ),
      ("F(a / // keep\n b);", "F(a /// keep\n b);"),
      ("F(x); // keep\n G(y);", "F(x); // keep G(y);"),
      ("F(x); // keep\n G(y);", "F(x); // edit\n G(y);"),
      ("F(a > b);", "F(a >= b);"),
      ("#pragma warning disable CS0168\nF();", "#pragma warning disable CS0169\nF();"),
      ("var x = [1, // last\n];", "var x = [1 // last\n];"),
      ("F(a >> b);", "F(a>\n> b);"),
      ("int? x;", "int?\nx;"),
      ("F($\"{x + 1}\");", "F($\"{x + 2}\");"),
      ("F(\"\"\"\n    text\n    \"\"\");", "F(\"\"\"\n    other\n    \"\"\");"),
    ] {
      parse(before, &[], &mut tree, &mut buffers).unwrap();
      assert!(!buffers.simple_edits(&tree, after), "{before} -> {after}");
    }
  }

  #[test]
  fn distinguishes_calls_from_lambdas_with_a_return_type() {
    for (expr, kind) in [
      ("A.B()", "InvocationExpression"),
      ("A.B(x)", "InvocationExpression"),
      ("A.B(1)", "InvocationExpression"),
      ("A.B () => 1", "ParenthesizedLambdaExpression"),
      ("A.B (x) => x", "ParenthesizedLambdaExpression"),
      ("A.B (int x) => x", "ParenthesizedLambdaExpression"),
    ] {
      let source = format!("var value = {expr};");
      assert!(dump(&source, &[]).contains(kind), "{expr}");
    }
  }

  #[test]
  fn keeps_errors_when_retrying_await_as_an_expression() {
    for (source, expected) in [
      ("class C { void M() { await Method(var", 37),
      ("class C { void M() { await Method().ConfigureAwait( var false ); } }", 56),
    ] {
      let error = parse(source, &[], &mut Tree::default(), &mut Buffers::default()).unwrap_err();
      let Error::Syntax { at, message } = error else { panic!("{error:?}") };
      assert_eq!(at, expected, "{source}");
      assert_eq!(message, "Unexpected token", "{source}");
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
  fn flatten(
    text: &str,
    trivia: &[TriviaData],
    tokens: &[Lexed],
    lexer: &lexer::Scratch,
  ) -> Vec<String> {
    fn walk(
      (lexer, tokens): (&lexer::Scratch, &[Lexed]),
      at: usize,
      outer: usize,
      text: &str,
      trivia: &[TriviaData],
      out: &mut Vec<String>,
      pending: &mut Option<std::ops::Range<u32>>,
    ) {
      let token = tokens[at];
      if token.kind == SyntaxKind::InterpolatedStringToken {
        let mut part = outer + lexer.first_part(token);
        loop {
          let kind = tokens[part].kind;
          walk((lexer, tokens), part, outer, text, trivia, out, pending);
          part += 1;
          if matches!(
            kind,
            SyntaxKind::InterpolatedStringEndToken | SyntaxKind::InterpolatedRawStringEndToken
          ) {
            return;
          }
        }
      }
      if token.kind == SyntaxKind::EndOfFileToken && at >= outer {
        *pending = Some(token.leading..token.trailing(trivia));
        return;
      }
      let mut line = format!(
        "{} {:?}",
        token.kind.name(),
        &text[token.start as usize..(token.start + token.len) as usize]
      );
      let leading = pending.take().unwrap_or(token.leading..token.trailing(trivia));
      show(text, trivia, leading, '<', &mut line);
      show(text, trivia, token.trailing(trivia)..token.end, '>', &mut line);
      out.push(line);
    }
    let mut out = Vec::new();
    let mut pending = None;
    let outer = tokens.iter().position(|t| t.kind == SyntaxKind::EndOfFileToken).unwrap() + 1;
    for at in 0..outer {
      walk((lexer, tokens), at, outer, text, trivia, &mut out, &mut pending);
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
        let scratch = std::mem::take(&mut lexer.scratch);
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
        let actual = flatten(&text, &trivia, &tokens, &scratch);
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
