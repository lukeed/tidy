//! Implements [`Js`] with oxc's parser. It plays the role that acorn plays for Svelte's own parser.
//!
//! oxc parses a whole text and has no goal for a part of one, so a part is parsed twice. The first parse reads the
//! component from the part's start and stops at the first token that can't continue it: at a fatal error, after
//! which oxc reads nothing more. The second parses what came before that token, which is the part and the trivia
//! after it, and gives its tree.

use super::ast::{Expression, ExpressionKind, Span};
use super::embed::is_reserved_word;
use super::parser::{Js, ParsedExpression, Statement};
use crate::strings;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast as js;
use oxc_ast_visit::Visit;
use oxc_diagnostics::OxcDiagnostic;
use oxc_parser::{ParseOptions, Parser, ParserReturn};
use oxc_span::{GetSpan, SourceType};
use rustc_hash::FxHashMap;

/// What precedes a type, which oxc only parses in a declaration.
const BEFORE_TYPE: &str = "type _=";

/// The expressions that were parsed as the printer parses them, by the address of their text.
pub(crate) type Parsed<'t> = FxHashMap<usize, ParsedCode<'t>>;

#[derive(Copy, Clone)]
pub(crate) struct ParsedCode<'t> {
  /// Of the expression in the component.
  pub(crate) len: usize,
  /// The expression in parentheses, which `program` was parsed from.
  pub(crate) text: &'t str,
  pub(crate) program: &'t js::Program<'t>,
}

pub(crate) struct FromParser<'t> {
  /// The component as it's written.
  source: &'t str,
  /// Holds the trees of `parsed`.
  trees: &'t Allocator,
  pub(crate) parsed: Parsed<'t>,
  /// The component, with the flags of regular expressions that oxc rejects replaced. See [`FromParser::repair`].
  text: std::borrow::Cow<'t, str>,
  allocator: Allocator,
  is_typescript: bool,
}

impl<'t> FromParser<'t> {
  pub(crate) fn new(text: &'t str, trees: &'t Allocator) -> FromParser<'t> {
    FromParser {
      source: text,
      trees,
      parsed: Parsed::default(),
      text: std::borrow::Cow::Borrowed(text),
      allocator: Allocator::default(),
      is_typescript: false,
    }
  }
}

fn options() -> ParseOptions {
  ParseOptions { preserve_parens: true, ..ParseOptions::default() }
}

fn offset(error: &OxcDiagnostic) -> u32 {
  error.labels.as_ref().first().map_or(0, |it| it.offset())
}

/// The offset of the first error among `errors`.
fn first_error(errors: &[OxcDiagnostic]) -> u32 {
  errors.iter().map(offset).min().unwrap_or(0)
}

/// The offset of a flag of a regular expression that oxc rejects, if that is among `errors`.
fn flag_error(errors: &[OxcDiagnostic]) -> Option<u32> {
  let is_flag = |message: &str| {
    message.starts_with("Unexpected flag ")
      || (message.starts_with("Flag ") && message.ends_with("in regular expression literal"))
  };
  errors.iter().find(|it| is_flag(&it.message)).map(offset)
}

/// Where oxc stopped reading: the last of `errors`, one of which is fatal.
fn stop(errors: &[OxcDiagnostic]) -> u32 {
  errors.iter().map(offset).max().unwrap_or(0)
}

/// The expression inside the parentheses around `e`, and the innermost of them.
fn without_parentheses<'a, 'e>(
  mut e: &'e js::Expression<'a>,
) -> (&'e js::Expression<'a>, Option<oxc_span::Span>) {
  let mut innermost = None;
  while let js::Expression::ParenthesizedExpression(parens) = e {
    innermost = Some(parens.span);
    e = &parens.expression;
  }
  (e, innermost)
}

