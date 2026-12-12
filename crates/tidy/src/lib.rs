//! A fast formatter for markup, style sheets, data, Markdown and C#, with Prettier's style by default, and CSharpier's for
//! C#.
//!
//! Each `Options` struct can gain fields in a minor release, so build one from its default:
//! `tidy::Shared { width: Some(100), ..tidy::Shared::default() }`.

/// Declares a function that `--cfg tidy_bench` makes public, for `bench/parse` and the oracles. It is crate-private
/// otherwise.
macro_rules! bench_pub {
  ($(#[$meta:meta])* fn $name:ident $($rest:tt)*) => {
    #[cfg(tidy_bench)]
    $(#[$meta])* pub fn $name $($rest)*
    #[cfg(not(tidy_bench))]
    $(#[$meta])* pub(crate) fn $name $($rest)*
  };
}

#[cfg(feature = "astro")]
pub mod astro;
#[cfg(feature = "config")]
pub mod config;
#[cfg(feature = "csharp")]
pub mod csharp;
pub mod css;
mod directive;
#[cfg(tidy_bench)]
pub mod doc;
#[cfg(not(tidy_bench))]
pub(crate) mod doc;
pub mod dockerfile;
pub mod embed;
mod front_matter;
pub mod graphql;
pub mod handlebars;
#[cfg(feature = "config")]
#[doc(hidden)]
pub mod host;
pub mod html;
pub mod ini;
#[cfg(feature = "js")]
pub mod js;
pub mod json;
mod languages;
pub mod markdown;
#[cfg(feature = "mdx")]
pub mod mdx;
mod options;
#[cfg(feature = "config")]
#[doc(hidden)]
pub mod schema;
mod stack;
mod strings;
#[cfg(feature = "svelte")]
pub mod svelte;
mod syntax;
#[cfg(feature = "tailwind")]
pub mod tailwind;
mod text;
pub mod toml;
#[cfg(feature = "walk")]
pub mod walk;
pub mod xml;
pub mod yaml;

pub use doc::Eol;
pub use options::{Formatter, Language, Options, Shared, TailwindConfig, format};

/// Where whitespace is significant, with the same names in each language. Each language has its own default: `Auto`
/// for HTML, Vue and Handlebars, `Strict` for XML.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Whitespace {
  /// Wherever it could be. Prettier's `strict`.
  Strict,
  /// Where the language says it is. In HTML, Vue and Handlebars, where the default `display` of an element makes it
  /// significant: Prettier's `css`. In XML, in the text of an element, but not between elements: the plugin's
  /// `preserve`.
  Auto,
  /// Nowhere. Prettier's `ignore`.
  Ignore,
}

/// How prose breaks into lines: the words of Markdown paragraphs, and of YAML's flow scalars and folded block scalars.
/// Prettier's `proseWrap`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wrap {
  /// Keep the line breaks as written.
  #[default]
  Preserve,
  /// Fill each line up to the line width.
  Always,
  /// Put each paragraph on one line.
  Never,
}

/// Why a text can't be formatted.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
  /// A syntax error: its message, and the byte offset where it is.
  Syntax { message: String, at: usize },
  /// The text nests too deeply to format.
  TooDeep,
}

impl std::fmt::Display for Error {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Error::Syntax { message, .. } => f.write_str(message),
      Error::TooDeep => f.write_str("the text nests too deeply to format"),
    }
  }
}

impl std::error::Error for Error {}

impl From<syntax::SyntaxError> for Error {
  fn from(error: syntax::SyntaxError) -> Self {
    Error::Syntax { message: error.0.text().to_owned(), at: error.1 as usize }
  }
}

/// Splits off a byte order mark. Prettier's `formatWithCursor` puts it back in front of the output.
pub(crate) fn without_bom(text: &str) -> (bool, &str) {
  match text.strip_prefix('\u{FEFF}') {
    Some(rest) => (true, rest),
    None => (false, text),
  }
}

/// Reads `text` without its byte order mark, if it has one, with the offsets of errors in `text`.
#[cfg(feature = "config")]
pub(crate) fn read_without_bom<T>(
  text: &str,
  read: fn(&str) -> Result<T, Error>,
) -> Result<T, Error> {
  let (bom, rest) = without_bom(text);
  let shift = if bom { '\u{FEFF}'.len_utf8() } else { 0 };
  read(rest).map_err(|error| match error {
    Error::Syntax { message, at } => Error::Syntax { message, at: at + shift },
    error => error,
  })
}

/// `error` at its offset in `text`, which a formatter was given, from its offset in what it parsed: `text` without a
/// byte order mark, and with each `\r\n` as `\n` if `lf`.
pub(crate) fn located(error: Error, text: &str, lf: bool) -> Error {
  let Error::Syntax { message, at } = error else { return error };
  let (bom, rest) = without_bom(text);
  let shift = if bom { '\u{FEFF}'.len_utf8() } else { 0 };
  let bytes = rest.as_bytes();
  let mut original = at;
  if lf {
    let (mut read, mut parsed) = (0, 0);
    while parsed < at && read < bytes.len() {
      read += if bytes[read..].starts_with(b"\r\n") { 2 } else { 1 };
      parsed += 1;
    }
    original = read + (at - parsed);
  }
  Error::Syntax { message, at: original + shift }
}

/// Puts back the byte order mark that `without_bom` split off.
pub(crate) fn with_bom(had: bool, output: &mut String) -> &str {
  if had {
    output.insert(0, '\u{FEFF}');
  }
  output
}

/// The parsers that aren't public, for `bench/parse` only: built with `--cfg tidy_bench`, never as a feature.
#[cfg(tidy_bench)]
pub mod bench {
  #[cfg(feature = "astro")]
  pub use crate::astro::{
    bench_dump as astro_dump, bench_parse as astro, bench_scan as astro_scan,
    bench_tsx as astro_tsx,
  };
  #[cfg(feature = "csharp")]
  pub use crate::csharp::bench::parse as csharp;
  pub use crate::css::bench_parse as css;
  pub use crate::dockerfile::bench_parse as dockerfile;
  pub use crate::graphql::bench_parse as graphql;
  pub use crate::handlebars::bench_parse as handlebars;
  pub use crate::html::bench_parse as html;
  pub use crate::ini::bench_parse as ini;
  pub use crate::xml::bench_parse as xml;
}
