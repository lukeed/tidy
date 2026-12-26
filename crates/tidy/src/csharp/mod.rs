//! C# as CSharpier 1.4.3 formats it, with a port of its printer, over a parser that builds Roslyn's syntax trees.
//!
//! ```text
//! text ─ parse::parse ─→ syntax::Tree ─ print::print ─→ doc::Stream ─ doc::print ─→ String
//! ```
//!
//! As CSharpier does, the formatted text is parsed and printed again with each set of preprocessor symbols that
//! turns on a branch of its `#if` directives, so the code in every branch is formatted. See `readme.md`.

pub(crate) mod doc;
mod parse;
mod preprocessor;
mod print;
mod syntax;
mod verify;

use crate::Error;
use crate::doc::Eol;
use syntax::{SyntaxKind, Tree};

/// Whether the name is C#, independently of whether generated code is enabled.
pub(crate) fn is_csharp_path(path: &str) -> bool {
  let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
  name.len() > 3 && name.as_bytes()[name.len() - 3..].eq_ignore_ascii_case(b".cs")
}

/// The generated C# filenames that CSharpier skips unless generated code is enabled.
pub fn is_generated_path(path: &str) -> bool {
  let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
  if !is_csharp_path(name) {
    return false;
  }
  let stem = &name.as_bytes()[..name.len() - 3];
  stem.get(..23).is_some_and(|start| start.eq_ignore_ascii_case(b"TemporaryGeneratedFile_"))
    || [b".designer".as_slice(), b".generated", b".g", b".g.i"].iter().any(|end| {
      stem.len() >= end.len() && stem[stem.len() - end.len()..].eq_ignore_ascii_case(end)
    })
}

/// Options of the C# formatter, CSharpier's by default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
  /// `printWidth`.
  pub width: usize,
  /// `indentSize`.
  pub tab_width: usize,
  /// `useTabs`.
  pub tabs: bool,
  /// `endOfLine`: `None` is CSharpier's `auto`, the line break that the text uses first.
  pub eol: Option<Eol>,
  /// Format generated headers and, when a path is provided, generated filenames: CSharpier's `--include-generated`.
  pub generated: bool,
}

impl Default for Options {
  fn default() -> Self {
    Options { width: 100, tab_width: 4, tabs: false, eol: None, generated: false }
  }
}

/// Formats `text`.
pub fn format(text: &str, options: &Options) -> Result<String, Error> {
  Formatter::default().format(text, options).map(str::to_owned)
}

/// Bound speculative reservations and spare lexer buffers. Larger files can
/// still grow the buffers as needed (16K lexer tokens take about 512 KiB).
const RESERVE_LIMIT: usize = 16 * 1024;

/// Formats one C# text after another, reusing its buffers.
#[derive(Default)]
pub struct Formatter {
  tree: Tree,
  checked: Tree,
  pending: Vec<(u32, u32)>,
  parse: parse::Buffers,
  print: print::Buffers,
  output: String,
}

impl Formatter {
  /// Formats `text`.
  pub fn format(&mut self, text: &str, options: &Options) -> Result<&str, Error> {
    self.format_path(text, options, None)
  }

  pub(crate) fn format_path(
    &mut self,
    text: &str,
    options: &Options,
    path: Option<&str>,
  ) -> Result<&str, Error> {
    let source = text;
    let (bom, text) = crate::without_bom(text);
    self.output.clear();
    if !options.generated
      && (path.is_some_and(is_generated_path)
        || parse::begins_with_auto_generated_comment(text, &mut self.tree))
    {
      self.output.push_str(text);
      return Ok(crate::with_bom(bom, &mut self.output));
    }
    // Branch and verification passes can leave the larger tree in either buffer.
    // Start a new file in the larger one so one large input needn't grow both.
    if self.tree.tokens.capacity() < self.checked.tokens.capacity() {
      std::mem::swap(&mut self.tree, &mut self.checked);
    }
    parse::parse(text, &[], &mut self.tree, &mut self.parse)
      .map_err(|error| crate::located(error, source, false))?;
    self.print_tree(options)?;
    Ok(crate::with_bom(bom, &mut self.output))
  }

  fn print_tree(&mut self, options: &Options) -> Result<(), Error> {
    let print = print_options(options, self.tree.text());
    print::print(&self.tree, &print, &mut self.output, &mut self.print)?;
    let sets = if self.tree.has_directives { preprocessor::sets(&self.tree)? } else { Vec::new() };
    self.verify(&[])?;
    for set in sets {
      let symbols: Vec<&str> = set.iter().map(String::as_str).collect();
      std::mem::swap(&mut self.tree, &mut self.checked);
      parse::branch(&self.output, &symbols, &mut self.tree, &mut self.parse, &self.checked)?;
      self.output.clear();
      print::print(&self.tree, &print, &mut self.output, &mut self.print)?;
      self.verify(&symbols)?;
    }
    Ok(())
  }

