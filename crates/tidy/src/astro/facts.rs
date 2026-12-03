//! What the template's printer needs that its TSX doesn't say, worked out as prettier-plugin-astro's `parser.ts` does:
//! SVG, `prettier-ignore`, class names, whitespace, tag pairs, and the code of scripts and style sheets.

use super::Template;
use super::children::{Children, Claimed, Pair};
use super::format::{Compress, Options};
use super::scan::{Kind, Note};
use super::tree::{Container, Kid, Tree};
use super::whitespace::{self, Change, Settings, is_blank};
use crate::Error;
use crate::embed::{Embed, Hole, Request};
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, VisitMut, walk, walk_mut};
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;

/// How an element's content prints, in place of its children.
pub(crate) enum Content<'a> {
  /// As it is written. `group` puts the tags and the text in a group.
  Verbatim { group: bool },
  /// A program of a script, printed in the document.
  Script(Box<crate::js::template::Embedded<'a>>),
  /// A style sheet's document.
  Sheet(crate::css::Document),
  /// Code that another formatter or the host formatted.
  Text(String),
  /// Sass, formatted, whose lines start at the margin: Astro hands it to Sass as it is written, and Sass rejects an
  /// indented first line.
  Margin(String),
}

/// How an attribute's value prints, for `compressHTML` but `"jsx"`.
pub(crate) enum Attribute {
  /// A `srcset`, laid out as its candidates, or as written with `&quot;` if they don't parse.
  Srcset(Option<Vec<(String, String, usize)>>, String),
  /// A `style`'s declarations.
  Style(crate::css::Document),
}

pub(crate) struct Facts<'a> {
  pub(crate) print: &'a str,
  pub(crate) settings: Settings,
  pub(crate) shorthand: Option<bool>,
  /// The template has children, so it prints.
  pub(crate) has_template: bool,
  notes: Vec<Note>,
  /// The texts that print otherwise than they're written, by where oxc's text starts: Astro's texts in it.
  texts: FxHashMap<u32, Vec<Cow<'a, str>>>,
  contents: FxHashMap<u32, Content<'a>>,
  ignored: FxHashSet<u32>,
  /// The values of attributes that print otherwise than they're written, with their quotes, by where each starts.
  strings: FxHashMap<u32, String>,
  /// What each doctype prints, by where it starts.
  doctypes: FxHashMap<u32, String>,
  /// The top-level elements whose content prints at the margin, without `indentBlocks`, by where each starts.
  flush: FxHashSet<u32>,
  /// How the children of each element and fragment print, by where it starts, if the plugin prints them.
  claimed: FxHashMap<u32, Claimed>,
  /// The values of `srcset` and `style` attributes that the plugin formats, by where each attribute starts.
  attributes: FxHashMap<u32, Attribute>,
}

/// `printDoctype`: `<!doctype html>`, whatever the case of `doctype` and of the name.
fn doctype(raw: &str) -> String {
  let value = ["doctype", "DOCTYPE", "Doctype"]
    .iter()
    .find_map(|it| raw.strip_prefix(it))
    .map_or(raw.trim(), str::trim);
  let space = value.find(char::is_whitespace).unwrap_or(value.len());
  format!("<!doctype {}{}>", value[..space].to_lowercase(), &value[space..])
}

