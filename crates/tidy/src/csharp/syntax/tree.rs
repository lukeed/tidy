//! The syntax tree: Roslyn's red tree, as flat arrays.
//!
//! A node has Roslyn's kind and Roslyn's fields, in order, as slots: each slot is a node, a token, or nothing. A list,
//! such as the statements of a block, is a node of kind `List` whose slots are its elements; a separated list has its
//! separators between them. An empty list is an empty slot. As in Roslyn, the parent of a list's element is the node
//! that has the list, and lists are transparent to [`Node::children`].
//!
//! Tokens are in the order of the text, each with its leading and trailing trivia. A directive is trivia with a
//! structure: a node whose tokens come after the tokens of the text, in [`Tree::tokens`], and which have no parent
//! in it. Documentation comments are trivia without a structure.

use super::SyntaxKind;
use super::nodes;
use std::marker::PhantomData;

pub(crate) const NONE: u32 = u32::MAX;

/// A slot of a node: nothing, a node, or a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct Elem(u32);

const TOKEN: u32 = 1 << 31;

impl Elem {
  pub(crate) const ABSENT: Elem = Elem(0);

  pub(crate) fn node(id: u32) -> Elem {
    Elem(id + 1)
  }

  pub(crate) fn token(id: u32) -> Elem {
    Elem(id | TOKEN)
  }

  pub(crate) fn is_absent(self) -> bool {
    self.0 == 0
  }

  pub(crate) fn as_node(self) -> Option<u32> {
    (self.0 != 0 && self.0 & TOKEN == 0).then(|| self.0 - 1)
  }

  pub(crate) fn as_token(self) -> Option<u32> {
    (self.0 & TOKEN != 0).then_some(self.0 & !TOKEN)
  }
}

/// The flags of a directive, Roslyn's `IsActive`, `BranchTaken` and `ConditionValue`.
pub mod flags {
  pub const IS_ACTIVE: u8 = 1;
  pub const BRANCH_TAKEN: u8 = 2;
  pub const CONDITION_VALUE: u8 = 4;
}

/// Precomputed trivia and text flags on [`TokenData`] for fast-path token printing.
pub(crate) mod token_flags {
  /// At least one leading trivia is not whitespace or end-of-line.
  pub const LEADING_NON_WS: u8 = 1;
  /// At least one trailing trivia is a single- or multi-line comment.
  pub const TRAILING_COMMENT: u8 = 2;
  /// Token kind may require special multi-line text printing (or is `None`).
  pub const SPECIAL_TEXT: u8 = 4;

  pub(crate) fn text(kind: super::SyntaxKind, first: Option<u8>) -> u8 {
    use super::SyntaxKind as K;
    match kind {
      K::None
      | K::InterpolatedStringTextToken
      | K::MultiLineRawStringLiteralToken
      | K::InterpolatedMultiLineRawStringStartToken
      | K::InterpolatedRawStringEndToken => SPECIAL_TEXT,
      K::StringLiteralToken if matches!(first, None | Some(b'@')) => SPECIAL_TEXT,
      _ => 0,
    }
  }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeData {
  pub kind: SyntaxKind,
  pub flags: u8,
  pub parent: u32,
  /// Number of slots, saturated for long lists. See `Tree::slot_range`.
  pub slot_count: u8,
  pub first_slot: u32,
  /// Its tokens: `tokens[first_token..end_token]`.
  pub first_token: u32,
  pub end_token: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TokenData {
  pub kind: SyntaxKind,
  pub flags: u8,
  /// The node that has it, or `NONE` while it has none.
  pub parent: u32,
  /// Where its text is in [`Tree::text`], without its trivia.
  pub start: u32,
  pub len: u32,
  /// Its trivia, `trivia[leading..end]`, split at the start of the token.
  pub leading: u32,
  pub end: u32,
  pub leading_count: u8,
}

impl TokenData {
  /// Almost all tokens have at most a few leading trivia. Long runs of
  /// comments or empty lines can find the split by source position.
  #[inline]
  pub(crate) fn trailing(&self, trivia: &[TriviaData]) -> u32 {
    trailing(trivia, self.start, self.leading, self.leading_count, self.end)
  }
}

#[inline]
pub(crate) fn trailing(
  trivia: &[TriviaData],
  start: u32,
  leading: u32,
  count: u8,
  end: u32,
) -> u32 {
  if count != u8::MAX {
    return leading + count as u32;
  }
  let items = &trivia[leading as usize..end as usize];
  leading + items.partition_point(|item| item.start < start) as u32
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TriviaData {
  pub kind: SyntaxKind,
  pub start: u32,
  pub len: u32,
  /// The node of a directive, or `NONE`.
  pub structure: u32,
}

/// A parsed text. [`Tree::root`] is its compilation unit.
#[derive(Default, Debug)]
pub struct Tree {
  pub(crate) text: String,
  pub(crate) nodes: Vec<NodeData>,
  pub(crate) slots: Vec<Elem>,
  pub(crate) tokens: Vec<TokenData>,
  pub(crate) trivia: Vec<TriviaData>,
  pub(crate) root: u32,
  pub(crate) has_directives: bool,
}

impl Tree {
  /// Empties the tree, keeping its buffers.
  pub(crate) fn clear(&mut self) {
    self.text.clear();
    self.nodes.clear();
    self.slots.clear();
    self.tokens.clear();
    self.trivia.clear();
    self.root = NONE;
    self.has_directives = false;
  }

  pub fn text(&self) -> &str {
    &self.text
  }

  pub fn root(&self) -> Node<'_> {
    Node { tree: self, id: self.root }
  }

  pub(crate) fn node(&self, id: u32) -> Node<'_> {
    Node { tree: self, id }
  }

  pub(crate) fn token(&self, id: u32) -> Token<'_> {
    Token { tree: self, id }
  }

