//! The parser's machinery: Roslyn's `SyntaxParser`, with the tokens the lexer read, reset points for speculative
//! parses, and the builders of nodes and lists.

use super::Fail;
use super::lexer::Lexed;
use crate::csharp::syntax::{Elem, NONE, NodeData, SyntaxKind, Tree, nodes};
use crate::stack::Stack;

pub(super) type PResult<T> = Result<T, Fail>;
pub(super) type K = SyntaxKind;

/// Roslyn's `TerminatorState`.
pub(super) mod term {
  pub(in super::super) const IS_NAMESPACE_MEMBER_START_OR_STOP: u32 = 1 << 0;
  pub(in super::super) const IS_ATTRIBUTE_DECLARATION_TERMINATOR: u32 = 1 << 1;
  pub(in super::super) const IS_POSSIBLE_AGGREGATE_CLAUSE_START_OR_STOP: u32 = 1 << 2;
  pub(in super::super) const IS_POSSIBLE_MEMBER_START_OR_STOP: u32 = 1 << 3;
  pub(in super::super) const IS_END_OF_RETURN_TYPE: u32 = 1 << 4;
  pub(in super::super) const IS_END_OF_PARAMETER_LIST: u32 = 1 << 5;
  pub(in super::super) const IS_END_OF_FIELD_DECLARATION: u32 = 1 << 6;
  pub(in super::super) const IS_POSSIBLE_END_OF_VARIABLE_DECLARATION: u32 = 1 << 7;
  pub(in super::super) const IS_END_OF_TYPE_ARGUMENT_LIST: u32 = 1 << 8;
  pub(in super::super) const IS_POSSIBLE_STATEMENT_START_OR_STOP: u32 = 1 << 9;
  pub(in super::super) const IS_END_OF_FIXED_STATEMENT: u32 = 1 << 10;
  pub(in super::super) const IS_END_OF_TRY_BLOCK: u32 = 1 << 11;
  pub(in super::super) const IS_END_OF_CATCH_CLAUSE: u32 = 1 << 12;
  pub(in super::super) const IS_END_OF_FILTER_CLAUSE: u32 = 1 << 13;
  pub(in super::super) const IS_END_OF_CATCH_BLOCK: u32 = 1 << 14;
  pub(in super::super) const IS_END_OF_DO_WHILE_EXPRESSION: u32 = 1 << 15;
  pub(in super::super) const IS_END_OF_FOR_STATEMENT_ARGUMENT: u32 = 1 << 16;
  pub(in super::super) const IS_END_OF_DECLARATION_CLAUSE: u32 = 1 << 17;
  pub(in super::super) const IS_END_OF_ARGUMENT_LIST: u32 = 1 << 18;
  pub(in super::super) const IS_SWITCH_SECTION_START: u32 = 1 << 19;
  pub(in super::super) const IS_END_OF_TYPE_PARAMETER_LIST: u32 = 1 << 20;
  pub(in super::super) const IS_END_OF_METHOD_SIGNATURE: u32 = 1 << 21;
  pub(in super::super) const IS_END_OF_NAME_IN_EXPLICIT_INTERFACE: u32 = 1 << 22;
  pub(in super::super) const IS_END_OF_FUNCTION_POINTER_PARAMETER_LIST: u32 = 1 << 23;
  pub(in super::super) const IS_END_OF_FUNCTION_POINTER_PARAMETER_LIST_ERRORED: u32 = 1 << 24;
  pub(in super::super) const IS_END_OF_FUNCTION_POINTER_CALLING_CONVENTION: u32 = 1 << 25;
  pub(in super::super) const IS_END_OF_TYPE_SIGNATURE: u32 = 1 << 26;
  pub(in super::super) const IS_EXPRESSION_OR_PATTERN_IN_CASE_LABEL_OF_SWITCH_STATEMENT: u32 =
    1 << 27;
  pub(in super::super) const IS_PATTERN_IN_SWITCH_EXPRESSION_ARM: u32 = 1 << 28;
}

/// How deep the parse may nest before it gives up, as Roslyn does when its stack runs out.
const MAX_DEPTH: u32 = 1500;

