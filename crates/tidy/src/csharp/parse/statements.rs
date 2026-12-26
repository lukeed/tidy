//! Statements: Roslyn's `ParseStatementCore` and the parsers of each statement, blocks and local declarations.

use super::decls::{Modifier, modifier_kind};
use super::expressions::Precedence;
use super::member_parts::variable;
use super::members::{is_predefined_type, is_type_modifier_or_type_keyword};
use super::parser::{K, PResult, Parser, term};
use super::types::{ParseTypeMode, ScanTypeFlags};
use crate::csharp::syntax::Elem;

/// Roslyn's `IsDeclarationModifier`.
fn is_declaration_modifier(kind: K) -> bool {
  matches!(kind, K::ConstKeyword | K::StaticKeyword | K::ReadOnlyKeyword | K::VolatileKeyword)
}

/// Roslyn's `IsAdditionalLocalFunctionModifier`.
fn is_additional_local_function_modifier(kind: K) -> bool {
  matches!(
    kind,
    K::StaticKeyword
      | K::AsyncKeyword
      | K::UnsafeKeyword
      | K::SafeKeyword
      | K::ExternKeyword
      | K::PublicKeyword
      | K::InternalKeyword
      | K::ProtectedKeyword
      | K::PrivateKeyword
  )
}

fn is_accessibility_modifier(kind: K) -> bool {
  matches!(kind, K::PublicKeyword | K::InternalKeyword | K::ProtectedKeyword | K::PrivateKeyword)
}

