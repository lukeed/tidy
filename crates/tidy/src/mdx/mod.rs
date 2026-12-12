//! MDX: Markdown with ESM, JSX and JavaScript expressions.
//!
//! markdown-rs identifies MDX boundaries, with Oxc validating its JavaScript. Markdown
//! is printed by [`crate::markdown`], and JavaScript by [`crate::js`]. JSX children
//! remain Markdown, not JavaScript JSX text.

mod parse;

use std::ops::Range;

use markdown_mdx::mdast::{AttributeContent, AttributeValue, Node};

use crate::embed::{Hole, Host, Request};
use crate::{Error, js, markdown};

/// Formats MDX using the JavaScript printer's reusable thread-local buffers.
#[derive(Default)]
pub struct Formatter {
  output: String,
}

impl Formatter {
  /// Formats MDX using Markdown's prose options and JavaScript's script options.
  /// The callback formats fenced code and front matter, as in [`markdown::format_with`].
  pub fn format(
    &mut self,
    source: &str,
    markdown: &markdown::Options,
    scripts: &js::Options,
    mut code: impl FnMut(markdown::Code<'_>) -> Option<String>,
  ) -> Result<&str, Error> {
    let original = source;
    let (bom, source) = crate::without_bom(source);
    let tree = parse::parse(source).map_err(|error| crate::located(error, original, false))?;
    let scripts = js::Options {
      dialect: js::Dialect::Js,
      width: markdown.width,
      eol: crate::Eol::Lf,
      ..scripts.clone()
    };
    let mut prefix = "tidymdx".to_owned();
    while source.contains(&prefix) {
      prefix.push('x');
    }
    let mut writer = Writer {
      source,
      markdown,
      scripts: &scripts,
      code: &mut code,
      prefix,
      next: 0,
      mark: Mark::new(source),
      stack: crate::stack::Stack::new(),
    };
    self.output = writer
      .markdown(tree.children().unwrap(), 0..source.len(), false, None)
      .map_err(|error| crate::located(error, original, false))?
      .replace("\r\n", "\n");
    // Refuse invalid generated MDX rather than allowing a partially formatted file to
    // be written. The same JavaScript callbacks validate the output's MDX boundaries.
    parse::parse(&self.output)?;
    Ok(crate::with_bom(bom, &mut self.output))
  }
}

struct Writer<'a> {
  source: &'a str,
  markdown: &'a markdown::Options,
  scripts: &'a js::Options,
  code: &'a mut dyn FnMut(markdown::Code<'_>) -> Option<String>,
  prefix: String,
  next: usize,
  mark: Mark<'a>,
  stack: crate::stack::Stack,
}

/// Unique private-use characters that name inline placeholders. One character keeps a
/// placeholder as narrow as the shortest inline node, so it can be padded to its width.
struct Mark<'a> {
  source: &'a str,
  private: bool,
  next: u32,
}

impl<'a> Mark<'a> {
  fn new(source: &'a str) -> Self {
    let private = source.chars().any(|char| Self::range(char as u32).is_some());
    Mark { source, private, next: 0xE000 }
  }

  /// The private-use range containing `code`, as its last code point.
  fn range(code: u32) -> Option<u32> {
    [(0xE000, 0xF8FF), (0xF0000, 0xFFFFD), (0x100000, 0x10FFFD)]
      .into_iter()
      .find_map(|(start, end)| (start..=end).contains(&code).then_some(end))
  }

  fn take(&mut self) -> Option<char> {
    loop {
      let code = self.next;
      self.next = match Self::range(code)? {
        0xF8FF if code == 0xF8FF => 0xF0000,
        0xFFFFD if code == 0xFFFFD => 0x100000,
        _ => code + 1,
      };
      let char = char::from_u32(code)?;
      if !self.private || !self.source.contains(char) {
        return Some(char);
      }
    }
  }
}

struct Replacement {
  range: Range<usize>,
  token: String,
  text: String,
  container: bool,
}