fn kind_of(e: &js::Expression<'_>) -> ExpressionKind {
  use js::Expression as E;
  match e {
    E::Identifier(_) => ExpressionKind::Identifier,
    E::StringLiteral(_) => ExpressionKind::StringLiteral,
    E::NullLiteral(_)
    | E::BooleanLiteral(_)
    | E::NumericLiteral(_)
    | E::BigIntLiteral(_)
    | E::RegExpLiteral(_) => ExpressionKind::OtherLiteral,
    E::SequenceExpression(_) => ExpressionKind::Sequence,
    E::CallExpression(_) => ExpressionKind::Call,
    E::ChainExpression(chain)
      if matches!(chain.expression, js::ChainElement::CallExpression(_)) =>
    {
      ExpressionKind::Call
    }
    E::ObjectExpression(_) => ExpressionKind::Object,
    _ => ExpressionKind::Other,
  }
}

/// Describes `e`, which was parsed from text that starts at offset `at` in the component, less `shift`.
fn describe(program: &js::Program<'_>, e: &js::Expression<'_>, at: u32, shift: u32) -> Expression {
  let (e, innermost) = without_parentheses(e);
  let span = e.span();
  // Svelte attaches the comments before a parenthesis to the `ParenthesizedExpression`, which it drops.
  let after = innermost.map_or(shift, |it| it.start + 1);
  let from = (program.comments.iter().map(|it| it.span))
    .find(|it| it.start >= after && it.end <= span.start)
    .map_or(span.start, |it| it.start);
  let span = Span { start: at + span.start - shift, end: at + span.end - shift };
  Expression { from: at + from - shift, ..Expression::new(span, kind_of(e)) }
}

/// True for `const` in `a as const`, which bun's tree tells apart from a type.
fn is_const(ty: &js::TSType<'_>) -> bool {
  matches!(ty, js::TSType::TSTypeReference(it)
        if matches!(&it.type_name, js::TSTypeName::IdentifierReference(name) if name.name == "const"))
}

/// Finds the outermost `a as T` that ends where `e` ends. Returns the end of `a` and the start of `T`.
fn assertion_at_end(e: &js::Expression<'_>) -> Option<(u32, u32)> {
  use js::Expression as E;
  let (mut at, _) = without_parentheses(e);
  let end = at.span().end;
  loop {
    // Only a node's last child can end where the node ends.
    let child = match at {
      E::TSTypeAssertion(it) => &it.expression,
      E::TSAsExpression(it) if is_const(&it.type_annotation) => return None,
      E::TSAsExpression(it) => {
        return Some((it.expression.span().end, it.type_annotation.span().start));
      }
      E::BinaryExpression(it) => &it.right,
      E::LogicalExpression(it) => &it.right,
      E::PrivateInExpression(it) => &it.right,
      E::SequenceExpression(it) => it.expressions.last()?,
      E::AssignmentExpression(it) => &it.right,
      E::ConditionalExpression(it) => &it.alternate,
      E::UnaryExpression(it) => &it.argument,
      E::AwaitExpression(it) => &it.argument,
      E::YieldExpression(it) => it.argument.as_ref()?,
      E::ArrowFunctionExpression(it) => it.get_expression()?,
      _ => return None,
    };
    (at, _) = without_parentheses(child);
    if at.span().end != end {
      return None;
    }
  }
}

/// Finds the errors that acorn reports and oxc's parser leaves to its semantic checks.
#[derive(Default)]
struct EarlyErrors {
  /// Number of non-arrow functions and classes that enclose the current node.
  depth: u32,
  first_error: Option<u32>,
}

impl<'a> Visit<'a> for EarlyErrors {
  fn enter_node(&mut self, kind: AstKind<'a>) {
    let error = match kind {
      AstKind::Function(_) | AstKind::Class(_) => {
        self.depth += 1;
        None
      }
      AstKind::Super(it) => (self.depth == 0).then_some(it.span.start),
      AstKind::YieldExpression(it) => (self.depth == 0).then_some(it.span.start),
      AstKind::PrivateInExpression(it) => (self.depth == 0).then_some(it.left.span.start),
      // "The keyword 'yield' is reserved"
      AstKind::IdentifierReference(it) => (it.name == "yield").then_some(it.span.start),
      _ => None,
    };
    if let Some(error) = error {
      self.first_error = Some(self.first_error.map_or(error, |it| it.min(error)));
    }
  }