/// The parsers that the plugin picks for a `<script>`: `inferScriptParser`.
fn script_parser(tree: &Tree<'_, '_>, element: &JSXElement<'_>) -> &'static str {
  let only_src = element.opening_element.attributes.iter().all(|item| match item {
    JSXAttributeItem::Attribute(it) => tree.attribute_name(it) == "src",
    JSXAttributeItem::SpreadAttribute(_) => false,
  });
  if only_src {
    return "babel-ts";
  }
  match tree.string_attribute(element, "type") {
    None | Some("module" | "text/javascript" | "text/babel" | "application/javascript") => "babel",
    Some("application/x-typescript") => "babel-ts",
    Some("text/markdown") => "markdown",
    Some("text/html") => "html",
    Some("text/x-handlebars-template") => "glimmer",
    Some(kind)
      if kind.ends_with("json") || kind.ends_with("importmap") || kind == "speculationrules" =>
    {
      "json"
    }
    Some(_) => "babel-ts",
  }
}

/// `manualDedent`: the text without the indent that all its lines with text share.
fn manual_dedent(input: &str) -> Cow<'_, str> {
  let is_space = |it: char| {
    crate::strings::trim_js_whitespace(it.encode_utf8(&mut [0; 4]).as_bytes()).is_empty()
  };
  let mut least = usize::MAX;
  let mut fill = None;
  for row in input.split('\n') {
    let Some(first) = row.chars().next() else { continue };
    if !is_space(first) {
      least = 0;
      break;
    }
    let indent = row.chars().take_while(|it| is_space(*it)).count();
    if row.chars().nth(indent).is_none() {
      continue;
    }
    fill.get_or_insert(first);
    least = least.min(row.chars().take(indent).map(char::len_utf16).sum());
  }
  let (Some(fill), 1..=usize::MAX) = (fill, least) else { return Cow::Borrowed(input) };
  if least == usize::MAX {
    return Cow::Borrowed(input);
  }
  let prefix: String = std::iter::repeat_n(fill, least).collect();
  let rows: Vec<&str> =
    input.split('\n').map(|row| row.strip_prefix(prefix.as_str()).unwrap_or(row)).collect();
  Cow::Owned(rows.join("\n"))
}

/// `printClassNames`: each line of a `class` with one space between its names.
fn class_names(value: &str) -> String {
  let is_space = |it: char| {
    crate::strings::trim_js_whitespace(it.encode_utf8(&mut [0; 4]).as_bytes()).is_empty()
  };
  let trimmed = crate::strings::trim_js_whitespace(value.as_bytes());
  let trimmed = std::str::from_utf8(trimmed).unwrap_or(value);
  let rows = trimmed.split(['\r', '\n']).filter(|row| !row.is_empty());
  let rows = rows.map(|row| {
    let lead: String = row.chars().take_while(|it| is_space(*it)).collect();
    let words: Vec<&str> = row.split(is_space).filter(|it| !it.is_empty()).collect();
    format!("{lead}{}", words.join(" "))
  });
  rows.collect::<Vec<_>>().join("\n")
}