pub(super) struct Parser<'a> {
  pub(super) tokens: &'a mut [Lexed],
  pub(super) outer: usize,
  pub(super) lexer: &'a super::lexer::Scratch,
  /// The current token, which only `seek` moves.
  pos: usize,
  /// The kind and the contextual kind of the current token, kept by `seek`.
  cur_kind: K,
  cur_contextual: K,
  pub(super) tree: &'a mut Tree,
  /// The elements of the lists being built, as a stack.
  pub(super) scratch: Vec<Elem>,
  /// How many reset points are open.
  speculating: u32,
  /// Errors in the speculative parse, which fail the parse if it is kept.
  errors: u32,
  first_error: Option<Fail>,
  /// Whether the text nests too deeply, which no speculation recovers from.
  pub(super) too_deep: bool,
  pub(super) term: u32,
  pub(super) in_async: bool,
  pub(super) in_query: bool,
  pub(super) in_field_keyword: bool,
  pub(super) force_conditional_access: bool,
  pub(super) depth: u32,
  stack: Stack,
}

/// Roslyn's `ResetPoint`: where to go back to.
#[derive(Clone, Copy)]
pub(super) struct Reset {
  pos: usize,
  /// The lengths of the tree's arrays.
  pub(super) tree: [usize; 4],
  /// The length of the scratch stack.
  pub(super) scratch: usize,
  term: u32,
  in_async: bool,
  in_query: bool,
  in_field_keyword: bool,
  force_conditional_access: bool,
  errors: u32,
  /// How many reset points were open before this one.
  speculating: u32,
  depth: u32,
}

impl<'a> Parser<'a> {
  /// A parser of `tokens` into `tree`, with `scratch` for its lists.
  pub(super) fn new(
    tokens: &'a mut [Lexed],
    outer: usize,
    lexer: &'a super::lexer::Scratch,
    tree: &'a mut Tree,
    scratch: Vec<Elem>,
  ) -> Self {
    Parser {
      outer,
      lexer,
      pos: 0,
      cur_kind: tokens[0].kind,
      cur_contextual: tokens[0].contextual,
      tokens,
      tree,
      scratch,
      speculating: 0,
      errors: 0,
      first_error: None,
      too_deep: false,
      term: 0,
      in_async: false,
      in_query: false,
      in_field_keyword: false,
      force_conditional_access: false,
      depth: 0,
      stack: Stack::new(),
    }
  }

  // ───────────────────────────── tokens ─────────────────────────────

  #[inline]
  pub(super) fn cur(&self) -> &Lexed {
    &self.tokens[self.pos]
  }

  /// Where the current token is.
  #[inline]
  pub(super) fn pos(&self) -> usize {
    self.pos
  }

  /// The parser can distinguish a line break here. An edit at this gap
  /// must preserve it even when we go back and try a different parse.
  pub(super) fn mark_declarator(&mut self) {
    self.tokens[self.pos].follows_type = true;
  }

  /// Makes the token at `pos` the current one.
  #[inline]
  pub(super) fn seek(&mut self, pos: usize) {
    let token = &self.tokens[pos];
    (self.pos, self.cur_kind, self.cur_contextual) = (pos, token.kind, token.contextual);
  }

  /// The current token's kind: Roslyn's `CurrentToken.Kind`.
  #[inline]
  pub(super) fn kind(&self) -> K {
    self.cur_kind
  }

  /// The current token's contextual kind: Roslyn's `CurrentToken.ContextualKind`.
  #[inline]
  pub(super) fn ckind(&self) -> K {
    self.cur_contextual
  }

  /// Roslyn's `PeekToken(n)`: never past the end of the file.
  #[inline]
  pub(super) fn peek(&self, n: usize) -> &Lexed {
    if n == 1 {
      return &self.tokens[self.pos + usize::from(self.cur_kind != K::EndOfFileToken)];
    }
    let mut at = self.pos;
    for _ in 0..n {
      if self.tokens[at].kind == K::EndOfFileToken {
        break;
      }
      at += 1;
    }
    &self.tokens[at]
  }

  #[inline]
  pub(super) fn peek_kind(&self, n: usize) -> K {
    self.peek(n).kind
  }

