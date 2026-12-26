//! CSharpier's printer: its `SyntaxPrinter`, from Roslyn's syntax nodes to docs, which it writes into a stream as it
//! goes: each printer writes one doc. Each file ports the CSharpier file of the same name, and each function the
//! method of the same name.

mod argument_list_like_syntax;
mod argument_list_with_trailing_lambda;
mod attribute_lists;
mod constraint_clauses;
mod csharpier_ignore;
mod extra_new_lines;
mod members_with_forced_lines;
mod modifiers;
mod namespace_like_printer;
mod node;
mod optional_braces;
mod right_hand_side;
mod separated_syntax_list;
mod syntax_node_extensions;
mod syntax_node_printers;
mod token;
mod trailing_comma;
mod unhandled_node;
mod using_directives;

use super::doc::{self, Doc, GroupId, Kind, Line, PrintOptions, Stream};
use super::syntax::{Tree, Trivia};
use crate::Error;
use bumpalo::Bump;
use bumpalo::collections::Vec as BumpVec;
pub(super) use modifiers::get_index as modifier_index;
#[cfg(tidy_bench)]
use rustc_hash::FxHashMap;
pub(super) use token::{is_raw_whitespace, raw_string_value_lines, split_lines};

/// The arena and the doc buffers of the printers, which a `Formatter` keeps between files.
#[derive(Default)]
pub(crate) struct Buffers {
  bump: Bump,
  doc: doc::Buffers,
}

/// The largest arena that a `Formatter` keeps between files.
const ARENA_LIMIT: usize = 64 << 20;

/// Prints `tree` into `output`.
pub(crate) fn print(
  tree: &Tree,
  options: &PrintOptions<'_>,
  output: &mut String,
  buffers: &mut Buffers,
) -> Result<(), Error> {
  buffers.bump.reset();
  let result = print_in(&buffers.bump, &mut buffers.doc, tree, options, output);
  // Keeps the arena for the next file, unless a huge file made it huge.
  if buffers.bump.allocated_bytes() > ARENA_LIMIT {
    buffers.bump = Bump::new();
  }
  result
}

fn print_in(
  bump: &Bump,
  buffers: &mut doc::Buffers,
  tree: &Tree,
  options: &PrintOptions<'_>,
  output: &mut String,
) -> Result<(), Error> {
  // Texts come from the text and the printers, which are ASCII.
  let mut stream = buffers.stream(tree.text().is_ascii());
  // Estimate one and a half ops per token and less text in the stream than the
  // output, which also includes indentation. Bound whitespace-heavy inputs.
  let count = tree.tokens.len().min(super::RESERVE_LIMIT).next_power_of_two();
  let bytes = tree.text().len().min(8 * count).next_power_of_two();
  stream.reserve(count + count / 2, bytes / 2);
  output.reserve(bytes);
  let mut context = Context::new(bump, stream, options.end_of_line, tree.text());
  node::print(tree.root(), &mut context);
  if context.stack.ran_out() {
    return Err(Error::TooDeep);
  }
  buffers.print(context.out, options, output);
  Ok(())
}

/// The doc of `tree`, as CSharpier's `DocSerializer` writes it for `IncludeDocTree`: after printing, which turns the
/// lines in `ForceFlat` into spaces.
#[cfg(tidy_bench)]
pub(crate) fn serialize(tree: &Tree) -> String {
  let bump = Bump::new();
  let text = tree.text();
  let line_ending = match text.find('\n') {
    Some(at) if text[..at].ends_with('\r') => "\r\n",
    _ => "\n",
  };
  let mut context = Context::new(&bump, doc::marked_stream(), line_ending, text);
  context.group_names = Some(Vec::new());
  node::print(tree.root(), &mut context);
  let names = context.group_names.take().unwrap_or_default();
  doc::serialize(context.out, &names)
}

/// CSharpier's `CSharpPrintingContext`, and the stream that the printers write.
pub(crate) struct Context<'a> {
  pub bump: &'a Bump,
  pub out: Stream,
  /// `LineEnding`.
  pub line_ending: &'a str,
  pub state: State<'a>,
  stack: crate::stack::Stack,
  depth: u32,
  /// Whether the text has `csharpier-ignore` comments: if not, nodes needn't be checked for them.
  pub ignores: bool,
  next_id: u32,
  #[cfg(tidy_bench)]
  group_numbers: FxHashMap<&'static str, u32>,
  #[cfg(tidy_bench)]
  next_group: u32,
  #[cfg(tidy_bench)]
  group_names: Option<Vec<&'a str>>,
}

/// `PrintingContextState`.
#[derive(Default)]
pub(crate) struct State<'a> {
  pub next_trivia_needs_line: bool,
  pub in_interpolated_string: bool,
  /// `TrailingComma`: a trailing comment, and the comma to print before it.
  pub trailing_comma: Option<(Trivia<'a>, trailing_comma::Comma)>,
}