impl Writer<'_> {
  fn markdown(
    &mut self,
    children: &[Node],
    range: Range<usize>,
    inline: bool,
    container: Option<&str>,
  ) -> Result<String, Error> {
    if !self.stack.has_room() {
      return Err(Error::TooDeep);
    }
    let mut replacements = Vec::new();
    self.collect(children, &mut replacements, inline || container.is_some(), false)?;
    let mut masked = String::new();
    let mut at = range.start;
    for replacement in &replacements {
      masked.push_str(&self.source[at..replacement.range.start]);
      masked.push_str(&replacement.token);
      at = replacement.range.end;
    }
    masked.push_str(&self.source[at..range.end]);
    if let Some(prefix) = container {
      let plain = masked
        .lines()
        .enumerate()
        .map(|(index, line)| {
          if index == 0 {
            line
          } else {
            line
              .strip_prefix(prefix)
              .or_else(|| line.strip_prefix(prefix.trim_end()))
              .unwrap_or(line)
          }
        })
        .collect::<Vec<_>>()
        .join("\n");
      masked = if inline { plain } else { unindent(&plain) };
    }
    // Inline JSX text is observable by components (including repeated and boundary
    // spaces). Unlike prose, it must not go through Markdown's whitespace collapsing.
    let output =
      if inline { masked } else { markdown::format_with(&masked, self.markdown, &mut self.code) };
    let layouts = if replacements.iter().any(|replacement| replacement.container) {
      literal_layouts(&output, &self.prefix)
    } else {
      Vec::new()
    };
    let mut layouts = layouts.into_iter().peekable();
    let mut restored = String::with_capacity(output.len());
    let mut cursor = 0;
    for replacement in replacements {
      let Some(offset) = output[cursor..].find(&replacement.token) else {
        return Err(syntax("Markdown printer lost an MDX node", replacement.range.start));
      };
      let at = cursor + offset;
      let line = output[..at].rsplit('\n').next().unwrap_or_default();
      let prefix = continuation(line);
      while layouts.peek().is_some_and(|&(offset, _)| offset < at) {
        layouts.next();
      }
      let layout =
        layouts.peek().filter(|&&(offset, _)| offset == at).map_or(0, |&(_, width)| width);
      let literal_prefix =
        if replacement.container { &prefix[..prefix.len().saturating_sub(layout)] } else { "" };
      let text = continue_lines(&replacement.text, &prefix, literal_prefix);
      restored.push_str(&output[cursor..at]);
      restored.push_str(&text);
      cursor = at + replacement.token.len();
    }
    restored.push_str(&output[cursor..]);
    Ok(restored)
  }

  fn collect(
    &mut self,
    nodes: &[Node],
    out: &mut Vec<Replacement>,
    jsx: bool,
    container: bool,
  ) -> Result<(), Error> {
    if !self.stack.has_room() {
      return Err(Error::TooDeep);
    }
    for node in nodes {
      let position = node.position().unwrap();
      let mut range = position.start.offset..position.end.offset;
      if jsx && matches!(node, Node::Paragraph(_) | Node::Heading(_)) {
        let raw = &self.source[range.clone()];
        range.start += raw.len() - raw.trim_start_matches([' ', '\t']).len();
      }
      let (text, flow) = match node {
        Node::Paragraph(_) | Node::Heading(_) if jsx => {
          let prefix =
            continuation(self.source[..range.start].rsplit('\n').next().unwrap_or_default());
          let text = self.markdown(node.children().unwrap(), range.clone(), true, Some(&prefix))?;
          let flow = matches!(node, Node::Paragraph(_))
            && node.children().unwrap().iter().all(|node| {
              matches!(node, Node::MdxJsxTextElement(_) | Node::MdxTextExpression(_))
                || matches!(node, Node::Text(text) if text.value.trim().is_empty())
            });
          (text, flow)
        }
        Node::MdxjsEsm(esm) => {
          let request =
            Request { width: self.scripts.width, ..Request::new(&esm.value, "babel", Hole::Block) };
          let text = js::template::format(&request, self.scripts, Host::Template)
            .ok_or_else(|| syntax("Could not print MDX ESM", range.start))?;
          (text, true)
        }
        Node::MdxFlowExpression(expression) => {
          (self.expression(&expression.value, range.start)?, true)
        }
        Node::MdxTextExpression(expression) => {
          (self.expression(&expression.value, range.start)?, false)
        }
        Node::MdxJsxFlowElement(element) => (
          self.element(
            &element.name,
            &element.attributes,
            &element.children,
            range.clone(),
            true,
          )?,
          true,
        ),
        Node::MdxJsxTextElement(element) => (
          self.element(
            &element.name,
            &element.attributes,
            &element.children,
            range.clone(),
            false,
          )?,
          false,
        ),
        _ => {
          if let Some(children) = node.children() {
            self.collect(
              children,
              out,
              jsx,
              container || matches!(node, Node::Blockquote(_) | Node::ListItem(_)),
            )?;
          }
          continue;
        }
      };
      let token = if flow {
        format!("<!--{}{}-->", self.prefix, self.next)
      } else {
        // Markdown measures the token in place of the node (table columns, prose
        // wrapping), so a single-line node's token is padded to the node's width.
        let mark = self.mark.take().ok_or_else(|| syntax("Too many MDX nodes", range.start))?;
        let mut token = format!("`{mark}");
        if !text.contains('\n') {
          for _ in 3..crate::markdown::width::width(&text) {
            token.push('x');
          }
        }
        token.push('`');
        token
      };
      self.next += 1;
      out.push(Replacement { range, token, text, container });
    }
    Ok(())
  }

  fn javascript(&self, source: &str, at: usize) -> Result<String, Error> {
    let request = Request {
      width: self.scripts.width,
      ..Request::new(source, "__js_expression", Hole::Expression)
    };
    js::template::format(&request, self.scripts, Host::Template)
      .ok_or_else(|| syntax("Could not print MDX JavaScript", at))
  }

  fn expression(&self, source: &str, at: usize) -> Result<String, Error> {
    let source = expression_source(source);
    // JSX empty expressions, including comments, are not JavaScript expression roots.
    if let Ok(printed) = self.javascript(&source, at) {
      return Ok(format!("{{{printed}}}"));
    }
    let wrapped = format!("<>{{{source}\n}}</>");
    let printed = self.javascript(&wrapped, at)?;
    let start = printed.find('{').ok_or_else(|| syntax("Missing MDX expression", at))?;
    let end = printed.rfind('}').ok_or_else(|| syntax("Missing MDX expression", at))?;
    Ok(printed[start..=end].to_owned())
  }

  fn element(
    &mut self,
    name: &Option<String>,
    attributes: &[AttributeContent],
    children: &[Node],
    range: Range<usize>,
    flow: bool,
  ) -> Result<String, Error> {
    let raw = &self.source[range.clone()];
    let close = format!("</{}>", name.as_deref().unwrap_or_default());
    let self_closing = name.is_some() && raw.trim_end().ends_with("/>");
    let mut opening = format!("<{}", name.as_deref().unwrap_or_default());
    for attribute in attributes {
      opening.push(' ');
      match attribute {
        AttributeContent::Expression(expression) => {
          opening.push_str(&format!("{{{}}}", expression_source(&expression.value)));
        }
        AttributeContent::Property(property) => {
          opening.push_str(&property.name);
          match &property.value {
            None => {}
            Some(AttributeValue::Expression(expression)) => {
              opening.push_str(&format!("={{{}}}", expression_source(&expression.value)));
            }
            Some(AttributeValue::Literal(value)) => {
              let value = value.replace('&', "&amp;").replace('"', "&quot;");
              opening.push_str(&format!("=\"{value}\""));
            }
          }
        }
      }
    }
    if name.is_some() {
      opening.push_str(" />");
      opening = self.javascript(&opening, range.start)?;
      if !self_closing {
        let end = opening.rfind("/>").ok_or_else(|| syntax("Missing JSX tag", range.start))?;
        opening.truncate(end);
        while opening.ends_with(' ') {
          opening.pop();
        }
        opening.push('>');
      }
    } else {
      opening.push('>');
    }
    if self_closing {
      return Ok(opening);
    }
    let Some(first) = children.first() else {
      return Ok(format!("{opening}{close}"));
    };
    let start = first.position().unwrap().start.offset;
    let end = children.last().unwrap().position().unwrap().end.offset;
    let container =
      continuation(self.source[..range.start].rsplit('\n').next().unwrap_or_default());
    let open_end = opening_end(&self.source[range.start..start], &container) + range.start;
    let close_start = self.source[end..range.end].rfind('<').unwrap() + end;
    let body =
      self.markdown(children, open_end..close_start, !flow, flow.then_some(container.as_str()))?;
    if !flow {
      return Ok(format!("{opening}{body}{close}"));
    }
    // Markdown block structure is indentation-sensitive (four spaces can stop a
    // heading or quote being recognized). Only JSX/phrasing-only bodies take JSX
    // indentation; actual Markdown blocks keep the Markdown writer's indentation.
    let indent = if !children.iter().all(|node| {
      matches!(node, Node::Paragraph(_) | Node::MdxFlowExpression(_) | Node::MdxJsxFlowElement(_))
    }) {
      String::new()
    } else if self.scripts.tabs {
      "\t".into()
    } else {
      " ".repeat(self.scripts.tab_width)
    };
    let body = indent_layout(body.trim_end(), &indent);
    Ok(format!("{opening}\n{body}\n{close}"))
  }
}