impl<'a> Facts<'a> {
  pub(crate) fn build(
    template: &mut Template<'a>,
    options: &Options,
    scripts: &crate::js::Options,
    allocator: &'a oxc_allocator::Allocator,
    embed: &mut dyn Embed,
  ) -> Result<Facts<'a>, Error> {
    template.notes.sort_by_key(|it| it.start);
    let settings = Settings { mode: options.compress, sensitivity: options.whitespace };
    let print = template.print;
    let Some(root) = root_of(&template.program) else {
      return Err(Error::Syntax { message: "the template isn't a fragment".into(), at: 0 });
    };
    let mut tree = Tree::new(print, &template.notes);
    tree.mark_svg(root);
    let changes = match settings.mode {
      Compress::Jsx => whitespace::normalize(&tree, Container::Fragment(root), settings),
      _ => whitespace::blank_containers(&tree, root, settings),
    };
    let mut walker = Walker {
      tree: &tree,
      options,
      scripts,
      allocator,
      embed,
      changes: &changes,
      depth: 0,
      indent: 1,
      flush: FxHashSet::default(),
      error: None,
      texts: FxHashMap::default(),
      contents: FxHashMap::default(),
      ignored: FxHashSet::default(),
      strings: FxHashMap::default(),
      attributes: FxHashMap::default(),
    };
    walker.container(Container::Fragment(root));
    walker.visit_jsx_fragment_children(root);
    if let Some(error) = walker.error {
      return Err(error);
    }
    let has_template = tree.kids(Container::Fragment(root)).iter().any(|kid| match kid {
      Kid::Text { start, .. } => changes.get(start) != Some(&Change::Drop),
      _ => true,
    });
    let Walker { texts, contents, ignored, strings, attributes, flush, .. } = walker;
    let children = Children { tree: &tree, changes: &changes, ignored: &ignored, settings };
    let mut claims = Claims {
      children: &children,
      root: root.span.start,
      claim: settings.mode != Compress::Jsx,
      self_close: FxHashSet::default(),
      clear: FxHashSet::default(),
      claimed: FxHashMap::default(),
    };
    claims.visit_jsx_fragment(root);
    let Claims { self_close, clear, claimed, .. } = claims;
    let dropped: FxHashSet<u32> = changes
      .iter()
      .filter(|(_, change)| **change == Change::Drop)
      .map(|(start, _)| *start)
      .collect();
    drop(tree);
    let mut pairs =
      Pairs { self_close: &self_close, clear: &clear, dropped: &dropped, breaks: &template.notes };
    pairs.visit_program(&mut template.program);
    let doctypes = (template.notes.iter())
      .filter(|it| it.kind == Kind::Doctype)
      .map(|it| (it.start, doctype(&print[it.start as usize + 2..it.end as usize - 1])))
      .collect();
    Ok(Facts {
      flush,
      attributes,
      claimed,
      doctypes,
      print,
      settings,
      shorthand: options.shorthand,
      has_template,
      notes: std::mem::take(&mut template.notes),
      texts,
      contents,
      ignored,
      strings,
    })
  }

  /// The note that starts at `start`, of one of `kinds`.
  pub(crate) fn note(&self, start: u32, kinds: &[Kind]) -> Option<Note> {
    let first = self.notes.partition_point(|it| it.start < start);
    self.notes[first..]
      .iter()
      .take_while(|it| it.start == start)
      .find(|it| kinds.contains(&it.kind))
      .copied()
  }

  /// Astro's texts in oxc's text at `start`, if they print otherwise than oxc's.
  pub(crate) fn texts(&self, start: u32) -> Option<&[Cow<'a, str>]> {
    self.texts.get(&start).map(|it| &it[..])
  }

  pub(crate) fn content(&self, start: u32) -> Option<&Content<'a>> {
    self.contents.get(&start)
  }

  pub(crate) fn is_ignored(&self, start: u32) -> bool {
    self.ignored.contains(&start)
  }

  /// The value with quotes that prints for the string at `start`, if it isn't the one written.
  pub(crate) fn string(&self, start: u32) -> Option<&str> {
    self.strings.get(&start).map(String::as_str)
  }

  pub(crate) fn attribute(&self, start: u32) -> Option<&Attribute> {
    self.attributes.get(&start)
  }

  /// Whether the content of the element at `start` prints at the margin.
  pub(crate) fn is_flush(&self, start: u32) -> bool {
    self.flush.contains(&start)
  }

  pub(crate) fn claimed(&self, start: u32) -> Option<&Claimed> {
    self.claimed.get(&start)
  }

  pub(crate) fn doctype(&self, start: u32) -> &str {
    self.doctypes.get(&start).map_or("", String::as_str)
  }

  pub(crate) fn text(&self, start: u32, end: u32) -> &'a str {
    &self.print[start as usize..end as usize]
  }
}

fn root_of<'p, 'a>(program: &'p Program<'a>) -> Option<&'p JSXFragment<'a>> {
  match program.body.first()? {
    Statement::ExpressionStatement(it) => match &it.expression {
      Expression::JSXFragment(fragment) => Some(fragment),
      _ => None,
    },
    _ => None,
  }
}

struct Walker<'w, 't, 'a> {
  tree: &'w Tree<'t, 'a>,
  options: &'w Options,
  scripts: &'w crate::js::Options,
  allocator: &'a oxc_allocator::Allocator,
  embed: &'w mut dyn Embed,
  changes: &'w FxHashMap<u32, Change>,
  /// The indents around what is visited: the elements and braces it's in.
  depth: usize,
  /// The indent that the content of the element being visited starts at.
  indent: usize,
  flush: FxHashSet<u32>,
  error: Option<Error>,
  texts: FxHashMap<u32, Vec<Cow<'a, str>>>,
  contents: FxHashMap<u32, Content<'a>>,
  ignored: FxHashSet<u32>,
  strings: FxHashMap<u32, String>,
  attributes: FxHashMap<u32, Attribute>,
}

