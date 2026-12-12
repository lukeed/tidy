use std::cell::RefCell;

use markdown_mdx::{Constructs, MdxExpressionKind, MdxSignal, ParseOptions, mdast::Node};
use oxc_allocator::Allocator;
use oxc_ast::ast::Statement;
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};

use crate::Error;

thread_local! {
  static ALLOCATOR: RefCell<Allocator> = RefCell::default();
}

pub(super) fn parse(source: &str) -> Result<Node, Error> {
  let options = ParseOptions {
    constructs: Constructs {
      frontmatter: true,
      gfm_table: true,
      gfm_strikethrough: true,
      gfm_task_list_item: true,
      gfm_footnote_definition: true,
      gfm_label_start_footnote: true,
      ..Constructs::mdx()
    },
    mdx_esm_parse: Some(Box::new(esm)),
    mdx_expression_parse: Some(Box::new(expression)),
    ..ParseOptions::default()
  };
  markdown_mdx::to_mdast(source, &options).map_err(|error| {
    use markdown_mdx::message::Place;
    let at = match error.place.as_deref() {
      Some(Place::Point(point)) => point.offset,
      Some(Place::Position(position)) => position.start.offset,
      None => 0,
    };
    Error::Syntax { message: error.reason, at }
  })
}

fn incomplete(message: impl Into<String>) -> MdxSignal {
  // The MDX tokenizer calls us at candidate `}`/blank-line boundaries, including inside
  // regexes, templates, comments and JSX. Only the JavaScript parser can accept a boundary.
  MdxSignal::Eof(message.into(), Box::new("tidy".into()), Box::new("mdx-javascript".into()))
}

fn esm(source: &str) -> MdxSignal {
  ALLOCATOR.with(|cell| {
    let mut allocator = cell.borrow_mut();
    allocator.reset();
    let parsed = Parser::new(&allocator, source, SourceType::jsx()).parse();
    if let Some(error) = parsed.diagnostics.first() {
      return incomplete(error.message.to_string());
    }
    if let Some(statement) = parsed.program.body.iter().find(|statement| {
      !statement.is_module_declaration() && !matches!(statement, Statement::EmptyStatement(_))
    }) {
      return MdxSignal::Error(
        "MDX ESM blocks may contain only imports and exports".into(),
        statement.span().start as usize,
        Box::new("tidy".into()),
        Box::new("mdx-javascript".into()),
      );
    }
    MdxSignal::Ok
  })
}

fn expression(source: &str, kind: &MdxExpressionKind) -> MdxSignal {
  ALLOCATOR.with(|cell| {
    let mut allocator = cell.borrow_mut();
    allocator.reset();
    let text = match kind {
      MdxExpressionKind::AttributeExpression => format!("<T {{{source}\n}} />"),
      MdxExpressionKind::AttributeValueExpression => format!("<T x={{{source}\n}} />"),
      MdxExpressionKind::Expression => format!("({source}\n)"),
    };
    let parsed = Parser::new(&allocator, &text, SourceType::jsx()).parse();
    if parsed.diagnostics.is_empty() && parsed.program.body.len() == 1 {
      return MdxSignal::Ok;
    }
    if matches!(kind, MdxExpressionKind::Expression) {
      let empty = Parser::new(&allocator, source, SourceType::jsx()).parse();
      if empty.diagnostics.is_empty() && empty.program.body.is_empty() {
        return MdxSignal::Ok;
      }
    }
    incomplete(parsed.diagnostics.first().map_or_else(
      || "Expected a single JavaScript expression".into(),
      |error| error.message.to_string(),
    ))
  })
}