  /// Nodes and their slots are appended together, including when a parse resumes
  /// after a reset. Lists of any size use the same representation.
  #[inline]
  pub(crate) fn slot_range(&self, node: u32) -> std::ops::Range<usize> {
    let index = node as usize;
    let data = &self.nodes[index];
    let start = data.first_slot as usize;
    let end = if data.slot_count == u8::MAX {
      self.nodes.get(index + 1).map_or(self.slots.len(), |next| next.first_slot as usize)
    } else {
      start + data.slot_count as usize
    };
    start..end
  }

  // ───────────────────────────── building ─────────────────────────────

  #[cfg(any(test, tidy_bench))]
  /// Adds trivia, returning its index.
  pub(crate) fn add_trivia(
    &mut self,
    kind: SyntaxKind,
    start: u32,
    len: u32,
    structure: u32,
  ) -> u32 {
    if is_directive(kind) {
      self.has_directives = true;
    }
    self.trivia.push(TriviaData { kind, start, len, structure });
    self.trivia.len() as u32 - 1
  }

  /// Adds a token whose leading trivia are `trivia[leading..trailing]` and trailing trivia `trivia[trailing..end]`.
  pub(crate) fn add_token(
    &mut self,
    kind: SyntaxKind,
    start: u32,
    len: u32,
    leading: u32,
    trailing: u32,
    end: u32,
  ) -> u32 {
    let mut flags = token_flags::text(kind, self.text.as_bytes().get(start as usize).copied());
    if leading != trailing {
      for t in &self.trivia[leading as usize..trailing as usize] {
        if !matches!(t.kind, SyntaxKind::WhitespaceTrivia | SyntaxKind::EndOfLineTrivia) {
          flags |= token_flags::LEADING_NON_WS;
          break;
        }
      }
    }
    if trailing != end {
      for t in &self.trivia[trailing as usize..end as usize] {
        if matches!(
          t.kind,
          SyntaxKind::SingleLineCommentTrivia | SyntaxKind::MultiLineCommentTrivia
        ) {
          flags |= token_flags::TRAILING_COMMENT;
          break;
        }
      }
    }
    self.push_token(TokenData {
      kind,
      flags,
      parent: NONE,
      start,
      len,
      leading,
      leading_count: (trailing - leading).min(u8::MAX as u32) as u8,
      end,
    })
  }

  #[inline]
  pub(crate) fn push_token(&mut self, token: TokenData) -> u32 {
    self.tokens.push(token);
    self.tokens.len() as u32 - 1
  }

