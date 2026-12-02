//! Code in markup and Markdown, by the names of Prettier's parsers. See `js.rs`.

mod js;

pub(crate) use js::{Embedded, format, format_for, formats, sorted_script};
