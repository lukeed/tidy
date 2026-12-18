//! The syntax tree as bun's printer reads it: the handles of bun's `bun_lint::ast`, over oxc's tree. See `../readme.md`.

pub(crate) mod comments;
mod decl;
mod expr;
mod hir;
pub(crate) mod jsdoc;
mod key;
mod list;
mod name;
mod node;
mod pat;
mod span;
mod stmt;
mod ty;

pub(crate) use comments::*;
pub(crate) use decl::*;
pub(crate) use expr::*;
pub(crate) use hir::*;
pub(crate) use key::*;
pub(crate) use list::*;
pub(crate) use name::*;
pub(crate) use node::*;
pub(crate) use pat::*;
pub(crate) use span::{Span, Spanned};
pub(crate) use stmt::*;
pub(crate) use ty::*;

use oxc_ast::AstKind;
use oxc_ast::ast::Program;
use oxc_ast_visit::Visit;
use oxc_span::SourceType;

/// No node: the parent of the program.
pub(crate) const NONE: u32 = u32::MAX;

/// A parsed file, with tables of its nodes by id.
pub(crate) struct File<'a> {
  pub(crate) text: &'a str,
  /// Starts with a NUL byte for an expression in HTML.
  path: &'a [u8],
  source_type: SourceType,
  /// The parser reported errors. The entry point sets it.
  pub(crate) errors: bool,
  /// Values computed once per file, such as its attached comments.
  extension: std::cell::OnceCell<Box<dyn std::any::Any>>,
  /// The text that JSDoc comments are read from, once a comment breaks a line with something other than `\n`.
  jsdoc_text: std::cell::OnceCell<Box<[u8]>>,
  /// For the names that the source doesn't spell out, such as `1000` for the key `1e3`.
  allocator: &'a oxc_allocator::Allocator,
  pub(crate) program: &'a Program<'a>,
  kinds: Vec<Option<AstKind<'a>>>,
  parents: Vec<u32>,
  /// Each node's children in the order of oxc's visitor, which is the order of their fields, grouped by parent.
  children: Vec<u32>,
  /// Where each node's children start in `children`, and how many there are.
  ranges: Vec<(u32, u32)>,
  /// Each node's index in `children`.
  positions: Vec<u32>,
  /// The parentheses around each node that has some, by node id and then innermost first.
  parens: Vec<(u32, Span)>,
  /// The comments, in source order.
  records: Vec<Record>,
  /// The elements of each array pattern or target that has holes, by node id, with [`NONE`] for a hole.
  holey: Vec<(u32, &'a [u32])>,
  /// Position in an optional chain. Empty if the file contains no optional links.
  chains: Vec<Chain>,
  /// [`Expr::tag`] of each node once it's known.
  pub(crate) tags: Vec<std::cell::Cell<Option<ExprTag>>>,
  /// What an Astro template's TSX doesn't say, for the template's printer.
  #[cfg(feature = "astro")]
  pub(crate) astro: Option<&'a crate::astro::Facts<'a>>,
}