  /// Adds a node with `slots`, which become its children. A token's or node's parent is the node; a list's elements
  /// get the node as their parent too. `flags` are those of a directive.
  pub(crate) fn add_node(&mut self, kind: SyntaxKind, slots: &[Elem], flags: u8) -> u32 {
    let id = self.nodes.len() as u32;
    let first_slot = self.slots.len() as u32;
    let (mut first_token, mut end_token) = (NONE, 0);
    for &slot in slots {
      let (start, end) = if let Some(token) = slot.as_token() {
        if kind != SyntaxKind::List {
          self.tokens[token as usize].parent = id;
        }
        (token, token + 1)
      } else if let Some(node) = slot.as_node() {
        let data = &mut self.nodes[node as usize];
        if kind != SyntaxKind::List {
          data.parent = id;
          if data.kind == SyntaxKind::List {
            self.adopt_list(node, id);
          }
        }
        let data = &self.nodes[node as usize];
        (data.first_token, data.end_token)
      } else {
        continue;
      };
      if first_token == NONE {
        first_token = start;
      }
      end_token = end;
    }
    if first_token == NONE {
      first_token = 0;
    }
    self.slots.extend_from_slice(slots);
    self.nodes.push(NodeData {
      kind,
      flags,
      parent: NONE,
      first_slot,
      slot_count: slots.len().min(u8::MAX as usize) as u8,
      first_token,
      end_token,
    });
    id
  }

  /// List elements have the parent of the list, just as in Roslyn.
  pub(crate) fn adopt_list(&mut self, list: u32, parent: u32) {
    for &elem in &self.slots[self.slot_range(list)] {
      if let Some(token) = elem.as_token() {
        self.tokens[token as usize].parent = parent;
      } else if let Some(node) = elem.as_node() {
        self.nodes[node as usize].parent = parent;
      }
    }
  }

  /// The lengths of the arrays, to go back to with [`Tree::truncate`] when a speculative parse fails.
  pub(crate) fn checkpoint(&self) -> [usize; 4] {
    [self.nodes.len(), self.slots.len(), self.tokens.len(), self.trivia.len()]
  }

  pub(crate) fn truncate(&mut self, at: [usize; 4]) {
    self.nodes.truncate(at[0]);
    self.slots.truncate(at[1]);
    self.tokens.truncate(at[2]);
    self.trivia.truncate(at[3]);
  }
}

// ───────────────────────────── nodes ─────────────────────────────

/// A node of a tree: Roslyn's `SyntaxNode`.
#[derive(Clone, Copy)]
pub struct Node<'t> {
  pub(crate) tree: &'t Tree,
  pub(crate) id: u32,
}

impl PartialEq for Node<'_> {
  fn eq(&self, other: &Self) -> bool {
    self.id == other.id && std::ptr::eq(self.tree, other.tree)
  }
}

impl Eq for Node<'_> {}

impl std::hash::Hash for Node<'_> {
  fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
    self.id.hash(state)
  }
}

impl std::fmt::Debug for Node<'_> {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "{:?}#{} {:?}", self.kind(), self.id, self.text())
  }
}

/// A child of a node: a node or a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Child<'t> {
  Node(Node<'t>),
  Token(Token<'t>),
}

impl<'t> Child<'t> {
  pub fn as_node(self) -> Option<Node<'t>> {
    match self {
      Child::Node(node) => Some(node),
      Child::Token(_) => None,
    }
  }
}