  fn leave_node(&mut self, kind: AstKind<'a>) {
    if matches!(kind, AstKind::Function(_) | AstKind::Class(_)) {
      self.depth -= 1;
    }
  }
}

/// Finds where the first `as`, `satisfies` or `!` of TypeScript is, which acorn stops before.
#[derive(Default)]
struct TypeScriptOperators {
  /// The end of the first one's operand.
  first: Option<u32>,
}

impl<'a> Visit<'a> for TypeScriptOperators {
  fn enter_node(&mut self, kind: AstKind<'a>) {
    let operand = match kind {
      AstKind::TSAsExpression(it) => &it.expression,
      AstKind::TSSatisfiesExpression(it) => &it.expression,
      AstKind::TSNonNullExpression(it) => &it.expression,
      _ => return,
    };
    let end = operand.span().end;
    self.first = Some(self.first.map_or(end, |it| it.min(end)));
  }
}

/// Describes the expression that `program` holds in parentheses, which is at `at` in the component.
fn parsed_expression(program: &js::Program<'_>, at: usize) -> Option<ParsedExpression> {
  let [js::Statement::ExpressionStatement(statement)] = &program.body[..] else { return None };
  let js::Expression::ParenthesizedExpression(wrapper) = &statement.expression else { return None };
  let whole = &wrapper.expression;
  let (e, _) = without_parentheses(whole);
  let first = match e {
    js::Expression::SequenceExpression(sequence) => sequence.expressions.first(),
    _ => None,
  };
  let at = at as u32;
  let assertion = assertion_at_end(first.unwrap_or(e));
  Some(ParsedExpression {
    expression: describe(program, whole, at, 1),
    end: at + whole.span().end - 1,
    first: first.map(|it| describe(program, it, at, 1)),
    assertion: assertion.map(|it| (at + it.0 - 1, at + it.1 - 1)),
  })
}

fn early_error(program: &js::Program<'_>) -> Option<u32> {
  let mut early = EarlyErrors::default();
  early.visit_program(program);
  early.first_error
}

impl<'t> FromParser<'t> {
  fn source_type(&self) -> SourceType {
    match self.is_typescript {
      true => SourceType::ts(),
      false => SourceType::mjs(),
    }
  }

