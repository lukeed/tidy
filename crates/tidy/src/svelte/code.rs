//! Formats the code embedded in a component. This is the plugin's `embed.ts`, from `textToDoc` on.

use super::doc::{self, Arena, Brace, Code, Js, JsKind, Parser};
use super::embed::{Write, with_file, with_parsed, write_path};
use super::js::Parsed;
use super::print::preformatted_body;
use crate::embed::{Embed, Kind as Hole, Request};
use crate::js::base::*;
use crate::js::embed::doc::{Texts, Writer as DocWriter, write_string};
use crate::js::format::{ExprOptions, write_expression};
use crate::js::parentheses::expression::needs_parentheses;
use crate::js::print::function::{FormatFunctionOptions, write_function};
use crate::js::print::parameters::should_hug_function_parameters;
use crate::js::template::{
  Embedded, SVELTE_EXPRESSION_JSX, SVELTE_EXPRESSION_TS, SVELTE_EXPRESSION_TSX, SVELTE_HEAD_JSX,
  SVELTE_HEAD_TS, SVELTE_HEAD_TSX, Syntax, expression_of, paths_of,
};
use crate::js::write;
use crate::stack::Stack;
use crate::strings;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::cmp::Reverse;

use super::writer::Writer;

pub(crate) struct CodeSettings<'o> {
  /// The component's options.
  pub(crate) options: &'o super::Options,
  /// The options of the scripts, in the component's width and indent.
  pub(crate) scripts: &'o crate::js::Options,
  /// `_svelte_ts`
  pub(crate) is_typescript: bool,
  pub(crate) stack: &'o Stack,
  pub(crate) parsed: &'o Parsed<'o>,
  /// Holds the trees of `parsed`.
  pub(crate) trees: &'o Allocator,
}

/// True if `e`'s printed form starts with something that Svelte reads differently right after `brace`:
/// `{/a/.test(b)}` closes a block, `{#a in b}` opens one, `{@a class {}}` is a tag and `{let[0]}` is a declaration.
/// The plugin prints these verbatim.
fn starts_like_a_tag<'a>(mut e: Expr<'a>, brace: Brace, f: &Formatter<'a>) -> bool {
  loop {
    if needs_parentheses(e, f) {
      return false;
    }
    e = match e.kind() {
      ExprKind::Regex(_) => return brace == Brace::InMarkup,
      ExprKind::Ident(name) => {
        return brace == Brace::InMarkup && matches!(name.0, "let" | "interface");
      }
      ExprKind::PrivateIdentifier(_) => return true,
      ExprKind::Class(class) => return class.decorators().next().is_some(),
      ExprKind::Dot { obj, .. } | ExprKind::Index { obj, .. } => obj,
      ExprKind::Call(call) | ExprKind::TaggedTemplate(call) => call.callee(),
      ExprKind::Binary { left, .. } => left,
      ExprKind::Assign { target, .. } => target,
      ExprKind::Cond { test, .. } => test,
      ExprKind::Unary { op: UnOp::PostInc | UnOp::PostDec, operand } => operand,
      ExprKind::As { expr, .. } | ExprKind::AsConst(expr) if !e.is_angle_bracket_assertion() => {
        expr
      }
      ExprKind::Satisfies { expr, .. }
      | ExprKind::NonNull(expr)
      | ExprKind::Instantiation { expr, .. } => expr,
      _ => return false,
    };
  }
}