/// `decodeQuoteEntities`
fn decode_quotes(text: &str) -> String {
  text.replace("&apos;", "'").replace("&quot;", "\"")
}

impl<'a> Walker<'_, '_, 'a> {
  fn visit_jsx_fragment_children(&mut self, root: &JSXFragment<'a>) {
    for child in &root.children {
      self.visit_jsx_child(child);
    }
  }

  /// The text that a child text prints, or `None` if it's dropped.
  fn kid_text(&self, kid: Kid<'_, 'a>) -> Option<Cow<'a, str>> {
    let Kid::Text { start, .. } = kid else { return None };
    match self.changes.get(&start) {
      Some(Change::Drop) => None,
      Some(Change::Text(text)) => Some(Cow::Owned(text.clone())),
      None => Some(Cow::Borrowed(self.tree.text_of(kid))),
    }
  }

  /// `applyPrettierIgnore`, and the texts of the children, for one element or fragment.
  fn container(&mut self, container: Container<'_, 'a>) {
    let kids = self.tree.kids(container);
    for (index, kid) in kids.iter().enumerate() {
      let Kid::Comment(start) = *kid else { continue };
      let Some(note) = self.tree.note(start, &[Kind::Comment]) else { continue };
      let value = self.tree.text(note.start + 4, note.end - 3);
      if crate::strings::trim_js_whitespace(value.as_bytes()) != self.options.ignore.as_bytes() {
        continue;
      }
      if let Some(target) = kids[index + 1..].iter().find(|it| !it.is_text()) {
        self.ignored.insert(target.start());
      }
    }
    let mut next = 0;
    for child in container.children() {
      let JSXChild::Text(text) = child else {
        next += 1;
        continue;
      };
      let first = next;
      while kids
        .get(next)
        .is_some_and(|kid| matches!(kid, Kid::Text { end, .. } if *end <= text.span.end))
      {
        next += 1;
      }
      let pieces = &kids[first..next];
      let changed =
        pieces.len() > 1 || pieces.iter().any(|kid| self.changes.contains_key(&kid.start()));
      if changed {
        let texts = pieces.iter().filter_map(|kid| self.kid_text(*kid)).collect();
        self.texts.insert(text.span.start, texts);
      }
    }
  }

  /// `markAttribute`: a `class`'s names one space apart, and for `compressHTML` but `"jsx"`, the values of `srcset` and
  /// `style`.
  fn attributes(&mut self, element: &JSXElement<'a>) {
    let tag = self.tree.tag(element);
    let is_html = tag.is_some() && !super::tree::is_component(tag);
    let formats = self.options.compress != Compress::Jsx && self.options.format_embedded;
    for item in &element.opening_element.attributes {
      let JSXAttributeItem::Attribute(attribute) = item else { continue };
      let (Some(value), Some(JSXAttributeValue::StringLiteral(literal))) =
        (self.tree.string(attribute), &attribute.value)
      else {
        continue;
      };
      let name = self.tree.attribute_name(attribute);
      let written = value;
      #[cfg(feature = "tailwind")]
      let sorted = (self.options.tailwind.as_ref())
        .and_then(|sort| super::tailwind::sorted_static(sort, name, value));
      #[cfg(not(feature = "tailwind"))]
      let sorted: Option<String> = None;
      let value = sorted.as_deref().unwrap_or(value);
      if name == "class" {
        let names = class_names(value);
        if names != written {
          self.strings.insert(literal.span.start, format!("\"{}\"", names.replace('"', "&quot;")));
        }
      } else if value != written {
        let quote = self.tree.text(literal.span.start, literal.span.start + 1);
        self.strings.insert(literal.span.start, format!("{quote}{value}{quote}"));
      }
      if !formats || is_blank(value) {
        continue;
      }
      let lower = name.to_ascii_lowercase();
      if lower == "srcset" && matches!(tag, Some("img" | "source")) {
        let decoded = decode_quotes(value);
        let entries = crate::html::srcset_entries(decoded.as_bytes());
        self
          .attributes
          .insert(attribute.span.start, Attribute::Srcset(entries, value.replace('"', "&quot;")));
      } else if lower == "style" && is_html {
        let options = crate::css::Options {
          width: self.options.width,
          tab_width: self.options.tab_width,
          tabs: self.options.tabs,
          ..crate::css::Options::default()
        };
        let code = decode_quotes(value);
        if let Ok(document) = crate::css::document(&code, &options, true, false, &mut *self.embed) {
          self.attributes.insert(attribute.span.start, Attribute::Style(document));
        }
      }
    }
  }

  /// The plugin's `embed` for an element's content, and its printing of raw content without `embed`.
  fn content(&mut self, element: &JSXElement<'a>) -> Result<(), Error> {
    if self.tree.tag(element).is_none() || self.ignored.contains(&element.span.start) {
      return Ok(());
    }
    let Some(closing) = &element.closing_element else { return Ok(()) };
    let tag = self.tree.tag(element).unwrap_or_default();
    let (start, end) = (element.opening_element.span.end, closing.span.start);
    let source = self.tree.text(start, end);
    let raw = self.tree.opens_raw_subtree(element);
    if !self.options.format_embedded {
      if raw && !element.children.is_empty() && !is_blank(source) {
        self.contents.insert(element.span.start, Content::Verbatim { group: false });
      }
      return Ok(());
    }
    let is_sass = tag == "style"
      && (self.tree.string_attribute(element, "lang"))
        .is_some_and(|it| it.eq_ignore_ascii_case("sass"));
    let flush = is_sass || (!self.options.indent_blocks && self.depth == 0);
    self.indent = if flush { 0 } else { self.depth + 1 };
    let content = match tag {
      "script" | "style" if is_blank(source) => return Ok(()),
      "script" => self.script(element, source)?,
      "style" => self.style(element, source)?,
      _ if raw => Content::Verbatim { group: false },
      _ => return Ok(()),
    };
    if flush && !matches!(content, Content::Verbatim { .. } | Content::Margin(_)) {
      self.flush.insert(element.span.start);
    }
    self.contents.insert(element.span.start, content);
    Ok(())
  }

  fn request<'c>(&self, code: &'c str, parser: &'c str) -> Request<'c> {
    let (lang, host) = match parser {
      "babel" => ("js", Some("astro")),
      "babel-ts" => ("ts", Some("astro")),
      _ => (Request::new(code, parser, Hole::Block).lang, None),
    };
    Request {
      lang,
      host,
      width: self.options.width,
      indent: self.indent,
      ..Request::new(code, parser, Hole::Block)
    }
  }

  fn script(&mut self, element: &JSXElement<'a>, source: &'a str) -> Result<Content<'a>, Error> {
    let parser = script_parser(self.tree, element);
    let request = self.request(source, parser);
    if let Some(text) = self.embed.format(request) {
      return Ok(Content::Text(text));
    }
    if let Some(program) =
      crate::js::template::Embedded::parse(self.allocator, &request, self.scripts)
    {
      return Ok(Content::Script(Box::new(program)));
    }
    let (tab_width, tabs) = (self.options.tab_width, self.options.tabs);
    let text = match parser {
      "html" => {
        let options = crate::html::Options {
          width: self.options.width.saturating_sub(self.indent * tab_width),
          tab_width,
          tabs,
          js: self.scripts.clone(),
          ..crate::html::Options::default()
        };
        let formatted = crate::html::format(source, &options, &mut *self.embed);
        let formatted = formatted.map_err(|error| inside(element, error))?;
        Some(formatted.trim_end().to_owned())
      }
      "glimmer" => {
        let options = crate::handlebars::Options {
          width: self.options.width.saturating_sub(self.indent * tab_width),
          tab_width,
          tabs,
          ..crate::handlebars::Options::default()
        };
        let formatted = crate::handlebars::format(source, &options, &mut *self.embed);
        let formatted = formatted.map_err(|error| inside(element, error))?;
        Some(formatted.trim_end().to_owned())
      }
      _ => crate::embed::builtin(&request, tab_width, tabs, self.scripts),
    };
    text.map(Content::Text).ok_or_else(|| script_error(element, source, parser))
  }

  fn style(&mut self, element: &JSXElement<'a>, source: &'a str) -> Result<Content<'a>, Error> {
    let lang = self.tree.string_attribute(element, "lang").map(str::to_ascii_lowercase);
    let dialect = match lang.as_deref() {
      None | Some("css") => crate::css::Dialect::Css,
      Some("scss") => crate::css::Dialect::Scss,
      Some("less") => crate::css::Dialect::Less,
      Some("sass") => crate::css::Dialect::Sass,
      _ => return Ok(Content::Verbatim { group: true }),
    };
    let code = manual_dedent(source);
    let parser = match dialect {
      crate::css::Dialect::Scss => "scss",
      crate::css::Dialect::Less => "less",
      crate::css::Dialect::Sass => "sass",
      _ => "css",
    };
    let is_sass = dialect == crate::css::Dialect::Sass;
    if let Some(text) = self.embed.format(self.request(&code, parser)) {
      return Ok(if is_sass { Content::Margin(text) } else { Content::Text(text) });
    }
    let base = if is_sass { &self.options.sass } else { &self.options.css };
    let options = crate::css::Options {
      dialect,
      width: self.options.width,
      tab_width: self.options.tab_width,
      tabs: self.options.tabs,
      ..base.clone()
    };
    if is_sass {
      return crate::css::format(&code, &options, &mut *self.embed)
        .map(|text| Content::Margin(text.trim_end().to_owned()))
        .map_err(|error| sheet_error(element, source, &code, error));
    }
    crate::css::document(&code, &options, false, false, &mut *self.embed)
      .map(Content::Sheet)
      .map_err(|error| sheet_error(element, source, &code, error))
  }
}