  fn parse<'a>(
    allocator: &'a Allocator,
    text: &'a str,
    source_type: SourceType,
  ) -> ParserReturn<'a> {
    Parser::new(allocator, text, source_type).with_options(options()).parse()
  }

  /// The program parsed from `text`, or the offset of its first error.
  fn program<'a>(
    allocator: &'a Allocator,
    text: &'a str,
    source_type: SourceType,
  ) -> Result<js::Program<'a>, u32> {
    let parsed = Self::parse(allocator, text, source_type);
    // TypeScript's parser leaves some errors to its checker, and so does acorn-typescript.
    let error = match source_type.is_typescript() && !parsed.fatal_error {
      true => crate::js::rejection(&parsed).map(offset),
      false => (!parsed.diagnostics.is_empty()).then(|| first_error(&parsed.diagnostics)),
    };
    match error {
      None => Ok(parsed.program),
      Some(error) => Err(error),
    }
  }

  /// The length of the part at the start of `source` and the trivia after it, if `source` is read as an expression
  /// or as a program.
  /// `Err` is the offset of a flag of a regular expression that oxc rejects.
  fn part_len(
    allocator: &mut Allocator,
    source: &str,
    source_type: SourceType,
    is_expression: bool,
  ) -> Result<usize, u32> {
    allocator.reset();
    let parser = Parser::new(allocator, source, source_type).with_options(options());
    let errors = match is_expression {
      true => parser.parse_expression().err(),
      false => {
        let parsed = parser.parse();
        parsed.fatal_error.then_some(parsed.diagnostics)
      }
    };
    let Some(errors) = errors else { return Ok(source.len()) };
    // In an expression, oxc reports bad flags as an unexpected token where the regular expression starts.
    if is_expression && source.as_bytes().get(stop(&errors) as usize) == Some(&b'/') {
      allocator.reset();
      let parsed = Parser::new(allocator, source, source_type).with_options(options()).parse();
      if let Some(flag) = flag_error(&parsed.diagnostics) {
        return Err(flag);
      }
    }
    match flag_error(&errors) {
      Some(flag) => Err(flag),
      None => Ok((stop(&errors) as usize).min(source.len())),
    }
  }

  /// Replaces the flag of a regular expression at `at`, which oxc rejects, with one that it takes, and returns true.
  /// Svelte reads any letter there, and the code is printed as it is written anyway.
  fn repair(&mut self, at: usize) -> bool {
    let bytes = self.text.as_bytes();
    if !bytes.get(at).is_some_and(u8::is_ascii_alphanumeric) {
      return false;
    }
    let is_flag = u8::is_ascii_alphanumeric;
    let start = bytes[..at].iter().rposition(|it| !is_flag(it)).map_or(0, |it| it + 1);
    let end = bytes[at..].iter().position(|it| !is_flag(it)).map_or(bytes.len(), |it| at + it);
    let flags = &bytes[start..end];
    let Some(&free) = b"dgimsy".iter().find(|it| !flags.contains(it)) else { return false };
    self.text.to_mut().replace_range(at..at + 1, &char::from(free).to_string());
    true
  }

  /// The part at `at` and the trivia after it, as `wrap` wraps it, which puts `shift` bytes before it. oxc reads
  /// TypeScript's `as`, `satisfies` and `!` in JavaScript too, where acorn stops before them, so the part ends there.
  fn wrapped_part(
    &mut self,
    (at, mut until): (usize, usize),
    is_expression: bool,
    (wrap, shift): (fn(&str) -> String, usize),
  ) -> Result<String, usize> {
    loop {
      let len = self.part(at, until, is_expression)?;
      let wrapped = wrap(self.text.get(at..at + len).ok_or(at)?);
      if self.is_typescript || !may_have_operators(wrapped.as_bytes()) {
        return Ok(wrapped);
      }
      self.allocator.reset();
      let parsed = Self::parse(&self.allocator, &wrapped, self.source_type());
      let mut operators = TypeScriptOperators::default();
      if !parsed.fatal_error {
        operators.visit_program(&parsed.program);
      }
      match operators.first {
        Some(end) if (end as usize) < wrapped.len() => {
          until = at + (end as usize).saturating_sub(shift)
        }
        _ => return Ok(wrapped),
      }
    }
  }

  /// The expression at `at`, if it has no comments and ends at the next `}` that isn't in it. The parser would stop at
  /// that `}` too, so it's parsed once, up to there. `None` means that it has to be read token by token.
  fn expression_before_brace(&mut self, text: &[u8], at: usize) -> Option<ParsedExpression> {
    let code = self.source.get(at..closing_brace(text, at)?)?;
    let start = at + (code.len() - code.trim_ascii_start().len());
    let code = code.trim_ascii();
    // Without a `<`, JSX and type arguments don't matter, so the printer can use the tree.
    let is_shared = !strings::contains_char(code.as_bytes(), b'<');
    let source_type = match (is_shared, self.is_typescript) {
      (true, true) => SourceType::tsx(),
      (true, false) => SourceType::jsx(),
      (false, _) => self.source_type(),
    };
    let trees = self.trees;
    let wrapped = trees.alloc_concat_strs_array(["(", code, "\n)"]);
    let parsed = Self::parse(trees, wrapped, source_type.with_module(true));
    if !parsed.diagnostics.is_empty() || !parsed.program.comments.is_empty() {
      return None;
    }
    let program = &*trees.alloc(parsed.program);
    if early_error(program).is_some() {
      return None;
    }
    if !self.is_typescript && may_have_operators(code.as_bytes()) {
      let mut operators = TypeScriptOperators::default();
      operators.visit_program(program);
      if operators.first.is_some() {
        return None;
      }
    }
    let expression = parsed_expression(program, start)?;
    if is_shared {
      let parsed = ParsedCode { len: code.len(), text: wrapped, program };
      self.parsed.insert(code.as_ptr().addr(), parsed);
    }
    Some(expression)
  }

  /// The length of the part of the component at `at`, up to `until`, and the trivia after it.
  fn part(&mut self, at: usize, until: usize, is_expression: bool) -> Result<usize, usize> {
    loop {
      let source_type = self.source_type();
      let source = self.text.get(at..until).ok_or(at)?;
      return match Self::part_len(&mut self.allocator, source, source_type, is_expression) {
        Ok(len) => Ok(len),
        Err(flag) if self.repair(at + flag as usize) => continue,
        Err(flag) => Ok(flag as usize),
      };
    }
  }
}