/// True if one of the `comments` in `text` could be printed last. A comment at the start or end of its line is
/// deferred to the end of a line: `a[0\n/* b */\n]` prints as `a[0]\n/* b */`. Any other comment stays before the
/// token after it, unless that token is dropped, like parentheses and a statement's `;`, or is printed before the
/// comment: `a as B[/* c */]` prints as `a as B[] /* c */`. So it can end up last only if nothing but closing tokens
/// follows it.
fn can_end_with_comment(text: &[u8], comments: CommentList<'_>) -> bool {
  // The list is in print order, not source order.
  let Some(end) = comments.iter().map(|it| it.span().end).max() else {
    return false;
  };
  let mut after = text.get(end as usize..).unwrap_or_default();
  loop {
    after = strings::trim_js_whitespace_end(after);
    match after {
      [before @ .., b')' | b']' | b'}' | b'>' | b';'] => after = before,
      _ => break,
    }
  }
  after.is_empty()
    || (comments.iter()).any(|it| it.is_line() || it.has_newline_before() || it.has_newline_after())
}

/// True if `e`'s printed form can end with `as B`. `() => (a as B)` loses its parentheses, for example.
fn can_end_with_assertion(mut e: Expr<'_>) -> bool {
  loop {
    e = match e.kind() {
      ExprKind::As { expr, .. } | ExprKind::AsConst(expr) if e.is_angle_bracket_assertion() => expr,
      ExprKind::As { .. } | ExprKind::AsConst(_) => return true,
      ExprKind::Fn(function) => match function.body() {
        FnBody::Expr(body) => body,
        _ => return false,
      },
      ExprKind::Unary { op: UnOp::PostInc | UnOp::PostDec, .. } => return false,
      ExprKind::Assign { value: it, .. }
      | ExprKind::Binary { right: it, .. }
      | ExprKind::Cond { no: it, .. }
      | ExprKind::Unary { operand: it, .. }
      | ExprKind::Await(it)
      | ExprKind::Spread(it)
      | ExprKind::Yield { value: Some(it), .. } => it,
      _ => return false,
    };
  }
}

/// `textToDoc(forceIntoExpression(text), ..)`, plus the plugin's post-processing of the document. Returns
/// `Some(true)` if the output ends with a comment that runs to the end of its line, and `None` if nothing was
/// written.
fn write_js_expression(
  f: &mut Formatter<'_>,
  allocator: &mut Allocator,
  js: &Js<'_>,
  in_html: InHtml,
  settings: &CodeSettings<'_>,
) -> Option<bool> {
  if !js.is_on_one_line && write_path(f, js.text) {
    return Some(false);
  }
  let mut ends_with_line_comment = false;
  let parsed = settings.parsed.get(&js.text.as_ptr().addr()).filter(|it| it.len == js.text.len());
  let wrapped = match parsed {
    Some(parsed) => Cow::Borrowed(parsed.text.as_bytes()),
    None => Cow::Owned([b"(", js.text, b"\n)"].concat()),
  };
  let paths: &[&[u8]] = match settings.is_typescript {
    true if js.is_on_one_line => &[SVELTE_HEAD_TSX, SVELTE_HEAD_TS],
    true => &[SVELTE_EXPRESSION_TSX, SVELTE_EXPRESSION_TS],
    false if js.is_on_one_line => &[SVELTE_HEAD_JSX],
    false => &[SVELTE_EXPRESSION_JSX],
  };
  let write: Write<'_> = &mut |file, f| {
    let Some(e) = expression_of(file) else {
      return false;
    };
    let comments = f.comments().all();
    // The source text doesn't end with a comment, but the printed text could: `{#each a[0 // b\n]}`. The
    // source also has no `as` that Svelte would read as the block's own, but `{#each () => (a as B)}` has one
    // once its parentheses are gone.
    if js.forbids_trailing_comment
      && (can_end_with_comment(&wrapped, comments) || can_end_with_assertion(e))
    {
      return false;
    }
    // A comment on its own line is also printed at the end of a line, and so is every comment after it. A comment
    // that ends parentheses inside the expression is printed after it too: `{a ? b : (c // d\n)}`.
    let trailing = f.comments().of_node(e.as_chain_element()).trailing;
    ends_with_line_comment = (comments.iter())
      .filter(|it| {
        it.span().start >= e.span().end || trailing.iter().any(|t| t.span() == it.span())
      })
      .any(|it| it.is_line() || it.has_newline_before());
    let is_in_parentheses = (js.follows).is_some_and(|brace| starts_like_a_tag(e, brace, f));
    let content = format_with(|f| {
      if is_in_parentheses {
        return write!(f, ["(", e, ")"]);
      }
      match js.remove_parentheses {
        // `removeParentheses` mistakes a leading block comment for an unterminated one and keeps the
        // parentheses, which Svelte rejects around the two functions of a `bind:`.
        true => {
          let node = e.as_chain_element();
          write!(f, leading_comments(node));
          write_expression(e, ExprOptions::None, f);
          write!(f, trailing_comments(node));
        }
        false => write!(f, e),
      }
    });
    // After removing the line breaks, the plugin prints whatever follows a `//` comment at the end of its line before
    // it: `{#if a && b} // c`.
    match js.is_on_one_line {
      true if comments.iter().any(|it| it.is_line()) => {
        f.write_with_lines_removed_but_suffixes(&content)
      }
      true => f.write_with_lines_removed(&content),
      false => write!(f, content),
    }
    true
  };
  let is_written = match parsed {
    Some(parsed) => with_parsed(f, (parsed, settings.trees), paths[0], in_html, write),
    None => with_file(f, allocator, &wrapped, paths, in_html, write),
  };
  is_written.then_some(ends_with_line_comment)
}