fn syntax(message: &str, at: usize) -> Error {
  Error::Syntax { message: message.into(), at }
}

/// The parsed opening tag is followed only by container prefixes and whitespace
/// before the first child. A block quote's `>` is not the tag's closing delimiter.
fn opening_end(mut prefix: &str, container: &str) -> usize {
  while let Some((head, tail)) = prefix.rsplit_once('\n') {
    if !tail.strip_prefix(container.trim_end()).unwrap_or(tail).trim().is_empty() {
      break;
    }
    prefix = head;
  }
  prefix.rfind('>').unwrap() + 1
}

/// MDX removes up to two spaces from expression continuation lines. Restore that
/// grammar prefix before printing JavaScript, without making it depend on JSX depth.
fn expression_source(source: &str) -> String {
  let source = source.replace("\r\n", "\n");
  let mut output = String::with_capacity(source.len());
  for (index, line) in source.split('\n').enumerate() {
    if index > 0 {
      output.push('\n');
      if !line.is_empty() {
        output.push_str("  ");
      }
    }
    output.push_str(line);
  }
  output
}

/// The JavaScript printer marks literal line breaks with CRLF. Carry those marks
/// through composition; only layout breaks receive the surrounding JSX indentation.
fn indent_layout(source: &str, indent: &str) -> String {
  let mut output = String::with_capacity(source.len());
  let mut literal = false;
  for line in source.split_inclusive('\n') {
    if !literal && !line.trim_end_matches(['\r', '\n']).is_empty() {
      output.push_str(indent);
    }
    output.push_str(line);
    literal = line.ends_with("\r\n");
  }
  output
}

