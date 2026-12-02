//! Astro components: TypeScript front matter, and a template that oxc parses as TSX once `scan` rewrites it.

mod fence;
mod map;
mod scan;

use oxc_allocator::Allocator;
use oxc_ast_visit::VisitMut;
use oxc_parser::{ParseOptions, Parser, ParserReturn};
use oxc_span::{SourceType, Span};

#[cfg(tidy_bench)]
use scan::Kind;
pub(crate) use scan::Note;

pub(crate) struct Parsed<'a> {
  pub(crate) front_matter: Option<ParserReturn<'a>>,
  pub(crate) template: ParserReturn<'a>,
  pub(crate) notes: Vec<Note>,
}

fn options() -> ParseOptions {
  ParseOptions { allow_return_outside_function: true, ..ParseOptions::default() }
}

fn rejected(parsed: &ParserReturn<'_>, at: impl Fn(u32) -> u32) -> Option<crate::Error> {
  let error = crate::js::rejection(parsed)?;
  let offset = error.labels.as_ref().first().map_or(0, |it| it.offset() as u32);
  Some(crate::Error::Syntax { message: error.message.to_string(), at: at(offset) as usize })
}

pub(crate) fn parse<'a>(
  allocator: &'a Allocator,
  text: &'a str,
) -> Result<Parsed<'a>, crate::Error> {
  let fences = fence::find(text);
  let front_matter = match &fences {
    Some(fences) => {
      let mut padded = String::with_capacity(fences.code.end);
      padded.extend(std::iter::repeat_n(' ', fences.code.start));
      padded.push_str(&text[fences.code.clone()]);
      let source = allocator.alloc_str(&padded);
      let parsed = Parser::new(allocator, source, SourceType::ts()).with_options(options()).parse();
      if let Some(error) = rejected(&parsed, |it| it) {
        return Err(error);
      }
      Some(parsed)
    }
    None => None,
  };
  let tsx = scan::rewrite(text, fences.map_or(0, |it| it.body))?;
  let source = allocator.alloc_str(&tsx.text);
  let mut template =
    Parser::new(allocator, source, SourceType::tsx()).with_options(options()).parse();
  if let Some(error) = rejected(&template, |it| tsx.map.start(it)) {
    return Err(error);
  }
  let mut remap = Remap(&tsx.map);
  remap.visit_program(&mut template.program);
  for comment in template.program.comments.iter_mut() {
    remap.visit_span(&mut comment.span);
  }
  Ok(Parsed { front_matter, template, notes: tsx.notes })
}

struct Remap<'m>(&'m map::Map);

impl<'a> VisitMut<'a> for Remap<'_> {
  fn visit_span(&mut self, span: &mut Span) {
    let start = self.0.start(span.start);
    *span = Span::new(start, self.0.end(span.end).max(start));
  }
}

/// Parses `text` into what prints. For `bench/parse` only.
#[cfg(tidy_bench)]
pub fn bench_parse(text: &str) -> bool {
  let allocator = Allocator::default();
  let Ok(parsed) = parse(&allocator, text) else { return false };
  parsed.notes.iter().filter(|it| it.kind == Kind::Script).all(|note| {
    let code = &text[note.start as usize..note.end as usize];
    let parsed = Parser::new(&allocator, code, SourceType::ts()).with_options(options()).parse();
    std::hint::black_box(rejected(&parsed, |it| it)).is_none()
  })
}

/// Rewrites `text` without parsing it. For `bench/parse` only.
#[cfg(tidy_bench)]
pub fn bench_scan(text: &str) -> bool {
  let body = fence::find(text).map_or(0, |it| it.body);
  std::hint::black_box(scan::rewrite(text, body)).is_ok()
}

/// The TSX that `text` is rewritten as. For the parse oracle only.
#[cfg(tidy_bench)]
pub fn bench_tsx(text: &str) -> Result<String, crate::Error> {
  let body = fence::find(text).map_or(0, |it| it.body);
  scan::rewrite(text, body).map(|it| it.text)
}