/// Same as `write_js_expression`, for `forceIntoFunction(text)`, where `text` is a name and parameters.
fn write_js_function(
  f: &mut Formatter<'_>,
  allocator: &mut Allocator,
  js: &Js<'_>,
  in_html: InHtml,
  is_typescript: bool,
) -> bool {
  let program = [b"function ", js.text, b" {}"].concat();
  let paths = paths_of(syntax_of(is_typescript), &String::from_utf8_lossy(&program));
  with_file(f, allocator, &program, paths, in_html, &mut |file, f| {
    let Some(StmtKind::Fn(function)) = file.body().iter().next().map(|it| it.kind()) else {
      return false;
    };
    // This kind of comment is printed after the name, where Svelte requires the `(`:
    // `{#snippet a /* b */(c)}`.
    let first = function.params_with_this().next();
    let is_after_name = |it: Comment<'_>| {
      function.open_paren().is_some_and(|open| it.span().start < open)
        || (!it.is_line()
                        // A comment on its own line is printed before the parameter.
                        && !it.has_newline_before()
                        && (it.has_newline_after() || {
                            let after = file.text().get(it.span().end as usize..);
                            strings::trim_js_whitespace_start(after.unwrap_or_default())
                                .starts_with(b"//")
                        })
                        && first.is_some_and(|first| it.span().start < first.span().start))
    };
    // When the only parameter is hugged, no line ends before the `)`. A comment deferred to the end of a line
    // is then printed after the `)`, where Svelte requires the `}`: `{#snippet a({ b } = {}) // c\n}`. Inside
    // the brackets of the pattern or the default, and inside a type's braces, a line does end after the
    // comment.
    let hugged = first.filter(|_| should_hug_function_parameters(function, false, f));
    // Only the outermost ones, in source order.
    let types_with_braces = OnceCell::new();
    let types_with_braces = || {
      types_with_braces.get_or_init(|| {
        let all = (0..file.node_count()).filter_map(|id| match file.kind(id)? {
          AstKind::TSTypeLiteral(it) => Some(it.span),
          AstKind::TSMappedType(it) => Some(it.span),
          _ => None,
        });
        let mut spans: Vec<Span> = all.map(|it| Span::new(it.start, it.end)).collect();
        crate::js::sort::sort_by_key(&mut spans, |it| (it.start, Reverse(it.end)));
        spans.dedup_by(|it, outer| it.end <= outer.end);
        spans
      })
    };
    let is_after_hugged = |it: Comment<'_>| {
      let is_in = |part: Span| part.start <= it.span().start && it.span().end <= part.end;
      (it.is_line() || it.has_newline_before())
        && hugged.is_some_and(|hugged| {
          !is_in(hugged.pat().span())
            && !hugged.default().is_some_and(|it| is_in(it.span()))
            && !{
              let types = types_with_braces();
              let after = types.partition_point(|part| part.start <= it.span().start);
              after.checked_sub(1).is_some_and(|at| is_in(types[at]))
            }
        })
    };
    // Prettier moves a comment after a default's `=` into the parentheses that the default starts with, moves
    // it back out on the next run, and keeps alternating: `a = // b\n(c as D).e`.
    let starts = OnceCell::new();
    let starts = || {
      starts.get_or_init(|| {
        let all = (0..file.node_count()).filter_map(|id| match file.kind(id)? {
          AstKind::StaticMemberExpression(it) => Some((id, it.span)),
          AstKind::ComputedMemberExpression(it) => Some((id, it.span)),
          AstKind::PrivateFieldExpression(it) => Some((id, it.span)),
          AstKind::CallExpression(it) => Some((id, it.span)),
          _ => None,
        });
        let outermost =
          all.filter(|&(id, _)| !matches!(Node::of(file, file.parent_id(id)), Some(Node::Expr(_))));
        let mut starts: Vec<u32> = outermost.map(|(_, it)| it.start).collect();
        crate::js::sort::sort(&mut starts[..]);
        starts
      })
    };
    let is_before_parenthesis = |it: Comment<'_>| {
      let after = file.text().get(it.span().end as usize..).unwrap_or_default();
      let code = strings::trim_js_whitespace_start(after);
      let at = it.span().end + (after.len() - code.len()) as u32;
      it.is_line()
        && !it.has_newline_before()
        && code.starts_with(b"(")
        && starts().binary_search(&at).is_ok()
    };
    let comments = f.comments().all();
    if (comments.iter())
      .any(|it| is_after_name(it) || is_after_hugged(it) || is_before_parenthesis(it))
    {
      return false;
    }
    write_function(function, FormatFunctionOptions::default(), f);
    true
  })
}