  fn verify(&mut self, symbols: &[&str]) -> Result<(), Error> {
    if self.output == self.tree.text() || self.parse.simple_edits(&self.tree, &self.output) {
      return Ok(());
    }
    if parse::parse(&self.output, symbols, &mut self.checked, &mut self.parse).is_ok()
      && verify::equivalent(&self.tree, &self.checked, &mut self.pending)
    {
      // Keep the tree that owns the trivia of the most recent lex for the next branch.
      std::mem::swap(&mut self.tree, &mut self.checked);
      return Ok(());
    }
    Err(Error::Syntax { at: 0, message: "formatting changed the C# syntax tree".into() })
  }
}

fn is_generated_comment(kind: SyntaxKind, text: &str) -> bool {
  matches!(kind, SyntaxKind::SingleLineCommentTrivia | SyntaxKind::MultiLineCommentTrivia)
    && (text.contains("<autogenerated") || text.contains("<auto-generated"))
}

fn print_options(options: &Options, text: &str) -> doc::PrintOptions<'static> {
  doc::PrintOptions {
    width: options.width,
    indent_size: options.tab_width,
    use_tabs: options.tabs,
    end_of_line: match options.eol {
      Some(eol) => eol.text(),
      None => line_ending(text),
    },
    trim_initial_lines: true,
  }
}

/// CSharpier's `PrinterOptions.GetLineEnding` for `auto`: `\r\n` if the first line break is one, `\n` otherwise.
fn line_ending(text: &str) -> &'static str {
  match text.find('\n') {
    Some(at) if at > 0 && text.as_bytes()[at - 1] == b'\r' => "\r\n",
    _ => "\n",
  }
}

/// The parser and printer on their own, for `bench/parse` and `tests/oracle/csharp` only.
#[cfg(tidy_bench)]
pub mod bench {
  use super::*;

  /// Parses `text`, and returns its tree in the text form of `syntax::dump`.
  pub fn parse_dump(text: &str) -> Result<String, Error> {
    let mut tree = Tree::default();
    parse::parse(text, &[], &mut tree, &mut parse::Buffers::default())?;
    Ok(tree.dump())
  }

  /// Parses `text`, for the parse bench.
  pub fn parse(text: &str) -> bool {
    let mut tree = Tree::default();
    let parsed = parse::parse(text, &[], &mut tree, &mut parse::Buffers::default()).is_ok();
    std::hint::black_box(tree);
    parsed
  }

  /// Prints a tree in the text form once, without the passes for preprocessor symbols: what CSharpier prints for
  /// the tree that Roslyn parsed. `text` is the text the tree was parsed from, for its line breaks.
  pub fn print_dump(dump: &str, options: &Options) -> Result<String, String> {
    let tree = Tree::load(dump)?;
    let print = print_options(options, tree.text());
    let mut output = String::new();
    print::print(&tree, &print, &mut output, &mut print::Buffers::default())
      .map_err(|error| error.to_string())?;
    Ok(output)
  }

  /// Formats a Roslyn tree through the complete pipeline, including generated headers and branch passes.
  pub fn format_dump(dump: &str, options: &Options) -> Result<String, String> {
    let tree = Tree::load(dump)?;
    if !options.generated
      && tree
        .root()
        .leading_trivia()
        .iter()
        .any(|trivia| is_generated_comment(trivia.kind(), trivia.text()))
    {
      return Ok(tree.text().to_owned());
    }
    let mut formatter = Formatter { tree, ..Formatter::default() };
    formatter.print_tree(options).map_err(|error| error.to_string())?;
    Ok(formatter.output)
  }

  /// The doc of a tree in the text form, as CSharpier's `DocSerializer` writes it.
  pub fn doc_dump(dump: &str) -> Result<String, String> {
    let tree = Tree::load(dump)?;
    Ok(print::serialize(&tree))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn finds_csharp_files() {
    assert!(is_csharp_path("src/Program.cs"));
    assert!(is_csharp_path("A.B.CS"));
    for path in ["Form1.Designer.cs", "Api.g.cs", "x.g.i.cs", "TemporaryGeneratedFile_123.cs"] {
      assert!(is_csharp_path(path));
      assert!(is_generated_path(path));
    }
    assert!(!is_generated_path("Program.cs"));
    assert!(!is_generated_path("Api.g.ts"));
    assert!(!is_csharp_path("script.csx"));
    assert!(!is_csharp_path(".cs"));
  }

  #[test]
  fn detects_line_endings() {
    assert_eq!(line_ending("a\r\nb\n"), "\r\n");
    assert_eq!(line_ending("a\nb\r\n"), "\n");
    assert_eq!(line_ending("\r\n"), "\r\n");
    assert_eq!(line_ending("\n"), "\n");
    assert_eq!(line_ending("a"), "\n");
  }
}
