//! Lambdas and anonymous methods: Roslyn's scans that tell them from parenthesized expressions and casts, and
//! their modifiers, parameters and bodies.

use super::expressions::Precedence;
use super::lexer::Lexed;
use super::member_parts::is_parameter_modifier_excluding_scoped;
use super::members::is_predefined_type;
use super::parser::{K, PResult, Parser, term};
use super::types::{ParseTypeMode, ScanTypeFlags};
use crate::csharp::syntax::Elem;

impl Parser<'_> {
  /// Roslyn's `IsPossibleAnonymousMethodExpression`.
  pub(super) fn is_possible_anonymous_method_expression(&self) -> bool {
    let mut index = 0;
    while self.peek_kind(index) == K::StaticKeyword || self.peek_ckind(index) == K::AsyncKeyword {
      index += 1;
      if self.peek_kind(index) == K::EndOfFileToken {
        break;
      }
    }
    self.peek_kind(index) == K::DelegateKeyword && self.peek_kind(index + 1) != K::AsteriskToken
  }

  /// Roslyn's `IsPossibleLambdaExpression`.
  pub(super) fn is_possible_lambda_expression(&mut self, precedence: Precedence) -> bool {
    if precedence > Precedence::Expression {
      return false;
    }
    if self.peek_kind(1) == K::EqualsGreaterThanToken {
      return true;
    }
    // A plain name at the start of a lambda here would be its return type.
    if self.kind() == K::IdentifierToken
      && !matches!(self.ckind(), K::AsyncKeyword | K::PartialKeyword)
      && (!continues_type(self.peek_kind(1))
        || (!self.pending_error() && !possible_return_type(&self.tokens[self.pos() + 1..])))
    {
      return false;
    }
    self.lookahead(|p| {
      if p.kind() == K::OpenBracketToken {
        let Ok(attributes) = p.parse_attribute_declarations(true) else { return false };
        let count = p.slot_count(attributes);
        if count > 0 {
          let last = p.slot(attributes, count - 1);
          if p.is_missing_token(p.slot(last, 3)) {
            return false;
          }
        }
      }
      if (p.kind() == K::StaticKeyword || matches!(p.ckind(), K::AsyncKeyword | K::PartialKeyword))
        && p.is_unambiguous_anonymous_function_modifier_list_followed_by_open_paren()
      {
        return true;
      }
      let mut seen_static = false;
      if p.kind() == K::StaticKeyword {
        p.skip();
        seen_static = true;
      } else if p.ckind() == K::AsyncKeyword && p.peek_kind(1) == K::StaticKeyword {
        p.skip();
        p.skip();
        seen_static = true;
      }
      if seen_static && matches!(p.kind(), K::EqualsGreaterThanToken | K::OpenParenToken) {
        return true;
      }
      if p.kind() == K::IdentifierToken && p.peek_kind(1) == K::EqualsGreaterThanToken {
        return true;
      }
      if p.ckind() == K::AsyncKeyword && p.is_anonymous_function_async_modifier() {
        p.skip();
      }
      let start = p.checkpoint();
      let scan = p.scan_type(false);
      if scan == ScanTypeFlags::NotType || p.kind() != K::OpenParenToken {
        p.rewind(&start);
      }
      if p.kind() == K::IdentifierToken && p.peek_kind(1) == K::EqualsGreaterThanToken {
        return true;
      }
      if p.kind() != K::OpenParenToken {
        return false;
      }
      p.scan_parenthesized_lambda(precedence)
    })
  }

  /// Roslyn's `ScanParenthesizedLambda`.
  fn scan_parenthesized_lambda(&mut self, precedence: Precedence) -> bool {
    self.scan_simple_parenthesized_lambda(precedence)
      || self.scan_explicitly_typed_lambda(precedence)
  }

  /// Roslyn's `ScanImplicitlyTypedLambdaOrSimpleExplicitlyTypedParenthesizedLambda`.
  fn scan_simple_parenthesized_lambda(&self, precedence: Precedence) -> bool {
    if precedence > Precedence::Expression {
      return false;
    }
    let mut index = 1;
    loop {
      let token = *self.peek(index);
      index += 1;
      if self.is_true_identifier_token(&token)
        || token.kind == K::CommaToken
        || is_parameter_modifier_excluding_scoped(token.kind)
        || token.contextual == K::ScopedKeyword
      {
        if token.kind == K::EndOfFileToken {
          return false;
        }
        continue;
      }
      return token.kind == K::CloseParenToken
        && self.peek_kind(index) == K::EqualsGreaterThanToken;
    }
  }

  /// Roslyn's `ScanExplicitlyTypedLambda`.
  fn scan_explicitly_typed_lambda(&mut self, precedence: Precedence) -> bool {
    if precedence > Precedence::Expression {
      return false;
    }
    self.lookahead(|p| {
      loop {
        p.skip();
        if p.parse_attribute_declarations(true).is_err() {
          return false;
        }
        if is_parameter_modifier_excluding_scoped(p.kind()) || p.ckind() == K::ScopedKeyword {
          let mark = p.mark();
          if p.parse_parameter_modifiers(false, true).is_err() {
            return false;
          }
          p.scratch.truncate(mark);
        }
        if p.should_parse_lambda_parameter_type() && p.scan_type(false) == ScanTypeFlags::NotType {
          return false;
        }
        if p.is_true_identifier() {
          p.skip();
        }
        if p.kind() == K::EqualsToken {
          p.skip();
          if p.kind() == K::OpenBracketToken {
            return false;
          }
          if p.parse_expression_core().is_err() {
            return false;
          }
        }
        match p.kind() {
          K::CommaToken => {}
          K::CloseParenToken => return p.peek_kind(1) == K::EqualsGreaterThanToken,
          _ => return false,
        }
      }
    })
  }

  /// Roslyn's `ShouldParseLambdaParameterType`.
  fn should_parse_lambda_parameter_type(&mut self) -> bool {
    if is_predefined_type(self.kind())
      || self.kind() == K::OpenParenToken
      || self.is_function_pointer_start()
    {
      return true;
    }
    let current = *self.cur();
    self.is_true_identifier_token(&current)
      && !matches!(
        self.peek_kind(1),
        K::CommaToken
          | K::CloseParenToken
          | K::EqualsGreaterThanToken
          | K::OpenBraceToken
          | K::EqualsToken
      )
  }

  /// Roslyn's `IsAnonymousFunctionAsyncModifier`.
  fn is_anonymous_function_async_modifier(&self) -> bool {
    match self.peek_kind(1) {
      K::OpenParenToken
      | K::IdentifierToken
      | K::StaticKeyword
      | K::RefKeyword
      | K::DelegateKeyword => true,
      kind => is_predefined_type(kind),
    }
  }

  /// Roslyn's `ParseAnonymousFunctionModifiers`: pushes them to the scratch stack, and tells whether one is `async`.
  fn parse_anonymous_function_modifiers(&mut self) -> bool {
    let allow_partial = self.ckind() == K::PartialKeyword && {
      let mut index = 1;
      loop {
        let token = self.peek(index);
        if token.kind == K::StaticKeyword {
          break true;
        }
        if !matches!(token.contextual, K::PartialKeyword | K::AsyncKeyword)
          || token.kind == K::EndOfFileToken
        {
          break false;
        }
        index += 1;
      }
    };
    let mut is_async = false;
    loop {
      if allow_partial && self.ckind() == K::PartialKeyword {
        let token = self.eat_as(K::PartialKeyword);
        self.push(token);
      } else if self.kind() == K::StaticKeyword {
        let token = self.eat();
        self.push(token);
      } else if self.ckind() == K::AsyncKeyword && self.is_anonymous_function_async_modifier() {
        let token = self.eat_as(K::AsyncKeyword);
        self.push(token);
        is_async = true;
      } else {
        return is_async;
      }
    }
  }

  /// Roslyn's `IsUnambiguousAnonymousFunctionModifierListFollowedByOpenParen`.
  pub(super) fn is_unambiguous_anonymous_function_modifier_list_followed_by_open_paren(
    &mut self,
  ) -> bool {
    self.lookahead(|p| {
      let mark = p.mark();
      p.parse_anonymous_function_modifiers();
      let is_static = p.scratch[mark..].iter().any(|it| p.kind_of(*it) == K::StaticKeyword);
      p.scratch.truncate(mark);
      p.kind() == K::OpenParenToken && is_static
    })
  }

  /// Roslyn's `ParseAnonymousMethodExpression`.
  pub(super) fn parse_anonymous_method_expression(&mut self) -> PResult<Elem> {
    let mark = self.mark();
    let is_async = self.parse_anonymous_function_modifiers();
    let (in_async, force) = (self.in_async, self.force_conditional_access);
    self.in_async |= is_async;
    self.force_conditional_access = false;
    let result = (|| {
      let delegate = self.expect(K::DelegateKeyword)?;
      let parameters = if self.kind() == K::OpenParenToken {
        self.parse_parenthesized_parameter_list(false)?
      } else {
        Elem::ABSENT
      };
      if self.kind() != K::OpenBraceToken {
        self.error("{ expected")?;
      }
      let block = self.parse_block(Elem::ABSENT)?;
      Ok((delegate, parameters, block))
    })();
    self.in_async = in_async;
    self.force_conditional_access = force;
    let (delegate, parameters, block) = result?;
    let modifiers = self.list(mark);
    Ok(
      self.node(
        K::AnonymousMethodExpression,
        &[modifiers, delegate, parameters, block, Elem::ABSENT],
      ),
    )
  }

  /// Roslyn's `TryParseLambdaExpression`: `ABSENT` for `x ? () => y :`.
  pub(super) fn try_parse_lambda_expression(&mut self) -> PResult<Elem> {
    let point = self.reset_point();
    let lambda = self.parse_lambda_expression()?;
    if self.kind() == K::ColonToken
      && self.kind_of(lambda) == K::ParenthesizedLambdaExpression
      && self.kind_of(self.slot(lambda, 2)) == K::NullableType
    {
      self.restore(point);
      return Ok(Elem::ABSENT);
    }
    self.release(point)?;
    Ok(lambda)
  }

  /// Roslyn's `ParseLambdaExpression`.
  pub(super) fn parse_lambda_expression(&mut self) -> PResult<Elem> {
    let attributes = self.parse_attribute_declarations(true)?;
    let mark = self.mark();
    let is_async = self.parse_anonymous_function_modifiers();
    let (in_async, force) = (self.in_async, self.force_conditional_access);
    self.in_async |= is_async;
    self.force_conditional_access = false;
    let result = self.parse_lambda_rest();
    self.in_async = in_async;
    self.force_conditional_access = force;
    let (kind, slots) = result?;
    let modifiers = self.list(mark);
    if kind == K::ParenthesizedLambdaExpression {
      let [return_type, parameters, arrow, block, body] = slots;
      return Ok(
        self.node(kind, &[attributes, modifiers, return_type, parameters, arrow, block, body]),
      );
    }
    let [parameter, arrow, block, body, _] = slots;
    Ok(self.node(kind, &[attributes, modifiers, parameter, arrow, block, body]))
  }

  fn parse_lambda_rest(&mut self) -> PResult<(K, [Elem; 5])> {
    let point = self.reset_point();
    let mut return_type = self.parse_return_type()?;
    if self.kind() != K::OpenParenToken {
      self.restore(point);
      return_type = Elem::ABSENT;
    } else {
      self.release(point)?;
    }
    if self.kind() == K::OpenParenToken {
      let parameters = self.parse_lambda_parameter_list()?;
      let arrow = self.expect(K::EqualsGreaterThanToken)?;
      let (block, body) = self.parse_lambda_body()?;
      return Ok((K::ParenthesizedLambdaExpression, [return_type, parameters, arrow, block, body]));
    }
    let identifier =
      if self.kind() != K::IdentifierToken && self.peek_kind(1) == K::EqualsGreaterThanToken {
        self.error("Identifier expected")?;
        self.eat_as(K::IdentifierToken)
      } else {
        self.parse_identifier_token()?
      };
    let arrow = self.expect(K::EqualsGreaterThanToken)?;
    let parameter = self
      .node(K::Parameter, &[Elem::ABSENT, Elem::ABSENT, Elem::ABSENT, identifier, Elem::ABSENT]);
    let (block, body) = self.parse_lambda_body()?;
    Ok((K::SimpleLambdaExpression, [parameter, arrow, block, body, Elem::ABSENT]))
  }

  /// Roslyn's `ParseLambdaBody`.
  fn parse_lambda_body(&mut self) -> PResult<(Elem, Elem)> {
    if self.kind() == K::OpenBraceToken {
      return Ok((self.parse_block(Elem::ABSENT)?, Elem::ABSENT));
    }
    Ok((Elem::ABSENT, self.parse_possible_ref_expression()?))
  }

  /// Roslyn's `ParseLambdaParameterList`.
  fn parse_lambda_parameter_list(&mut self) -> PResult<Elem> {
    let open = self.expect(K::OpenParenToken)?;
    let save = self.term;
    self.term |= term::IS_END_OF_PARAMETER_LIST;
    let parameters = self.parse_comma_list(
      K::CloseParenToken,
      false,
      false,
      |p| p.is_possible_lambda_parameter(),
      |p| p.parse_lambda_parameter(),
    );
    self.term = save;
    let parameters = parameters?;
    let close = self.expect(K::CloseParenToken)?;
    Ok(self.node(K::ParameterList, &[open, parameters, close]))
  }

  /// Roslyn's `IsPossibleLambdaParameter`.
  fn is_possible_lambda_parameter(&mut self) -> bool {
    match self.kind() {
      K::ParamsKeyword
      | K::ReadOnlyKeyword
      | K::RefKeyword
      | K::OutKeyword
      | K::InKeyword
      | K::OpenParenToken
      | K::OpenBracketToken => true,
      K::IdentifierToken => self.is_true_identifier(),
      K::DelegateKeyword => self.is_function_pointer_start(),
      kind => is_predefined_type(kind),
    }
  }

  /// Roslyn's `ParseLambdaParameter`.
  fn parse_lambda_parameter(&mut self) -> PResult<Elem> {
    let attributes = self.parse_attribute_declarations(false)?;
    let mark = self.mark();
    if is_parameter_modifier_excluding_scoped(self.kind()) || self.ckind() == K::ScopedKeyword {
      self.parse_parameter_modifiers(false, true)?;
    }
    let ty = if self.should_parse_lambda_parameter_type() {
      self.parse_type_mode(ParseTypeMode::Parameter, 0)?
    } else {
      Elem::ABSENT
    };
    let identifier = self.parse_identifier_token()?;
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
}