impl<'t> Node<'t> {
  fn data(self) -> &'t NodeData {
    &self.tree.nodes[self.id as usize]
  }

  pub fn kind(self) -> SyntaxKind {
    self.data().kind
  }

  /// The flags of a directive: see [`flags`].
  pub fn flags(self) -> u8 {
    self.data().flags
  }

  /// Roslyn's `IsActive` of a directive.
  pub fn is_active(self) -> bool {
    self.flags() & flags::IS_ACTIVE != 0
  }

  #[cfg(test)]
  /// Roslyn's `BranchTaken` of a branching directive.
  pub fn branch_taken(self) -> bool {
    self.flags() & flags::BRANCH_TAKEN != 0
  }

  /// The node that has it, or `None` for the root and the structure of a directive.
  pub fn parent(self) -> Option<Node<'t>> {
    let parent = self.data().parent;
    (parent != NONE).then(|| self.tree.node(parent))
  }

  pub fn ancestors(self) -> impl Iterator<Item = Node<'t>> {
    std::iter::successors(self.parent(), |it| it.parent())
  }

  /// The first ancestor for which `test` is true: CSharpier's `FindParent`.
  pub fn find_parent(self, test: impl Fn(Node<'t>) -> bool) -> Option<Node<'t>> {
    self.ancestors().find(|it| test(*it))
  }

  pub fn slot_count(self) -> usize {
    self.tree.slot_range(self.id).len()
  }

  pub(crate) fn slot(self, index: usize) -> Elem {
    let data = self.data();
    if index >= data.slot_count as usize
      && (data.slot_count != u8::MAX || index >= self.slot_count())
    {
      return Elem::ABSENT;
    }
    self.tree.slots[data.first_slot as usize + index]
  }

  #[cfg(any(test, tidy_bench))]
  pub fn child(self, index: usize) -> Option<Child<'t>> {
    let slot = self.slot(index);
    if let Some(token) = slot.as_token() {
      Some(Child::Token(self.tree.token(token)))
    } else {
      slot.as_node().map(|node| Child::Node(self.tree.node(node)))
    }
  }

  pub(crate) fn node_at(self, index: usize) -> Option<Node<'t>> {
    self.slot(index).as_node().map(|it| self.tree.node(it))
  }

  pub(crate) fn token_at(self, index: usize) -> Token<'t> {
    Token { tree: self.tree, id: self.slot(index).as_token().unwrap_or(NONE) }
  }

  pub(crate) fn list_at(self, index: usize) -> SyntaxList<'t> {
    SyntaxList::new(self.tree, self.slot(index))
  }

  pub(crate) fn separated_at(self, index: usize) -> SeparatedList<'t> {
    SeparatedList::new(self.tree, self.slot(index))
  }

  pub(crate) fn token_list_at(self, index: usize) -> TokenList<'t> {
    TokenList(SyntaxList::new(self.tree, self.slot(index)))
  }

  /// Its nodes and tokens, with lists flattened: Roslyn's `ChildNodesAndTokens`.
  pub fn children(self) -> impl DoubleEndedIterator<Item = Child<'t>> + Clone {
    let tree = self.tree;
    tree.slots[tree.slot_range(self.id)].iter().flat_map(move |&slot| {
      let (inner, single): (&[Elem], Option<Elem>) = match slot.as_node() {
        Some(node) if tree.nodes[node as usize].kind == SyntaxKind::List => {
          (&tree.slots[tree.slot_range(node)], None)
        }
        _ => (&[], (!slot.is_absent()).then_some(slot)),
      };
      inner.iter().copied().chain(single).map(move |elem| match elem.as_token() {
        Some(token) => Child::Token(tree.token(token)),
        None => Child::Node(tree.node(elem.as_node().unwrap())),
      })
    })
  }

  /// Its child nodes, with lists flattened: Roslyn's `ChildNodes`.
  pub fn child_nodes(self) -> impl DoubleEndedIterator<Item = Node<'t>> + Clone {
    self.children().filter_map(Child::as_node)
  }

  /// Its descendant nodes, in order, not counting itself: Roslyn's `DescendantNodes`, without trivia.
  pub fn descendants(self) -> impl Iterator<Item = Node<'t>> {
    let mut stack: Vec<Node<'t>> = self.child_nodes().rev().collect();
    std::iter::from_fn(move || {
      let next = stack.pop()?;
      stack.extend(next.child_nodes().rev());
      Some(next)
    })
  }

  /// Its tokens, in order, with those of zero width.
  pub fn tokens(self) -> impl DoubleEndedIterator<Item = Token<'t>> + Clone + ExactSizeIterator {
    let data = self.data();
    let tree = self.tree;
    (data.first_token..data.end_token).map(move |id| tree.token(id))
  }

  #[cfg(test)]
  /// Roslyn's `GetFirstToken()`: its first token with a width.
  pub fn first_token(self) -> Token<'t> {
    self.tokens().find(|it| it.data().len > 0).unwrap_or(Token::none(self.tree))
  }

  /// Roslyn's `GetLastToken()`: its last token with a width.
  pub fn last_token(self) -> Token<'t> {
    self.tokens().rev().find(|it| it.data().len > 0).unwrap_or(Token::none(self.tree))
  }

  /// Its first token, even if it has no width.
  pub fn first_token_with_zero_width(self) -> Token<'t> {
    self.tokens().next().unwrap_or(Token::none(self.tree))
  }

  /// Its last token, even if it has no width.
  pub fn last_token_with_zero_width(self) -> Token<'t> {
    self.tokens().next_back().unwrap_or(Token::none(self.tree))
  }

  /// Roslyn's `GetLeadingTrivia()`.
  pub fn leading_trivia(self) -> TriviaList<'t> {
    self.first_token_with_zero_width().leading_trivia()
  }

  /// Roslyn's `GetTrailingTrivia()`.
  pub fn trailing_trivia(self) -> TriviaList<'t> {
    self.last_token_with_zero_width().trailing_trivia()
  }

  /// Where its text starts, without its leading trivia: Roslyn's `SpanStart`.
  pub fn span_start(self) -> usize {
    let first = self.first_token_with_zero_width();
    if first.is_none() { 0 } else { first.data().start as usize }
  }

  /// Where its text ends, without its trailing trivia.
  pub fn span_end(self) -> usize {
    let last = self.last_token_with_zero_width();
    if last.is_none() { 0 } else { (last.data().start + last.data().len) as usize }
  }

  pub fn full_span_start(self) -> usize {
    self.first_token_with_zero_width().full_span_start()
  }

  pub fn full_span_end(self) -> usize {
    self.last_token_with_zero_width().full_span_end()
  }

  /// Its text, without its leading and trailing trivia: Roslyn's `ToString()`.
  pub fn text(self) -> &'t str {
    &self.tree.text[self.span_start()..self.span_end().max(self.span_start())]
  }

  /// Its text with all its trivia: Roslyn's `ToFullString()`.
  pub fn full_text(self) -> &'t str {
    &self.tree.text[self.full_span_start()..self.full_span_end().max(self.full_span_start())]
  }

  pub fn is_statement(self) -> bool {
    nodes::is_statement(self.kind())
  }
}

