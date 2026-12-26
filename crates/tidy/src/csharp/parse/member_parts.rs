//! The parts of members: Roslyn's constructors, methods, operators, properties, accessors, parameters, events,
//! fields and their declarators, delegates, enums, type parameters and member names.

use super::expressions::Precedence;
use super::lexer::Lexed;
use super::parser::{K, PResult, Parser, term};
use super::types::{ParseTypeMode, name_options};
use crate::csharp::syntax::Elem;

/// Roslyn's `VariableFlags`.
pub(super) mod variable {
  pub(in super::super) const FIXED: u8 = 1;
  pub(in super::super) const CONST: u8 = 2;
  pub(in super::super) const LOCAL_OR_FIELD: u8 = 4;
  pub(in super::super) const FOR_STATEMENT: u8 = 8;
}

/// What declares the accessors: Roslyn's `AccessorDeclaringKind`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Declaring {
  Property,
  Indexer,
  Event,
}

/// Roslyn's `NoTriviaBetween`, for two tokens of the text.
pub(super) fn no_trivia_between(first: &Lexed, second: &Lexed) -> bool {
  first.start + first.len == second.start
}

/// Roslyn's `SyntaxFacts.IsOverloadableBinaryOperator`.
fn is_overloadable_binary(kind: K) -> bool {
  matches!(
    kind,
    K::PlusToken
      | K::MinusToken
      | K::AsteriskToken
      | K::SlashToken
      | K::PercentToken
      | K::CaretToken
      | K::AmpersandToken
      | K::BarToken
      | K::EqualsEqualsToken
      | K::LessThanToken
      | K::LessThanEqualsToken
      | K::LessThanLessThanToken
      | K::GreaterThanToken
      | K::GreaterThanEqualsToken
      | K::GreaterThanGreaterThanToken
      | K::GreaterThanGreaterThanGreaterThanToken
      | K::ExclamationEqualsToken
  )
}

/// Roslyn's `SyntaxFacts.IsOverloadableUnaryOperator`.
fn is_overloadable_unary(kind: K) -> bool {
  matches!(
    kind,
    K::PlusToken
      | K::MinusToken
      | K::TildeToken
      | K::ExclamationToken
      | K::PlusPlusToken
      | K::MinusMinusToken
      | K::TrueKeyword
      | K::FalseKeyword
  )
}

/// Roslyn's `SyntaxFacts.IsOverloadableCompoundAssignmentOperator`.
fn is_overloadable_compound_assignment(kind: K) -> bool {
  matches!(
    kind,
    K::PlusEqualsToken
      | K::MinusEqualsToken
      | K::AsteriskEqualsToken
      | K::SlashEqualsToken
      | K::PercentEqualsToken
      | K::AmpersandEqualsToken
      | K::BarEqualsToken
      | K::CaretEqualsToken
      | K::LessThanLessThanEqualsToken
      | K::GreaterThanGreaterThanEqualsToken
      | K::GreaterThanGreaterThanGreaterThanEqualsToken
  )
}

/// Roslyn's `SyntaxFacts.IsAnyOverloadableOperator`.
pub(super) fn is_any_overloadable_operator(kind: K) -> bool {
  is_overloadable_binary(kind)
    || is_overloadable_unary(kind)
    || is_overloadable_compound_assignment(kind)
}

/// Roslyn's `SyntaxFacts.IsBinaryExpressionOperatorToken`.
pub(super) fn is_binary_operator_token(kind: K) -> bool {
  matches!(
    kind,
    K::QuestionQuestionToken
      | K::IsKeyword
      | K::AsKeyword
      | K::BarToken
      | K::CaretToken
      | K::AmpersandToken
      | K::EqualsEqualsToken
      | K::ExclamationEqualsToken
      | K::LessThanToken
      | K::LessThanEqualsToken
      | K::GreaterThanToken
      | K::GreaterThanEqualsToken
      | K::LessThanLessThanToken
      | K::GreaterThanGreaterThanToken
      | K::GreaterThanGreaterThanGreaterThanToken
      | K::PlusToken
      | K::MinusToken
      | K::AsteriskToken
      | K::SlashToken
      | K::PercentToken
      | K::AmpersandAmpersandToken
      | K::BarBarToken
  )
}

/// After an identifier on a new line, a declarator may instead continue an expression.
pub(super) fn continues_expression(kind: K) -> bool {
  matches!(kind, K::DotToken | K::OpenParenToken | K::MinusGreaterThanToken)
    || (kind != K::EqualsToken && is_binary_operator_token(kind))
}