fn continues_type(kind: K) -> bool {
  matches!(
    kind,
    K::DotToken
      | K::ColonColonToken
      | K::LessThanToken
      | K::QuestionToken
      | K::AsteriskToken
      | K::OpenBracketToken
      | K::OpenParenToken
  )
}

/// Rule out common calls before speculatively parsing a return type and parameter list.
pub(super) fn possible_return_type(mut tail: &[Lexed]) -> bool {
  while let [dot, name, rest @ ..] = tail
    && dot.kind == K::DotToken
    && name.kind == K::IdentifierToken
  {
    tail = rest;
  }
  let Some((next, args)) = tail.split_first() else {
    return false;
  };
  if next.kind != K::OpenParenToken {
    return continues_type(next.kind);
  }
  match args {
    [close, after, ..] if close.kind == K::CloseParenToken => {
      after.kind == K::EqualsGreaterThanToken
    }
    [id, close, after, ..]
      if id.contextual == K::IdentifierToken && close.kind == K::CloseParenToken =>
    {
      after.kind == K::EqualsGreaterThanToken
    }
    [arg, ..]
      if matches!(
        arg.kind,
        K::StringLiteralToken
          | K::NumericLiteralToken
          | K::TrueKeyword
          | K::FalseKeyword
          | K::NullKeyword
          | K::NewKeyword
      ) =>
    {
      false
    }
    _ => {
      // Stop at the first nontrivial parameter. A list of names, dots and
      // commas has no nested parentheses, attributes or default values.
      for (i, token) in args.iter().take(12).enumerate() {
        match token.kind {
          K::IdentifierToken | K::DotToken | K::CommaToken => {}
          K::CloseParenToken => {
            return args.get(i + 1).is_some_and(|it| it.kind == K::EqualsGreaterThanToken);
          }
          _ => break,
        }
      }
      true
    }
  }
}