/// Same as `write_js_expression`, for a statement, which is printed without its `;`.
fn write_js_statement(
  f: &mut Formatter<'_>,
  allocator: &mut Allocator,
  js: &Js<'_>,
  in_html: InHtml,
  is_typescript: bool,
) -> bool {
  let paths = paths_of(syntax_of(is_typescript), &String::from_utf8_lossy(js.text));
  with_file(f, allocator, js.text, paths, in_html, &mut |file, f| {
    let Some(statement) = file.body().iter().next() else {
      return false;
    };
    // The source text doesn't end with a comment, but the printed text could: `{const a = (b /* c */)}`.
    let comments = f.comments().all();
    if js.forbids_trailing_comment && can_end_with_comment(js.text, comments) {
      return false;
    }
    write!(f, statement);
    true
  })
}

/// `babel` or `babel-ts`
fn syntax_of(is_typescript: bool) -> Syntax {
  match is_typescript {
    true => Syntax::BabelTs,
    false => Syntax::Babel,
  }
}

fn write_js(
  js: &Js<'_>,
  out: &mut Writer<'_, '_>,
  allocator: &mut Allocator,
  settings: &CodeSettings<'_>,
) {
  let is_typescript = settings.is_typescript;
  let in_html = InHtml {
    root: match js.kind {
      JsKind::Statement => HtmlRoot::SvelteStatement,
      JsKind::Expression | JsKind::Function => HtmlRoot::SvelteExpression,
    },
    has_single_quotes: js.has_single_quotes,
    has_babel_tree: true,
    ..InHtml::default()
  };
  let ends_with_line_comment = out.foreign(|f| match js.kind {
    JsKind::Expression => write_js_expression(f, allocator, js, in_html, settings),
    JsKind::Function => {
      write_js_function(f, allocator, js, in_html, is_typescript).then_some(false)
    }
    JsKind::Statement => {
      write_js_statement(f, allocator, js, in_html, is_typescript).then_some(false)
    }
  });
  match ends_with_line_comment {
    // The plugin prints whatever follows the code before the comment: `{@const a = b} // c`.
    Some(true) => out.hardline(),
    Some(false) => {}
    // `catch (e) { return getText(node, options, true); }`
    None => {
      // The text may have lost its parentheses: `{(/a/b)}`.
      let is_in_parentheses = js.follows.is_some()
        && matches!(js.text.trim_ascii_start(), [b'/' | b'#' | b'@' | b':', ..])
        && !matches!(js.text.trim_ascii_start(), [b'/', b'/' | b'*', ..]);
      match is_in_parentheses {
        true => out.string(&[b"(", js.text, b")"].concat()),
        false => out.string(js.text),
      }
      let last_line = strings::last_index_of_char(js.text, b'\n').map_or(0, |it| it + 1);
      if strings::contains(&js.text[last_line..], b"//") {
        out.hardline();
      }
    }
  }
}