impl Parser<'_> {
  // ───────────────────────────── constructors and methods ─────────────────────────────

  pub(super) fn parse_constructor_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
  ) -> PResult<Elem> {
    let name = self.parse_identifier_token()?;
    let save = self.term;
    self.term |= term::IS_END_OF_METHOD_SIGNATURE;
    let parameters = self.parse_parenthesized_parameter_list(false)?;
    let initializer = self.try_parse_constructor_initializer()?;
    let (body, expression_body, semicolon) = self.parse_bodies(true)?;
    self.term = save;
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::ConstructorDeclaration,
      &[attributes, modifiers, name, parameters, initializer, body, expression_body, semicolon],
    ))
  }

  fn try_parse_constructor_initializer(&mut self) -> PResult<Elem> {
    let parse = self.kind() == K::ColonToken
      || (self.kind() == K::EqualsGreaterThanToken
        && matches!(self.peek_kind(1), K::ThisKeyword | K::BaseKeyword)
        && self.peek_kind(2) == K::OpenParenToken);
    if !parse {
      return Ok(Elem::ABSENT);
    }
    self.parse_constructor_initializer()
  }

  fn parse_constructor_initializer(&mut self) -> PResult<Elem> {
    if self.kind() != K::ColonToken {
      self.error("':' expected")?;
    }
    let colon = self.eat_as(K::ColonToken);
    let keyword = if matches!(self.kind(), K::BaseKeyword | K::ThisKeyword) {
      self.eat()
    } else {
      self.missing(K::ThisKeyword)?
    };
    let arguments = if self.kind() == K::OpenParenToken {
      self.parse_parenthesized_argument_list()?
    } else {
      let open = self.missing(K::OpenParenToken)?;
      let close = self.missing(K::CloseParenToken)?;
      self.node(K::ArgumentList, &[open, Elem::ABSENT, close])
    };
    let kind = if self.kind_of(keyword) == K::BaseKeyword {
      K::BaseConstructorInitializer
    } else {
      K::ThisConstructorInitializer
    };
    Ok(self.node(kind, &[colon, keyword, arguments]))
  }

  pub(super) fn parse_destructor_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
  ) -> PResult<Elem> {
    let tilde = self.expect(K::TildeToken)?;
    let name = self.parse_identifier_token()?;
    let open = self.expect(K::OpenParenToken)?;
    let close = self.expect(K::CloseParenToken)?;
    let parameters = self.node(K::ParameterList, &[open, Elem::ABSENT, close]);
    let (body, expression_body, semicolon) = self.parse_bodies(true)?;
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::DestructorDeclaration,
      &[attributes, modifiers, tilde, name, parameters, body, expression_body, semicolon],
    ))
  }

  /// Roslyn's `ParseBlockAndExpressionBodiesWithSemicolon`: the block, the expression body and the semicolon.
  pub(super) fn parse_bodies(
    &mut self,
    semicolon_after_block: bool,
  ) -> PResult<(Elem, Elem, Elem)> {
    if self.kind() == K::SemicolonToken {
      return Ok((Elem::ABSENT, Elem::ABSENT, self.eat()));
    }
    let block = if self.kind() == K::OpenBraceToken {
      self.parse_method_or_accessor_body_block(Elem::ABSENT, false)?
    } else {
      Elem::ABSENT
    };
    let expression = if self.kind() == K::EqualsGreaterThanToken {
      self.parse_arrow_expression_clause()?
    } else {
      Elem::ABSENT
    };
    let semicolon = if !expression.is_absent() || block.is_absent() {
      self.expect(K::SemicolonToken)?
    } else if semicolon_after_block && self.kind() == K::SemicolonToken {
      self.error("Semicolon after method or accessor block is not valid")?;
      self.eat()
    } else {
      Elem::ABSENT
    };
    Ok((block, expression, semicolon))
  }

  /// Roslyn's `ParseMethodDeclaration`.
  pub(super) fn parse_method_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
    ty: Elem,
    explicit: Elem,
    name: Elem,
    type_parameters: Elem,
  ) -> PResult<Elem> {
    let save = self.term;
    self.term |= term::IS_END_OF_METHOD_SIGNATURE;
    let parameters = self.parse_parenthesized_parameter_list(false)?;
    let mut constraints = Elem::ABSENT;
    if self.ckind() == K::WhereKeyword {
      constraints = self.parse_type_parameter_constraint_clauses()?;
    } else if self.kind() == K::ColonToken {
      self.error("Unexpected token ':'")?;
      self.parse_constructor_initializer()?;
    }
    self.term = save;
    let in_async = self.in_async;
    self.in_async = self.scratch[modifiers..].iter().any(|it| self.kind_of(*it) == K::AsyncKeyword);
    let bodies = self.parse_bodies(true);
    self.in_async = in_async;
    let (body, expression_body, semicolon) = bodies?;
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::MethodDeclaration,
      &[
        attributes,
        modifiers,
        ty,
        explicit,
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

  /// Roslyn's `ParseReturnType`.
  pub(super) fn parse_return_type(&mut self) -> PResult<Elem> {
    let save = self.term;
    self.term |= term::IS_END_OF_RETURN_TYPE;
    let ty = self.parse_type_or_void();
    self.term = save;
    ty
  }

  /// Roslyn's `IsEndOfReturnType`.
  pub(super) fn is_end_of_return_type(&self) -> bool {
    matches!(self.kind(), K::OpenParenToken | K::OpenBraceToken | K::SemicolonToken)
  }

  // ───────────────────────────── operators ─────────────────────────────

  /// Roslyn's `TryParseConversionOperatorDeclaration`.
  pub(super) fn try_parse_conversion_operator_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
  ) -> PResult<Option<Elem>> {
    if !matches!(self.kind(), K::ImplicitKeyword | K::ExplicitKeyword) {
      let possible = self.lookahead(|p| {
        let mut explicit_name = false;
        let mut separator = K::None;
        if p.kind() == K::IdentifierToken {
          while p.kind() != K::OperatorKeyword {
            let before = p.pos();
            let point = p.checkpoint();
            p.scan_named_type_part();
            if p.is_dot_or_colon_colon() || (p.pos() > before && p.kind() != K::OpenParenToken) {
              explicit_name = true;
              if p.is_dot_or_colon_colon() {
                separator = p.kind();
                p.eat();
              } else {
                separator = K::None;
              }
            } else {
              p.rewind(&point);
              break;
            }
            if p.kind() == K::EndOfFileToken {
              break;
            }
          }
        }
        if p.kind() != K::OperatorKeyword || (explicit_name && separator != K::DotToken) {
          false
        } else if matches!(p.peek_kind(1), K::CheckedKeyword | K::UncheckedKeyword) {
          !is_any_overloadable_operator(p.peek_kind(2))
        } else {
          !is_any_overloadable_operator(p.peek_kind(1))
        }
      });
      if !possible {
        return Ok(None);
      }
    }
    let point = self.reset_point();
    let style = if matches!(self.kind(), K::ImplicitKeyword | K::ExplicitKeyword) {
      self.eat()
    } else {
      self.missing(K::ExplicitKeyword)?
    };
    let explicit = self.try_parse_explicit_interface_specifier()?;
    if !explicit.is_absent() && self.kind() != K::OperatorKeyword {
      self.error("Identifier expected")?;
    }
    let operator = self.expect(K::OperatorKeyword)?;
    let checked = self.try_eat_checked_or_handle_unchecked()?;
    let ty = self.parse_type(0)?;
    let parameters = self.parse_parenthesized_parameter_list(false)?;
    let (body, expression_body, semicolon) = self.parse_bodies(true)?;
    self.release(point)?;
    let modifiers = self.list(modifiers);
    Ok(Some(self.node(
      K::ConversionOperatorDeclaration,
      &[
        attributes,
        modifiers,
        style,
        explicit,
        operator,
        checked,
        ty,
        parameters,
        body,
        expression_body,
        semicolon,
      ],
    )))
  }

  /// The `tryParseExplicitInterfaceSpecifier` of `TryParseConversionOperatorDeclaration`.
  fn try_parse_explicit_interface_specifier(&mut self) -> PResult<Elem> {
    if self.kind() != K::IdentifierToken {
      return Ok(Elem::ABSENT);
    }
    let mut name = Elem::ABSENT;
    let mut separator = Elem::ABSENT;
    loop {
      let part = self.lookahead(|p| {
        if p.kind() == K::OperatorKeyword {
          return false;
        }
        let before = p.pos();
        p.scan_named_type_part();
        p.is_dot_or_colon_colon() || (p.pos() > before && p.kind() != K::OpenParenToken)
      });
      if !part {
        if self.kind_of(separator) == K::ColonColonToken {
          self.error("Alias qualifier is not valid in an expression")?;
        }
        break;
      }
      let before = self.pos();
      self.accumulate_explicit_interface_name(&mut name, &mut separator)?;
      if self.pos() == before {
        break;
      }
    }
    if name.is_absent() {
      return Ok(Elem::ABSENT);
    }
    if self.kind_of(separator) != K::DotToken {
      self.error("'.' expected")?;
    }
    Ok(self.node(K::ExplicitInterfaceSpecifier, &[name, separator]))
  }

  /// Roslyn's `TryEatCheckedOrHandleUnchecked`.
  fn try_eat_checked_or_handle_unchecked(&mut self) -> PResult<Elem> {
    if self.kind() == K::UncheckedKeyword {
      self.error("'unchecked' is not valid here")?;
      self.eat();
      return Ok(Elem::ABSENT);
    }
    Ok(self.try_eat(K::CheckedKeyword))
  }

  /// Roslyn's `ParseOperatorDeclaration`.
  pub(super) fn parse_operator_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
    ty: Elem,
    explicit: Elem,
  ) -> PResult<Elem> {
    if matches!(self.kind(), K::ExplicitKeyword | K::ImplicitKeyword)
      && self.peek_kind(1) == K::OperatorKeyword
    {
      self.error("User-defined operator cannot have a return type")?;
      if let Some(conversion) =
        self.try_parse_conversion_operator_declaration(attributes, modifiers)?
      {
        return Ok(conversion);
      }
    }
    let operator = self.expect(K::OperatorKeyword)?;
    let checked = self.try_eat_checked_or_handle_unchecked()?;
    let op_kind;
    let op = if is_any_overloadable_operator(self.kind()) {
      op_kind = self.merged_operator_kind();
      self.eat_merged(op_kind)
    } else if matches!(self.kind(), K::ImplicitKeyword | K::ExplicitKeyword) {
      self.error("User-defined operator cannot have a return type")?;
      op_kind = K::PlusToken;
      self.eat_as(K::PlusToken)
    } else if self.is_at_dot_dot() {
      op_kind = K::DotDotToken;
      self.eat_dot_dot()?
    } else {
      op_kind = self.kind();
      self.eat()
    };
    let parameters = self.parse_parenthesized_parameter_list(false)?;
    let count = self.slot_count(self.slot(parameters, 1)).div_ceil(2);
    let valid = match count {
      1 => is_overloadable_unary(op_kind) || is_overloadable_compound_assignment(op_kind),
      2 => is_overloadable_binary(op_kind),
      0 => matches!(op_kind, K::PlusPlusToken | K::MinusMinusToken),
      _ => false,
    };
    if !valid {
      self.error("Overloadable operator expected")?;
    }
    let (body, expression_body, semicolon) = self.parse_bodies(true)?;
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::OperatorDeclaration,
      &[
        attributes,
        modifiers,
        ty,
        explicit,
        operator,
        checked,
        op,
        parameters,
        body,
        expression_body,
        semicolon,
      ],
    ))
  }

  /// The kind of the operator at the current token, with `>>`, `>>>`, `>>=` and `>>>=` from the `>` and `>=` they're
  /// lexed as.
  pub(super) fn merged_operator_kind(&self) -> K {
    let first = *self.cur();
    if first.kind != K::GreaterThanToken {
      return first.kind;
    }
    let second = *self.peek(1);
    if !no_trivia_between(&first, &second) {
      return K::GreaterThanToken;
    }
    match second.kind {
      K::GreaterThanToken => {
        let third = *self.peek(2);
        if no_trivia_between(&second, &third) {
          match third.kind {
            K::GreaterThanToken => return K::GreaterThanGreaterThanGreaterThanToken,
            K::GreaterThanEqualsToken => return K::GreaterThanGreaterThanGreaterThanEqualsToken,
            _ => {}
          }
        }
        K::GreaterThanGreaterThanToken
      }
      K::GreaterThanEqualsToken => K::GreaterThanGreaterThanEqualsToken,
      _ => K::GreaterThanToken,
    }
  }

  /// Eats the tokens of `kind`, which `merged_operator_kind` told, as one token.
  pub(super) fn eat_merged(&mut self, kind: K) -> Elem {
    let count = match kind {
      K::GreaterThanGreaterThanToken | K::GreaterThanGreaterThanEqualsToken => 2,
      K::GreaterThanGreaterThanGreaterThanToken
      | K::GreaterThanGreaterThanGreaterThanEqualsToken => 3,
      _ => 1,
    };
    if count == 1 {
      return self.eat_as(kind);
    }
    let first = *self.cur();
    let last = *self.peek(count - 1);
    for _ in 0..count {
      self.seek(self.pos() + 1);
    }
    let token = Lexed {
      follows_type: false,
      kind,
      contextual: kind,
      start: first.start,
      len: last.start + last.len - first.start,
      leading: first.leading,
      leading_count: first.leading_count,
      end: last.end,
      flags: (first.flags & crate::csharp::syntax::token_flags::LEADING_NON_WS)
        | (last.flags & crate::csharp::syntax::token_flags::TRAILING_COMMENT),
    };
    self.add_token(token, kind)
  }

  // ───────────────────────────── properties, indexers and accessors ─────────────────────────────

  pub(super) fn parse_indexer_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
    ty: Elem,
    explicit: Elem,
    this: Elem,
    type_parameters: Elem,
  ) -> PResult<Elem> {
    if !type_parameters.is_absent() {
      self.error("An indexer cannot have type parameters")?;
    }
    let parameters = self.parse_bracketed_parameter_list()?;
    let (mut accessors, mut expression_body, mut semicolon) =
      (Elem::ABSENT, Elem::ABSENT, Elem::ABSENT);
    if self.kind() == K::EqualsGreaterThanToken {
      expression_body = self.parse_arrow_expression_clause()?;
      semicolon = self.expect(K::SemicolonToken)?;
    } else {
      accessors = self.parse_accessor_list(Declaring::Indexer)?;
      if self.kind() == K::SemicolonToken {
        self.error("Unexpected ';'")?;
        semicolon = self.eat();
      }
    }
    if self.kind() == K::EqualsGreaterThanToken && semicolon.is_absent() {
      expression_body = self.parse_arrow_expression_clause()?;
      semicolon = self.expect(K::SemicolonToken)?;
    }
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::IndexerDeclaration,
      &[
        attributes,
        modifiers,
        ty,
        explicit,
        this,
        parameters,
        accessors,
        expression_body,
        semicolon,
      ],
    ))
  }

  pub(super) fn parse_property_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
    ty: Elem,
    explicit: Elem,
    name: Elem,
    type_parameters: Elem,
  ) -> PResult<Elem> {
    if !type_parameters.is_absent() {
      self.error("A property cannot have type parameters")?;
    }
    if self.kind() == K::SemicolonToken {
      self.error("Unexpected ';'")?;
      self.eat();
    }
    let accessors = if self.kind() == K::OpenBraceToken {
      self.parse_accessor_list(Declaring::Property)?
    } else {
      Elem::ABSENT
    };
    let (mut expression_body, mut initializer) = (Elem::ABSENT, Elem::ABSENT);
    if self.kind() == K::EqualsGreaterThanToken {
      let save = self.in_field_keyword;
      self.in_field_keyword = true;
      let body = self.parse_arrow_expression_clause();
      self.in_field_keyword = save;
      expression_body = body?;
    } else if self.kind() == K::EqualsToken {
      let equals = self.eat();
      let value = self.parse_variable_initializer()?;
      initializer = self.node(K::EqualsValueClause, &[equals, value]);
    }
    let semicolon = if !expression_body.is_absent() || !initializer.is_absent() {
      self.expect(K::SemicolonToken)?
    } else if self.kind() == K::SemicolonToken {
      self.error("Unexpected ';'")?;
      self.eat()
    } else {
      Elem::ABSENT
    };
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::PropertyDeclaration,
      &[
        attributes,
        modifiers,
        ty,
        explicit,
        name,
        accessors,
        expression_body,
        initializer,
        semicolon,
      ],
    ))
  }

  /// Roslyn's `ParseAccessorList`.
  pub(super) fn parse_accessor_list(&mut self, declaring: Declaring) -> PResult<Elem> {
    let open = self.expect(K::OpenBraceToken)?;
    let mark = self.mark();
    while self.kind() != K::CloseBraceToken {
      if self.is_possible_accessor() {
        let accessor = self.parse_accessor_declaration(declaring)?;
        self.push(accessor);
      } else {
        if !self.is_terminator() {
          self.error("A get or set accessor expected")?;
        }
        break;
      }
    }
    let accessors = self.list(mark);
    let close = self.expect(K::CloseBraceToken)?;
    Ok(self.node(K::AccessorList, &[open, accessors, close]))
  }

  /// Roslyn's `ParseArrowExpressionClause`.
  pub(super) fn parse_arrow_expression_clause(&mut self) -> PResult<Elem> {
    let arrow = self.expect(K::EqualsGreaterThanToken)?;
    let expression = self.parse_possible_ref_expression()?;
    Ok(self.node(K::ArrowExpressionClause, &[arrow, expression]))
  }

  /// Roslyn's `ParsePossibleRefExpression`.
  pub(super) fn parse_possible_ref_expression(&mut self) -> PResult<Elem> {
    let ref_keyword = if self.kind() == K::RefKeyword
      && !self.is_possible_lambda_expression(Precedence::Expression)
    {
      self.eat()
    } else {
      Elem::ABSENT
    };
    let expression = self.parse_expression_core()?;
    if ref_keyword.is_absent() {
      return Ok(expression);
    }
    Ok(self.node(K::RefExpression, &[ref_keyword, expression]))
  }

  /// Roslyn's `IsPossibleAccessor`.
  fn is_possible_accessor(&mut self) -> bool {
    if self.is_possible_attribute_declaration() {
      return true;
    }
    self.lookahead(|p| {
      let mark = p.mark();
      p.parse_accessor_modifiers();
      let modifiers = p.scratch.len() > mark;
      p.scratch.truncate(mark);
      if accessor_kind(p.ckind()) != K::UnknownAccessorDeclaration {
        return true;
      }
      if is_accessor_body_start(p.kind()) {
        return true;
      }
      if modifiers {
        matches!(p.kind(), K::CloseBraceToken | K::EndOfFileToken)
          || (p.kind() == K::IdentifierToken && is_accessor_body_start(p.peek_kind(1)))
      } else {
        p.kind() == K::IdentifierToken
      }
    })
  }

  /// Roslyn's `ParseAccessorDeclaration`.
  fn parse_accessor_declaration(&mut self, declaring: Declaring) -> PResult<Elem> {
    let save = self.in_field_keyword;
    self.in_field_keyword = declaring == Declaring::Property;
    let result = self.parse_accessor_declaration_core(declaring);
    self.in_field_keyword = save;
    result
  }

  fn parse_accessor_declaration_core(&mut self, declaring: Declaring) -> PResult<Elem> {
    let attributes = self.parse_attribute_declarations(false)?;
    let modifiers = self.mark();
    self.parse_accessor_modifiers();
    let kind = if self.kind() == K::IdentifierToken {
      accessor_kind(self.ckind())
    } else {
      K::UnknownAccessorDeclaration
    };
    let keyword = if kind == K::UnknownAccessorDeclaration {
      self.error(if declaring == Declaring::Event {
        "An add or remove accessor expected"
      } else {
        "A get or set accessor expected"
      })?;
      if self.kind() == K::IdentifierToken {
        self.eat()
      } else {
        self.missing(K::IdentifierToken)?
      }
    } else {
      self.eat_keyword()
    };
    let (mut body, mut expression_body, mut semicolon) = (Elem::ABSENT, Elem::ABSENT, Elem::ABSENT);
    match self.kind() {
      K::OpenBraceToken | K::EqualsGreaterThanToken => {
        (body, expression_body, semicolon) = self.parse_bodies(true)?;
      }
      K::SemicolonToken => semicolon = self.eat(),
      _ => {
        if kind != K::UnknownAccessorDeclaration {
          semicolon = self.missing(K::SemicolonToken)?;
        }
      }
    }
    let modifiers = self.list(modifiers);
    Ok(self.node(kind, &[attributes, modifiers, keyword, body, expression_body, semicolon]))
  }

  // ───────────────────────────── parameters ─────────────────────────────

  /// Roslyn's `ParseParenthesizedParameterList`.
  pub(super) fn parse_parenthesized_parameter_list(
    &mut self,
    extension_or_union: bool,
  ) -> PResult<Elem> {
    let (open, parameters, close) =
      self.parse_parameter_list(K::OpenParenToken, K::CloseParenToken, extension_or_union)?;
    Ok(self.node(K::ParameterList, &[open, parameters, close]))
  }

  /// Roslyn's `ParseBracketedParameterList`.
  pub(super) fn parse_bracketed_parameter_list(&mut self) -> PResult<Elem> {
    let (open, parameters, close) =
      self.parse_parameter_list(K::OpenBracketToken, K::CloseBracketToken, false)?;
    Ok(self.node(K::BracketedParameterList, &[open, parameters, close]))
  }

  fn parse_parameter_list(
    &mut self,
    open: K,
    close: K,
    extension_or_union: bool,
  ) -> PResult<(Elem, Elem, Elem)> {
    let open = self.expect(open)?;
    let save = self.term;
    self.term |= term::IS_END_OF_PARAMETER_LIST;
    let parameters = self.parse_comma_list(
      close,
      false,
      extension_or_union,
      |p| p.is_possible_parameter(),
      |p| p.parse_parameter(extension_or_union),
    );
    self.term = save;
    let parameters = parameters?;
    let close = self.expect(close)?;
    Ok((open, parameters, close))
  }

  /// Roslyn's `IsEndOfParameterList`.
  pub(super) fn is_end_of_parameter_list(&self) -> bool {
    matches!(self.kind(), K::CloseParenToken | K::CloseBracketToken | K::SemicolonToken)
  }

  /// Roslyn's `IsPossibleParameter`.
  pub(super) fn is_possible_parameter(&mut self) -> bool {
    match self.kind() {
      K::OpenBracketToken | K::ArgListKeyword | K::OpenParenToken => true,
      K::DelegateKeyword if self.is_function_pointer_start() => true,
      K::IdentifierToken => self.is_true_identifier(),
      kind => {
        is_parameter_modifier_excluding_scoped(kind)
          || self.is_definite_scoped_modifier(false, false)
          || super::members::is_predefined_type(kind)
      }
    }
  }

  /// Roslyn's `ParseParameter`.
  fn parse_parameter(&mut self, identifier_optional: bool) -> PResult<Elem> {
    let attributes = self.parse_attribute_declarations(false)?;
    let mark = self.mark();
    self.parse_parameter_modifiers(false, false)?;
    if self.kind() == K::ArgListKeyword {
      let modifiers = self.list(mark);
      let arglist = self.eat();
      return Ok(
        self.node(K::Parameter, &[attributes, modifiers, Elem::ABSENT, arglist, Elem::ABSENT]),
      );
    }
    let ty = self.parse_type_mode(ParseTypeMode::Parameter, 0)?;
    let identifier =
      if self.kind() == K::IdentifierToken && self.is_current_token_where_of_constraint_clause() {
        if identifier_optional { Elem::ABSENT } else { self.missing(K::IdentifierToken)? }
      } else if identifier_optional && self.kind() != K::IdentifierToken {
        Elem::ABSENT
      } else {
        self.parse_identifier_token()?
      };
    if !identifier.is_absent()
      && self.kind() == K::OpenBracketToken
      && self.peek_kind(1) == K::CloseBracketToken
    {
      self.error("Bad array declarator")?;
      self.eat();
      self.eat();
    }
    let default = if self.kind() == K::EqualsToken {
      let equals = self.eat();
      let value = self.parse_expression_core()?;
      self.node(K::EqualsValueClause, &[equals, value])
    } else {
      Elem::ABSENT
    };
    let modifiers = self.list(mark);
    Ok(self.node(K::Parameter, &[attributes, modifiers, ty, identifier, default]))
  }

  /// Roslyn's `ParseParameterModifiers`: pushes them to the scratch stack.
  pub(super) fn parse_parameter_modifiers(
    &mut self,
    function_pointer: bool,
    lambda: bool,
  ) -> PResult<()> {
    let mut seen_scoped = false;
    loop {
      if is_parameter_modifier_excluding_scoped(self.kind()) {
        let token = self.eat();
        self.push(token);
        continue;
      }
      if self.is_definite_scoped_modifier(function_pointer, lambda)
        && (!seen_scoped
          || !matches!(self.peek_kind(1), K::CloseParenToken | K::CommaToken | K::EqualsToken))
      {
        seen_scoped = true;
        let token = self.expect_contextual(K::ScopedKeyword)?;
        self.push(token);
        continue;
      }
      return Ok(());
    }
  }

  // ───────────────────────────── events and fields ─────────────────────────────

  pub(super) fn parse_fixed_size_buffer_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
  ) -> PResult<Elem> {
    let fixed = self.eat();
    self.push(fixed);
    let ty = self.parse_type(0)?;
    let variables = self.parse_field_declarators(ty, variable::FIXED)?;
    let declaration = self.node(K::VariableDeclaration, &[ty, variables]);
    let semicolon = self.expect(K::SemicolonToken)?;
    let modifiers = self.list(modifiers);
    Ok(self.node(K::FieldDeclaration, &[attributes, modifiers, declaration, semicolon]))
  }

  pub(super) fn parse_event_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
    parent: K,
  ) -> PResult<Elem> {
    let event = self.eat();
    let ty = self.parse_type(0)?;
    if self.is_field_declaration(true, parent == K::CompilationUnit) {
      let variables = self.parse_field_declarators(ty, 0)?;
      if self.kind() == K::DotToken {
        self.error(
          "An explicit interface implementation of an event must use event accessor syntax",
        )?;
      }
      let declaration = self.node(K::VariableDeclaration, &[ty, variables]);
      let semicolon = self.expect(K::SemicolonToken)?;
      let modifiers = self.list(modifiers);
      return Ok(
        self
          .node(K::EventFieldDeclaration, &[attributes, modifiers, event, declaration, semicolon]),
      );
    }
    let (explicit, name, type_parameters) = self.parse_member_name(true)?;
    if !explicit.is_absent() && !matches!(self.kind(), K::OpenBraceToken | K::SemicolonToken) {
      self
        .error("An explicit interface implementation of an event must use event accessor syntax")?;
    }
    let name = if name.is_absent() || self.kind_of(name) != K::IdentifierToken {
      self.error("Identifier expected")?;
      if name.is_absent() { self.missing(K::IdentifierToken)? } else { name }
    } else {
      name
    };
    if !type_parameters.is_absent() {
      self.error("An event cannot have type parameters")?;
    }
    let (accessors, semicolon) = if !explicit.is_absent() && self.kind() == K::SemicolonToken {
      (Elem::ABSENT, self.eat())
    } else {
      (self.parse_accessor_list(Declaring::Event)?, Elem::ABSENT)
    };
    if self.kind() == K::SemicolonToken {
      self.error("Unexpected ';'")?;
      self.eat();
    }
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::EventDeclaration,
      &[attributes, modifiers, event, ty, explicit, name, accessors, semicolon],
    ))
  }

  pub(super) fn parse_normal_field_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
    ty: Elem,
  ) -> PResult<Elem> {
    let variables = self.parse_field_declarators(ty, variable::LOCAL_OR_FIELD)?;
    let mut ty = ty;
    if self.scratch.len() > modifiers
      && let Some(&last) = self.scratch.last()
      && self.kind_of(last) == K::ScopedKeyword
    {
      self.scratch.pop();
      ty = self.node(K::ScopedType, &[last, ty]);
    }
    let declaration = self.node(K::VariableDeclaration, &[ty, variables]);
    let semicolon = self.expect(K::SemicolonToken)?;
    let modifiers = self.list(modifiers);
    Ok(self.node(K::FieldDeclaration, &[attributes, modifiers, declaration, semicolon]))
  }

  pub(super) fn parse_constant_field_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
  ) -> PResult<Elem> {
    let keyword = self.expect(K::ConstKeyword)?;
    self.push(keyword);
    let ty = self.parse_type(0)?;
    let variables = self.parse_field_declarators(ty, variable::CONST)?;
    let declaration = self.node(K::VariableDeclaration, &[ty, variables]);
    let semicolon = self.expect(K::SemicolonToken)?;
    let modifiers = self.list(modifiers);
    Ok(self.node(K::FieldDeclaration, &[attributes, modifiers, declaration, semicolon]))
  }

  /// Roslyn's `ParseFieldDeclarationVariableDeclarators`.
  fn parse_field_declarators(&mut self, ty: Elem, flags: u8) -> PResult<Elem> {
    let save = self.term;
    self.term |= term::IS_END_OF_FIELD_DECLARATION;
    let mark = self.mark();
    let result = self.parse_variable_declarators(ty, flags, false, false, Elem::ABSENT, 0);
    self.term = save;
    let local_function = result?;
    debug_assert!(local_function.is_absent());
    Ok(self.list(mark))
  }

  /// Roslyn's `ParseVariableDeclarators`: pushes the declarators and their commas to the scratch stack, or returns a
  /// local function, if `local_functions` and the first declarator is one.
  pub(super) fn parse_variable_declarators(
    &mut self,
    ty: Elem,
    flags: u8,
    local_functions: bool,
    stop_on_close_paren: bool,
    attributes: Elem,
    modifiers: usize,
  ) -> PResult<Elem> {
    // Every declarator checks the break after the same type.
    self.mark_declarator();
    let (first, local_function) = self.parse_variable_declarator(
      ty,
      flags,
      true,
      local_functions,
      attributes,
      modifiers,
      false,
    )?;
    if !local_function.is_absent() {
      return Ok(local_function);
    }
    self.push(first);
    while self.kind() != K::SemicolonToken {
      if stop_on_close_paren && self.kind() == K::CloseParenToken {
        break;
      }
      if self.kind() != K::CommaToken {
        break;
      }
      if flags & variable::FOR_STATEMENT != 0 && self.peek_kind(1) != K::SemicolonToken {
        let next = *self.peek(1);
        let legal = self.is_true_identifier_token(&next)
          && matches!(self.peek_kind(2), K::CommaToken | K::EqualsToken | K::SemicolonToken);
        if !legal {
          break;
        }
      }
      let comma = self.eat();
      self.push(comma);
      let (declarator, _) =
        self.parse_variable_declarator(ty, flags, false, false, attributes, modifiers, false)?;
      self.push(declarator);
    }
    Ok(Elem::ABSENT)
  }

  /// Roslyn's `ParseVariableDeclarator`: the declarator, or a local function.
  #[allow(clippy::too_many_arguments)]
  pub(super) fn parse_variable_declarator(
    &mut self,
    ty: Elem,
    flags: u8,
    first: bool,
    local_functions: bool,
    attributes: Elem,
    modifiers: usize,
    expression_context: bool,
  ) -> PResult<(Elem, Elem)> {
    if !expression_context && self.kind() == K::IdentifierToken && self.after_newline(ty) {
      let bad = self.lookahead(|p| {
        p.eat();
        let kind = p.kind();
        if continues_expression(kind) {
          let local = matches!(kind, K::OpenParenToken | K::LessThanToken);
          return !local || !p.is_local_function_after_identifier();
        }
        false
      });
      if bad {
        self.error("Identifier expected")?;
      }
    }
    let name = self.parse_identifier_token()?;
    let fixed = flags & variable::FIXED != 0;
    let constant = flags & variable::CONST != 0;
    let local_or_field = flags & variable::LOCAL_OR_FIELD != 0;
    if !first && self.is_true_identifier() {
      self
        .error("Cannot use more than one type in a for, using, fixed, or declaration statement")?;
    }
    let (mut arguments, mut initializer) = (Elem::ABSENT, Elem::ABSENT);
    match self.kind() {
      K::EqualsToken if !fixed => {
        initializer = self.parse_declarator_initializer(local_or_field && !constant)?;
      }
      K::LessThanToken | K::OpenParenToken if local_functions && first => {
        let local_function =
          self.try_parse_local_function_statement_body(attributes, modifiers, ty, name)?;
        if !local_function.is_absent() {
          return Ok((Elem::ABSENT, local_function));
        }
        self.error("Bad array declarator")?;
      }
      K::OpenParenToken => {
        self.error("Bad array declarator")?;
        let save = self.term;
        self.term |= term::IS_POSSIBLE_END_OF_VARIABLE_DECLARATION;
        self.parse_bracketed_argument_list()?;
        self.term = save;
      }
      K::OpenBracketToken => {
        arguments = self.parse_fixed_dimensions(fixed)?;
        if !fixed && self.kind() == K::EqualsToken {
          initializer = self.parse_declarator_initializer(local_or_field && !constant)?;
        }
      }
      _ => {
        if self.looks_like_variable_initializer(name) {
          self.error("= expected")?;
        }
        if constant {
          self.error("A const field requires a value to be provided")?;
        } else if fixed {
          self.error(
            "A fixed size buffer field must have the array size specifier after the field name",
          )?;
        }
      }
    }
    Ok((self.node(K::VariableDeclarator, &[name, arguments, initializer]), Elem::ABSENT))
  }

  /// Whether the last token of `elem` ends its line.
  pub(super) fn after_newline(&self, elem: Elem) -> bool {
    let Some(token) = self.last_token(elem) else { return false };
    let data = self.tree.tokens[token as usize];
    (data.trailing(&self.tree.trivia)..data.end)
      .any(|at| self.tree.trivia[at as usize].kind == K::EndOfLineTrivia)
  }

  /// `= value` of a declarator, with `ref` for a local or field that isn't a constant.
  fn parse_declarator_initializer(&mut self, allow_ref: bool) -> PResult<Elem> {
    let equals = self.eat();
    let ref_keyword = if allow_ref
      && self.kind() == K::RefKeyword
      && !self.is_possible_lambda_expression(Precedence::Expression)
    {
      self.eat()
    } else {
      Elem::ABSENT
    };
    let mut value = self.parse_variable_initializer()?;
    if !ref_keyword.is_absent() {
      value = self.node(K::RefExpression, &[ref_keyword, value]);
    }
    Ok(self.node(K::EqualsValueClause, &[equals, value]))
  }

  /// The `[...]` after the name of a fixed size buffer, as a bracketed argument list: errors elsewhere.
  fn parse_fixed_dimensions(&mut self, fixed: bool) -> PResult<Elem> {
    let save = self.term;
    self.term |= term::IS_POSSIBLE_END_OF_VARIABLE_DECLARATION;
    let specifier = self.parse_array_rank_specifier();
    self.term = save;
    let (specifier, saw_size) = specifier?;
    if !fixed || !saw_size {
      self.error("Array size cannot be specified in a variable declaration")?;
    }
    let open = self.slot(specifier, 0);
    let sizes = self.slot(specifier, 1);
    let close = self.slot(specifier, 2);
    let mark = self.mark();
    for index in 0..self.slot_count(sizes) {
      let item = self.slot(sizes, index);
      if item.as_token().is_some() {
        self.push(item);
      } else {
        if self.kind_of(item) == K::OmittedArraySizeExpression {
          self.error("Array size cannot be specified in a variable declaration")?;
        }
        let argument = self.node(K::Argument, &[Elem::ABSENT, Elem::ABSENT, item]);
        self.push(argument);
      }
    }
    let arguments = self.list(mark);
    Ok(self.node(K::BracketedArgumentList, &[open, arguments, close]))
  }

  /// Roslyn's `looksLikeVariableInitializer` of `ParseVariableDeclarator`.
  fn looks_like_variable_initializer(&mut self, name: Elem) -> bool {
    let _ = name;
    if self.kind() == K::EqualsToken {
      return false;
    }
    if self.kind() == K::IdentifierToken
      && matches!(
        self.peek_kind(1),
        K::IdentifierToken
          | K::CommaToken
          | K::EqualsToken
          | K::SemicolonToken
          | K::CloseParenToken
          | K::EndOfFileToken
      )
    {
      return false;
    }
    if !self.can_start_expression() {
      return false;
    }
    self.lookahead(|p| {
      let point = p.checkpoint();
      match p.parse_expression_core() {
        Ok(expression) => {
          !crate::csharp::syntax::nodes::is_type(p.kind_of(expression))
            && !p.has_errors_since(&point)
        }
        Err(_) => false,
      }
    })
  }

  /// Roslyn's `IsLocalFunctionAfterIdentifier`.
  pub(super) fn is_local_function_after_identifier(&mut self) -> bool {
    self.lookahead(|p| {
      if p.parse_type_parameter_list().is_err() {
        return false;
      }
      if p.kind() != K::OpenParenToken {
        return false;
      }
      if p.parse_parenthesized_parameter_list(false).is_err() {
        return false;
      }
      matches!(p.kind(), K::OpenBraceToken | K::EqualsGreaterThanToken)
        || p.ckind() == K::WhereKeyword
    })
  }

  /// Roslyn's `IsPossibleEndOfVariableDeclaration`.
  pub(super) fn is_possible_end_of_variable_declaration(&self) -> bool {
    matches!(self.kind(), K::CommaToken | K::SemicolonToken)
  }

  /// Roslyn's `ParseVariableInitializer`.
  pub(super) fn parse_variable_initializer(&mut self) -> PResult<Elem> {
    if self.kind() == K::OpenBraceToken {
      self.parse_array_initializer()
    } else {
      self.parse_expression_core()
    }
  }

  // ───────────────────────────── delegates and enums ─────────────────────────────

  pub(super) fn parse_delegate_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
  ) -> PResult<Elem> {
    let delegate = self.expect(K::DelegateKeyword)?;
    let ty = self.parse_return_type()?;
    let save = self.term;
    self.term |= term::IS_END_OF_METHOD_SIGNATURE;
    let name = self.parse_identifier_token()?;
    let type_parameters = self.parse_type_parameter_list()?;
    let parameters = self.parse_parenthesized_parameter_list(false)?;
    let constraints = if self.ckind() == K::WhereKeyword {
      self.parse_type_parameter_constraint_clauses()?
    } else {
      Elem::ABSENT
    };
    self.term = save;
    let semicolon = self.expect(K::SemicolonToken)?;
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::DelegateDeclaration,
      &[
        attributes,
        modifiers,
        delegate,
        ty,
        name,
        type_parameters,
        parameters,
        constraints,
        semicolon,
      ],
    ))
  }

  pub(super) fn parse_enum_declaration(
    &mut self,
    attributes: Elem,
    modifiers: usize,
  ) -> PResult<Elem> {
    let enum_keyword = self.expect(K::EnumKeyword)?;
    let name = self.parse_identifier_token()?;
    if !self.parse_type_parameter_list()?.is_absent() {
      self.error("An enum cannot have type parameters")?;
    }
    let base_list = if self.kind() == K::ColonToken {
      let colon = self.eat();
      let ty = self.parse_type(0)?;
      let base = self.node(K::SimpleBaseType, &[ty]);
      let mark = self.mark();
      self.push(base);
      let types = self.list(mark);
      self.node(K::BaseList, &[colon, types])
    } else {
      Elem::ABSENT
    };
    let (open, members, close, semicolon);
    if self.kind() == K::SemicolonToken {
      semicolon = self.eat();
      (open, members, close) = (Elem::ABSENT, Elem::ABSENT, Elem::ABSENT);
    } else {
      open = self.expect(K::OpenBraceToken)?;
      members = self.parse_comma_list(
        K::CloseBraceToken,
        true,
        false,
        |p| p.kind() == K::OpenBracketToken || p.is_true_identifier(),
        |p| p.parse_enum_member_declaration(),
      )?;
      close = self.expect(K::CloseBraceToken)?;
      semicolon = self.try_eat(K::SemicolonToken);
    }
    let modifiers = self.list(modifiers);
    Ok(self.node(
      K::EnumDeclaration,
      &[attributes, modifiers, enum_keyword, name, base_list, open, members, close, semicolon],
    ))
  }

  fn parse_enum_member_declaration(&mut self) -> PResult<Elem> {
    let attributes = self.parse_attribute_declarations(false)?;
    let name = self.parse_identifier_token()?;
    let value = if self.kind() == K::EqualsToken {
      let equals = self.eat();
      let value = if matches!(self.kind(), K::CommaToken | K::CloseBraceToken) {
        self.error("Expected a constant value")?;
        self.missing_identifier_name()?
      } else {
        self.parse_expression_core()?
      };
      self.node(K::EqualsValueClause, &[equals, value])
    } else {
      Elem::ABSENT
    };
    Ok(self.node(K::EnumMemberDeclaration, &[attributes, Elem::ABSENT, name, value]))
  }

  // ───────────────────────────── type parameters and member names ─────────────────────────────

  /// Roslyn's `ParseTypeParameterList`.
  pub(super) fn parse_type_parameter_list(&mut self) -> PResult<Elem> {
    if self.kind() != K::LessThanToken {
      return Ok(Elem::ABSENT);
    }
    let save = self.term;
    self.term |= term::IS_END_OF_TYPE_PARAMETER_LIST;
    let open = self.eat();
    let parameters = self.parse_comma_list(
      K::GreaterThanToken,
      false,
      true,
      |p| p.is_start_of_type_parameter(),
      |p| p.parse_type_parameter(),
    );
    self.term = save;
    let parameters = parameters?;
    let close = self.expect(K::GreaterThanToken)?;
    Ok(self.node(K::TypeParameterList, &[open, parameters, close]))
  }

  /// Roslyn's `IsEndOfTypeParameterList`.
  pub(super) fn is_end_of_type_parameter_list(&self) -> bool {
    matches!(self.kind(), K::OpenParenToken | K::ColonToken | K::OpenBraceToken)
      || self.is_current_token_where_of_constraint_clause()
  }

  fn is_start_of_type_parameter(&mut self) -> bool {
    if self.is_current_token_where_of_constraint_clause() {
      return false;
    }
    if matches!(self.kind(), K::OpenBracketToken | K::InKeyword | K::OutKeyword) {
      return true;
    }
    self.is_true_identifier()
  }

  fn parse_type_parameter(&mut self) -> PResult<Elem> {
    let attributes = if self.kind() == K::OpenBracketToken {
      let save = self.term;
      self.term = term::IS_END_OF_TYPE_ARGUMENT_LIST;
      let attributes = self.parse_attribute_declarations(false);
      self.term = save;
      attributes?
    } else {
      Elem::ABSENT
    };
    if self.is_current_token_where_of_constraint_clause()
      || self.is_current_token_definitely_partial_modifier(false)
    {
      let identifier = self.missing(K::IdentifierToken)?;
      return Ok(self.node(K::TypeParameter, &[attributes, Elem::ABSENT, identifier]));
    }
    let variance =
      if matches!(self.kind(), K::InKeyword | K::OutKeyword) { self.eat() } else { Elem::ABSENT };
    let identifier = self.parse_identifier_token()?;
    Ok(self.node(K::TypeParameter, &[attributes, variance, identifier]))
  }

  /// Roslyn's `ParseMemberName`: the explicit interface, the name or `this`, and the type parameters.
  pub(super) fn parse_member_name(&mut self, event: bool) -> PResult<(Elem, Elem, Elem)> {
    let (mut identifier, mut type_parameters) = (Elem::ABSENT, Elem::ABSENT);
    if !self.is_possible_member_name() {
      return Ok((Elem::ABSENT, Elem::ABSENT, Elem::ABSENT));
    }
    let mut name = Elem::ABSENT;
    let mut separator = Elem::ABSENT;
    loop {
      if self.kind() == K::ThisKeyword {
        identifier = self.eat();
        type_parameters = self.parse_type_parameter_list()?;
        break;
      }
      let member_name = self.lookahead(|p| {
        p.scan_named_type_part();
        !p.is_dot_or_colon_colon()
      });
      if member_name {
        if self.kind_of(separator) == K::ColonColonToken {
          self.error("Alias qualifier is not valid in an expression")?;
        }
        identifier = self.parse_identifier_token()?;
        type_parameters = self.parse_type_parameter_list()?;
        break;
      }
      let before = self.pos();
      self.accumulate_explicit_interface_name(&mut name, &mut separator)?;
      if self.pos() == before {
        break;
      }
    }
    let mut explicit = Elem::ABSENT;
    if !name.is_absent() {
      if self.kind_of(separator) != K::DotToken {
        self.error("'.' expected")?;
      }
      if event && !matches!(self.kind(), K::OpenBraceToken | K::SemicolonToken) {
        self.error(
          "An explicit interface implementation of an event must use event accessor syntax",
        )?;
      }
      explicit = self.node(K::ExplicitInterfaceSpecifier, &[name, separator]);
    }
    Ok((explicit, identifier, type_parameters))
  }

  /// Roslyn's `AccumulateExplicitInterfaceName`.
  fn accumulate_explicit_interface_name(
    &mut self,
    name: &mut Elem,
    separator: &mut Elem,
  ) -> PResult<()> {
    let save = self.term;
    self.term |= term::IS_END_OF_NAME_IN_EXPLICIT_INTERFACE;
    let result = (|| {
      if name.is_absent() {
        *name = self.parse_simple_name(name_options::IN_TYPE_LIST)?;
        *separator =
          if self.kind() == K::ColonColonToken { self.eat() } else { self.expect(K::DotToken)? };
      } else {
        *name = self.parse_qualified_name_right(name_options::IN_TYPE_LIST, *name, *separator)?;
        *separator = if self.kind() == K::ColonColonToken {
          self.error("Unexpected aliased name")?;
          self.eat()
        } else {
          self.expect(K::DotToken)?
        };
      }
      Ok(())
    })();
    self.term = save;
    result
  }

  /// Roslyn's `IsEndOfNameInExplicitInterface`.
  pub(super) fn is_end_of_name_in_explicit_interface(&self) -> bool {
    self.is_dot_or_colon_colon()
  }

  pub(super) fn is_dot_or_colon_colon(&self) -> bool {
    matches!(self.kind(), K::DotToken | K::ColonColonToken)
  }

  fn is_operator_keyword(&self) -> bool {
    matches!(self.kind(), K::ImplicitKeyword | K::ExplicitKeyword | K::OperatorKeyword)
  }

  /// Roslyn's `IsOperatorStart`: `Some` with the explicit interface specifier, if any, at the start of an
  /// operator, where the parse then is if `advance`.
  pub(super) fn is_operator_start(&mut self, advance: bool) -> PResult<Option<Elem>> {
    if self.is_operator_keyword() {
      return Ok(Some(Elem::ABSENT));
    }
    if self.kind() != K::IdentifierToken {
      return Ok(None);
    }
    let point = self.reset_point();
    let mut name = Elem::ABSENT;
    let mut separator = Elem::ABSENT;
    loop {
      let part = self.lookahead(|p| {
        if p.is_operator_keyword() {
          return false;
        }
        p.scan_named_type_part();
        p.is_dot_or_colon_colon() || p.is_operator_keyword()
      });
      if !part {
        if self.kind_of(separator) == K::ColonColonToken {
          self.error("Alias qualifier is not valid in an expression")?;
        }
        break;
      }
      let before = self.pos();
      self.accumulate_explicit_interface_name(&mut name, &mut separator)?;
      if self.pos() == before {
        break;
      }
    }
    if !self.is_operator_keyword() || name.is_absent() {
      self.restore(point);
      return Ok(None);
    }
    if !advance {
      self.restore(point);
      return Ok(Some(Elem::ABSENT));
    }
    if self.kind_of(separator) != K::DotToken {
      self.error("'.' expected")?;
    }
    self.release(point)?;
    Ok(Some(self.node(K::ExplicitInterfaceSpecifier, &[name, separator])))
  }

  /// Roslyn's `IsTrueIdentifier(token)`: an identifier that isn't a query keyword in a query.
  pub(super) fn is_true_identifier_token(&self, token: &Lexed) -> bool {
    token.kind == K::IdentifierToken
      && !(self.in_query && is_query_contextual_keyword(token.contextual))
  }
}