/// A view of a node of some type, made by the generated views in `nodes`.
pub trait Typed<'t>: Copy {
  fn from_node(node: Node<'t>) -> Self;
}

impl<'t> Typed<'t> for Node<'t> {
  fn from_node(node: Node<'t>) -> Self {
    node
  }
}

// ───────────────────────────── tokens ─────────────────────────────

/// A token: Roslyn's `SyntaxToken`. A field without a token has a token of kind `None`, as in Roslyn.
#[derive(Clone, Copy)]
pub struct Token<'t> {
  pub(crate) tree: &'t Tree,
  pub(crate) id: u32,
}

impl PartialEq for Token<'_> {
  fn eq(&self, other: &Self) -> bool {
    self.id == other.id && std::ptr::eq(self.tree, other.tree)
  }
}

impl Eq for Token<'_> {}

impl std::hash::Hash for Token<'_> {
  fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
    self.id.hash(state)
  }
}

impl std::fmt::Debug for Token<'_> {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "{:?} {:?}", self.kind(), self.text())
  }
}

impl<'t> Token<'t> {
  pub(crate) fn none(tree: &'t Tree) -> Self {
    Token { tree, id: NONE }
  }

  fn data(self) -> &'t TokenData {
    &self.tree.tokens[self.id as usize]
  }

  pub fn is_none(self) -> bool {
    self.id == NONE
  }

  /// Precomputed [`token_flags`] for this token, or `SPECIAL_TEXT` if absent.
  #[inline]
  pub(crate) fn flags(self) -> u8 {
    if self.is_none() { token_flags::SPECIAL_TEXT } else { self.data().flags }
  }

  /// Whether all leading trivia are whitespace or end-of-line (or empty).
  #[inline]
  pub(crate) fn has_leading_non_ws(self) -> bool {
    !self.is_none() && (self.data().flags & token_flags::LEADING_NON_WS) != 0
  }

  /// Whether any trailing trivia is a single- or multi-line comment.
  #[inline]
  pub(crate) fn has_trailing_comment(self) -> bool {
    !self.is_none() && (self.data().flags & token_flags::TRAILING_COMMENT) != 0
  }

  /// Its kind, `None` if there's no token.
  pub fn kind(self) -> SyntaxKind {
    if self.is_none() { SyntaxKind::None } else { self.data().kind }
  }

  /// Its text, without trivia: Roslyn's `Text` and `ToString()`.
  pub fn text(self) -> &'t str {
    if self.is_none() {
      return "";
    }
    let data = self.data();
    &self.tree.text[data.start as usize..(data.start + data.len) as usize]
  }

  /// The node that has it.
  pub fn parent(self) -> Option<Node<'t>> {
    if self.is_none() {
      return None;
    }
    let parent = self.data().parent;
    (parent != NONE).then(|| self.tree.node(parent))
  }

  pub fn leading_trivia(self) -> TriviaList<'t> {
    if self.is_none() {
      return TriviaList { tree: self.tree, start: 0, end: 0 };
    }
    let data = self.data();
    TriviaList { tree: self.tree, start: data.leading, end: data.trailing(&self.tree.trivia) }
  }

  pub fn trailing_trivia(self) -> TriviaList<'t> {
    if self.is_none() {
      return TriviaList { tree: self.tree, start: 0, end: 0 };
    }
    let data = self.data();
    TriviaList { tree: self.tree, start: data.trailing(&self.tree.trivia), end: data.end }
  }

  /// Roslyn's `SpanStart`.
  pub fn span_start(self) -> usize {
    if self.is_none() { 0 } else { self.data().start as usize }
  }

  pub fn span_end(self) -> usize {
    if self.is_none() { 0 } else { (self.data().start + self.data().len) as usize }
  }

  pub fn full_span_start(self) -> usize {
    match self.leading_trivia().first() {
      Some(first) => first.data().start as usize,
      None => self.span_start(),
    }
  }

  pub fn full_span_end(self) -> usize {
    match self.trailing_trivia().last() {
      Some(last) => (last.data().start + last.data().len) as usize,
      None => self.span_end(),
    }
  }

  /// Its text with its trivia: Roslyn's `ToFullString()`.
  pub fn full_text(self) -> &'t str {
    &self.tree.text[self.full_span_start()..self.full_span_end()]
  }

  #[cfg(test)]
  /// Whether it is in the structure of a directive. The tokens of directives come after all the tokens of the text.
  pub fn is_in_structure(self) -> bool {
    !self.is_none()
      && self.tree.nodes.get(self.tree.root as usize).is_some_and(|it| self.id >= it.end_token)
  }

  /// Roslyn's `GetNextToken()`: the next token with a width, outside of the structure of directives.
  pub fn next_token(self) -> Token<'t> {
    self.step(1)
  }

  /// Roslyn's `GetPreviousToken()`: the token with a width before it, outside of the structure of directives.
  pub fn previous_token(self) -> Token<'t> {
    self.step(-1)
  }

  fn step(self, by: i64) -> Token<'t> {
    if self.is_none() {
      return self;
    }
    // The tokens of the text are those of the root; the tokens of directives come after them.
    let end = self.tree.nodes.get(self.tree.root as usize).map_or(0, |it| it.end_token as i64);
    let mut at = self.id as i64 + by;
    while at >= 0 && at < end {
      let token = self.tree.token(at as u32);
      if token.data().len > 0 {
        return token;
      }
      at += by;
    }
    Token::none(self.tree)
  }
}

