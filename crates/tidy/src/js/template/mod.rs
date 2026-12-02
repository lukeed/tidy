//! Code in markup and Markdown, by the names of Prettier's parsers. See `js.rs`.

mod js;

#[cfg(feature = "astro")]
pub(crate) use js::Embedded;
pub(crate) use js::{format, format_for, formats, sorted_script};