/// The texts of a style sheet, as they are.
struct Plain;

impl<'a> Texts<'a> for Plain {
  fn write(&mut self, text: &str, width: u32, f: &mut Formatter<'a>) {
    write_string(text.as_bytes(), width, f);
  }
}

/// How the content of a `<script>` or `<style>` is printed.
enum Body<'a> {
  /// What the hook or a formatter of tidy printed, with the indent on each line after the first.
  Text(String),
  Program(Box<Embedded<'a>>),
  Sheet(crate::css::Document),
}

/// The language of the content, by the name that `--lang` takes, and Prettier's parser.
fn names_of(parser: Parser) -> (&'static str, &'static str) {
  match parser {
    Parser::TypeScript => ("ts", "typescript"),
    Parser::BabelTs => ("js", "babel-ts"),
    Parser::Json => ("json", "json"),
    Parser::Css => ("css", "css"),
    Parser::Scss => ("scss", "scss"),
    Parser::Less => ("less", "less"),
    Parser::Sass => ("sass", "sass"),
  }
}

/// `textToDoc(content, { parser })`: the hook's text, or else tidy's own formatting. `level` is the number of indents
/// that the content starts at, if it's known.
fn body<'a>(
  content: &str,
  parser: Parser,
  level: Option<usize>,
  settings: &CodeSettings<'_>,
  (embed, allocator): (&mut dyn Embed, &'a Allocator),
) -> Option<Body<'a>> {
  let options = settings.options;
  let (lang, name) = names_of(parser);
  let request = Request {
    code: content,
    lang,
    kind: Hole::Block,
    host: Some("svelte"),
    attribute: false,
    indent: level.unwrap_or_default(),
    prefix: 0,
    suffix: 0,
    width: options.width,
    module: true,
  };
  if let Some(level) = level
    && let Some(text) = embed.format(Request { indent: level, ..request })
  {
    return Some(Body::Text(text));
  }
  let dialect = match parser {
    Parser::TypeScript | Parser::BabelTs => {
      let request = Request { lang: name, host: None, ..request };
      let program = Embedded::parse(allocator, &request, settings.scripts)?;
      return Some(Body::Program(Box::new(program)));
    }
    Parser::Json => {
      level?;
      let (tab_width, tabs) = (options.tab_width, options.tabs);
      let text = crate::embed::builtin(&request, tab_width, tabs, settings.scripts)?;
      return Some(Body::Text(text));
    }
    Parser::Css => crate::css::Dialect::Css,
    Parser::Scss => crate::css::Dialect::Scss,
    Parser::Less => crate::css::Dialect::Less,
    Parser::Sass => return None,
  };
  let css = crate::css::Options {
    dialect,
    width: options.width,
    tab_width: options.tab_width,
    tabs: options.tabs,
    ..options.css.clone()
  };
  let sheet = crate::css::document(content, &css, false, false, embed).ok()?;
  Some(Body::Sheet(sheet))
}

