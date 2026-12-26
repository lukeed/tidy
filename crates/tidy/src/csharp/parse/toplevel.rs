//! Top-level statements and members: Roslyn's `ParseMemberDeclarationOrStatement`, which tries a member, a
//! statement, and a local declaration, and keeps the first that fits.

use super::parser::{K, PResult, Parser, Reset, term};
use crate::csharp::syntax::Elem;

impl Parser<'_> {
  /// Roslyn's `ParseMemberDeclarationOrStatement`, at the top level: `None` if nothing starts a member.
  pub(super) fn parse_member_declaration_or_statement(
    &mut self,
    parent: K,
  ) -> PResult<Option<Elem>> {
    self.enter()?;
    let save = self.term;
    let attributes = self.parse_statement_attribute_declarations()?;
    let point = self.reset_point();
    let result = self.parse_member_or_statement_core(parent, attributes, &point);
    self.term = save;
    self.leave();
    let result = result?;
    self.release(point)?;
    Ok(result)
  }

  fn parse_member_or_statement_core(
    &mut self,
    parent: K,
    attributes: Elem,
    after_attributes: &Reset,
  ) -> PResult<Option<Elem>> {
    let have_attributes = !attributes.is_absent();
    {
      let in_async = self.in_async;
      self.in_async = true;
      let statement = match self.kind() {
        K::UnsafeKeyword if self.peek_kind(1) == K::OpenBraceToken => {
          Some(self.parse_unsafe_statement(attributes))
        }
        K::UnsafeKeyword if self.peek_kind(1) == K::OpenParenToken => {
          Some(self.parse_expression_statement_or_local_function_starting_with_unsafe(attributes))
        }
        K::FixedKeyword if self.peek_kind(1) == K::OpenParenToken => {
          Some(self.parse_fixed_statement(attributes))
        }
        K::DelegateKeyword if self.is_anonymous_delegate_expression() => {
          Some(self.parse_expression_statement(attributes))
        }
        K::NewKeyword if self.is_possible_new_expression() => {
          Some(self.parse_expression_statement(attributes))
        }
        _ => None,
      };
      self.in_async = in_async;
      if let Some(statement) = statement {
        let statement = statement?;
        return Ok(Some(self.global_statement(statement)));
      }
    }
    let modifiers = self.mark();
    let possible_type = self.parse_modifiers(true)?;
    let have_modifiers = self.scratch.len() > modifiers;
    if self.kind() == K::IdentifierToken
      && self.peek_kind(1) == K::OpenParenToken
      && (have_attributes || have_modifiers)
      && let Some(result) =
        self.try_local_declaration_from(attributes, after_attributes, K::LocalFunctionStatement)?
    {
      return Ok(Some(result));
    }
    if self.kind() == K::ConstKeyword {
      if let Some(result) = self.try_local_declaration_from(
        attributes,
        after_attributes,
        K::LocalDeclarationStatement,
      )? {
        return Ok(Some(result));
      }
      return self.parse_constant_field_declaration(attributes, modifiers).map(Some);
    }
    if self.kind() == K::EventKeyword {
      return self.parse_event_declaration(attributes, modifiers, parent).map(Some);
    }
    if self.kind() == K::FixedKeyword {
      return self.parse_fixed_size_buffer_declaration(attributes, modifiers).map(Some);
    }
    if let Some(conversion) =
      self.try_parse_conversion_operator_declaration(attributes, modifiers)?
    {
      return Ok(Some(conversion));
    }
    if self.kind() == K::NamespaceKeyword {
      return self.parse_namespace_declaration(attributes, modifiers).map(Some);
    }
    if possible_type && self.is_type_declaration_start() {
      return match self.kind() {
        K::DelegateKeyword => self.parse_delegate_declaration(attributes, modifiers),
        K::EnumKeyword => self.parse_enum_declaration(attributes, modifiers),
        _ => self.parse_main_type_declaration(attributes, modifiers),
      }
      .map(Some);
    }
    let mut ty = self.parse_return_type()?;
    let mut after_type = self.checkpoint();
    if !have_modifiers
      && (self.kind_of(ty) == K::RefType || self.is_operator_start(false)?.is_none())
    {
      self.rewind(after_attributes);
      if !matches!(self.kind(), K::CloseBraceToken | K::EndOfFileToken)
        && self.is_possible_statement()
      {
        let save = self.term;
        self.term |= term::IS_POSSIBLE_STATEMENT_START_OR_STOP;
        let in_async = self.in_async;
        self.in_async = true;
        let statement = self.parse_statement_core(attributes, true);
        self.in_async = in_async;
        self.term = save;
        let statement = statement?;
        if self.is_acceptable_non_declaration_statement(statement) {
          return Ok(Some(self.global_statement(statement)));
        }
      }
      // Trying a statement discarded the type's arena entries; a checkpoint cannot restore them.
      self.rewind(after_attributes);
      ty = self.parse_return_type()?;
      after_type = self.checkpoint();
    }
    if self.is_misplaced_modifier(ty) {
      self.error("Misplaced modifier")?;
    }
    loop {
      let is_ref = self.kind_of(ty) == K::RefType;
      if !is_ref && let Some(explicit) = self.is_operator_start(true)? {
        return self.parse_operator_declaration(attributes, modifiers, ty, explicit).map(Some);
      }
      if self.is_field_declaration(false, true) {
        let save = self.term;
        self.term |= term::IS_POSSIBLE_STATEMENT_START_OR_STOP;
        if let Some(result) = self.attempt_from(after_attributes, |p| {
          p.try_local_declaration(attributes, K::LocalDeclarationStatement)
        })? {
          return Ok(Some(result));
        }
        if !is_ref {
          return self.parse_normal_field_declaration(attributes, modifiers, ty).map(Some);
        }
        self.term = save;
      }
      let (explicit, name, type_parameters) = self.parse_member_name(false)?;
      if !have_modifiers
        && !have_attributes
        && explicit.is_absent()
        && name.is_absent()
        && type_parameters.is_absent()
        && self.kind_of(ty) != K::RefType
        && !self.is_followed_by_possible_using_directive()
        && let Some(result) = self.try_local_declaration_from(
          attributes,
          after_attributes,
          K::LocalDeclarationStatement,
        )?
      {
        return Ok(Some(result));
      }
      if explicit.is_absent() && name.is_absent() && type_parameters.is_absent() {
        // Roslyn makes an incomplete member, or gives up: both are errors.
        self.error("Invalid token in a member declaration")?;
        return Ok(None);
      }
      if self.reconsider_async(ty, name, modifiers) {
        self.rewind(&after_type);
        let identifier = self.slot(ty, 0);
        self.retype_token(identifier, K::AsyncKeyword);
        self.push(identifier);
        ty = self.parse_return_type()?;
        after_type = self.checkpoint();
        continue;
      }
      if self.kind_of(name) == K::ThisKeyword {
        return self
          .parse_indexer_declaration(attributes, modifiers, ty, explicit, name, type_parameters)
          .map(Some);
      }
      if self.is_start_of_property_body(0) {
        let name = if name.is_absent() { self.missing(K::IdentifierToken)? } else { name };
        return self
          .parse_property_declaration(attributes, modifiers, ty, explicit, name, type_parameters)
          .map(Some);
      }
      if explicit.is_absent()
        && let Some(result) = self.try_local_declaration_from(
          attributes,
          after_attributes,
          K::LocalFunctionStatement,
        )?
      {
        return Ok(Some(result));
      }
      if !have_modifiers && let Some(result) = self.try_statement(attributes, after_attributes)? {
        return Ok(Some(result));
      }
      return self
        .parse_method_declaration(attributes, modifiers, ty, explicit, name, type_parameters)
        .map(Some);
    }
  }

  fn global_statement(&mut self, statement: Elem) -> Elem {
    self.node(K::GlobalStatement, &[Elem::ABSENT, Elem::ABSENT, statement])
  }

  /// Roslyn's `isAcceptableNonDeclarationStatement`, out of scripts.
  fn is_acceptable_non_declaration_statement(&self, statement: Elem) -> bool {
    match self.kind_of(statement) {
      K::None | K::LocalFunctionStatement => false,
      K::ExpressionStatement => {
        let expression = self.slot(statement, 1);
        let semicolon = self.slot(statement, 2);
        let missing = semicolon.as_token().is_some_and(|it| self.tree.tokens[it as usize].len == 0);
        !(self.kind_of(expression) == K::IdentifierName && missing)
      }
      K::LocalDeclarationStatement => !self.slot(statement, 2).is_absent(),
      _ => true,
    }
  }

  /// Roslyn's `tryParseLocalDeclarationStatement`: a local declaration or function of `kind`, as a global
  /// statement.
  fn try_local_declaration(&mut self, attributes: Elem, kind: K) -> PResult<Option<Elem>> {
    let in_async = self.in_async;
    self.in_async = true;
    let before = self.pos();
    let statement = self.parse_local_declaration_statement(attributes);
    self.in_async = in_async;
    let statement = statement?;
    if self.kind_of(statement) == kind && self.pos() > before {
      return Ok(Some(self.global_statement(statement)));
    }
    Ok(None)
  }

  /// Roslyn's `tryParseLocalDeclarationStatementFromStartPoint`.
  fn try_local_declaration_from(
    &mut self,
    attributes: Elem,
    start: &Reset,
    kind: K,
  ) -> PResult<Option<Elem>> {
    self.attempt_from(start, |p| p.try_local_declaration(attributes, kind))
  }

  /// Goes back to `start` to run `attempt`, and if it fails, to where the parse was, with the modifiers the scratch
  /// stack had since `start`, which going back drops.
  fn attempt_from(
    &mut self,
    start: &Reset,
    attempt: impl FnOnce(&mut Self) -> PResult<Option<Elem>>,
  ) -> PResult<Option<Elem>> {
    let failure = self.checkpoint();
    let kept: Vec<Elem> = self.scratch[start.scratch..].to_vec();
    // Rewinding destroys arena entries, not just the cursor. Keep the failed alternative's suffix
    // so its handles remain valid when this attempt does not produce a statement.
    let [nodes, slots, tokens, trivia] = start.tree;
    let saved = (
      self.tree.nodes[nodes..].to_vec(),
      self.tree.slots[slots..].to_vec(),
      self.tree.tokens[tokens..].to_vec(),
      self.tree.trivia[trivia..].to_vec(),
    );
    self.rewind(start);
    if let Some(result) = attempt(self)? {
      return Ok(Some(result));
    }
    self.rewind(start);
    self.tree.nodes.extend_from_slice(&saved.0);
    self.tree.slots.extend_from_slice(&saved.1);
    self.tree.tokens.extend_from_slice(&saved.2);
    self.tree.trivia.extend_from_slice(&saved.3);
    self.scratch.extend_from_slice(&kept);
    self.rewind(&failure);
    Ok(None)
  }

  /// Roslyn's `tryParseStatement`.
  fn try_statement(&mut self, attributes: Elem, start: &Reset) -> PResult<Option<Elem>> {
    self.attempt_from(start, |p| {
      if !p.is_possible_statement() {
        return Ok(None);
      }
      let save = p.term;
      p.term |= term::IS_POSSIBLE_STATEMENT_START_OR_STOP;
      let in_async = p.in_async;
      p.in_async = true;
      let statement = p.parse_statement_core(attributes, true);
      p.in_async = in_async;
      p.term = save;
      let statement = statement?;
      Ok((!statement.is_absent()).then(|| p.global_statement(statement)))
    })
  }

  /// Roslyn's `isFollowedByPossibleUsingDirective`.
  fn is_followed_by_possible_using_directive(&mut self) -> bool {
    if self.kind() == K::UsingKeyword {
      return !self.is_possible_top_level_using_local_declaration_statement();
    }
    if self.ckind() == K::GlobalKeyword && self.peek_kind(1) == K::UsingKeyword {
      return self.lookahead(|p| {
        p.eat();
        !p.is_possible_top_level_using_local_declaration_statement()
      });
    }
    false
  }

  /// The checks of `ReconsideredTypeAsAsyncModifier`: `async` taken for a type before a member's name.
  fn reconsider_async(&self, ty: Elem, name: Elem, modifiers: usize) -> bool {
    if self.kind_of(ty) != K::IdentifierName || self.kind_of(name) != K::IdentifierToken {
      return false;
    }
    if matches!(self.kind(), K::OpenParenToken | K::OpenBraceToken | K::EqualsGreaterThanToken) {
      return false;
    }
    let Some(token) = self.slot(ty, 0).as_token() else { return false };
    self.token_text(token) == "async"
      && !self.scratch[modifiers..].iter().any(|it| self.kind_of(*it) == K::AsyncKeyword)
  }
}