impl<'a> Context<'a> {
  fn new(bump: &'a Bump, out: Stream, line_ending: &str, text: &str) -> Self {
    Context {
      bump,
      out,
      line_ending: bump.alloc_str(line_ending),
      state: State::default(),
      stack: crate::stack::Stack::new(),
      depth: 0,
      ignores: crate::strings::index_of(text.as_bytes(), b"csharpier-ignore").is_some(),
      next_id: 0,
      #[cfg(tidy_bench)]
      group_numbers: FxHashMap::default(),
      #[cfg(tidy_bench)]
      next_group: 0,
      #[cfg(tidy_bench)]
      group_names: None,
    }
  }

  /// Check the stack periodically as the parser does. Most nodes are shallow.
  #[inline]
  fn enter_node(&mut self) -> bool {
    if self.depth & 31 == 0 && !self.stack.has_room() {
      return false;
    }
    self.depth += 1;
    true
  }

  /// A copy of `text` in the arena.
  pub fn str(&self, text: &str) -> &'a str {
    self.bump.alloc_str(text)
  }

  /// An empty list in the arena.
  pub fn vec<T>(&self, capacity: usize) -> BumpVec<'a, T> {
    BumpVec::with_capacity_in(capacity, self.bump)
  }

  // ───── leaves ─────

  /// `StringDoc`.
  #[inline]
  pub fn text(&mut self, text: &str) {
    self.out.text(text);
  }

  /// `Doc.Null`.
  #[inline]
  pub fn null(&mut self) {
    self.out.null();
  }

  /// `Doc.Line`.
  #[inline]
  pub fn line(&mut self) {
    self.out.line(Line::Line);
  }

  /// `Doc.SoftLine`.
  #[inline]
  pub fn soft_line(&mut self) {
    self.out.line(Line::Soft);
  }

  /// `Doc.HardLine`.
  #[inline]
  pub fn hard_line(&mut self) {
    self.out.line(Line::Hard);
  }

  /// A leaf doc, or a piece, again.
  #[inline]
  pub fn emit(&mut self, doc: Doc<'_>) {
    self.out.emit(doc);
  }

  /// Leaf docs, or pieces.
  pub fn emit_all(&mut self, docs: &[Doc<'_>]) {
    for doc in docs {
      self.out.emit(*doc);
    }
  }

  pub fn break_parent(&mut self) {
    self.out.break_parent();
  }

  // ───── containers ─────

  /// `Doc.Concat`: what `f` writes, none of which is `Doc.Null` and one of which is itself.
  #[inline]
  pub fn concat<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
    let begun = self.out.open_concat(Kind::Concat);
    let result = f(self);
    self.out.close_concat(begun);
    result
  }

  /// A concat that stays one when CSharpier removes its items.
  pub fn kept_concat<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
    let begun = self.out.open_concat(Kind::Kept);
    let result = f(self);
    self.out.close_concat(begun);
    result
  }

  /// `Doc.Group` of what `f` writes.
  #[inline]
  pub fn group<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
    self.group_with_id(GroupId::NONE, f)
  }

  /// `Doc.GroupWithId`.
  #[inline]
  pub fn group_with_id<R>(&mut self, id: GroupId, f: impl FnOnce(&mut Self) -> R) -> R {
    let open = self.out.open_group(id);
    let result = f(self);
    self.out.close_group(open);
    result
  }

  /// `Doc.Indent`.
  #[inline]
  pub fn indent<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
    let open = self.out.open_indent();
    let result = f(self);
    self.out.close_indent(open);
    result
  }

  /// `Doc.IndentIf`.
  #[inline]
  pub fn indent_if<R>(&mut self, condition: bool, f: impl FnOnce(&mut Self) -> R) -> R {
    if condition { self.indent(f) } else { f(self) }
  }

  /// `Doc.IfBreak(breakContents, flatContents, groupId)`.
  pub fn if_break(
    &mut self,
    id: GroupId,
    break_contents: impl FnOnce(&mut Self),
    flat_contents: impl FnOnce(&mut Self),
  ) {
    let open = self.out.open_if_break(id);
    break_contents(self);
    let open = self.out.flat(open);
    flat_contents(self);
    self.out.close_if_break(open);
  }

  /// `Doc.IndentIfBreak`.
  pub fn indent_if_break<R>(&mut self, id: GroupId, f: impl FnOnce(&mut Self) -> R) -> R {
    let open = self.out.open_indent_if_break(id);
    let result = f(self);
    self.out.close_indent_if_break(open);
    result
  }

  /// `Doc.ForceFlat`.
  pub fn force_flat<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
    let open = self.out.open_force_flat();
    let result = f(self);
    self.out.close_force_flat(open);
    result
  }

  /// `Doc.AlwaysFits`.
  pub fn always_fits<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
    let open = self.out.open_always_fits();
    let result = f(self);
    self.out.close_always_fits(open);
    result
  }

  /// `Doc.ConditionalGroup`: each option is an `option`.
  pub fn conditional_group(&mut self, f: impl FnOnce(&mut Self)) {
    let at = self.out.open_conditional();
    f(self);
    self.out.close_conditional(at);
  }

  /// An option of a conditional group.
  pub fn option(&mut self, f: impl FnOnce(&mut Self)) {
    let open = self.out.open_part();
    f(self);
    self.out.close_part(open);
  }

  /// The doc that `f` writes, to the side: a piece to `emit` later, once or more.
  pub fn piece(&mut self, f: impl FnOnce(&mut Self)) -> Doc<'a> {
    let open = self.out.open_piece();
    f(self);
    Doc::Piece(self.out.close_piece(open))
  }

  /// A piece written in a `ForceFlat`, whose lines it may turn into texts.
  pub fn flat_piece(&mut self, f: impl FnOnce(&mut Self)) -> Doc<'a> {
    let open = self.out.open_flat_piece();
    f(self);
    Doc::Piece(self.out.close_flat_piece(open))
  }

  /// Where tidy prints a token out of CSharpier's order, which prints the same unless a token is to take the line
  /// that `NextTriviaNeedsLine` asks for.
  #[inline]
  pub fn check_order(&self) {
    debug_assert!(!self.state.next_trivia_needs_line, "a token printed out of CSharpier's order");
  }

  /// `DocUtilities.ContainsBreak`.
  pub fn contains_break(&self, doc: Doc<'_>) -> bool {
    match doc {
      Doc::Piece(piece) => self.out.contains_break(piece),
      Doc::Line(line) => line.is_hard(),
      Doc::BreakParent => true,
      _ => false,
    }
  }

  /// `DocUtilities.RemoveInitialDoubleHardLine` of the doc that `f` writes.
  pub fn remove_initial_double_hard_line<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
    let begun = self.out.begin_scan(false);
    let result = f(self);
    self.out.end_scan(begun);
    result
  }

  /// `DocUtilities.RemoveInitialDoubleHardLine` of a list of docs, which `f` writes, and then `Doc.Concat` of them.
  pub fn remove_initial_double_hard_line_list<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
    let begun = self.out.begin_scan(true);
    let result = f(self);
    self.out.end_scan(begun);
    result
  }
  /// `GroupFor`: `value` with a number, `"LambdaArguments #2"`.
  #[inline]
  pub fn group_for(&mut self, value: &'static str) -> GroupId {
    let id = self.next_id;
    self.next_id += 1;
    #[cfg(tidy_bench)]
    if let Some(names) = &mut self.group_names {
      let number = self.group_numbers.entry(value).or_default();
      *number += 1;
      let number = *number;
      let name = Self::numbered(self.bump, value, " #", number);
      names.push(name);
    }
    let _ = value;
    GroupId(id)
  }

  /// `prefix`, `infix` and `number`, in the arena.
  #[cfg(tidy_bench)]
  fn numbered(bump: &'a Bump, prefix: &str, infix: &str, number: u32) -> &'a str {
    let mut digits = [0u8; 10];
    let mut at = digits.len();
    let mut rest = number;
    loop {
      at -= 1;
      digits[at] = b'0' + (rest % 10) as u8;
      rest /= 10;
      if rest == 0 {
        break;
      }
    }
    let mut text =
      bumpalo::collections::String::with_capacity_in(prefix.len() + infix.len() + 10, bump);
    text.push_str(prefix);
    text.push_str(infix);
    text.extend(digits[at..].iter().map(|it| *it as char));
    text.into_bump_str()
  }

  /// `Doc.NextGroupId()`, after `prefix`.
  #[inline]
  pub fn next_group_id(&mut self, prefix: &str) -> GroupId {
    let id = self.next_id;
    self.next_id += 1;
    #[cfg(tidy_bench)]
    if let Some(names) = &mut self.group_names {
      self.next_group += 1;
      let name = Self::numbered(self.bump, prefix, "Group_", self.next_group);
      names.push(name);
    }
    let _ = prefix;
    GroupId(id)
  }
}

/// What the printers use.
mod prelude {
  pub(super) use super::super::doc::{CommentType, Doc, Docs, GroupId, Line, dotnet_trim};
  pub(super) use super::super::syntax::{
    Node, SeparatedList, SyntaxKind, SyntaxList, Token, TokenList, Trivia, TriviaList, Typed,
    nodes, nodes::*,
  };
  pub(super) use super::syntax_node_printers::*;
  pub(super) use super::{
    Context, argument_list_like_syntax, argument_list_with_trailing_lambda, attribute_lists,
    constraint_clauses, csharpier_ignore, extra_new_lines, members_with_forced_lines, modifiers,
    namespace_like_printer, node, optional_braces, right_hand_side, separated_syntax_list, token,
    trailing_comma, unhandled_node, using_directives,
  };
  pub(super) use smallvec::SmallVec;
}