// ───────────────────────────── trivia ─────────────────────────────

/// Trivia: Roslyn's `SyntaxTrivia`.
#[derive(Clone, Copy)]
pub struct Trivia<'t> {
  pub(crate) tree: &'t Tree,
  pub(crate) id: u32,
}

impl PartialEq for Trivia<'_> {
  fn eq(&self, other: &Self) -> bool {
    self.id == other.id && std::ptr::eq(self.tree, other.tree)
  }
}

impl Eq for Trivia<'_> {}

impl std::fmt::Debug for Trivia<'_> {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "{:?} {:?}", self.kind(), self.full_text())
  }
}

impl<'t> Trivia<'t> {
  fn data(self) -> &'t TriviaData {
    &self.tree.trivia[self.id as usize]
  }

  pub fn kind(self) -> SyntaxKind {
    self.data().kind
  }

  /// Its whole text: Roslyn's `ToFullString()`.
  pub fn full_text(self) -> &'t str {
    let data = self.data();
    &self.tree.text[data.start as usize..(data.start + data.len) as usize]
  }

  /// Roslyn's `ToString()`: the text of a directive leaves out the trivia of its first and last tokens, such as the
  /// line break that ends it.
  pub fn text(self) -> &'t str {
    match self.structure() {
      Some(node) => node.text(),
      None => self.full_text(),
    }
  }

  /// Roslyn's `GetStructure()`: the node of a directive.
  pub fn structure(self) -> Option<Node<'t>> {
    let structure = self.data().structure;
    (structure != NONE).then(|| self.tree.node(structure))
  }

  pub fn span_start(self) -> usize {
    self.data().start as usize
  }

  pub fn span_end(self) -> usize {
    (self.data().start + self.data().len) as usize
  }

  /// Roslyn's `IsDirective`.
  pub fn is_directive(self) -> bool {
    is_directive(self.kind())
  }

  /// Whether it is a comment, Roslyn's `IsComment` extension, with documentation comments.
  pub fn is_comment(self) -> bool {
    matches!(
      self.kind(),
      SyntaxKind::SingleLineCommentTrivia
        | SyntaxKind::MultiLineCommentTrivia
        | SyntaxKind::SingleLineDocumentationCommentTrivia
        | SyntaxKind::MultiLineDocumentationCommentTrivia
    )
  }
}

