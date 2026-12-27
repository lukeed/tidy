//! Code in markup and Markdown, by the names of Prettier's parsers. See `js.rs`.

mod js;

#[cfg(any(feature = "astro", feature = "svelte"))]
pub(crate) use js::Embedded;
#[cfg(feature = "svelte")]
pub(crate) use js::{
  SVELTE_EXPRESSION_JSX, SVELTE_EXPRESSION_TS, SVELTE_EXPRESSION_TSX, SVELTE_HEAD_JSX,
  SVELTE_HEAD_TS, SVELTE_HEAD_TSX, expression_of, file_at,
};
#[cfg(any(feature = "svelte", feature = "tailwind"))]
pub(crate) use js::{SourceType, Syntax, parse, paths_of};
pub(crate) use js::{format, format_for, formats, sorted_script};
