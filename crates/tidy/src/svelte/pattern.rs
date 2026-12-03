//! The plugin's `_expandNode`, which prints the patterns of `{#each}`, `{:then}` and `{:catch}`.

use crate::js::ast::{Expr, ExprKind, File, Key, KeyKind, Pat, PatKind, PropKind, StmtKind};
use crate::js::strings::is_identifier;
use crate::stack::Stack;

/// A node that makes the plugin throw `unknown node type`.
struct Unknown;

struct Expander<'f, 's> {
  file: &'f File<'f>,
  out: Vec<u8>,
  stack: &'s Stack,
}

impl<'f> Expander<'f, '_> {
  fn push(&mut self, text: &[u8]) {
    self.out.extend_from_slice(text);
  }

  /// Calls `write` for each item, with commas in between.
  fn join<T>(
    &mut self,
    items: impl Iterator<Item = T>,
    mut write: impl FnMut(&mut Self, T) -> Result<(), Unknown>,
  ) -> Result<(), Unknown> {
    for (index, item) in items.enumerate() {
      if index > 0 {
        self.push(b",");
      }
      write(self, item)?;
    }
    Ok(())
  }

  /// Removes the leading space of what was written since `start`: `.slice(1)`.
  fn remove_first_from(&mut self, start: usize) {
    if start < self.out.len() {
      self.out.remove(start);
    }
  }

  /// Writes a property's key and the `:`. Before a pattern the plugin prints `key.name`, which a literal key
  /// doesn't have, so it prints `undefined:`.
  fn key(&mut self, key: Key<'f>) {
    let key_text = self.file.slice(key.inner_span(self.file));
    match key.is_computed() {
      true => [&b" ["[..], key_text, b"]:"].iter().for_each(|it| self.push(it)),
      false => [&b" "[..], key_text, b":"].iter().for_each(|it| self.push(it)),
    }
  }

  /// `left = right`
  fn with_default(&mut self, pattern: Pat<'f>, default: Option<Expr<'f>>) -> Result<(), Unknown> {
    self.pattern(pattern)?;
    if let Some(default) = default {
      self.push(b" =");
      self.expression(default);
    }
    Ok(())
  }

  fn pattern(&mut self, pattern: Pat<'f>) -> Result<(), Unknown> {
    if !self.stack.has_room() {
      return Ok(());
    }
    match pattern.kind() {
      PatKind::Missing => Err(Unknown),
      PatKind::Ident(name) => {
        self.push(b" ");
        self.push(name.bytes());
        Ok(())
      }
      PatKind::Array(elements) => {
        self.push(b" [");
        let start = self.out.len();
        self.join(elements.iter(), |it, element| {
          let Some(pattern) = element.pat() else {
            it.push(b" ");
            return Ok(());
          };
          if !element.is_rest() {
            return it.with_default(pattern, element.default());
          }
          it.push(b" ...");
          let start = it.out.len();
          it.pattern(pattern)?;
          it.remove_first_from(start);
          Ok(())
        })?;
        self.remove_first_from(start);
        self.push(b"]");
        Ok(())
      }
      PatKind::Object(properties) => {
        self.push(b" {");
        self.join(properties.iter(), |it, property| {
          let value = property.value();
          let Some(key) = property.key().filter(|_| !property.is_rest()) else {
            it.push(b" ...");
            let start = it.out.len();
            it.pattern(value)?;
            it.remove_first_from(start);
            return Ok(());
          };
          // The plugin also drops the key wherever there's a default, and where a computed key equals the
          // name: `b: c = 1` becomes `c = 1` and `[a]: a` becomes `a`.
          let is_shorthand = matches!(
              (key.kind(), value.kind()),
              (KeyKind::Ident(key), PatKind::Ident(name)) if key.bytes() == name.bytes()
          );
          if !is_shorthand {
            it.key(key);
          }
          it.with_default(value, property.default())
        })?;
        self.push(b" }");
        Ok(())
      }
    }
  }

  /// Writes a default value. The plugin only handles identifiers, literals, arrays and objects, and throws for
  /// `a = -1`. This port prints anything else verbatim.
  fn expression(&mut self, e: Expr<'f>) {
    let start = self.out.len();
    if self.known_expression(e).is_err() {
      self.out.truncate(start);
      self.push(b" ");
      self.push(self.file.slice(e.outer_span()));
    }
  }

  fn known_expression(&mut self, e: Expr<'f>) -> Result<(), Unknown> {
    if !self.stack.has_room() {
      return Ok(());
    }
    match e.kind() {
      ExprKind::Ident(_)
      | ExprKind::Null
      | ExprKind::True
      | ExprKind::False
      | ExprKind::Number(_)
      | ExprKind::String(_)
      | ExprKind::BigInt(_)
      | ExprKind::Regex(_) => {
        self.push(b" ");
        self.push(e.text());
        Ok(())
      }
      ExprKind::Array(elements) => {
        self.push(b" [");
        let start = self.out.len();
        self.join(elements.iter(), |it, element| match element.kind() {
          ExprKind::Missing => {
            it.push(b" ");
            Ok(())
          }
          _ => {
            it.expression(element);
            Ok(())
          }
        })?;
        self.remove_first_from(start);
        self.push(b"]");
        Ok(())
      }
      ExprKind::Object(properties) => {
        self.push(b" {");
        self.join(properties.iter(), |it, property| {
          let (Some(key), Some(value)) = (property.key(), property.value()) else {
            return Err(Unknown);
          };
          if !matches!(property.kind(), PropKind::Init | PropKind::Shorthand) {
            return Err(Unknown);
          }
          it.key(key);
          it.expression(value);
          Ok(())
        })?;
        self.push(b" }");
        Ok(())
      }
      _ => Err(Unknown),
    }
  }
}