/// Whether trivia of `kind` is a directive.
pub fn is_directive(kind: SyntaxKind) -> bool {
  nodes::is_directive_trivia(kind)
}

/// The leading or trailing trivia of a token: Roslyn's `SyntaxTriviaList`.
#[derive(Clone, Copy)]
pub struct TriviaList<'t> {
  pub(crate) tree: &'t Tree,
  pub(crate) start: u32,
  pub(crate) end: u32,
}

impl std::fmt::Debug for TriviaList<'_> {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.debug_list().entries(self.iter()).finish()
  }
}

impl<'t> TriviaList<'t> {
  pub fn len(self) -> usize {
    (self.end - self.start) as usize
  }

  pub fn is_empty(self) -> bool {
    self.start == self.end
  }

  pub fn get(self, index: usize) -> Trivia<'t> {
    assert!(index < self.len(), "trivia {index} of {}", self.len());
    Trivia { tree: self.tree, id: self.start + index as u32 }
  }

  pub fn first(self) -> Option<Trivia<'t>> {
    (!self.is_empty()).then(|| self.get(0))
  }

  pub fn last(self) -> Option<Trivia<'t>> {
    (!self.is_empty()).then(|| self.get(self.len() - 1))
  }

  pub fn iter(self) -> impl DoubleEndedIterator<Item = Trivia<'t>> + ExactSizeIterator + Clone {
    let tree = self.tree;
    (self.start..self.end).map(move |id| Trivia { tree, id })
  }

  /// Roslyn's `Any(kind)`.
  pub fn any(self, kind: SyntaxKind) -> bool {
    self.iter().any(|it| it.kind() == kind)
  }

  /// Whether any is a directive.
  pub fn any_directive(self) -> bool {
    self.tree.has_directives && self.iter().any(Trivia::is_directive)
  }

  /// Whether any is a comment.
  pub fn any_comment(self) -> bool {
    self.iter().any(Trivia::is_comment)
  }
}

impl<'t> IntoIterator for TriviaList<'t> {
  type Item = Trivia<'t>;
  type IntoIter = Box<dyn DoubleEndedIterator<Item = Trivia<'t>> + 't>;
  fn into_iter(self) -> Self::IntoIter {
    Box::new(self.iter())
  }
}

// ───────────────────────────── lists ─────────────────────────────

/// A list of nodes: Roslyn's `SyntaxList<T>`, of views `T`.
#[derive(Clone, Copy)]
pub struct SyntaxList<'t, T = Node<'t>> {
  tree: &'t Tree,
  /// Resolve the list's slots once. The range fits alongside the tree
  /// pointer and is shared by all typed views of the list.
  start: u32,
  end: u32,
  _of: PhantomData<T>,
}