  #[inline]
  pub(super) fn peek_ckind(&self, n: usize) -> K {
    self.peek(n).contextual
  }

  fn advance(&mut self) {
    if self.cur_kind != K::EndOfFileToken {
      self.seek(self.pos + 1);
    }
  }

  /// Adds a token of the text to the tree, as `kind`.
  pub(super) fn add_token(&mut self, token: Lexed, kind: K) -> Elem {
    Elem::token(self.tree.push_token(token.into_token(kind, NONE)))
  }

  /// Roslyn's `EatToken()`.
  pub(super) fn eat(&mut self) -> Elem {
    let pos = self.pos;
    self.advance();
    let token = self.tokens[pos];
    self.add_token(token, token.kind)
  }

  /// Eats the current token as `kind`: Roslyn's `ConvertToKeyword(EatToken())` and the like.
  pub(super) fn eat_as(&mut self, kind: K) -> Elem {
    let token = self.tokens[self.pos];
    self.advance();
    self.add_token(token, kind)
  }

  /// Roslyn's `ConvertToKeyword(EatToken())`: an identifier as its contextual keyword.
  pub(super) fn eat_keyword(&mut self) -> Elem {
    let kind = self.ckind();
    self.eat_as(kind)
  }

  /// Roslyn's `EatToken(kind)`.
  pub(super) fn expect(&mut self, kind: K) -> PResult<Elem> {
    if self.kind() == kind {
      return Ok(self.eat());
    }
    self.missing(kind)
  }

  /// Roslyn's `EatContextualToken(kind)`.
  pub(super) fn expect_contextual(&mut self, kind: K) -> PResult<Elem> {
    if self.ckind() == kind {
      return Ok(self.eat_as(kind));
    }
    self.missing(kind)
  }

  /// Roslyn's `TryEatToken(kind)`.
  pub(super) fn try_eat(&mut self, kind: K) -> Elem {
    if self.kind() == kind { self.eat() } else { Elem::ABSENT }
  }

  /// A token of `kind` that isn't there: an error.
  pub(super) fn missing(&mut self, kind: K) -> PResult<Elem> {
    self.error("Unexpected token")?;
    let start = self.cur().start;
    let empty = self.cur().leading;
    Ok(Elem::token(self.tree.add_token(kind, start, 0, empty, empty, empty)))
  }

  /// An error where Roslyn reports one: the parse fails, unless it is speculative.
  pub(super) fn error(&mut self, message: &'static str) -> PResult<()> {
    let fail = Fail::Syntax { at: self.cur().start, message };
    if self.speculating == 0 {
      return Err(fail);
    }
    self.errors += 1;
    self.first_error.get_or_insert(fail);
    Ok(())
  }

  /// A speculative parse can leave a diagnostic pending until the next
  /// reset point closes. Run the ordinary lookaheads in that case too.
  pub(super) fn pending_error(&self) -> bool {
    self.first_error.is_some()
  }

  /// Whether the speculative parse so far has had errors.
  pub(super) fn has_errors_since(&self, reset: &Reset) -> bool {
    self.errors > reset.errors
  }

  /// Fails for a construct that nests too deeply.
  #[inline]
  pub(super) fn enter(&mut self) -> PResult<()> {
    self.depth += 1;
    if self.depth > MAX_DEPTH || (self.depth & 31 == 0 && !self.stack.has_room()) {
      self.too_deep = true;
      return Err(Fail::TooDeep);
    }
    Ok(())
  }

  pub(super) fn leave(&mut self) {
    self.depth -= 1;
  }

  /// Whether a scan, which can't fail, has used too much of the stack: the parse then fails at its end.
  pub(super) fn out_of_stack(&mut self) -> bool {
    if self.stack.has_room() {
      return false;
    }
    self.too_deep = true;
    true
  }

  // ───────────────────────────── reset points ─────────────────────────────

  pub(super) fn reset_point(&mut self) -> Reset {
    let point = self.checkpoint();
    self.speculating += 1;
    point
  }