/// Roslyn's `GetAccessorKind` of a contextual kind.
fn accessor_kind(contextual: K) -> K {
  match contextual {
    K::GetKeyword => K::GetAccessorDeclaration,
    K::SetKeyword => K::SetAccessorDeclaration,
    K::InitKeyword => K::InitAccessorDeclaration,
    K::AddKeyword => K::AddAccessorDeclaration,
    K::RemoveKeyword => K::RemoveAccessorDeclaration,
    _ => K::UnknownAccessorDeclaration,
  }
}

fn is_accessor_body_start(kind: K) -> bool {
  matches!(kind, K::OpenBraceToken | K::SemicolonToken | K::EqualsGreaterThanToken)
}

/// Roslyn's `IsParameterModifierExcludingScoped`.
pub(super) fn is_parameter_modifier_excluding_scoped(kind: K) -> bool {
  matches!(
    kind,
    K::ThisKeyword
      | K::RefKeyword
      | K::OutKeyword
      | K::InKeyword
      | K::ParamsKeyword
      | K::ReadOnlyKeyword
  )
}

/// Roslyn's `SyntaxFacts.IsQueryContextualKeyword`.
pub(super) fn is_query_contextual_keyword(kind: K) -> bool {
  matches!(
    kind,
    K::FromKeyword
      | K::WhereKeyword
      | K::SelectKeyword
      | K::GroupKeyword
      | K::IntoKeyword
      | K::OrderByKeyword
      | K::JoinKeyword
      | K::LetKeyword
      | K::OnKeyword
      | K::EqualsKeyword
      | K::ByKeyword
      | K::AscendingKeyword
      | K::DescendingKeyword
  )
}
