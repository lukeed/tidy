//! Roslyn's C# syntax tree: its kinds, its nodes and their fields, as flat arrays.

#[cfg(any(test, tidy_bench))]
mod dump;
mod kind;
pub mod nodes;
mod tree;

pub use kind::SyntaxKind;
pub(crate) use tree::{Elem, NONE, NodeData, TokenData, TriviaData, token_flags, trailing};
pub use tree::{
  Node, SeparatedList, SyntaxList, Token, TokenList, Tree, Trivia, TriviaList, Typed, flags,
};