impl<'t, T: Typed<'t>> SyntaxList<'t, T> {
  fn new(tree: &'t Tree, slot: Elem) -> Self {
    let range = match slot.as_node() {
      Some(node) => {
        debug_assert_eq!(tree.nodes[node as usize].kind, SyntaxKind::List);
        tree.slot_range(node)
      }
      None => 0..0,
    };
    SyntaxList { tree, start: range.start as u32, end: range.end as u32, _of: PhantomData }
  }

  pub(crate) fn typed<U: Typed<'t>>(self) -> SyntaxList<'t, U> {
    SyntaxList { tree: self.tree, start: self.start, end: self.end, _of: PhantomData }
  }

  fn elems(self) -> &'t [Elem] {
    &self.tree.slots[self.start as usize..self.end as usize]
  }

  pub fn len(self) -> usize {
    (self.end - self.start) as usize
  }

  pub fn is_empty(self) -> bool {
    self.start == self.end
  }

  pub fn get(self, index: usize) -> T {
    T::from_node(self.tree.node(self.elems()[index].as_node().expect("a node")))
  }

  pub fn first(self) -> Option<T> {
    (!self.is_empty()).then(|| self.get(0))
  }

  pub fn iter(self) -> impl DoubleEndedIterator<Item = T> + ExactSizeIterator + Clone + 't
  where
    T: 't,
  {
    let tree = self.tree;
    self.elems().iter().map(move |elem| T::from_node(tree.node(elem.as_node().expect("a node"))))
  }
}

/// A list of nodes with separators: Roslyn's `SeparatedSyntaxList<T>`.
#[derive(Clone, Copy)]
pub struct SeparatedList<'t, T = Node<'t>> {
  inner: SyntaxList<'t, T>,
}

impl<'t, T: Typed<'t>> SeparatedList<'t, T> {
  fn new(tree: &'t Tree, slot: Elem) -> Self {
    SeparatedList { inner: SyntaxList::new(tree, slot) }
  }

  pub(crate) fn typed<U: Typed<'t>>(self) -> SeparatedList<'t, U> {
    SeparatedList { inner: self.inner.typed() }
  }

  /// The number of nodes.
  pub fn len(self) -> usize {
    self.inner.len().div_ceil(2)
  }

  pub fn is_empty(self) -> bool {
    self.inner.is_empty()
  }

  pub fn get(self, index: usize) -> T {
    let elem = self.inner.elems()[index * 2];
    T::from_node(self.inner.tree.node(elem.as_node().expect("a node")))
  }

  pub fn first(self) -> Option<T> {
    (!self.is_empty()).then(|| self.get(0))
  }

  pub fn last(self) -> Option<T> {
    (!self.is_empty()).then(|| self.get(self.len() - 1))
  }

  pub fn iter(self) -> impl DoubleEndedIterator<Item = T> + ExactSizeIterator + Clone + 't
  where
    T: 't,
  {
    let tree = self.inner.tree;
    self
      .inner
      .elems()
      .iter()
      .step_by(2)
      .map(move |elem| T::from_node(tree.node(elem.as_node().expect("a node"))))
  }

  /// The number of separators: Roslyn's `SeparatorCount`.
  pub fn separator_count(self) -> usize {
    self.inner.len() / 2
  }

  /// Roslyn's `GetSeparator(index)`: the separator after the node at `index`.
  pub fn separator(self, index: usize) -> Token<'t> {
    let elem = self.inner.elems()[index * 2 + 1];
    self.inner.tree.token(elem.as_token().expect("a separator"))
  }
}

/// A list of tokens, such as modifiers: Roslyn's `SyntaxTokenList`.
#[derive(Clone, Copy)]
pub struct TokenList<'t>(SyntaxList<'t>);

impl<'t> TokenList<'t> {
  pub fn len(self) -> usize {
    self.0.elems().len()
  }

  pub fn is_empty(self) -> bool {
    self.0.is_empty()
  }

  pub fn get(self, index: usize) -> Token<'t> {
    self.0.tree.token(self.0.elems()[index].as_token().expect("a token"))
  }

  pub fn iter(self) -> impl DoubleEndedIterator<Item = Token<'t>> + ExactSizeIterator + Clone + 't {
    let tree = self.0.tree;
    self.0.elems().iter().map(move |elem| tree.token(elem.as_token().expect("a token")))
  }

  /// Roslyn's `Any(kind)`.
  pub fn any(self, kind: SyntaxKind) -> bool {
    self.iter().any(|it| it.kind() == kind)
  }
}
