//! Astro components: TypeScript front matter, and a template that oxc parses as TSX once `scan` rewrites it.

#[cfg(tidy_bench)]
mod bench;
mod children;
mod facts;
mod fence;
mod format;
mod map;
mod scan;
mod tree;
mod whitespace;

use oxc_allocator::Allocator;
use oxc_parser::{ParseOptions, Parser, ParserReturn};
use oxc_span::SourceType;

#[cfg(tidy_bench)]
pub use bench::{bench_dump, bench_parse, bench_scan, bench_tsx};
pub(crate) use children::{Claimed, Item, Separator};
pub(crate) use facts::{Attribute, Content, Facts};
pub use format::{Compress, Formatter, Options, format};
pub(crate) use scan::{Kind, Note};

/// A template, parsed from its TSX.
pub(crate) struct Template<'a> {
  pub(crate) program: oxc_ast::ast::Program<'a>,
  /// The text that prints, whose offsets are the program's.
  pub(crate) print: &'a str,
  /// What the TSX can't say, at the offsets of `print`.
  pub(crate) notes: Vec<Note>,
  #[cfg(tidy_bench)]
  pub(crate) map: map::Map,
}

fn options() -> ParseOptions {
  ParseOptions { allow_return_outside_function: true, ..ParseOptions::default() }
}

fn rejected(parsed: &ParserReturn<'_>, at: impl Fn(u32) -> u32) -> Option<crate::Error> {
  let error = crate::js::rejection(parsed)?;
  let offset = error.labels.as_ref().first().map_or(0, |it| it.offset());
  Some(crate::Error::Syntax { message: error.message.to_string(), at: at(offset) as usize })
}

/// Parses the template of `text`, which starts at `body`.
pub(crate) fn parse_template<'a>(
  allocator: &'a Allocator,
  text: &str,
  body: usize,
) -> Result<Template<'a>, crate::Error> {
  let scan::Tsx { texts, notes } = scan::rewrite(text, body)?;
  let tsx = allocator.alloc_str(&texts.tsx);
  let parsed = Parser::new(allocator, tsx, SourceType::tsx()).with_options(options()).parse();
  if let Some(error) = rejected(&parsed, |it| texts.map.start(it)) {
    return Err(error);
  }
  let print = allocator.alloc_str(&texts.print);
  Ok(Template {
    program: parsed.program,
    print,
    notes,
    #[cfg(tidy_bench)]
    map: texts.map,
  })
}