/// `error` of the content of `element`, at its offset in the template's text.
fn inside(element: &JSXElement<'_>, error: Error) -> Error {
  match error {
    Error::Syntax { message, at } => {
      Error::Syntax { message, at: element.opening_element.span.end as usize + at }
    }
    error => error,
  }
}

/// The syntax error of a script that doesn't format, at its offset in the template's text.
fn script_error(element: &JSXElement<'_>, source: &str, parser: &str) -> Error {
  let start = element.opening_element.span.end;
  let source_type = match parser {
    "babel" => oxc_span::SourceType::jsx(),
    "babel-ts" => oxc_span::SourceType::tsx(),
    _ => {
      let message = format!("the {parser} of a <script> doesn't parse");
      return Error::Syntax { message, at: start as usize };
    }
  };
  let allocator = oxc_allocator::Allocator::default();
  let parsed =
    oxc_parser::Parser::new(&allocator, source, source_type).with_options(super::options()).parse();
  super::rejected(&parsed, |it| it + start).unwrap_or_else(|| Error::Syntax {
    message: "the script doesn't format".into(),
    at: start as usize,
  })
}

/// The syntax error of a style sheet, from its offset in `code`, which is `source` without its common indent, to its
/// offset in the template's text.
fn sheet_error(element: &JSXElement<'_>, source: &str, code: &str, error: Error) -> Error {
  let Error::Syntax { message, at } = error else { return error };
  let line = code[..at.min(code.len())].matches('\n').count();
  let column = at - code[..at.min(code.len())].rfind('\n').map_or(0, |it| it + 1);
  let removed = source.split('\n').nth(line).map_or(0, |row| {
    let kept = code.split('\n').nth(line).map_or(0, str::len);
    row.len() - kept
  });
  let row_start: usize = source.split('\n').take(line).map(|row| row.len() + 1).sum();
  let start = element.opening_element.span.end as usize;
  Error::Syntax { message, at: start + row_start + removed + column }
}

