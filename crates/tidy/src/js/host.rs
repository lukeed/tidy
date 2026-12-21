//! A language that a host formats by rewriting it as TSX: tidy parses and prints the TSX, and the host's notes, by the
//! offsets where they start, say what prints in place of the TSX.

use super::base::*;
use rustc_hash::FxHashMap;

/// What prints in place of the TSX that starts at a note's offset.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Note {
  /// The head of a function: what prints in place of `async function* name<…>`.
  Head(String),
  /// The keyword of a variable declaration, of `throw`, or the label of a labeled statement.
  Keyword(String),
  /// An expression statement that is the output of a template: no `;` ends it, and none guards it.
  Output,
  /// A fragment whose children print on their own lines, without its tags.
  Region,
  /// Braces among the children of an element around `() => { … }`, whose statements print in their place.
  Statements,
  /// A statement, or braces among children, that print as this text.
  Text(String),
  /// Braces among children that print as this text at the end of the line of the child before them, as a trailing
  /// line comment does. First among children, they print on a line of their own.
  Trailing(String),
  /// An attribute `name={name}` that prints as `{name}`.
  Shorthand,
  /// An expression that keeps its parentheses.
  Parentheses,
  /// An expression statement, the one statement of a case with a `Head`, that prints on the head's line without its `;`
  /// if it fits, or else in braces.
  Inline,
}

/// The notes of a text, by the offset where each starts.
#[derive(Clone, Debug, Default)]
pub struct Notes(FxHashMap<u32, Note>);

impl Notes {
  pub fn add(&mut self, at: u32, note: Note) {
    self.0.insert(at, note);
  }

  pub(crate) fn get(&self, at: u32) -> Option<&Note> {
    self.0.get(&at)
  }
}

/// The notes of the text that `f` prints, if a host rewrote it.
#[inline]
pub(crate) fn notes<'a>(f: &Formatter<'a>) -> Option<&'a Notes> {
  f.context().file().host
}

/// The note at `at`, if a host rewrote the text that `f` prints.
#[inline]
pub(crate) fn note<'a>(at: u32, f: &Formatter<'a>) -> Option<&'a Note> {
  notes(f).and_then(|notes| notes.get(at))
}

/// The keyword that prints at `at` in place of the TSX's.
pub(crate) fn keyword<'a>(at: u32, f: &Formatter<'a>) -> Option<&'a str> {
  match note(at, f) {
    Some(Note::Keyword(word)) => Some(word),
    _ => None,
  }
}

/// True if the child `e` of an element prints on lines of its own: statements, or a line comment.
pub(crate) fn is_line(e: Expr<'_>, f: &Formatter<'_>) -> bool {
  let Some(braces) = e.jsx_container_span() else { return false };
  match note(braces.start, f) {
    Some(Note::Statements) => true,
    Some(Note::Text(text) | Note::Trailing(text)) => text.starts_with("//") || text.contains('\n'),
    _ => false,
  }
}

/// True if the child `e` of an element prints at the end of the line of the child before it.
pub(crate) fn is_trailing(e: Expr<'_>, f: &Formatter<'_>) -> bool {
  e.jsx_container_span()
    .is_some_and(|braces| matches!(note(braces.start, f), Some(Note::Trailing(_))))
}

/// Formats `tsx` with `notes`, as `options` say.
pub fn format(tsx: &str, notes: &Notes, options: &super::Options) -> Result<String, crate::Error> {
  super::Formatter::default().format_host(tsx, notes, options).map(str::to_owned)
}