impl Parser<'_> {
  /// Roslyn's `ParsePossiblyAttributedStatement`: `ABSENT` where Roslyn's is null.
  pub(super) fn parse_possibly_attributed_statement(&mut self) -> PResult<Elem> {
    let attributes = self.parse_statement_attribute_declarations()?;
    self.parse_statement_core(attributes, false)
  }

  /// Roslyn's `ParseStatementAttributeDeclarations`.
  pub(super) fn parse_statement_attribute_declarations(&mut self) -> PResult<Elem> {
    if self.kind() != K::OpenBracketToken {
      return Ok(Elem::ABSENT);
    }
    let collection = self.lookahead(|p| {
      if p.parse_collection_expression().is_err() {
        return true;
      }
      let mut bracketed = false;
      while p.kind() == K::OpenBracketToken {
        if p.parse_bracketed_argument_list().is_err() {
          return true;
        }
        bracketed = true;
      }
      let mut collection = matches!(
        p.kind(),
        K::DotToken
          | K::QuestionToken
          | K::ExclamationToken
          | K::PlusPlusToken
          | K::MinusMinusToken
          | K::MinusGreaterThanToken
      ) || p.is_expected_binary_operator(p.kind())
        || p.is_expected_assignment_operator(p.kind())
        || (matches!(p.ckind(), K::SwitchKeyword | K::WithKeyword)
          && p.peek_kind(1) == K::OpenBraceToken);
      if !collection && bracketed && p.kind() == K::OpenParenToken {
        let point = p.checkpoint();
        collection =
          p.parse_return_type().is_err() || p.has_errors_since(&point) || !p.is_true_identifier();
      }
      collection
    });
    if collection {
      return Ok(Elem::ABSENT);
    }
    self.parse_attribute_declarations(true)
  }

  /// Roslyn's `ParseStatementCore`.
  pub(super) fn parse_statement_core(&mut self, attributes: Elem, global: bool) -> PResult<Elem> {
    self.enter()?;
    let point = self.reset_point();
    let result = self.parse_statement_switch(attributes, global, &point);
    self.leave();
    let result = result?;
    self.release(point)?;
    Ok(result)
  }

  fn parse_statement_switch(
    &mut self,
    attributes: Elem,
    global: bool,
    point: &super::parser::Reset,
  ) -> PResult<Elem> {
    match self.kind() {
      K::FixedKeyword => return self.parse_fixed_statement(attributes),
      K::BreakKeyword | K::ContinueKeyword => {
        let kind =
          if self.kind() == K::BreakKeyword { K::BreakStatement } else { K::ContinueStatement };
        let keyword = self.eat();
        let label =
          if self.is_true_identifier() { self.parse_identifier_name()? } else { Elem::ABSENT };
        let semicolon = self.expect(K::SemicolonToken)?;
        return Ok(self.node(kind, &[attributes, keyword, label, semicolon]));
      }
      K::TryKeyword | K::CatchKeyword | K::FinallyKeyword => {
        return self.parse_try_statement(attributes);
      }
      K::CheckedKeyword | K::UncheckedKeyword => {
        if self.peek_kind(1) == K::OpenParenToken {
          return self.parse_expression_statement(attributes);
        }
        let kind = if self.kind() == K::CheckedKeyword {
          K::CheckedStatement
        } else {
          K::UncheckedStatement
        };
        let keyword = self.eat();
        let block = self.parse_possibly_attributed_block()?;
        return Ok(self.node(kind, &[attributes, keyword, block]));
      }
      K::DoKeyword => return self.parse_do_statement(attributes),
      K::ForKeyword => return self.parse_for_or_foreach_statement(attributes),
      K::ForEachKeyword => return self.parse_foreach_statement(attributes, Elem::ABSENT),
      K::GotoKeyword => return self.parse_goto_statement(attributes),
      K::IfKeyword => return self.parse_if_statement(attributes),
      K::ElseKeyword => {
        self.error("Invalid 'else'")?;
        self.eat();
        return Ok(Elem::ABSENT);
      }
      K::LockKeyword => return self.parse_keyword_paren_statement(attributes, K::LockStatement),
      K::ReturnKeyword => {
        let keyword = self.eat();
        let expression = if self.kind() != K::SemicolonToken {
          self.parse_possible_ref_expression()?
        } else {
          Elem::ABSENT
        };
        let semicolon = self.expect(K::SemicolonToken)?;
        return Ok(self.node(K::ReturnStatement, &[attributes, keyword, expression, semicolon]));
      }
      K::SwitchKeyword | K::CaseKeyword => return self.parse_switch_statement(attributes),
      K::ThrowKeyword => {
        let keyword = self.eat();
        let expression = if self.kind() != K::SemicolonToken {
          self.parse_expression_core()?
        } else {
          Elem::ABSENT
        };
        let semicolon = self.expect(K::SemicolonToken)?;
        return Ok(self.node(K::ThrowStatement, &[attributes, keyword, expression, semicolon]));
      }
      K::UnsafeKeyword => match self.peek_kind(1) {
        K::OpenParenToken => {
          return self
            .parse_expression_statement_or_local_function_starting_with_unsafe(attributes);
        }
        K::OpenBraceToken => return self.parse_unsafe_statement(attributes),
        _ => {}
      },
      K::UsingKeyword => {
        return if self.peek_kind(1) == K::OpenParenToken {
          self.parse_using_statement(attributes, Elem::ABSENT)
        } else {
          self.parse_local_declaration_statement(attributes)
        };
      }
      K::WhileKeyword => return self.parse_keyword_paren_statement(attributes, K::WhileStatement),
      K::OpenBraceToken => return self.parse_block(attributes),
      K::SemicolonToken => {
        let semicolon = self.eat();
        return Ok(self.node(K::EmptyStatement, &[attributes, semicolon]));
      }
      K::IdentifierToken => {
        let statement = self.try_parse_statement_starting_with_identifier(attributes)?;
        if !statement.is_absent() {
          return Ok(statement);
        }
      }
      _ => {}
    }
    let _ = global;
    if !self.is_possible_local_declaration_statement(false) {
      return self.parse_expression_statement(attributes);
    }
    let await_start = self.ckind() == K::AwaitKeyword;
    let result = self.parse_local_declaration_statement(attributes)?;
    if result.is_absent() {
      self.reset(point);
      return Ok(Elem::ABSENT);
    }
    if await_start && !self.in_async && self.has_errors_since(point) {
      self.reset(point);
      let in_async = self.in_async;
      self.in_async = true;
      let result = self.parse_expression_statement(attributes);
      self.in_async = in_async;
      return result;
    }
    Ok(result)
  }

  /// Roslyn's `TryParseStatementStartingWithIdentifier`.
  fn try_parse_statement_starting_with_identifier(&mut self, attributes: Elem) -> PResult<Elem> {
    if self.ckind() == K::AwaitKeyword && self.peek_kind(1) == K::ForEachKeyword {
      let await_keyword = self.expect_contextual(K::AwaitKeyword)?;
      return self.parse_foreach_statement(attributes, await_keyword);
    }
    if self.is_possible_await_using() {
      if self.peek_kind(2) == K::OpenParenToken {
        let await_keyword = self.expect_contextual(K::AwaitKeyword)?;
        return self.parse_using_statement(attributes, await_keyword);
      }
      return Ok(Elem::ABSENT);
    }
    if self.peek_kind(1) == K::ColonToken && self.is_true_identifier() {
      let name = self.parse_identifier_token()?;
      let colon = self.expect(K::ColonToken)?;
      let mut statement = self.parse_possibly_attributed_statement()?;
      if statement.is_absent() {
        let semicolon = self.expect(K::SemicolonToken)?;
        statement = self.node(K::EmptyStatement, &[Elem::ABSENT, semicolon]);
      }
      return Ok(self.node(K::LabeledStatement, &[attributes, name, colon, statement]));
    }
    if self.ckind() == K::YieldKeyword
      && matches!(self.peek_kind(1), K::ReturnKeyword | K::BreakKeyword)
    {
      return self.parse_yield_statement(attributes);
    }
    if self.is_possible_await_expression_statement() {
      return self.parse_expression_statement(attributes);
    }
    if self.is_query_expression(true, false) {
      let query = self.parse_query_expression(Precedence::Expression)?;
      return self.finish_expression_statement(attributes, query);
    }
    Ok(Elem::ABSENT)
  }

  fn is_possible_await_using(&self) -> bool {
    self.ckind() == K::AwaitKeyword && self.peek_kind(1) == K::UsingKeyword
  }

  /// Roslyn's `ParseExpressionStatementOrLocalFunctionStartingWithUnsafe`.
  pub(super) fn parse_expression_statement_or_local_function_starting_with_unsafe(
    &mut self,
    attributes: Elem,
  ) -> PResult<Elem> {
    let point = self.reset_point();
    let result = self.parse_local_declaration_statement(attributes)?;
    if self.kind_of(result) == K::LocalFunctionStatement {
      self.release(point)?;
      return Ok(result);
    }
    self.restore(point);
    self.parse_expression_statement(attributes)
  }

  /// Roslyn's `IsPossibleLocalDeclarationStatement`.
  fn is_possible_local_declaration_statement(&mut self, global_script: bool) -> bool {
    let kind = self.kind();
    if kind == K::RefKeyword
      || is_declaration_modifier(kind)
      || (is_predefined_type(kind) && !matches!(self.peek_kind(1), K::DotToken | K::OpenParenToken))
    {
      return true;
    }
    if kind == K::UsingKeyword || self.is_possible_await_using() {
      return true;
    }
    if self.is_definite_scoped_modifier(false, false) {
      return true;
    }
    let contextual = self.ckind();
    if is_additional_local_function_modifier(contextual)
      && (!matches!(contextual, K::AsyncKeyword | K::SafeKeyword | K::ScopedKeyword)
        || self.should_contextual_keyword_be_treated_as_modifier(true))
    {
      return true;
    }
    self.is_possible_first_typed_identifier_in_local_declaration_statement(global_script)
  }

  /// Roslyn's `IsPossibleFirstTypedIdentifierInLocalDeclarationStatement`.
  fn is_possible_first_typed_identifier_in_local_declaration_statement(
    &mut self,
    global_script: bool,
  ) -> bool {
    let (cur, next) = (*self.cur(), *self.peek(1));
    if let Some(typed) = self.is_possible_typed_identifier_start(&cur, &next, false) {
      return typed;
    }
    if self.ckind() == K::IdentifierToken {
      let dot = *self.peek(1);
      if dot.kind == K::DotToken
        && (dot.trailing(&self.tree.trivia)..dot.end)
          .any(|at| self.tree.trivia[at as usize].kind == K::EndOfLineTrivia)
        && self.peek_kind(2) == K::IdentifierToken
        && self.peek_kind(3) == K::IdentifierToken
        && !matches!(
          self.peek_kind(4),
          K::SemicolonToken | K::EqualsToken | K::CommaToken | K::OpenParenToken | K::LessThanToken
        )
      {
        return false;
      }
    }
    self.lookahead(|p| {
      let scan = p.scan_type(false);
      if scan == ScanTypeFlags::MustBeType && !matches!(p.kind(), K::DotToken | K::OpenParenToken) {
        return true;
      }
      if scan == ScanTypeFlags::NotType {
        return false;
      }
      if p.kind() != K::IdentifierToken {
        return scan == ScanTypeFlags::GenericTypeOrExpression
          && (p.is_definite_statement()
            || p.is_type_declaration_start()
            || is_accessibility_modifier(p.kind()));
      }
      if global_script {
        // Scripts aren't parsed.
        return scan != ScanTypeFlags::PointerOrMultiplication;
      }
      true
    })
  }

  /// Roslyn's `IsPossibleTopLevelUsingLocalDeclarationStatement`.
  pub(super) fn is_possible_top_level_using_local_declaration_statement(&mut self) -> bool {
    if self.kind() != K::UsingKeyword {
      return false;
    }
    let next = self.peek_kind(1);
    if next == K::RefKeyword {
      return true;
    }
    if is_declaration_modifier(next) {
      if next != K::StaticKeyword {
        return true;
      }
    } else if is_predefined_type(next) {
      return true;
    }
    self.lookahead(|p| {
      p.skip();
      if p.is_definite_scoped_modifier(false, false) {
        return true;
      }
      if next == K::StaticKeyword {
        p.skip();
      }
      p.is_possible_first_typed_identifier_in_local_declaration_statement(false)
    })
  }

  /// Roslyn's `IsAnonymousDelegateExpression`.
  pub(super) fn is_anonymous_delegate_expression(&mut self) -> bool {
    match self.peek_kind(1) {
      K::OpenBraceToken => true,
      K::OpenParenToken => self.lookahead(|p| {
        p.skip();
        p.skip();
        !(p.scan_tuple_type() == ScanTypeFlags::TupleType && p.kind() == K::IdentifierToken)
      }),
      _ => false,
    }
  }

  /// Roslyn's `IsPossibleNewExpression`.
  pub(super) fn is_possible_new_expression(&mut self) -> bool {
    let next = *self.peek(1);
    if matches!(next.kind, K::OpenBraceToken | K::OpenBracketToken) {
      return true;
    }
    if matches!(
      next.kind,
      K::ClassKeyword | K::StructKeyword | K::InterfaceKeyword | K::EnumKeyword
    ) {
      return false;
    }
    match modifier_kind(next.kind, next.contextual) {
      Modifier::Partial => {
        let after = self.peek_kind(2);
        if is_predefined_type(after) || is_type_modifier_or_type_keyword(after) {
          return false;
        }
      }
      Modifier::None => {}
      _ => return false,
    }
    let after = *self.peek(2);
    if let Some(typed) = self.is_possible_typed_identifier_start(&next, &after, true) {
      return !typed;
    }
    self.lookahead(|p| {
      p.skip();
      let scan = p.scan_type(false);
      !p.is_possible_member_name() || scan == ScanTypeFlags::NotType
    })
  }

  /// Roslyn's `IsPossibleTypedIdentifierStart`.
  fn is_possible_typed_identifier_start(
    &self,
    current: &super::lexer::Lexed,
    next: &super::lexer::Lexed,
    allow_this: bool,
  ) -> Option<bool> {
    if !self.is_true_identifier_token(current) {
      return None;
    }
    match next.kind {
      K::DotToken
      | K::AsteriskToken
      | K::QuestionToken
      | K::OpenBracketToken
      | K::LessThanToken
      | K::ColonColonToken => None,
      K::OpenParenToken => {
        if current.contextual == K::VarKeyword {
          None
        } else {
          Some(false)
        }
      }
      K::IdentifierToken => Some(self.is_true_identifier_token(next)),
      K::ThisKeyword => Some(allow_this),
      _ => Some(false),
    }
  }

  // ───────────────────────────── blocks ─────────────────────────────

  fn parse_possibly_attributed_block(&mut self) -> PResult<Elem> {
    let attributes = self.parse_attribute_declarations(false)?;
    self.parse_block(attributes)
  }

  /// Roslyn's `ParseMethodOrAccessorBodyBlock`.
  pub(super) fn parse_method_or_accessor_body_block(
    &mut self,
    attributes: Elem,
    accessor: bool,
  ) -> PResult<Elem> {
    if accessor && self.kind() != K::OpenBraceToken {
      self.error("; or { expected")?;
    }
    self.parse_block(attributes)
  }

  /// Roslyn's `ParseBlock`.
  pub(super) fn parse_block(&mut self, attributes: Elem) -> PResult<Elem> {
    let open = self.expect(K::OpenBraceToken)?;
    let statements = self.parse_statements(false)?;
    let close = self.expect(K::CloseBraceToken)?;
    Ok(self.node(K::Block, &[attributes, open, statements, close]))
  }

  /// Roslyn's `ParseStatements`: the list of statements.
  fn parse_statements(&mut self, stop_on_switch_sections: bool) -> PResult<Elem> {
    let save = self.term;
    self.term |= term::IS_POSSIBLE_STATEMENT_START_OR_STOP;
    if stop_on_switch_sections {
      self.term |= term::IS_SWITCH_SECTION_START;
    }
    let mark = self.mark();
    let result = (|| {
      while !matches!(self.kind(), K::CloseBraceToken | K::EndOfFileToken)
        && !(stop_on_switch_sections && self.is_possible_switch_section())
      {
        let before = self.pos();
        if self.is_possible_statement() {
          let statement = self.parse_possibly_attributed_statement()?;
          if !statement.is_absent() {
            self.push(statement);
            if self.pos() == before {
              break;
            }
            continue;
          }
        }
        self.error("Invalid expression term")?;
        if self.pos() == before {
          self.eat();
        }
      }
      Ok(())
    })();
    self.term = save;
    result?;
    Ok(self.list(mark))
  }

  /// Roslyn's `IsPossibleStatementStartOrStop`.
  pub(super) fn is_possible_statement_start_or_stop(&mut self) -> bool {
    self.kind() == K::SemicolonToken || self.is_possible_statement()
  }

  /// Roslyn's `IsDefiniteStatement`.
  pub(super) fn is_definite_statement(&self) -> bool {
    matches!(
      self.kind(),
      K::FixedKeyword
        | K::BreakKeyword
        | K::ContinueKeyword
        | K::TryKeyword
        | K::ConstKeyword
        | K::DoKeyword
        | K::ForKeyword
        | K::ForEachKeyword
        | K::GotoKeyword
        | K::IfKeyword
        | K::ElseKeyword
        | K::LockKeyword
        | K::ReturnKeyword
        | K::UnsafeKeyword
        | K::UsingKeyword
        | K::WhileKeyword
        | K::VolatileKeyword
        | K::ExternKeyword
        | K::CaseKeyword
    )
  }

  /// Roslyn's `IsPossibleStatement`.
  pub(super) fn is_possible_statement(&mut self) -> bool {
    if self.is_definite_statement() {
      return true;
    }
    match self.kind() {
      K::CheckedKeyword
      | K::UncheckedKeyword
      | K::ThrowKeyword
      | K::SwitchKeyword
      | K::OpenBraceToken
      | K::SemicolonToken
      | K::StaticKeyword
      | K::ReadOnlyKeyword
      | K::RefKeyword
      | K::OpenBracketToken => true,
      K::IdentifierToken => self.is_true_identifier(),
      kind => is_predefined_type(kind) || self.is_possible_expression(),
    }
  }

  /// Roslyn's `ParseEmbeddedStatement`.
  fn parse_embedded_statement(&mut self) -> PResult<Elem> {
    let statement = self.parse_possibly_attributed_statement()?;
    if statement.is_absent() {
      let semicolon = self.expect(K::SemicolonToken)?;
      return Ok(self.node(K::EmptyStatement, &[Elem::ABSENT, semicolon]));
    }
    Ok(statement)
  }

  // ───────────────────────────── statements ─────────────────────────────

  /// Roslyn's `ParseFixedStatement`.
  pub(super) fn parse_fixed_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let fixed = self.expect(K::FixedKeyword)?;
    let open = self.expect(K::OpenParenToken)?;
    let save = self.term;
    self.term |= term::IS_END_OF_FIXED_STATEMENT;
    let declaration = self.parse_parenthesized_variable_declaration(0, Elem::ABSENT);
    self.term = save;
    let declaration = declaration?;
    let close = self.expect(K::CloseParenToken)?;
    let statement = self.parse_embedded_statement()?;
    Ok(self.node(K::FixedStatement, &[attributes, fixed, open, declaration, close, statement]))
  }

  /// Roslyn's `IsEndOfFixedStatement`.
  pub(super) fn is_end_of_fixed_statement(&self) -> bool {
    matches!(self.kind(), K::CloseParenToken | K::OpenBraceToken | K::SemicolonToken)
  }

  /// `while` and `lock`: a keyword, a parenthesized expression and a statement.
  fn parse_keyword_paren_statement(&mut self, attributes: Elem, kind: K) -> PResult<Elem> {
    let keyword = self.eat();
    let open = self.expect(K::OpenParenToken)?;
    let condition = self.parse_expression_core()?;
    let close = self.expect(K::CloseParenToken)?;
    let statement = self.parse_embedded_statement()?;
    Ok(self.node(kind, &[attributes, keyword, open, condition, close, statement]))
  }

  fn parse_try_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let try_keyword = self.expect(K::TryKeyword)?;
    let save = self.term;
    self.term |= term::IS_END_OF_TRY_BLOCK;
    let block = self.parse_possibly_attributed_block();
    self.term = save;
    let block = block?;
    let mark = self.mark();
    while self.kind() == K::CatchKeyword {
      let clause = self.parse_catch_clause()?;
      self.push(clause);
    }
    let catches = self.list(mark);
    let finally = if self.kind() == K::FinallyKeyword {
      let keyword = self.eat();
      let block = self.parse_possibly_attributed_block()?;
      self.node(K::FinallyClause, &[keyword, block])
    } else {
      Elem::ABSENT
    };
    if catches.is_absent() && finally.is_absent() {
      self.error("Expected catch or finally")?;
    }
    Ok(self.node(K::TryStatement, &[attributes, try_keyword, block, catches, finally]))
  }

  /// Roslyn's `IsEndOfTryBlock`.
  pub(super) fn is_end_of_try_block(&self) -> bool {
    matches!(self.kind(), K::CloseBraceToken | K::CatchKeyword | K::FinallyKeyword)
  }

  fn parse_catch_clause(&mut self) -> PResult<Elem> {
    let catch = self.eat();
    let save = self.term;
    let declaration = if self.kind() == K::OpenParenToken {
      let open = self.eat();
      self.term |= term::IS_END_OF_CATCH_CLAUSE;
      let ty = self.parse_type(0);
      let ty = match ty {
        Ok(ty) => ty,
        Err(error) => {
          self.term = save;
          return Err(error);
        }
      };
      let name =
        if self.is_true_identifier() { self.parse_identifier_token()? } else { Elem::ABSENT };
      self.term = save;
      let close = self.expect(K::CloseParenToken)?;
      self.node(K::CatchDeclaration, &[open, ty, name, close])
    } else {
      Elem::ABSENT
    };
    let mut filter = Elem::ABSENT;
    let keyword = self.ckind();
    if keyword == K::WhenKeyword || keyword == K::IfKeyword {
      if keyword == K::IfKeyword {
        self.error("'when' expected")?;
      }
      let when = self.eat_as(K::WhenKeyword);
      self.term |= term::IS_END_OF_FILTER_CLAUSE;
      let open = self.expect(K::OpenParenToken);
      let expression = open.and_then(|open| Ok((open, self.parse_expression_core()?)));
      self.term = save;
      let (open, expression) = expression?;
      let close = self.expect(K::CloseParenToken)?;
      filter = self.node(K::CatchFilterClause, &[when, open, expression, close]);
    }
    self.term |= term::IS_END_OF_CATCH_BLOCK;
    let block = self.parse_possibly_attributed_block();
    self.term = save;
    let block = block?;
    Ok(self.node(K::CatchClause, &[catch, declaration, filter, block]))
  }

  /// Roslyn's `IsEndOfCatchClause` and `IsEndOfFilterClause`.
  pub(super) fn is_end_of_catch_clause(&self) -> bool {
    matches!(
      self.kind(),
      K::CloseParenToken
        | K::OpenBraceToken
        | K::CloseBraceToken
        | K::CatchKeyword
        | K::FinallyKeyword
    )
  }

  /// Roslyn's `IsEndOfCatchBlock`.
  pub(super) fn is_end_of_catch_block(&self) -> bool {
    matches!(self.kind(), K::CloseBraceToken | K::CatchKeyword | K::FinallyKeyword)
  }

  fn parse_do_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let do_keyword = self.eat();
    let statement = self.parse_embedded_statement()?;
    let while_keyword = self.expect(K::WhileKeyword)?;
    let open = self.expect(K::OpenParenToken)?;
    let save = self.term;
    self.term |= term::IS_END_OF_DO_WHILE_EXPRESSION;
    let condition = self.parse_expression_core();
    self.term = save;
    let condition = condition?;
    let close = self.expect(K::CloseParenToken)?;
    let semicolon = self.expect(K::SemicolonToken)?;
    Ok(self.node(
      K::DoStatement,
      &[attributes, do_keyword, statement, while_keyword, open, condition, close, semicolon],
    ))
  }

  /// Roslyn's `IsEndOfDoWhileExpression`.
  pub(super) fn is_end_of_do_while_expression(&self) -> bool {
    matches!(self.kind(), K::CloseParenToken | K::SemicolonToken)
  }

  /// Roslyn's `ParseForOrForEachStatement`.
  fn parse_for_or_foreach_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let foreach = self.lookahead(|p| {
      p.skip();
      if p.kind() != K::OpenParenToken {
        return false;
      }
      p.skip();
      if p.scan_type(false) == ScanTypeFlags::NotType || p.kind() != K::IdentifierToken {
        return false;
      }
      p.skip();
      p.kind() == K::InKeyword
    });
    if foreach {
      return self.parse_foreach_statement(attributes, Elem::ABSENT);
    }
    self.parse_for_statement(attributes)
  }

  fn parse_for_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let save = self.term;
    self.term |= term::IS_END_OF_FOR_STATEMENT_ARGUMENT;
    let result = self.parse_for_statement_core(attributes);
    self.term = save;
    result
  }

  fn parse_for_statement_core(&mut self, attributes: Elem) -> PResult<Elem> {
    let for_keyword = self.expect(K::ForKeyword)?;
    let open = self.expect(K::OpenParenToken)?;
    let mut declaration = Elem::ABSENT;
    let mut initializers = Elem::ABSENT;
    let mut is_declaration = false;
    if self.ckind() == K::ScopedKeyword {
      if self.peek_kind(1) == K::RefKeyword {
        is_declaration = true;
      } else {
        is_declaration = self.lookahead(|p| {
          p.skip();
          p.scan_type(false) != ScanTypeFlags::NotType && p.kind() == K::IdentifierToken
        });
      }
    } else if self.kind() == K::RefKeyword {
      is_declaration = true;
    }
    if !is_declaration {
      is_declaration = !self.is_query_expression(true, false)
        && self
          .lookahead(|p| p.scan_type(false) != ScanTypeFlags::NotType && p.is_true_identifier());
    }
    if is_declaration {
      let scoped = self.parse_possible_scoped_keyword(false, false)?;
      declaration =
        self.parse_parenthesized_variable_declaration(variable::FOR_STATEMENT, scoped)?;
    } else if self.kind() != K::SemicolonToken {
      initializers = self.parse_for_expression_list()?;
    }
    let first = self.eat_comma_or_semicolon()?;
    let condition = if !matches!(self.kind(), K::SemicolonToken | K::CommaToken) {
      self.parse_expression_core()?
    } else {
      Elem::ABSENT
    };
    let second = self.eat_comma_or_semicolon()?;
    let incrementors = if self.kind() != K::CloseParenToken {
      self.parse_for_expression_list()?
    } else {
      Elem::ABSENT
    };
    if matches!(self.kind(), K::SemicolonToken | K::CommaToken) {
      self.error("')' expected")?;
      while matches!(self.kind(), K::SemicolonToken | K::CommaToken) {
        self.eat();
      }
    }
    let close = self.expect(K::CloseParenToken)?;
    let statement = self.parse_embedded_statement()?;
    Ok(self.node(
      K::ForStatement,
      &[
        attributes,
        for_keyword,
        open,
        declaration,
        initializers,
        first,
        condition,
        second,
        incrementors,
        close,
        statement,
      ],
    ))
  }

  fn eat_comma_or_semicolon(&mut self) -> PResult<Elem> {
    if self.kind() == K::CommaToken {
      self.error("';' expected")?;
      return Ok(self.eat_as(K::SemicolonToken));
    }
    self.expect(K::SemicolonToken)
  }

  /// The `parseForStatementExpressionList` of `ParseForStatement`.
  fn parse_for_expression_list(&mut self) -> PResult<Elem> {
    self.parse_comma_list(
      K::CloseParenToken,
      false,
      false,
      |p| p.is_possible_expression(),
      |p| p.parse_expression_core(),
    )
  }

  /// Roslyn's `IsEndOfForStatementArgument`.
  pub(super) fn is_end_of_for_statement_argument(&self) -> bool {
    matches!(self.kind(), K::SemicolonToken | K::CloseParenToken | K::OpenBraceToken)
  }

  /// Roslyn's `ParseForEachStatement`.
  fn parse_foreach_statement(&mut self, attributes: Elem, await_keyword: Elem) -> PResult<Elem> {
    let foreach = if self.kind() == K::ForKeyword {
      self.error("Syntax error, 'foreach' expected")?;
      self.eat_as(K::ForEachKeyword)
    } else {
      self.expect(K::ForEachKeyword)?
    };
    let open = self.expect(K::OpenParenToken)?;
    let variable = self.parse_expression_or_declaration(ParseTypeMode::Normal, true)?;
    let in_keyword = self.expect(K::InKeyword)?;
    if !self.is_valid_foreach_variable(variable) {
      self.error("Type and identifier are both required in a foreach statement")?;
    }
    let expression = self.parse_expression_core()?;
    let close = self.expect(K::CloseParenToken)?;
    let statement = self.parse_embedded_statement()?;
    if self.kind_of(variable) == K::DeclarationExpression {
      let designation = self.slot(variable, 1);
      if self.kind_of(designation) != K::ParenthesizedVariableDesignation {
        let ty = self.slot(variable, 0);
        let identifier = self.slot(designation, 0);
        if self.kind_of(designation) == K::DiscardDesignation {
          self.retype_token(identifier, K::IdentifierToken);
        }
        return Ok(self.node(
          K::ForEachStatement,
          &[
            attributes,
            await_keyword,
            foreach,
            open,
            ty,
            identifier,
            in_keyword,
            expression,
            close,
            statement,
          ],
        ));
      }
    }
    Ok(self.node(
      K::ForEachVariableStatement,
      &[
        attributes,
        await_keyword,
        foreach,
        open,
        variable,
        in_keyword,
        expression,
        close,
        statement,
      ],
    ))
  }

  /// Roslyn's `IsValidForeachVariable`.
  fn is_valid_foreach_variable(&self, variable: Elem) -> bool {
    match self.kind_of(variable) {
      K::DeclarationExpression | K::TupleExpression => true,
      K::IdentifierName => {
        let identifier = self.slot(variable, 0);
        identifier.as_token().is_some_and(|it| self.token_text(it) == "_")
      }
      _ => false,
    }
  }

  fn parse_goto_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let goto = self.eat();
    let (kind, case_or_default, argument) = match self.kind() {
      K::CaseKeyword => {
        let case = self.eat();
        (K::GotoCaseStatement, case, self.parse_expression_core()?)
      }
      K::DefaultKeyword => (K::GotoDefaultStatement, self.eat(), Elem::ABSENT),
      _ => (K::GotoStatement, Elem::ABSENT, self.parse_identifier_name()?),
    };
    let semicolon = self.expect(K::SemicolonToken)?;
    Ok(self.node(kind, &[attributes, goto, case_or_default, argument, semicolon]))
  }

  /// Roslyn's `ParseIfStatement`, with its chain of `else if`s.
  fn parse_if_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let mut stack: Vec<[Elem; 6]> = Vec::new();
    let mut alternative;
    loop {
      let if_keyword = self.expect(K::IfKeyword)?;
      let open = self.expect(K::OpenParenToken)?;
      let condition = self.parse_expression_core()?;
      let close = self.expect(K::CloseParenToken)?;
      let consequence = self.parse_embedded_statement()?;
      let else_keyword = if self.kind() == K::ElseKeyword { self.eat() } else { Elem::ABSENT };
      stack.push([if_keyword, open, condition, close, consequence, else_keyword]);
      if else_keyword.is_absent() {
        alternative = Elem::ABSENT;
        break;
      }
      if self.kind() != K::IfKeyword {
        alternative = self.parse_embedded_statement()?;
        break;
      }
    }
    let mut statement = Elem::ABSENT;
    while let Some([if_keyword, open, condition, close, consequence, else_keyword]) = stack.pop() {
      let else_clause = if alternative.is_absent() {
        Elem::ABSENT
      } else {
        self.node(K::ElseClause, &[else_keyword, alternative])
      };
      let attributes = if stack.is_empty() { attributes } else { Elem::ABSENT };
      statement = self.node(
        K::IfStatement,
        &[attributes, if_keyword, open, condition, close, consequence, else_clause],
      );
      alternative = statement;
    }
    Ok(statement)
  }

  fn parse_yield_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let yield_keyword = self.eat_as(K::YieldKeyword);
    let (kind, keyword, argument);
    if self.kind() == K::BreakKeyword {
      kind = K::YieldBreakStatement;
      keyword = self.eat();
      argument = Elem::ABSENT;
    } else {
      kind = K::YieldReturnStatement;
      keyword = self.expect(K::ReturnKeyword)?;
      if self.kind() == K::SemicolonToken {
        self.error("Expression expected after yield return")?;
        argument = Elem::ABSENT;
      } else {
        argument = self.parse_expression_core()?;
      }
    }
    let semicolon = self.expect(K::SemicolonToken)?;
    Ok(self.node(kind, &[attributes, yield_keyword, keyword, argument, semicolon]))
  }

  /// Roslyn's `ParseSwitchStatement`.
  fn parse_switch_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    if self.kind() == K::CaseKeyword {
      return self.missing(K::SwitchKeyword);
    }
    let switch = self.expect(K::SwitchKeyword)?;
    let expression = self.parse_expression_core()?;
    let (open, expression, close) = match self.kind_of(expression) {
      K::ParenthesizedExpression => {
        (self.slot(expression, 0), self.slot(expression, 1), self.slot(expression, 2))
      }
      K::TupleExpression => (Elem::ABSENT, expression, Elem::ABSENT),
      _ => {
        self.error("A switch expression or case label must be in parentheses")?;
        (Elem::ABSENT, expression, Elem::ABSENT)
      }
    };
    let open_brace = self.expect(K::OpenBraceToken)?;
    let mark = self.mark();
    while self.is_possible_switch_section() {
      let section = self.parse_switch_section()?;
      self.push(section);
    }
    let sections = self.list(mark);
    let close_brace = self.expect(K::CloseBraceToken)?;
    Ok(self.node(
      K::SwitchStatement,
      &[attributes, switch, open, expression, close, open_brace, sections, close_brace],
    ))
  }

  /// Roslyn's `IsPossibleSwitchSection`.
  pub(super) fn is_possible_switch_section(&self) -> bool {
    self.kind() == K::CaseKeyword
      || (self.kind() == K::DefaultKeyword && self.peek_kind(1) != K::OpenParenToken)
  }

  fn parse_switch_section(&mut self) -> PResult<Elem> {
    let mark = self.mark();
    loop {
      let label = if self.kind() == K::CaseKeyword {
        let case = self.eat();
        if self.kind() == K::ColonToken {
          self.error("Expected a constant value")?;
          let value = self.missing_identifier_name()?;
          let colon = self.eat();
          self.node(K::CaseSwitchLabel, &[case, value, colon])
        } else {
          let mut node = self.parse_expression_or_pattern_for_switch_statement()?;
          let is_pattern = |p: &Self, node: Elem| super::patterns::is_pattern_kind(p.kind_of(node));
          if self.ckind() == K::WhenKeyword && !is_pattern(self, node) {
            node = self.node(K::ConstantPattern, &[node]);
          }
          if self.kind_of(node) == K::DiscardPattern {
            self.error(
              "The discard pattern is not permitted as a case label in a switch statement",
            )?;
          }
          if is_pattern(self, node) {
            let when = self.parse_when_clause(Precedence::Expression)?;
            let colon = self.expect(K::ColonToken)?;
            self.node(K::CasePatternSwitchLabel, &[case, node, when, colon])
          } else {
            let colon = self.expect(K::ColonToken)?;
            self.node(K::CaseSwitchLabel, &[case, node, colon])
          }
        }
      } else {
        let default = self.expect(K::DefaultKeyword)?;
        let colon = self.expect(K::ColonToken)?;
        self.node(K::DefaultSwitchLabel, &[default, colon])
      };
      self.push(label);
      if !self.is_possible_switch_section() {
        break;
      }
    }
    let labels = self.list(mark);
    let statements = self.parse_statements(true)?;
    Ok(self.node(K::SwitchSection, &[labels, statements]))
  }

  pub(super) fn parse_unsafe_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let unsafe_keyword = self.expect(K::UnsafeKeyword)?;
    let block = self.parse_possibly_attributed_block()?;
    Ok(self.node(K::UnsafeStatement, &[attributes, unsafe_keyword, block]))
  }

  /// Roslyn's `ParseUsingStatement`.
  fn parse_using_statement(&mut self, attributes: Elem, await_keyword: Elem) -> PResult<Elem> {
    let using = self.expect(K::UsingKeyword)?;
    let open = self.expect(K::OpenParenToken)?;
    let point = self.reset_point();
    let parts = self.parse_using_expression(&point);
    let (declaration, expression) = parts?;
    self.release(point)?;
    let close = self.expect(K::CloseParenToken)?;
    let statement = self.parse_embedded_statement()?;
    Ok(self.node(
      K::UsingStatement,
      &[attributes, await_keyword, using, open, declaration, expression, close, statement],
    ))
  }

  /// Roslyn's `ParseUsingExpression`: the declaration or the expression.
  fn parse_using_expression(&mut self, point: &super::parser::Reset) -> PResult<(Elem, Elem)> {
    if self.is_await_expression() {
      return Ok((Elem::ABSENT, self.parse_expression_core()?));
    }
    let scan = if self.is_query_expression(true, false) {
      ScanTypeFlags::NotType
    } else {
      let scoped = self.parse_possible_scoped_keyword(false, false)?;
      if !scoped.is_absent() {
        return Ok((self.parse_parenthesized_variable_declaration(0, scoped)?, Elem::ABSENT));
      }
      self.scan_type(false)
    };
    if scan == ScanTypeFlags::NullableType {
      if self.kind() != K::IdentifierToken {
        self.reset(point);
        return Ok((Elem::ABSENT, self.parse_expression_core()?));
      }
      return match self.peek_kind(1) {
        K::CommaToken | K::CloseParenToken => {
          self.reset(point);
          Ok((self.parse_parenthesized_variable_declaration(0, Elem::ABSENT)?, Elem::ABSENT))
        }
        K::EqualsToken => {
          self.reset(point);
          let declaration = self.parse_parenthesized_variable_declaration(0, Elem::ABSENT)?;
          let ty = self.slot(declaration, 0);
          let element = self.slot(ty, 0);
          let variables = self.slot(declaration, 1);
          if self.kind() == K::ColonToken
            && self.kind_of(ty) == K::NullableType
            && matches!(
              self.kind_of(element),
              K::IdentifierName | K::GenericName | K::QualifiedName | K::AliasQualifiedName
            )
            && self.slot_count(variables) == 1
          {
            self.reset(point);
            return Ok((Elem::ABSENT, self.parse_expression_core()?));
          }
          Ok((declaration, Elem::ABSENT))
        }
        _ => {
          self.reset(point);
          Ok((Elem::ABSENT, self.parse_expression_core()?))
        }
      };
    }
    let declaration = (scan == ScanTypeFlags::MustBeType && self.kind() != K::DotToken)
      || (scan != ScanTypeFlags::NotType
        && self.kind() == K::IdentifierToken
        && (scan == ScanTypeFlags::NonGenericTypeOrExpression
          || self.peek_kind(1) == K::EqualsToken));
    self.reset(point);
    if declaration {
      return Ok((self.parse_parenthesized_variable_declaration(0, Elem::ABSENT)?, Elem::ABSENT));
    }
    Ok((Elem::ABSENT, self.parse_expression_core()?))
  }

  // ───────────────────────────── declarations ─────────────────────────────

  /// Roslyn's `ParseLocalDeclarationStatement`: a local declaration or function, or `ABSENT`.
  pub(super) fn parse_local_declaration_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let (mut await_keyword, mut using_keyword) = (Elem::ABSENT, Elem::ABSENT);
    let mut local_functions = false;
    if self.is_possible_await_using() {
      await_keyword = self.expect_contextual(K::AwaitKeyword)?;
      using_keyword = self.eat();
    } else if self.kind() == K::UsingKeyword {
      using_keyword = self.eat();
    } else {
      local_functions = true;
    }
    let modifiers = self.mark();
    self.parse_local_declaration_statement_modifiers(!using_keyword.is_absent())?;
    let scoped = self.parse_possible_scoped_keyword(false, false)?;
    if !scoped.is_absent() {
      self.push(scoped);
    }
    let variables_mark = self.mark();
    let (ty, local_function) = self.parse_local_declaration(
      local_functions,
      false,
      attributes,
      modifiers,
      Elem::ABSENT,
      0,
    )?;
    if !local_function.is_absent() {
      return Ok(local_function);
    }
    let variables = self.list(variables_mark);
    if local_functions
      && attributes.is_absent()
      && self.scratch.len() > modifiers
      && is_accessibility_modifier(self.kind_of(self.scratch[modifiers]))
    {
      self.scratch.truncate(modifiers);
      return Ok(Elem::ABSENT);
    }
    let mut ty = ty;
    if !scoped.is_absent() {
      self.scratch.pop();
      ty = self.node(K::ScopedType, &[scoped, ty]);
    }
    if using_keyword.is_absent()
      && self.scratch[modifiers..].iter().any(|it| {
        let kind = self.kind_of(*it);
        is_additional_local_function_modifier(kind)
      })
    {
      self.error("The modifier is not valid for this item")?;
    }
    let declaration = self.node(K::VariableDeclaration, &[ty, variables]);
    let semicolon = self.expect(K::SemicolonToken)?;
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::LocalDeclarationStatement,
      &[attributes, await_keyword, using_keyword, modifiers, declaration, semicolon],
    ))
  }

  /// Roslyn's `ParseParenthesizedVariableDeclaration`.
  pub(super) fn parse_parenthesized_variable_declaration(
    &mut self,
    flags: u8,
    scoped: Elem,
  ) -> PResult<Elem> {
    let mark = self.mark();
    let (ty, _) = self.parse_local_declaration(false, true, Elem::ABSENT, mark, scoped, flags)?;
    let variables = self.list(mark);
    Ok(self.node(K::VariableDeclaration, &[ty, variables]))
  }

  /// Roslyn's `ParseLocalDeclaration`: pushes the declarators, and returns the type, or a local function.
  fn parse_local_declaration(
    &mut self,
    local_functions: bool,
    stop_on_close_paren: bool,
    attributes: Elem,
    modifiers: usize,
    scoped: Elem,
    flags: u8,
  ) -> PResult<(Elem, Elem)> {
    let mut ty = if local_functions { self.parse_return_type()? } else { self.parse_type(0)? };
    if !scoped.is_absent() {
      ty = self.node(K::ScopedType, &[scoped, ty]);
    }
    let mut flags = flags | variable::LOCAL_OR_FIELD;
    if self.scratch[modifiers..].iter().any(|it| self.kind_of(*it) == K::ConstKeyword) {
      flags |= variable::CONST;
    }
    let save = self.term;
    self.term |= term::IS_END_OF_DECLARATION_CLAUSE;
    let local_function = self.parse_variable_declarators(
      ty,
      flags,
      local_functions,
      stop_on_close_paren,
      attributes,
      modifiers,
    );
    self.term = save;
    let local_function = local_function?;
    if local_functions && local_function.is_absent() && self.is_void_type(ty) {
      self.error("Keyword 'void' cannot be used in this context")?;
    }
    Ok((ty, local_function))
  }

  fn is_void_type(&self, ty: Elem) -> bool {
    self.kind_of(ty) == K::PredefinedType && self.kind_of(self.slot(ty, 0)) == K::VoidKeyword
  }

  /// Roslyn's `IsEndOfDeclarationClause`.
  pub(super) fn is_end_of_declaration_clause(&self) -> bool {
    matches!(self.kind(), K::SemicolonToken | K::ColonToken)
  }

  /// Roslyn's `ParseLocalDeclarationStatementModifiers`: pushes them to the scratch stack.
  fn parse_local_declaration_statement_modifiers(&mut self, using: bool) -> PResult<()> {
    loop {
      let kind = self.ckind();
      if !is_declaration_modifier(kind) && !is_additional_local_function_modifier(kind) {
        return Ok(());
      }
      let modifier = if matches!(kind, K::AsyncKeyword | K::SafeKeyword) {
        if !self.should_treat_as_local_modifier() {
          return Ok(());
        }
        self.eat_as(kind)
      } else {
        self.eat()
      };
      if using {
        self.error("A using declaration cannot have modifiers")?;
      } else if matches!(kind, K::ReadOnlyKeyword | K::VolatileKeyword) {
        self.error("The modifier is not valid for this item")?;
      }
      self.push(modifier);
    }
  }

  /// The `shouldTreatAsModifier` of `ParseLocalDeclarationStatementModifiers`.
  fn should_treat_as_local_modifier(&mut self) -> bool {
    self.lookahead(|p| {
      loop {
        p.skip();
        if is_declaration_modifier(p.kind()) || is_additional_local_function_modifier(p.kind()) {
          return true;
        }
        if p.lookahead(|p| {
          p.scan_type(false) != ScanTypeFlags::NotType && p.kind() == K::IdentifierToken
        }) {
          return true;
        }
        if !is_additional_local_function_modifier(p.ckind()) {
          return false;
        }
      }
    })
  }

  /// Roslyn's `TryParseLocalFunctionStatementBody`: `ABSENT` if it isn't one.
  pub(super) fn try_parse_local_function_statement_body(
    &mut self,
    attributes: Elem,
    modifiers: usize,
    ty: Elem,
    name: Elem,
  ) -> PResult<Elem> {
    let point = self.reset_point();
    let mut force = true;
    if self.kind_of(ty) == K::IdentifierName {
      let identifier = self.slot(ty, 0);
      force = identifier.as_token().is_none_or(|it| self.token_text(it) != "await");
    }
    let mut is_async = false;
    for at in modifiers..self.scratch.len() {
      match self.kind_of(self.scratch[at]) {
        K::AsyncKeyword => {
          force = true;
          is_async = true;
        }
        K::UnsafeKeyword | K::SafeKeyword => force = true,
        K::ReadOnlyKeyword | K::VolatileKeyword | K::StaticKeyword | K::ExternKeyword => {}
        _ => self.error("The modifier is not valid for this item")?,
      }
    }
    let in_async = self.in_async;
    self.in_async = is_async;
    let result = (|| {
      let type_parameters = self.parse_type_parameter_list()?;
      let before = self.checkpoint();
      let parameters = self.parse_parenthesized_parameter_list(false)?;
      if !force {
        let count = self.slot_count(self.slot(parameters, 1));
        force = count > 0 && !self.has_errors_since(&before);
      }
      let mut constraints = Elem::ABSENT;
      if self.ckind() == K::WhereKeyword {
        constraints = self.parse_type_parameter_constraint_clauses()?;
        force = true;
      }
      let (body, expression_body, semicolon) = self.parse_bodies(false)?;
      Ok((type_parameters, parameters, constraints, body, expression_body, semicolon))
    })();
    self.in_async = in_async;
    let (type_parameters, parameters, constraints, body, expression_body, semicolon) = result?;
    if !force && body.is_absent() && expression_body.is_absent() {
      self.restore(point);
      return Ok(Elem::ABSENT);
    }
    self.release(point)?;
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::LocalFunctionStatement,
      &[
        attributes,
        modifiers,
        ty,
        name,
        type_parameters,
        parameters,
        constraints,
        body,
        expression_body,
        semicolon,
      ],
    ))
  }

  /// Roslyn's `ParseExpressionStatement(attributes)`.
  pub(super) fn parse_expression_statement(&mut self, attributes: Elem) -> PResult<Elem> {
    let expression = self.parse_expression_core()?;
    self.finish_expression_statement(attributes, expression)
  }

  /// Roslyn's `ParseExpressionStatement(attributes, expression)`.
  fn finish_expression_statement(&mut self, attributes: Elem, expression: Elem) -> PResult<Elem> {
    let semicolon = self.expect(K::SemicolonToken)?;
    Ok(self.node(K::ExpressionStatement, &[attributes, expression, semicolon]))
  }
}