/// How far [`closing_brace`] looks, so that a brace that nothing closes doesn't cost a scan of the component each time.
const LONGEST_SCAN: usize = 1 << 12;

/// The offset of the `}` that seems to end the code at `at`. A string, a template or a regular expression can mislead
/// it, but then the code before that `}` doesn't parse.
fn closing_brace(text: &[u8], at: usize) -> Option<usize> {
  let (mut depth, mut has_template, mut i) = (0usize, false, at);
  let end = text.len().min(at + LONGEST_SCAN);
  while i < end {
    match text[i] {
      b'{' => depth += 1,
      b'}' if depth == 0 => return Some(i),
      b'}' => depth -= 1,
      b'`' => has_template = true,
      b'/' if matches!(text.get(i + 1), Some(b'/' | b'*')) => return None,
      quote @ (b'\'' | b'"') if !has_template => {
        i += 1;
        while *text.get(i)? != quote {
          i += match text[i] {
            b'\n' => return None,
            b'\\' => 2,
            _ => 1,
          };
        }
      }
      _ => {}
    }
    i += 1;
  }
  None
}

/// Whether `code` could hold TypeScript's `as`, `satisfies` or `!`.
fn may_have_operators(code: &[u8]) -> bool {
  strings::contains_char(code, b'!')
    || strings::contains(code, b"as")
    || strings::contains(code, b"satisfies")
}

/// A name or a chain of members at `at` that a `}` follows, as in `{a.b}`, which needs no parser.
fn path_at(text: &[u8], at: usize) -> Option<ParsedExpression> {
  let is_part = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$');
  let rest = text.get(at..)?;
  let start = at + (rest.len() - rest.trim_ascii_start().len());
  let (mut end, mut names) = (start, 0);
  loop {
    let len = text[end..].iter().take_while(|it| is_part(it)).count();
    let name = &text[end..end + len];
    if name.first()?.is_ascii_digit() || (names == 0 && is_reserved_word(name) && name != b"this") {
      return None;
    }
    (end, names) = (end + len, names + 1);
    match text[end..].first() {
      Some(b'.') => end += 1,
      _ => break,
    }
  }
  if text[end..].trim_ascii_start().first() != Some(&b'}') {
    return None;
  }
  let kind = match names == 1 && &text[start..end] != b"this" {
    true => ExpressionKind::Identifier,
    false => ExpressionKind::Other,
  };
  let expression = Expression::new(Span::new(start, end), kind);
  Some(ParsedExpression { expression, end: end as u32, first: None, assertion: None })
}

impl<'t> Js for FromParser<'t> {
  fn start(&mut self, is_typescript: bool) {
    self.is_typescript = is_typescript;
  }