  /// Goes back to `point`, which stays open.
  pub(super) fn reset(&mut self, point: &Reset) {
    self.rewind(point);
    self.speculating = point.speculating + 1;
  }

  /// Closes `point`, keeping what was parsed since: its errors fail the parse unless an outer speculation is open.
  pub(super) fn release(&mut self, point: Reset) -> PResult<()> {
    self.speculating = point.speculating;
    if self.speculating == 0 && self.errors > 0 {
      self.errors = 0;
      return Err(
        self.first_error.take().unwrap_or(Fail::Syntax { at: 0, message: "Syntax error" }),
      );
    }
    if self.errors == 0 {
      self.first_error = None;
    }
    Ok(())
  }

  /// Goes back to `point` and closes it: a scan that only looked ahead.
  pub(super) fn restore(&mut self, point: Reset) {
    self.rewind(&point);
    self.speculating = point.speculating;
    if self.errors == 0 {
      self.first_error = None;
    }
  }

  /// Runs `scan` and goes back to where it started: Roslyn's `using var _ = GetDisposableResetPoint(resetOnDispose:
  /// true)`.
  pub(super) fn lookahead<T>(&mut self, scan: impl FnOnce(&mut Self) -> T) -> T {
    let point = self.reset_point();
    let result = scan(self);
    self.restore(point);
    result
  }

  /// A place to go back to that isn't speculative: what's parsed after it is kept, errors and all, unless the parse
  /// goes back to it.
  pub(super) fn checkpoint(&self) -> Reset {
    Reset {
      pos: self.pos,
      tree: self.tree.checkpoint(),
      scratch: self.scratch.len(),
      term: self.term,
      in_async: self.in_async,
      in_query: self.in_query,
      in_field_keyword: self.in_field_keyword,
      force_conditional_access: self.force_conditional_access,
      errors: self.errors,
      speculating: self.speculating,
      depth: self.depth,
    }
  }

  /// Goes back to a checkpoint.
  pub(super) fn rewind(&mut self, point: &Reset) {
    self.seek(point.pos);
    self.tree.truncate(point.tree);
    self.scratch.truncate(point.scratch);
    self.term = point.term;
    self.in_async = point.in_async;
    self.in_query = point.in_query;
    self.in_field_keyword = point.in_field_keyword;
    self.force_conditional_access = point.force_conditional_access;
    self.errors = point.errors;
    self.depth = point.depth;
  }
  /// Changes the kind of a token in the tree: Roslyn's `ConvertToKeyword` of a token already eaten.
  pub(super) fn retype_token(&mut self, elem: Elem, kind: K) {
    if let Some(token) = elem.as_token() {
      self.tree.tokens[token as usize].kind = kind;
    }
  }

  // ───────────────────────────── nodes ─────────────────────────────

  /// A single-token name, literal or predefined type. Its span and parent
  /// are known before the token and the node go into their respective arenas.
  pub(super) fn leaf(&mut self, kind: K) -> Elem {
    debug_assert_eq!(nodes::slot_count(kind), Some(1));
    let token = *self.cur();
    self.advance();
    let tree = &mut *self.tree;
    let id = tree.nodes.len() as u32;
    let first_token = tree.push_token(token.into_token(token.kind, id));
    let first_slot = tree.slots.len() as u32;
    tree.slots.push(Elem::token(first_token));
    tree.nodes.push(NodeData {
      kind,
      flags: 0,
      parent: NONE,
      first_slot,
      slot_count: 1,
      first_token,
      end_token: first_token + 1,
    });
    Elem::node(id)
  }