/// The template's nodes, one per line, as `tests/oracle/astro-parse.ts` prints `@astrojs/compiler-rs`'s.
#[cfg(tidy_bench)]
pub fn bench_dump(text: &str) -> String {
  let allocator = Allocator::default();
  match parse(&allocator, text) {
    Ok(parsed) => dump::dump(&parsed),
    Err(error) => format!("ERROR {error}\n"),
  }
}

#[cfg(tidy_bench)]
mod dump {
  use super::{Kind, Parsed};
  use oxc_ast::ast::*;
  use oxc_ast_visit::{Visit, walk};
  use oxc_span::GetSpan;

  pub(super) fn dump(parsed: &Parsed<'_>) -> String {
    let mut dumper = Dumper { parsed, lines: Vec::new(), root: true };
    dumper.visit_program(&parsed.template.program);
    for note in &parsed.notes {
      if matches!(note.kind, Kind::Raw | Kind::Script) {
        dumper.lines.push((note.start, note.end, "Raw".into()));
      }
    }
    dumper.lines.sort();
    dumper.lines.iter().map(|(start, end, kind)| format!("{kind} {start} {end}\n")).collect()
  }

  struct Dumper<'p> {
    parsed: &'p Parsed<'p>,
    lines: Vec<(u32, u32, String)>,
    root: bool,
  }

  impl Dumper<'_> {
    fn push(&mut self, kind: &str, span: oxc_span::Span) {
      self.lines.push((span.start, span.end, kind.into()));
    }

    fn noted(&self, span: oxc_span::Span) -> Option<Kind> {
      self
        .parsed
        .notes
        .iter()
        .find(|it| {
          it.start == span.start
            && it.end == span.end
            && matches!(it.kind, Kind::Comment | Kind::Doctype)
        })
        .map(|it| it.kind)
    }
  }

  impl<'a> Visit<'a> for Dumper<'_> {
    fn visit_jsx_element(&mut self, it: &JSXElement<'a>) {
      self.push("JSXElement", it.span);
      walk::walk_jsx_element(self, it);
    }

    fn visit_jsx_fragment(&mut self, it: &JSXFragment<'a>) {
      match std::mem::take(&mut self.root) {
        true => walk::walk_jsx_fragment(self, it),
        false => {
          let synthetic = it.opening_fragment.span.is_empty();
          let span = match (synthetic, it.children.first(), it.children.last()) {
            (true, Some(first), Some(last)) => {
              oxc_span::Span::new(first.span().start, last.span().end)
            }
            _ => it.span,
          };
          self.push("JSXFragment", span);
          walk::walk_jsx_fragment(self, it);
        }
      }
    }

    fn visit_jsx_expression_container(&mut self, it: &JSXExpressionContainer<'a>) {
      match self.noted(it.span) {
        Some(Kind::Comment) => self.push("AstroComment", it.span),
        Some(Kind::Doctype) => self.push("AstroDoctype", it.span),
        _ => {
          self.push("JSXExpressionContainer", it.span);
          walk::walk_jsx_expression_container(self, it);
        }
      }
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
      self.push("JSXAttribute", it.span);
      if let Some(JSXAttributeValue::StringLiteral(value)) = &it.value {
        self.push("Literal", value.span);
      }
      walk::walk_jsx_attribute(self, it);
    }

    fn visit_jsx_spread_attribute(&mut self, it: &JSXSpreadAttribute<'a>) {
      self.push("JSXSpreadAttribute", it.span);
      walk::walk_jsx_spread_attribute(self, it);
    }

    fn visit_jsx_spread_child(&mut self, it: &JSXSpreadChild<'a>) {
      self.push("JSXSpreadChild", it.span);
      walk::walk_jsx_spread_child(self, it);
    }

    fn visit_jsx_text(&mut self, it: &JSXText<'a>) {
      let split = self.parsed.notes.iter().find(|note| {
        note.kind == Kind::Break && note.start > it.span.start && note.start < it.span.end
      });
      match split {
        Some(note) => {
          self.push("JSXText", oxc_span::Span::new(it.span.start, note.start));
          self.push("JSXText", oxc_span::Span::new(note.start, it.span.end));
        }
        None => self.push("JSXText", it.span),
      }
    }
  }
}