  fn expression_at(&mut self, text: &[u8], at: usize) -> Result<ParsedExpression, usize> {
    if let Some(path) = path_at(text, at) {
      return Ok(path);
    }
    if let Some(parsed) = self.expression_before_brace(text, at) {
      return Ok(parsed);
    }
    let wrapped = self.wrapped_part((at, text.len()), true, (|it| format!("({it}\n)"), 1))?;
    let code_len = wrapped.len() - 3;
    self.allocator.reset();
    let source_type = self.source_type();
    let program = Self::program(&self.allocator, &wrapped, source_type)
      .map_err(|it| at + (it as usize).saturating_sub(1).min(code_len))?;
    if let Some(error) = early_error(&program) {
      return Err(at + error as usize - 1);
    }
    parsed_expression(&program, at).ok_or(at)
  }

  fn ends_of_expressions(&mut self, text: &[u8], at: usize, until: usize) -> Vec<usize> {
    // Svelte cuts the text off at the last `as` before the error and parses what's left, until it parses.
    for end in candidates(text.get(..until).unwrap_or_default(), at).into_iter().rev() {
      let Some(source) = self.text.get(at..end) else { continue };
      self.allocator.reset();
      let parser = Parser::new(&self.allocator, source, self.source_type()).with_options(options());
      if let Ok(e) = parser.parse_expression() {
        return vec![at + e.span().end as usize];
      }
    }
    Vec::new()
  }

  fn statement_at(&mut self, text: &[u8], at: usize) -> Result<Statement, usize> {
    // `type` can be an identifier.
    if text.get(at..).is_some_and(|it| it.starts_with(b"type")) {
      return Ok(match self.expression_at(text, at) {
        Ok(_) => Statement::Expression,
        Err(_) => Statement::Other,
      });
    }
    let code = self.wrapped_part((at, text.len()), false, (str::to_owned, 0))?;
    self.allocator.reset();
    let source_type = self.source_type();
    let program =
      Self::program(&self.allocator, &code, source_type).map_err(|it| at + it as usize)?;
    if let Some(error) = early_error(&program) {
      return Err(at + error as usize);
    }
    let Some(statement) = program.body.first() else {
      return Err(at);
    };
    let js::Statement::VariableDeclaration(declaration) = statement else {
      return Ok(Statement::Other);
    };
    Ok(match declaration.kind {
      js::VariableDeclarationKind::Let | js::VariableDeclarationKind::Const => {
        Statement::Declaration(at as u32 + declaration.span.end)
      }
      _ => Statement::OtherDeclaration,
    })
  }

  fn type_at(&mut self, text: &[u8], at: usize) -> Result<(Span, bool), usize> {
    let rest = self.text.get(at..text.len()).ok_or(at)?;
    let source = format!("{BEFORE_TYPE}{rest}");
    let before = BEFORE_TYPE.len();
    let len = Self::part_len(&mut self.allocator, &source, SourceType::ts(), false);
    let len = len.unwrap_or_else(|it| it as usize).max(before);
    let code = source.get(..len).ok_or(at)?;
    self.allocator.reset();
    let program = Self::program(&self.allocator, code, SourceType::ts())
      .map_err(|it| at + (it as usize).saturating_sub(before))?;
    let Some(js::Statement::TSTypeAliasDeclaration(alias)) = program.body.first() else {
      return Err(at);
    };
    let span = alias.type_annotation.span();
    let span = Span::new(at + span.start as usize - before, at + span.end as usize - before);
    Ok((span, !program.comments.is_empty()))
  }

  fn check_pattern(&mut self, text: &[u8], pattern: Span) -> Result<bool, usize> {
    let at = pattern.start as usize;
    let code = std::str::from_utf8(pattern.of(text)).map_err(|_| at)?;
    let program = format!("({code} = 1\n)");
    self.allocator.reset();
    let parsed = Self::program(&self.allocator, &program, self.source_type()).map_err(|_| at)?;
    Ok(!parsed.comments.is_empty())
  }