const BEFORE_PATTERN: &[u8] = b"function _(";

/// Parses `pattern` as the parameter of a function, and calls `read` with the file, which may have errors.
fn with_function<R>(
  pattern: &[u8],
  is_typescript: bool,
  read: impl for<'f> FnOnce(&'f File<'f>) -> Option<R>,
) -> Option<R> {
  let program = [BEFORE_PATTERN, pattern, b"\n) {}"].concat();
  let text = std::str::from_utf8(&program).ok()?;
  let allocator = oxc_allocator::Allocator::default();
  let text = allocator.alloc_str(text);
  let (path, source_type): (&[u8], _) = match is_typescript {
    true => (b"dummy.ts", oxc_span::SourceType::ts()),
    false => (b"dummy.js", oxc_span::SourceType::mjs()),
  };
  let options =
    oxc_parser::ParseOptions { preserve_parens: true, ..oxc_parser::ParseOptions::default() };
  let parsed = oxc_parser::Parser::new(&allocator, text, source_type).with_options(options).parse();
  let errors = parsed.fatal_error || !parsed.diagnostics.is_empty();
  let program = allocator.alloc(parsed.program);
  let mut file = File::new(text, path, source_type, program, &allocator);
  file.errors = errors;
  read(&file)
}

/// `_expandNode(pattern)`
pub(crate) fn expand(pattern: &[u8], is_typescript: bool, stack: &Stack) -> Vec<u8> {
  let verbatim = || [b" ", pattern].concat();
  // Fast path: most patterns are a single identifier.
  if is_identifier(pattern) {
    return verbatim();
  }
  let expanded = with_function(pattern, is_typescript, |file| {
    if file.has_parse_errors() {
      return None;
    }
    let Some(StmtKind::Fn(function)) = file.body().iter().next().map(|it| it.kind()) else {
      return None;
    };
    let parameter = function.params().iter().next()?;
    // The plugin drops comments.
    if file.comment_count() > 0 {
      return None;
    }
    let mut expander = Expander { file, out: Vec::new(), stack };
    expander.pattern(parameter.pat()).ok()?;
    Some(expander.out)
  });
  expanded.unwrap_or_else(verbatim)
}