impl<'a> File<'a> {
  pub(crate) fn new(
    text: &'a str,
    path: &'a [u8],
    source_type: SourceType,
    program: &'a Program<'a>,
    allocator: &'a oxc_allocator::Allocator,
  ) -> File<'a> {
    let mut walk = Walk::default();
    walk.visit_program(program);
    let Walk { kinds, parents, edges, mut parens, holey, starts, .. } = walk;
    parens.sort_by_key(|it| it.0);
    let mut ranges = vec![(0, 0); kinds.len()];
    for &(parent, _) in &edges {
      ranges[parent as usize].1 += 1;
    }
    let mut start = 0;
    for range in &mut ranges {
      range.0 = start;
      start += range.1;
    }
    let mut filled = vec![0; kinds.len()];
    let mut children = vec![NONE; edges.len()];
    let mut positions = vec![NONE; kinds.len()];
    for (parent, child) in edges {
      let at = ranges[parent as usize].0 + filled[parent as usize];
      filled[parent as usize] += 1;
      children[at as usize] = child;
      positions[child as usize] = at;
    }
    let mut file = File {
      text,
      path,
      source_type,
      allocator,
      program,
      kinds,
      parents,
      children,
      ranges,
      positions,
      parens,
      records: Vec::new(),
      holey: Vec::new(),
      chains: Vec::new(),
      tags: Vec::new(),
      extension: std::cell::OnceCell::new(),
      jsdoc_text: std::cell::OnceCell::new(),
      errors: false,
      #[cfg(feature = "astro")]
      astro: None,
    };
    file.mark_chains(starts);
    file.tags = vec![std::cell::Cell::new(None); file.kinds.len()];
    file.holey = holey.into_iter().map(|id| (id, file.slots(id))).collect();
    file.holey.sort_unstable_by_key(|it| it.0);
    file.records = file.decorate(source_type.is_typescript());
    file
  }

  /// Walk up only from `?.`, not down from every member the printer visits. A parent continues
  /// the chain only through its object, callee or non-null operand, never an index or argument.
  /// The visitor saw outer `?.` links first, so each link is marked at most once.
  fn mark_chains(&mut self, starts: Vec<u32>) {
    if starts.is_empty() {
      return;
    }
    self.chains.resize(self.kinds.len(), Chain::No);
    for mut id in starts {
      self.chains[id as usize] = Chain::Start;
      while self.parens(id).is_empty() {
        let parent = self.parent_id(id);
        if parent == NONE || self.chains[parent as usize] != Chain::No {
          break;
        }
        if Expr::new(self, parent).chain_operand().map(Expr::id) != Some(id) {
          break;
        }
        self.chains[parent as usize] = Chain::Continue;
        id = parent;
      }
    }
  }

  /// The elements of the array pattern or target with `id`, with [`NONE`] for a hole, then the rest element.
  fn slots(&self, id: u32) -> &'a [u32] {
    let present: Vec<bool> = match self.kind(id) {
      Some(AstKind::ArrayPattern(it)) => it.elements.iter().map(Option::is_some).collect(),
      Some(AstKind::ArrayAssignmentTarget(it)) => it.elements.iter().map(Option::is_some).collect(),
      _ => Vec::new(),
    };
    let mut children = self.children(id).iter().copied();
    let mut ids: Vec<u32> = present
      .into_iter()
      .map(|present| if present { children.next().unwrap_or(NONE) } else { NONE })
      .collect();
    ids.extend(children);
    self.keep_ids(&ids)
  }

  /// The elements of the array pattern or target with `id`, if it has holes. See [`List::ids`].
  pub(crate) fn holey(&self, id: u32) -> Option<&'a [u32]> {
    let at = self.holey.binary_search_by_key(&id, |it| it.0).ok()?;
    Some(self.holey[at].1)
  }

  pub(crate) fn path(&self) -> &'a [u8] {
    self.path
  }

  /// `.js`, `.jsx`, `.mjs`, `.cjs`
  pub(crate) fn is_javascript(&self) -> bool {
    !self.source_type.is_typescript()
  }

  /// The top-level statements, with the directives first.
  pub(crate) fn body(&'a self) -> List<'a, Stmt<'a>> {
    decl::block(self, &self.program.directives, &self.program.body)
  }

  /// The size of the tables: every [`Node::index`] is below it.
  pub(crate) fn node_count(&self) -> u32 {
    self.kinds.len() as u32
  }

  /// The node with `id`, unless it's skipped: parentheses, a chain, or no node at all.
  pub(crate) fn kind(&self, id: u32) -> Option<AstKind<'a>> {
    self.kinds.get(id as usize).copied().flatten()
  }

  /// The id of the parent of the node with `id`, or [`NONE`] for the program. Parentheses and chains are skipped.
  pub(crate) fn parent_id(&self, id: u32) -> u32 {
    self.parents.get(id as usize).copied().unwrap_or(NONE)
  }

  /// The ids of the children of the node with `id`.
  pub(crate) fn children(&self, id: u32) -> &[u32] {
    let (start, len) = self.ranges.get(id as usize).copied().unwrap_or_default();
    &self.children[start as usize..(start + len) as usize]
  }

  /// The index of the node with `id` in [`File::children_at`].
  pub(crate) fn position(&self, id: u32) -> u32 {
    self.positions.get(id as usize).copied().unwrap_or(NONE)
  }

  /// The ids from index `start` of the table of children: a run of siblings.
  pub(crate) fn children_at(&self, start: u32, len: u32) -> &[u32] {
    self.children.get(start as usize..(start + len) as usize).unwrap_or_default()
  }

  /// The parentheses around the node with `id`, innermost first.
  pub(crate) fn parens(&self, id: u32) -> &[(u32, Span)] {
    let first = self.parens.partition_point(|it| it.0 < id);
    let count = self.parens[first..].iter().take_while(|it| it.0 == id).count();
    &self.parens[first..first + count]
  }

  pub(crate) fn has_parse_errors(&self) -> bool {
    self.errors
  }

  /// The value that `init` computes, computed once for the file. `None` if another type was computed first.
  pub(crate) fn extension<T: 'static>(&'a self, init: impl FnOnce() -> T) -> Option<&'a T> {
    self.extension.get_or_init(|| Box::new(init())).downcast_ref()
  }

  /// A copy of `text` that lives as long as the tree.
  pub(crate) fn keep(&self, text: &str) -> &'a str {
    self.allocator.alloc_str(text)
  }

  /// A copy of `ids` that lives as long as the tree.
  pub(crate) fn keep_ids(&self, ids: &[u32]) -> &'a [u32] {
    self.allocator.alloc_slice_copy(ids)
  }

  pub(crate) fn slice(&self, span: Span) -> &'a [u8] {
    self.text.as_bytes().get(span.start as usize..span.end as usize).unwrap_or_default()
  }

  pub(crate) fn str(&self, span: Span) -> &'a str {
    self.text.get(span.start as usize..span.end as usize).unwrap_or_default()
  }

  /// The whole source text.
  pub(crate) fn text(&self) -> &'a [u8] {
    self.text.as_bytes()
  }
}