/// Writes `body` into the document of `f`, after a line break.
fn write_printed_body(body: &Body<'_>, f: &mut Formatter<'_>) {
  match body {
    Body::Text(text) => super::embed::write_string(text.as_bytes(), f),
    Body::Program(program) => program.write(f),
    Body::Sheet(sheet) => {
      let bump = bumpalo::Bump::new();
      let mut docs = crate::doc::Docs::new(&bump);
      sheet.write(&mut docs);
      DocWriter::new(&docs, 1, true).write(1, docs.len(), &mut Plain, f);
    }
  }
}

/// The Sass of `content` without the indent its lines share, formatted by the hook or by tidy at the margin: Vite hands
/// it to Sass as it is written, and Sass rejects an indented first line. `None` if it doesn't parse.
fn sass(content: &str, settings: &CodeSettings<'_>, embed: &mut dyn Embed) -> Option<String> {
  let code = dedented(content);
  let options = settings.options;
  let request = Request {
    code: &code,
    lang: "sass",
    kind: Hole::Block,
    host: Some("svelte"),
    attribute: false,
    indent: 0,
    prefix: 0,
    suffix: 0,
    width: options.width,
    module: true,
  };
  if let Some(text) = embed.format(request) {
    return Some(text);
  }
  let sass = crate::css::Options {
    tab_width: options.tab_width,
    tabs: options.tabs,
    ..options.sass.clone()
  };
  crate::css::format(&code, &sass, embed).ok()
}

/// `text` without the white space that its lines that aren't blank start with in common.
fn dedented(text: &str) -> String {
  let indent = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
  let shared = text.lines().filter(|it| !it.trim().is_empty()).map(indent).min().unwrap_or(0);
  let lines = text.lines().map(|line| line.get(shared.min(indent(line))..).unwrap_or_default());
  lines.collect::<Vec<_>>().join("\n")
}

/// `formatBodyContent`
fn write_body(
  content: &[u8],
  parser: Parser,
  out: &mut Writer<'_, '_>,
  settings: &CodeSettings<'_>,
  (embed, allocator): (&mut dyn Embed, &mut Allocator),
) {
  if parser == Parser::Sass {
    let sass = std::str::from_utf8(content).ok().and_then(|it| sass(it, settings, embed));
    let mut write = doc::Write { code: &mut |_, _| {}, stack: settings.stack };
    let body = sass.as_deref().map_or(content, str::as_bytes);
    let bump = bumpalo::Bump::new();
    return doc::write(&preformatted_body(Arena(&bump), body), out, &mut write);
  }
  let indents = settings.options.indent_blocks;
  let level = out.indent_level().map(|it| it as usize + usize::from(indents));
  allocator.reset();
  let allocator = &*allocator;
  let printed = std::str::from_utf8(content)
    .ok()
    .and_then(|content| body(content, parser, level, settings, (embed, allocator)));
  // The plugin writes the error to stderr and keeps the tag's content as is, except for the line breaks at both
  // ends.
  let Some(printed) = printed else {
    let mut write = doc::Write { code: &mut |_, _| {}, stack: settings.stack };
    let bump = bumpalo::Bump::new();
    return doc::write(&preformatted_body(Arena(&bump), content), out, &mut write);
  };
  if indents {
    out.start_indent();
  }
  out.hardline();
  out.foreign(|f| write_printed_body(&printed, f));
  if indents {
    out.end_indent();
  }
  out.hardline();
}

pub(crate) fn write_code(
  code: &Code<'_>,
  out: &mut Writer<'_, '_>,
  settings: &CodeSettings<'_>,
  (embed, allocator): (&mut dyn Embed, &mut Allocator),
) {
  match code {
    Code::Js(js) => write_js(js, out, allocator, settings),
    Code::Body { content, parser, .. } => {
      write_body(content, *parser, out, settings, (embed, allocator))
    }
  }
}