/// Markdown container prefixes belong to every physical line, including literal
/// lines. Incidental layout indentation must not enter JavaScript literal values.
fn continue_lines(source: &str, prefix: &str, literal_prefix: &str) -> String {
  let mut output = String::with_capacity(source.len());
  let mut literal = false;
  for (index, line) in source.split_inclusive('\n').enumerate() {
    if index > 0 {
      output.push_str(if literal { literal_prefix } else { prefix });
    }
    output.push_str(line);
    literal = line.ends_with("\r\n");
  }
  output
}

/// Recover incidental indentation from Markdown's logical event text. Container
/// prefixes are absent from that text, and indented code removes four more spaces.
/// This keeps a padded placeholder from treating its padding as a list/quote margin.
fn literal_layouts(source: &str, prefix: &str) -> Vec<(usize, usize)> {
  use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
  let marker = format!("<!--{prefix}");
  let mut layouts = Vec::new();
  let mut code = 0;
  for (event, range) in Parser::new(source).into_offset_iter() {
    let text = match event {
      Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => {
        code = 4;
        continue;
      }
      Event::End(TagEnd::CodeBlock) => {
        code = 0;
        continue;
      }
      Event::Html(text) | Event::InlineHtml(text) | Event::Text(text) => text,
      _ => continue,
    };
    let mut at = range.start;
    for line in text.split_inclusive('\n') {
      let plain = line.trim_start_matches([' ', '\t']);
      let end = source[at..].find('\n').map_or(source.len(), |offset| at + offset + 1);
      if plain.starts_with(&marker)
        && let Some(offset) = source[at..end].find(&marker)
      {
        layouts.push((at + offset, code + line.len() - plain.len()));
      }
      at = end;
    }
  }
  layouts
}

fn unindent(source: &str) -> String {
  let lines: Vec<_> = source.trim_matches(['\r', '\n']).lines().collect();
  let width = lines
    .iter()
    .filter(|line| !line.trim().is_empty())
    .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
    .min()
    .unwrap_or(0);
  lines
    .into_iter()
    .map(|line| {
      let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
      &line[width.min(indent)..]
    })
    .collect::<Vec<_>>()
    .join("\n")
}