/// True for the nodes that bun's tree doesn't have: their children belong to their parent.
fn skipped(kind: AstKind) -> bool {
  matches!(
    kind,
    AstKind::ParenthesizedExpression(_)
      | AstKind::ChainExpression(_)
      | AstKind::TSParenthesizedType(_)
  )
}

#[derive(Default)]
struct Walk<'a> {
  kinds: Vec<Option<AstKind<'a>>>,
  parents: Vec<u32>,
  edges: Vec<(u32, u32)>,
  /// The nodes being walked, innermost last.
  stack: Vec<u32>,
  parens: Vec<(u32, Span)>,
  /// The parentheses entered since the last node, outermost first: they wrap the next node.
  pending: Vec<Span>,
  /// The array patterns and targets that have holes.
  holey: Vec<u32>,
  /// Members and calls with their own `?.`, in visitor order.
  starts: Vec<u32>,
}

impl<'a> Visit<'a> for Walk<'a> {
  fn enter_node(&mut self, kind: AstKind<'a>) {
    match kind {
      AstKind::ParenthesizedExpression(parens) => {
        self.pending.push(Span::new(parens.span.start, parens.span.end));
      }
      AstKind::TSParenthesizedType(parens) => {
        self.pending.push(Span::new(parens.span.start, parens.span.end));
      }
      _ => {}
    }
    if skipped(kind) {
      return;
    }
    let id = kind.node_id().index();
    self.parens.extend(self.pending.drain(..).rev().map(|span| (id as u32, span)));
    if self.kinds.len() <= id {
      self.kinds.resize(id + 1, None);
      self.parents.resize(id + 1, NONE);
    }
    self.kinds[id] = Some(kind);
    let id = id as u32;
    match kind {
      AstKind::StaticMemberExpression(it) if it.optional => self.starts.push(id),
      AstKind::ComputedMemberExpression(it) if it.optional => self.starts.push(id),
      AstKind::PrivateFieldExpression(it) if it.optional => self.starts.push(id),
      AstKind::CallExpression(it) if it.optional => self.starts.push(id),
      AstKind::ArrayPattern(it) if it.elements.iter().any(Option::is_none) => self.holey.push(id),
      AstKind::ArrayAssignmentTarget(it) if it.elements.iter().any(Option::is_none) => {
        self.holey.push(id)
      }
      _ => {}
    }
    if let Some(&parent) = self.stack.last() {
      self.parents[id as usize] = parent;
      self.edges.push((parent, id));
    }
    self.stack.push(id);
  }

  fn leave_node(&mut self, kind: AstKind<'a>) {
    if !skipped(kind) {
      self.stack.pop();
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn marks_only_the_links_of_optional_chains() {
    let text = "a?.b!.c?.(d?.e).f; (g?.h).i; j[k?.l].m; n(o?.p); (q?.r)!.s; t?.[u].v;";
    let allocator = oxc_allocator::Allocator::default();
    let parsed = crate::js::parse(&allocator, text, SourceType::ts());
    assert!(parsed.diagnostics.is_empty());
    let file = File::new(text, b"a.ts", SourceType::ts(), &parsed.program, &allocator);
    let mut links = (0..file.node_count())
      .filter_map(|id| {
        let expr = Expr::new(&file, id);
        (expr.chain() != Chain::No).then(|| (expr.source(), expr.chain()))
      })
      .collect::<Vec<_>>();
    links.sort_by_key(|it| it.0);
    use Chain::{Continue, Start};
    assert_eq!(
      links,
      [
        ("a?.b", Start),
        ("a?.b!", Continue),
        ("a?.b!.c", Continue),
        ("a?.b!.c?.(d?.e)", Start),
        ("a?.b!.c?.(d?.e).f", Continue),
        ("d?.e", Start),
        ("g?.h", Start),
        ("k?.l", Start),
        ("o?.p", Start),
        ("q?.r", Start),
        ("t?.[u]", Start),
        ("t?.[u].v", Continue),
      ]
    );
  }
}
