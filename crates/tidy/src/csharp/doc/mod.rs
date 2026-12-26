//! CSharpier's docs (`DocTypes`) and its printer (`DocPrinter`, `DocFitter` and `PropagateBreaks`), ported as they are:
//! CSharpier's printer differs from Prettier's, with comments, directives, regions and trimming of its own.
//!
//! The printers write a doc as a flat stream of ops, in order, as they walk the syntax tree: a container is opened,
//! its contents are written, and it is closed. Where CSharpier looks at a doc or changes it after making it, the
//! stream keeps track of what it needs as it is written, or the printers keep a doc to the side, as a piece that
//! is placed later, once or more.

use bumpalo::collections::Vec as BumpVec;

/// A group identifier: a dense index into `Printer::group_modes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupId(pub(crate) u32);

impl GroupId {
  pub const NONE: GroupId = GroupId(NONE);
}

/// A line, CSharpier's `LineDoc` and its kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::enum_variant_names, reason = "CSharpier's names")]
pub enum Line {
  /// `Doc.Line`: a space when flat.
  Line,
  /// `Doc.SoftLine`: nothing when flat.
  Soft,
  /// `Doc.HardLine`.
  Hard,
  /// `Doc.HardLineNoTrim`: keeps the whitespace before it.
  HardNoTrim,
  /// `Doc.HardLineForTrivia`.
  HardForTrivia,
  /// `Doc.HardLineIfNoPreviousLine`: nothing right after a line break.
  HardIfNoPreviousLine,
  /// `Doc.HardLineIfNoPreviousLineForTrivia`.
  HardIfNoPreviousLineForTrivia,
  /// `Doc.LiteralLine`: a line break without an indent.
  Literal,
}

impl Line {
  /// Whether it is a `HardLine` or a `LiteralLine`: CSharpier's `LineType.Hard`.
  pub fn is_hard(self) -> bool {
    !matches!(self, Line::Line | Line::Soft)
  }

  /// Whether it is a `HardLine` (not a `LiteralLine`).
  pub fn is_hard_line(self) -> bool {
    self.is_hard() && self != Line::Literal
  }

  fn is_for_trivia(self) -> bool {
    matches!(self, Line::HardForTrivia | Line::HardIfNoPreviousLineForTrivia)
  }