/// Prefix for subsequent lines of an opaque node inside Markdown containers.
fn continuation(line: &str) -> String {
  let bytes = line.as_bytes();
  let mut at = 0;
  while at < bytes.len() {
    match bytes[at] {
      b' ' | b'\t' | b'>' => at += 1,
      b'-' | b'+' | b'*' if bytes.get(at + 1).is_some_and(u8::is_ascii_whitespace) => {
        at += 1;
      }
      b'0'..=b'9' => {
        let start = at;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
          at += 1;
        }
        if matches!(bytes.get(at), Some(b'.' | b')'))
          && bytes.get(at + 1).is_some_and(u8::is_ascii_whitespace)
        {
          at += 1;
        } else {
          at = start;
          break;
        }
      }
      _ => break,
    }
  }
  line[..at].chars().map(|ch| if ch == '>' || ch == '\t' { ch } else { ' ' }).collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  fn shape(mut node: Node) -> Node {
    node.position_set(None);
    match &mut node {
      Node::Text(text) => text.value = text.value.replace('\n', " "),
      Node::MdxjsEsm(esm) => {
        esm.stops.clear();
        esm.value = script(&esm.value);
      }
      Node::MdxFlowExpression(expression) => {
        expression.stops.clear();
        expression.value = expression_shape(&expression.value);
      }
      Node::MdxTextExpression(expression) => {
        expression.stops.clear();
        expression.value = expression_shape(&expression.value);
      }
      Node::MdxJsxFlowElement(element) => attributes(&mut element.attributes),
      Node::MdxJsxTextElement(element) => attributes(&mut element.attributes),
      _ => {}
    }
    if let Some(children) = node.children_mut() {
      *children = std::mem::take(children).into_iter().map(shape).collect();
    }
    node
  }

  fn script(source: &str) -> String {
    js::Formatter::default()
      .format(source, "oracle.jsx", &js::Options::default())
      .unwrap()
      .to_owned()
  }

  fn expression_shape(source: &str) -> String {
    script(&format!("const mdx = <>{{{source}\n}}</>;"))
  }

  fn attributes(attributes: &mut [AttributeContent]) {
    for attribute in attributes {
      match attribute {
        AttributeContent::Expression(expression) => {
          expression.stops.clear();
          expression.value = script(&format!("const mdx = <T {{{}\n}} />;", expression.value));
        }
        AttributeContent::Property(property) => {
          if let Some(AttributeValue::Expression(expression)) = &mut property.value {
            expression.stops.clear();
            expression.value = expression_shape(&expression.value);
          }
        }
      }
    }
  }

  #[test]
  fn composed_indentation_is_stable_and_keeps_literal_values() {
    for input in [
      include_str!("../../tests/mdx/literal.mdx"),
      include_str!("../../tests/mdx/nested.mdx"),
      "<Panel value={`first\n  second\nlast`}>\n    {`before ${name}\n  after`}\n</Panel>\n",
      "export const value = `first\n  second\nlast`;\n\n<Panel />\n",
      "<Panel>\n    {'first\\\n  second'}\n</Panel>\n",
      "<Panel>\n\t{`first\n\t\tsecond\nlast`}\n</Panel>\n",
      "<Panel title=\"first\n  second\" />\n",
      "<Panel\n  title={value}\n>\n\n> {`first\n>   second\n> last`}\n\n- {`first\n    second\n  last`}\n\n</Panel>\n",
      "    <Panel>\n        {`first\n  second\nlast`}\n    </Panel>\n",
      "<Panel>\n\n# Heading\n\n- item\n\n> quote\n\n```js\nconst text = `first\n  second`;\n```\n\n</Panel>\n",
    ] {
      for (tab_width, tabs) in [(2, false), (4, false), (2, true), (4, true)] {
        for (first, rest) in [
          ("", ""),
          ("> ", "> "),
          ("- ", "  "),
          ("> - ", ">   "),
          ("10. ", "    "),
          ("- > ", "  > "),
          ("> > ", "> > "),
        ] {
          let source = input
            .lines()
            .enumerate()
            .map(|(index, line)| format!("{}{line}\n", if index == 0 { first } else { rest }))
            .collect::<String>();
          let expected = shape(parse::parse(&source).unwrap());
          let options = markdown::Options { width: 120, ..Default::default() };
          let scripts = js::Options { width: 120, tab_width, tabs, ..Default::default() };
          let mut formatter = Formatter::default();
          let mut previous = source;
          for pass in 1..=3 {
            let output = formatter
              .format(&previous, &options, &scripts, |_| None)
              .map(str::to_owned)
              .unwrap_or_else(|error| {
                panic!("{error}\ninput:\n{previous}\noutput:\n{}", formatter.output)
              });
            assert_eq!(
              shape(parse::parse(&output).unwrap()),
              expected,
              "semantics: pass {pass}, indent {tab_width}, tabs {tabs}, container {first:?}\n{output}"
            );
            if pass > 1 {
              assert_eq!(
                output, previous,
                "stability: pass {pass}, indent {tab_width}, tabs {tabs}, container {first:?}"
              );
            }
            previous = output;
          }
        }
      }
    }
  }

  #[test]
  fn recorded_prettier_cases() {
    let cases: serde_json::Value =
      serde_json::from_str(include_str!("../../tests/mdx/cases.json")).unwrap();
    for case in cases.as_array().unwrap() {
      let source = case["input"].as_str().unwrap();
      let expected = case["output"].as_str().unwrap();
      let name = case["name"].as_str().unwrap();
      let mut markdown = markdown::Options::default();
      let mut scripts = js::Options::default();
      if let Some(width) = case["options"]["printWidth"].as_u64() {
        markdown.width = width as usize;
      }
      if let Some(width) = case["options"]["tabWidth"].as_u64() {
        scripts.tab_width = width as usize;
      }
      scripts.tabs = case["options"]["useTabs"].as_bool().unwrap_or_default();
      let mut formatter = Formatter::default();
      let result = formatter.format(source, &markdown, &scripts, |_| None);
      if expected == "!error" || case["invalid"].as_bool() == Some(true) {
        assert!(result.is_err(), "{name}");
        continue;
      }
      let output = result.unwrap_or_else(|error| panic!("{name}: {error}")).to_owned();
      assert_eq!(
        shape(parse::parse(&output).unwrap()),
        shape(parse::parse(source).unwrap()),
        "source semantics: {name}\n{output}"
      );
      let reference = parse::parse(expected);
      match case["referenceIssue"].as_str() {
        Some("syntax") => assert!(reference.is_err(), "reference syntax: {name}"),
        Some("structure") => assert_ne!(
          shape(parse::parse(source).unwrap()),
          shape(reference.unwrap()),
          "reference unexpectedly preserves structure: {name}"
        ),
        None => assert_eq!(
          shape(parse::parse(&output).unwrap()),
          shape(reference.unwrap()),
          "reference semantics: {name}\n{output}"
        ),
        Some(issue) => panic!("unknown reference issue: {issue}"),
      }
      for pass in 2..=3 {
        assert_eq!(
          formatter.format(&output, &markdown, &scripts, |_| None).unwrap(),
          output,
          "idempotence: {name}, pass {pass}"
        );
      }
    }
  }

  #[test]
  fn aligns_table_cells_with_inline_nodes() {
    let source =
      "| Token | Value |\n| --- | --- |\n| a | {props.value} |\n| longer name | <b>x</b> |\n";
    let output = Formatter::default()
      .format(source, &markdown::Options::default(), &js::Options::default(), |_| None)
      .unwrap()
      .to_owned();
    assert_eq!(
      output,
      "| Token       | Value         |\n| ----------- | ------------- |\n| a           | {props.value} |\n| longer name | <b>x</b>      |\n"
    );
  }

  #[test]
  fn keeps_markdown_and_jsx_children() {
    for source in [
      "<div> hello <b>world</b> ! </div>\n",
      "<div><span>a</span> <span>b</span></div>\n",
      "Prose <span> a  b </span> after.\n",
      "<pre>a  b</pre>\n",
      "<Card>\n\n# Title\n\nKeep  spaces.\n\n</Card>\n",
      "<pre>line one\nline  two</pre>\n",
      "<Card>\n  text\n\u{2002}\n  text\n</Card>\n",
      "<div><span>a</span>{' '}<span>b</span></div>\n",
      "<div><span>a</span><span>b</span></div>\n",
      "Prose <Thing label=\"`tid&#121;mdx1x`\" /> {1+2}.\n",
      "Prose \u{E000} {1+2} and `\u{E001}x` <b>c</b>.\n",
      "> Text <span> a  b </span> after.\n",
      "<Card>\n\n> quoted  text\n\n1. first\n2. second\n\n</Card>\n",
      "<Card>\n\n# Title\n\n* one\n* two\n\n</Card>\n",
      "> <Card>\n>\n> # Title\n>\n> * one\n>\n> </Card>\n",
      "- <Card>\n\n  # Title\n\n  * one\n\n  </Card>\n",
    ] {
      let mut formatter = Formatter::default();
      let output = formatter
        .format(source, &markdown::Options::default(), &js::Options::default(), |_| None)
        .unwrap();
      assert_eq!(
        shape(parse::parse(output).unwrap()),
        shape(parse::parse(source).unwrap()),
        "{source}\n{output}"
      );
    }
  }
}