impl<'a> Visit<'a> for Walker<'_, '_, 'a> {
  fn visit_jsx_element(&mut self, it: &JSXElement<'a>) {
    if self.error.is_some() {
      return;
    }
    self.attributes(it);
    self.container(Container::Element(it));
    if let Err(error) = self.content(it) {
      self.error = Some(error);
      return;
    }
    self.depth += 1;
    walk::walk_jsx_element(self, it);
    self.depth -= 1;
  }

  fn visit_jsx_fragment(&mut self, it: &JSXFragment<'a>) {
    self.container(Container::Fragment(it));
    self.depth += 1;
    walk::walk_jsx_fragment(self, it);
    self.depth -= 1;
  }

  fn visit_jsx_expression_container(&mut self, it: &JSXExpressionContainer<'a>) {
    self.depth += 1;
    walk::walk_jsx_expression_container(self, it);
    self.depth -= 1;
  }
}

/// The tag pairs, and the children that the plugin prints itself.
struct Claims<'c, 'r, 't, 'a> {
  children: &'c Children<'r, 't, 'a>,
  root: u32,
  claim: bool,
  self_close: FxHashSet<u32>,
  clear: FxHashSet<u32>,
  claimed: FxHashMap<u32, Claimed>,
}

impl<'a> Visit<'a> for Claims<'_, '_, '_, 'a> {
  fn visit_jsx_element(&mut self, it: &JSXElement<'a>) {
    match self.children.pair(it) {
      Pair::SelfClose => {
        self.self_close.insert(it.span.start);
      }
      Pair::Clear => {
        self.clear.insert(it.span.start);
      }
      Pair::Keep => {}
    }
    if self.claim
      && let Some(claimed) = self.children.claim(Container::Element(it), false)
    {
      self.claimed.insert(it.span.start, claimed);
    }
    walk::walk_jsx_element(self, it);
  }