  fn squash(self) -> bool {
    matches!(self, Line::HardIfNoPreviousLine | Line::HardIfNoPreviousLineForTrivia)
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentType {
  SingleLine,
  MultiLine,
}

/// A doc that the printers keep, to write or look at later: a leaf, or a piece of the stream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Doc<'a> {
  /// `Doc.Null`.
  #[default]
  Null,
  /// `StringDoc`.
  Text(&'a str),
  /// `Doc.Directive`: a `StringDoc` that doesn't count when measuring.
  Directive(&'a str),
  Line(Line),
  BreakParent,
  Trim,
  LeadingComment(&'a str, CommentType),
  TrailingComment(&'a str, CommentType),
  /// `Doc.BeginRegion`, or `Doc.EndRegion` if `true`.
  Region(&'a str, bool),
  /// A doc written to the side of the stream.
  Piece(Piece),
}

impl<'a> Doc<'a> {
  pub const LINE: Doc<'a> = Doc::Line(Line::Line);
  pub const SOFT_LINE: Doc<'a> = Doc::Line(Line::Soft);
  pub const HARD_LINE: Doc<'a> = Doc::Line(Line::Hard);
  pub const HARD_LINE_NO_TRIM: Doc<'a> = Doc::Line(Line::HardNoTrim);
  pub const HARD_LINE_FOR_TRIVIA: Doc<'a> = Doc::Line(Line::HardForTrivia);
  pub const HARD_LINE_IF_NO_PREVIOUS_LINE: Doc<'a> = Doc::Line(Line::HardIfNoPreviousLine);
  pub const HARD_LINE_IF_NO_PREVIOUS_LINE_FOR_TRIVIA: Doc<'a> =
    Doc::Line(Line::HardIfNoPreviousLineForTrivia);
  pub const LITERAL_LINE: Doc<'a> = Doc::Line(Line::Literal);

  pub fn is_null(self) -> bool {
    matches!(self, Doc::Null)
  }

  /// `is HardLine`.
  pub fn is_hard_line(self) -> bool {
    matches!(self, Doc::Line(line) if line.is_hard_line())
  }
}

/// A doc written to the side of the stream, which only calls reach: the ops `at..at + len`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
  at: u32,
  len: u32,
  /// Whether it has ops whose printing a group's mode changes.
  effects: bool,
}

/// A list of docs in the arena.
pub type Docs<'a> = BumpVec<'a, Doc<'a>>;

/// No group id, and no op.
const NONE: u32 = u32::MAX;

/// Punctuation accounts for about half of the runs. Give the common
/// one-byte copy a known size in both the stream and the final output.
#[inline]
fn append_text(output: &mut String, text: &str) {
  if text.len() == 1 {
    output.push_str(&text[..1]);
  } else {
    output.push_str(text);
  }
}

/// A text in `Stream::buf`.
#[derive(Clone, Copy, Debug)]
struct Span {
  start: u32,
  len: u32,
}

/// Texts next to each other, measured once: they print and measure as their concatenation does.
#[derive(Clone, Copy, Debug)]
struct Run {
  /// Byte range in `Stream::buf`.
  start: u32,
  /// Its length in bytes, CSharpier's `outputLength`.
  len: u32,
  /// `GetPrintedWidth`.
  width: u32,
}

/// An op of the flat stream that a doc is written as. A container's contents are the ops after it, up to `len` ops
/// from it; concats are gone, and texts next to each other are one run.
///
/// CSharpier's `DocPrinter` and `DocFitter` walk the tree of docs, a command for each doc; here they walk ranges of
/// ops, and measure each run of texts once, which prints and measures the same. A doc in the tree more than once is
/// written once, and called where it is again.
#[derive(Clone, Copy, Debug)]
enum Op {
  Text(Run),
  /// As `Text`, but ends with a space or tab that `Trim` can remove.
  Padded(Run),
  /// `Doc.Text("")`: it prints nothing, but `PropagateBreaks` sees it.
  Empty,
  Directive(Span),
  /// A line, and whether it is an item of a concat, which `PropagateBreaks` turns into a text in a `ForceFlat`.
  Line(Line, bool),
  Trim,
  BreakParent,
  Group {
    len: u32,
    id: u32,
    broken: bool,
    visited: bool,
  },
  /// A group without lines, `IfBreak`s, ids or comments: it prints the same in any mode, and its contents are
  /// walked in place. All it does is `shouldRemeasure = false`, as `ProcessGroup` does whatever it chooses.
  Plain {
    len: u32,
    broken: bool,
    visited: bool,
  },
  /// A group of text, lines and indentation whose flat spelling is one
  /// contiguous run of ASCII. Keep the ops too, for its broken layout.
  FlatGroup {
    len: u32,
    text: Span,
    visited: bool,
  },
  /// A conditional group, whose contents are a `Part` for each of its options, the first its contents.
  Conditional {
    len: u32,
    broken: bool,
    visited: bool,
  },
  Part {
    len: u32,
  },
  Indent {
    len: u32,
  },
  /// Its break contents, then its flat contents from `flat` on.
  IfBreak {
    len: u32,
    flat: u32,
    id: u32,
  },
  /// `IndentIfBreak`: its contents, indented if the group breaks.
  IndentIfBreak {
    len: u32,
    id: u32,
  },
  ForceFlat {
    len: u32,
  },
  AlwaysFits {
    len: u32,
  },
  LeadingComment(Span, CommentType),
  /// A trailing comment, and its type for the serializer.
  TrailingComment(Span, #[cfg_attr(not(tidy_bench), allow(dead_code))] CommentType),
  /// `Doc.BeginRegion`, or `Doc.EndRegion` if `true`.
  Region(Span, bool),
  /// The ops `at..at + len`, here.
  Call {
    at: u32,
    len: u32,
  },
  /// Ops that only calls reach.
  Detached {
    len: u32,
  },
  /// A concat, for the serializer only.
  Concat {
    len: u32,
  },
  /// `Doc.Null`, for the serializer only.
  Null,
  /// Nothing: a concat of one doc, for the serializer only.
  Hidden,
}

const _: () = assert!(std::mem::size_of::<Op>() <= 16);

impl Op {
  /// How many ops it takes, with its contents.
  fn len(self) -> u32 {
    match self {
      Op::Group { len, .. }
      | Op::Plain { len, .. }
      | Op::FlatGroup { len, .. }
      | Op::Conditional { len, .. }
      | Op::Part { len }
      | Op::Indent { len }
      | Op::IfBreak { len, .. }
      | Op::IndentIfBreak { len, .. }
      | Op::ForceFlat { len }
      | Op::AlwaysFits { len }
      | Op::Detached { len }
      | Op::Concat { len } => len,
      _ => 1,
    }
  }

  fn set_len(&mut self, new: u32) {
    match self {
      Op::Group { len, .. }
      | Op::Plain { len, .. }
      | Op::FlatGroup { len, .. }
      | Op::Conditional { len, .. }
      | Op::Part { len }
      | Op::Indent { len }
      | Op::IfBreak { len, .. }
      | Op::IndentIfBreak { len, .. }
      | Op::ForceFlat { len }
      | Op::AlwaysFits { len }
      | Op::Detached { len }
      | Op::Concat { len } => *len = new,
      _ => unreachable!("not a container"),
    }
  }
}

mod dotnet;
mod print;
mod propagate;
#[cfg(tidy_bench)]
mod serialize;
mod stream;
mod width;

pub use dotnet::{dotnet_trim, is_dotnet_whitespace, read_lines};
pub(crate) use print::{Buffers, PrintOptions};
#[cfg(tidy_bench)]
pub(crate) use serialize::{marked_stream, serialize};
pub(crate) use stream::{Kind, Stream};
pub use width::{leading_indentation, width};
