//! The parsers' entry points for `bench/parse` and the parse oracle, which builds with `--cfg tidy_bench`.

use super::scan::{self, Kind};
use super::{fence, options, parse_template, rejected};
use oxc_allocator::Allocator;
use oxc_ast_visit::VisitMut;
use oxc_parser::Parser;
use oxc_span::{SourceType, Span};

/// The error of the front matter of `text`, if it has one.
fn front_matter_error(allocator: &Allocator, text: &str) -> Option<crate::Error> {
  let code = &text[fence::find(text)?.code];
  let parsed = Parser::new(allocator, code, SourceType::ts()).with_options(options()).parse();
  rejected(&parsed, |it| it)
}

/// Parses `text`: the front matter, the template, and the scripts.
pub fn bench_parse(text: &str) -> bool {
  let allocator = Allocator::default();
  let fences = fence::find(text);
  if front_matter_error(&allocator, text).is_some() {
    return false;
  }
  let Ok(template) = parse_template(&allocator, text, fences.map_or(0, |it| it.body)) else {
    return false;
  };
  template.notes.iter().filter(|it| it.kind == Kind::Script).all(|note| {
    let code = &template.print[note.start as usize..note.end as usize];
    let parsed = Parser::new(&allocator, code, SourceType::ts()).with_options(options()).parse();
    std::hint::black_box(rejected(&parsed, |it| it)).is_none()
  })
}

/// Rewrites `text` without parsing it.
pub fn bench_scan(text: &str) -> bool {
  let body = fence::find(text).map_or(0, |it| it.body);
  std::hint::black_box(scan::rewrite(text, body)).is_ok()
}

/// The TSX that `text` is rewritten as.
pub fn bench_tsx(text: &str) -> Result<String, crate::Error> {
  let body = fence::find(text).map_or(0, |it| it.body);
  scan::rewrite(text, body).map(|it| it.texts.tsx)
}

/// The template's nodes at the template's offsets, one per line, as `tests/oracle/astro-parse.ts` prints compiler-rs's.
pub fn bench_dump(text: &str) -> String {
  let allocator = Allocator::default();
  if let Some(error) = front_matter_error(&allocator, text) {
    return format!("ERROR {error}\n");
  }
  let body = fence::find(text).map_or(0, |it| it.body);
  match parse_template(&allocator, text, body) {
    Ok(mut template) => {
      let mut remap = Remap(&template.map);
      remap.visit_program(&mut template.program);
      for note in &mut template.notes {
        let start = template.map.start(note.start);
        note.end = template.map.end(note.end).max(start);
        note.start = start;
      }
      dump::dump(&template)
    }
    Err(error) => format!("ERROR {error}\n"),
  }
}

struct Remap<'m>(&'m super::map::Map);

impl<'a> VisitMut<'a> for Remap<'_> {
  fn visit_span(&mut self, span: &mut Span) {
    let start = self.0.start(span.start);
    *span = Span::new(start, self.0.end(span.end).max(start));
  }
}

mod dump {
  use super::Kind;
  use crate::astro::Template;
  use oxc_ast::ast::*;
  use oxc_ast_visit::{Visit, walk};
  use oxc_span::GetSpan;

  pub(super) fn dump(parsed: &Template<'_>) -> String {
    let mut dumper = Dumper { parsed, lines: Vec::new(), root: true };
    dumper.visit_program(&parsed.program);
    for note in &parsed.notes {
      if matches!(note.kind, Kind::Raw | Kind::Script) {
        dumper.lines.push((note.start, note.end, "Raw".into()));
      }
    }
    dumper.lines.sort();
    dumper.lines.iter().map(|(start, end, kind)| format!("{kind} {start} {end}\n")).collect()
  }

  struct Dumper<'p> {
    parsed: &'p Template<'p>,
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
      let raw = self.parsed.notes.iter().any(|note| {
        matches!(note.kind, Kind::Raw | Kind::Script)
          && note.start <= it.span.start
          && it.span.end <= note.end
      });
      if raw {
        return;
      }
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