  fn check_parameters(&mut self, text: &[u8], parameters: Span) -> Result<(), usize> {
    let at = parameters.start as usize;
    let code = std::str::from_utf8(parameters.of(text)).map_err(|_| at)?;
    let program = format!("({code} => {{}}\n)");
    self.allocator.reset();
    let parsed = Self::program(&self.allocator, &program, self.source_type()).map_err(|_| at)?;
    let Some(js::Statement::ExpressionStatement(statement)) = parsed.body.first() else {
      return Err(at);
    };
    match without_parentheses(&statement.expression).0 {
      js::Expression::ArrowFunctionExpression(_) => Ok(()),
      _ => Err(at),
    }
  }
}

fn is_name_byte(byte: u8) -> bool {
  byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | 0x80..)
}

/// The offsets of the words `as` in `text` from `at` on that an expression can end before: outside brackets, strings
/// and comments, after a name, a literal or a closing bracket. They are found as Svelte's `match_bracket` finds the
/// end of a pattern, so that the expression isn't parsed again for each `as`.
fn candidates(text: &[u8], at: usize) -> Vec<usize> {
  let mut found = Vec::new();
  let (mut depth, mut templates, mut last) = (0usize, Vec::new(), 0u8);
  let mut i = at;
  // Scans template text from `i`, after a backtick or a `}`. Returns where it ends, and true at a `${`.
  let template = |mut i: usize| {
    while let Some(&byte) = text.get(i) {
      i += 1;
      match byte {
        b'\\' => i += 1,
        b'`' => return (i, false),
        b'$' if text.get(i) == Some(&b'{') => return (i + 1, true),
        _ => {}
      }
    }
    (i, false)
  };
  while let Some(&byte) = text.get(i) {
    match byte {
      b'\'' | b'"' => {
        i += 1;
        while let Some(&it) = text.get(i) {
          i += if it == b'\\' { 2 } else { 1 };
          if it == byte {
            break;
          }
        }
        last = byte;
        continue;
      }
      b'`' => {
        let opened;
        (i, opened) = template(i + 1);
        match opened {
          true => {
            templates.push(depth);
            depth += 1;
          }
          false => last = byte,
        }
        continue;
      }
      b'/' if text.get(i + 1) == Some(&b'*') => {
        let rest = text.get(i + 2..).unwrap_or_default();
        i += crate::strings::index_of(rest, b"*/").map_or(text.len(), |it| it + 4);
        continue;
      }
      b'/' if text.get(i + 1) == Some(&b'/') => {
        let rest = text.get(i..).unwrap_or_default();
        i += crate::strings::index_of_char_usize(rest, b'\n').unwrap_or(rest.len());
        continue;
      }
      b'(' | b'[' | b'{' => depth += 1,
      b'}' if depth > 0 && templates.last() == Some(&(depth - 1)) => {
        depth -= 1;
        templates.pop();
        let opened;
        (i, opened) = template(i + 1);
        match opened {
          true => {
            templates.push(depth);
            depth += 1;
          }
          false => last = b'`',
        }
        continue;
      }
      b')' | b']' | b'}' => depth = depth.saturating_sub(1),
      _ if byte.is_ascii_whitespace() => {
        i += 1;
        continue;
      }
      _ if is_name_byte(byte) => {
        let is_word_start = i == 0 || !is_name_byte(text[i - 1]);
        let can_end =
          is_name_byte(last) || matches!(last, b')' | b']' | b'}' | b'\'' | b'"' | b'`');
        if is_word_start && depth == 0 && can_end && text[i..].starts_with(b"as") {
          found.push(i);
        }
        while text.get(i).is_some_and(|it| is_name_byte(*it)) {
          i += 1;
        }
        last = b'a';
        continue;
      }
      _ => {}
    }
    last = byte;
    i += 1;
  }
  found
}