  pub(super) fn node<const N: usize>(&mut self, kind: K, slots: &[Elem; N]) -> Elem {
    const { assert!(N < u8::MAX as usize) };
    debug_assert_eq!(nodes::slot_count(kind), Some(slots.len()), "{kind:?}");
    // `Tree::add_node`, for the few slots of a node.
    let tree = &mut *self.tree;
    let id = tree.nodes.len() as u32;
    let first_slot = tree.slots.len() as u32;
    let (mut first_token, mut end_token) = (NONE, 0);
    for &slot in slots {
      let (start, end) = if let Some(token) = slot.as_token() {
        tree.tokens[token as usize].parent = id;
        (token, token + 1)
      } else if let Some(node) = slot.as_node() {
        let data = &mut tree.nodes[node as usize];
        data.parent = id;
        let range = (data.first_token, data.end_token);
        if data.kind == K::List {
          tree.adopt_list(node, id);
        }
        range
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
    tree.slots.extend_from_slice(slots);
    tree.nodes.push(NodeData {
      kind,
      flags: 0,
      parent: NONE,
      first_slot,
      slot_count: N as u8,
      first_token,
      end_token,
    });
    Elem::node(id)
  }

  /// Where a list starts on the scratch stack.
  #[inline]
  pub(super) fn mark(&self) -> usize {
    self.scratch.len()
  }

  #[inline]
  pub(super) fn push(&mut self, elem: Elem) {
    self.scratch.push(elem);
  }

  /// The list of the elements pushed since `mark`, or nothing if there are none.
  pub(super) fn list(&mut self, mark: usize) -> Elem {
    let count = self.scratch.len() - mark;
    if count == 0 {
      return Elem::ABSENT;
    }
    // A list's elements are in the text's order, and each has tokens: its tokens run from its first element's to its
    // last's. Its elements get their parent when a node takes the list.
    let range = |tree: &Tree, elem: Elem| match (elem.as_token(), elem.as_node()) {
      (Some(token), _) => (token, token + 1),
      (_, Some(node)) => {
        (tree.nodes[node as usize].first_token, tree.nodes[node as usize].end_token)
      }
      _ => (0, 0),
    };
    let (first_token, _) = range(self.tree, self.scratch[mark]);
    let (_, end_token) = range(self.tree, self.scratch[self.scratch.len() - 1]);
    let id = self.tree.nodes.len() as u32;
    let first_slot = self.tree.slots.len() as u32;
    self.tree.slots.extend_from_slice(&self.scratch[mark..]);
    self.tree.nodes.push(NodeData {
      kind: K::List,
      flags: 0,
      parent: NONE,
      first_slot,
      slot_count: count.min(u8::MAX as usize) as u8,
      first_token,
      end_token,
    });
    self.scratch.truncate(mark);
    Elem::node(id)
  }

  /// The kind of a node or token.
  pub(super) fn kind_of(&self, elem: Elem) -> K {
    if let Some(node) = elem.as_node() {
      self.tree.nodes[node as usize].kind
    } else if let Some(token) = elem.as_token() {
      self.tree.tokens[token as usize].kind
    } else {
      K::None
    }
  }

  /// A slot of a node.
  pub(super) fn slot(&self, elem: Elem, index: usize) -> Elem {
    let Some(node) = elem.as_node() else { return Elem::ABSENT };
    self.tree.node(node).slot(index)
  }

  pub(super) fn slot_count(&self, elem: Elem) -> usize {
    elem.as_node().map_or(0, |node| self.tree.node(node).slot_count())
  }

  /// Changes the kind of a node, as Roslyn's conversions of one node to another with the same slots do.
  pub(super) fn set_kind(&mut self, elem: Elem, kind: K) {
    if let Some(node) = elem.as_node() {
      self.tree.nodes[node as usize].kind = kind;
    }
  }

  /// The first token of a node or token, with or without width.
  pub(super) fn first_token(&self, elem: Elem) -> Option<u32> {
    if let Some(token) = elem.as_token() {
      return Some(token);
    }
    let node = elem.as_node()?;
    let data = &self.tree.nodes[node as usize];
    (data.end_token > data.first_token).then_some(data.first_token)
  }

  /// The last token of a node or token.
  pub(super) fn last_token(&self, elem: Elem) -> Option<u32> {
    if let Some(token) = elem.as_token() {
      return Some(token);
    }
    let node = elem.as_node()?;
    let data = &self.tree.nodes[node as usize];
    (data.end_token > data.first_token).then_some(data.end_token - 1)
  }

  /// The text of a token in the tree.
  pub(super) fn token_text(&self, token: u32) -> &str {
    let data = &self.tree.tokens[token as usize];
    &self.tree.text[data.start as usize..(data.start + data.len) as usize]
  }
}