  fn visit_jsx_fragment(&mut self, it: &JSXFragment<'a>) {
    let is_root = it.span.start == self.root;
    if self.claim
      && let Some(claimed) = self.children.claim(Container::Fragment(it), is_root)
    {
      self.claimed.insert(it.span.start, claimed);
    }
    walk::walk_jsx_fragment(self, it);
  }
}

/// Applies the tag pairs and drops the texts that whitespace drops.
struct Pairs<'p> {
  self_close: &'p FxHashSet<u32>,
  clear: &'p FxHashSet<u32>,
  dropped: &'p FxHashSet<u32>,
  breaks: &'p [Note],
}

impl Pairs<'_> {
  /// Whether all of Astro's texts in an oxc text are dropped.
  fn drops(&self, text: &JSXText<'_>) -> bool {
    let first = self.breaks.partition_point(|it| it.start <= text.span.start);
    let inner = self.breaks[first..]
      .iter()
      .take_while(|it| it.start < text.span.end)
      .filter(|it| it.kind == Kind::Break);
    self.dropped.contains(&text.span.start)
      && inner.clone().all(|it| self.dropped.contains(&it.start))
  }

  fn retain(&self, children: &mut oxc_allocator::Vec<'_, JSXChild<'_>>) {
    children.retain(|child| !matches!(child, JSXChild::Text(text) if self.drops(text)));
  }
}

impl<'a> VisitMut<'a> for Pairs<'_> {
  fn visit_jsx_element(&mut self, it: &mut JSXElement<'a>) {
    if self.self_close.contains(&it.span.start) {
      it.closing_element = None;
      it.children.clear();
    } else if self.clear.contains(&it.span.start) {
      it.children.clear();
    } else {
      self.retain(&mut it.children);
    }
    walk_mut::walk_jsx_element(self, it);
  }

  fn visit_jsx_fragment(&mut self, it: &mut JSXFragment<'a>) {
    self.retain(&mut it.children);
    walk_mut::walk_jsx_fragment(self, it);
  }
}
