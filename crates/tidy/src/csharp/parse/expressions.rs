//! Expressions: Roslyn's `ParseSubExpression` and what it calls, with its decisions between casts, parenthesized
//! expressions and tuples. Lambdas, creation expressions, queries and interpolated strings have files of their own.

use super::lexer::Lexed;
use super::member_parts::no_trivia_between;
use super::members::is_predefined_type;
use super::parser::{K, PResult, Parser, term};
use super::types::{ParseTypeMode, ScanTypeFlags, name_options};
use crate::csharp::syntax::Elem;

/// Roslyn's `Precedence`, from the loosest.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Precedence {
  /// Also assignments and lambdas.
  Expression,
  Conditional,
  Coalescing,
  ConditionalOr,
  ConditionalAnd,
  LogicalOr,
  LogicalXor,
  LogicalAnd,
  Equality,
  Relational,
  Shift,
  Additive,
  Multiplicative,
  Switch,
  Range,
  Unary,
  Cast,
  PointerIndirection,
  AddressOf,
  Primary,
}

/// Roslyn's `GetPrecedence`.
pub(super) fn precedence_of(kind: K) -> Precedence {
  use Precedence as P;
  match kind {
    K::QueryExpression
    | K::ParenthesizedLambdaExpression
    | K::SimpleLambdaExpression
    | K::AnonymousMethodExpression
    | K::ConditionalExpression => P::Expression,
    kind if is_assignment_expression(kind) => P::Expression,
    K::CoalesceExpression | K::ThrowExpression => P::Coalescing,
    K::LogicalOrExpression => P::ConditionalOr,
    K::LogicalAndExpression => P::ConditionalAnd,
    K::BitwiseOrExpression => P::LogicalOr,
    K::ExclusiveOrExpression => P::LogicalXor,
    K::BitwiseAndExpression => P::LogicalAnd,
    K::EqualsExpression | K::NotEqualsExpression => P::Equality,
    K::LessThanExpression
    | K::LessThanOrEqualExpression
    | K::GreaterThanExpression
    | K::GreaterThanOrEqualExpression
    | K::IsExpression
    | K::AsExpression
    | K::IsPatternExpression => P::Relational,
    K::SwitchExpression | K::WithExpression => P::Switch,
    K::LeftShiftExpression | K::RightShiftExpression | K::UnsignedRightShiftExpression => P::Shift,
    K::AddExpression | K::SubtractExpression => P::Additive,
    K::MultiplyExpression | K::DivideExpression | K::ModuloExpression => P::Multiplicative,
    K::UnaryPlusExpression
    | K::UnaryMinusExpression
    | K::BitwiseNotExpression
    | K::LogicalNotExpression
    | K::PreIncrementExpression
    | K::PreDecrementExpression
    | K::TypeOfExpression
    | K::SizeOfExpression
    | K::CheckedExpression
    | K::UncheckedExpression
    | K::UnsafeExpression
    | K::MakeRefExpression
    | K::RefValueExpression
    | K::RefTypeExpression
    | K::AwaitExpression
    | K::IndexExpression => P::Unary,
    K::CastExpression => P::Cast,
    K::PointerIndirectionExpression => P::PointerIndirection,
    K::AddressOfExpression => P::AddressOf,
    K::RangeExpression => P::Range,
    _ => P::Primary,
  }
}

fn is_assignment_expression(kind: K) -> bool {
  matches!(
    kind,
    K::SimpleAssignmentExpression
      | K::AddAssignmentExpression
      | K::SubtractAssignmentExpression
      | K::MultiplyAssignmentExpression
      | K::DivideAssignmentExpression
      | K::ModuloAssignmentExpression
      | K::AndAssignmentExpression
      | K::ExclusiveOrAssignmentExpression
      | K::OrAssignmentExpression
      | K::LeftShiftAssignmentExpression
      | K::RightShiftAssignmentExpression
      | K::UnsignedRightShiftAssignmentExpression
      | K::CoalesceAssignmentExpression
  )
}

/// Roslyn's `IsRightAssociative`.
fn is_right_associative(kind: K) -> bool {
  is_assignment_expression(kind) || kind == K::CoalesceExpression
}

/// Roslyn's `SyntaxFacts.GetPrefixUnaryExpression`.
fn prefix_unary_expression(token: K) -> K {
  match token {
    K::PlusToken => K::UnaryPlusExpression,
    K::MinusToken => K::UnaryMinusExpression,
    K::TildeToken => K::BitwiseNotExpression,
    K::ExclamationToken => K::LogicalNotExpression,
    K::PlusPlusToken => K::PreIncrementExpression,
    K::MinusMinusToken => K::PreDecrementExpression,
    K::AmpersandToken => K::AddressOfExpression,
    K::AsteriskToken => K::PointerIndirectionExpression,
    K::CaretToken => K::IndexExpression,
    _ => K::None,
  }
}

/// Roslyn's `SyntaxFacts.GetBinaryExpression`.
pub(super) fn binary_expression(token: K) -> K {
  match token {
    K::QuestionQuestionToken => K::CoalesceExpression,
    K::IsKeyword => K::IsExpression,
    K::AsKeyword => K::AsExpression,
    K::BarToken => K::BitwiseOrExpression,
    K::CaretToken => K::ExclusiveOrExpression,
    K::AmpersandToken => K::BitwiseAndExpression,
    K::EqualsEqualsToken => K::EqualsExpression,
    K::ExclamationEqualsToken => K::NotEqualsExpression,
    K::LessThanToken => K::LessThanExpression,
    K::LessThanEqualsToken => K::LessThanOrEqualExpression,
    K::GreaterThanToken => K::GreaterThanExpression,
    K::GreaterThanEqualsToken => K::GreaterThanOrEqualExpression,
    K::LessThanLessThanToken => K::LeftShiftExpression,
    K::GreaterThanGreaterThanToken => K::RightShiftExpression,
    K::GreaterThanGreaterThanGreaterThanToken => K::UnsignedRightShiftExpression,
    K::PlusToken => K::AddExpression,
    K::MinusToken => K::SubtractExpression,
    K::AsteriskToken => K::MultiplyExpression,
    K::SlashToken => K::DivideExpression,
    K::PercentToken => K::ModuloExpression,
    K::AmpersandAmpersandToken => K::LogicalAndExpression,
    K::BarBarToken => K::LogicalOrExpression,
    _ => K::None,
  }
}

/// Roslyn's `SyntaxFacts.GetAssignmentExpression`.
fn assignment_expression(token: K) -> K {
  match token {
    K::BarEqualsToken => K::OrAssignmentExpression,
    K::AmpersandEqualsToken => K::AndAssignmentExpression,
    K::CaretEqualsToken => K::ExclusiveOrAssignmentExpression,
    K::LessThanLessThanEqualsToken => K::LeftShiftAssignmentExpression,
    K::GreaterThanGreaterThanEqualsToken => K::RightShiftAssignmentExpression,
    K::GreaterThanGreaterThanGreaterThanEqualsToken => K::UnsignedRightShiftAssignmentExpression,
    K::PlusEqualsToken => K::AddAssignmentExpression,
    K::MinusEqualsToken => K::SubtractAssignmentExpression,
    K::AsteriskEqualsToken => K::MultiplyAssignmentExpression,
    K::SlashEqualsToken => K::DivideAssignmentExpression,
    K::PercentEqualsToken => K::ModuloAssignmentExpression,
    K::EqualsToken => K::SimpleAssignmentExpression,
    K::QuestionQuestionEqualsToken => K::CoalesceAssignmentExpression,
    _ => K::None,
  }
}

/// Roslyn's `IsInvalidSubExpression`.
fn is_invalid_sub_expression(kind: K) -> bool {
  matches!(
    kind,
    K::BreakKeyword
      | K::CaseKeyword
      | K::CatchKeyword
      | K::ConstKeyword
      | K::ContinueKeyword
      | K::DoKeyword
      | K::FinallyKeyword
      | K::ForKeyword
      | K::ForEachKeyword
      | K::GotoKeyword
      | K::IfKeyword
      | K::ElseKeyword
      | K::LockKeyword
      | K::ReturnKeyword
      | K::SwitchKeyword
      | K::TryKeyword
      | K::UsingKeyword
      | K::WhileKeyword
  )
}

/// Roslyn's `CanFollowCast`.
fn can_follow_cast(kind: K) -> bool {
  !matches!(
    kind,
    K::AsKeyword
      | K::IsKeyword
      | K::SemicolonToken
      | K::CloseParenToken
      | K::CloseBracketToken
      | K::OpenBraceToken
      | K::CloseBraceToken
      | K::CommaToken
      | K::EqualsToken
      | K::PlusEqualsToken
      | K::MinusEqualsToken
      | K::AsteriskEqualsToken
      | K::SlashEqualsToken
      | K::PercentEqualsToken
      | K::AmpersandEqualsToken
      | K::CaretEqualsToken
      | K::BarEqualsToken
      | K::LessThanLessThanEqualsToken
      | K::GreaterThanGreaterThanEqualsToken
      | K::GreaterThanGreaterThanGreaterThanEqualsToken
      | K::QuestionToken
      | K::ColonToken
      | K::BarBarToken
      | K::AmpersandAmpersandToken
      | K::BarToken
      | K::CaretToken
      | K::AmpersandToken
      | K::EqualsEqualsToken
      | K::ExclamationEqualsToken
      | K::LessThanToken
      | K::LessThanEqualsToken
      | K::GreaterThanToken
      | K::GreaterThanEqualsToken
      | K::QuestionQuestionEqualsToken
      | K::LessThanLessThanToken
      | K::GreaterThanGreaterThanToken
      | K::GreaterThanGreaterThanGreaterThanToken
      | K::PlusToken
      | K::MinusToken
      | K::AsteriskToken
      | K::SlashToken
      | K::PercentToken
      | K::PlusPlusToken
      | K::MinusMinusToken
      | K::OpenBracketToken
      | K::DotToken
      | K::MinusGreaterThanToken
      | K::QuestionQuestionToken
      | K::EndOfFileToken
      | K::SwitchKeyword
      | K::EqualsGreaterThanToken
  )
}

/// Roslyn's `SyntaxFacts.GetLiteralExpression`.
fn literal_expression(token: K) -> K {
  match token {
    K::StringLiteralToken
    | K::SingleLineRawStringLiteralToken
    | K::MultiLineRawStringLiteralToken => K::StringLiteralExpression,
    K::Utf8StringLiteralToken
    | K::Utf8SingleLineRawStringLiteralToken
    | K::Utf8MultiLineRawStringLiteralToken => K::Utf8StringLiteralExpression,
    K::CharacterLiteralToken => K::CharacterLiteralExpression,
    K::NumericLiteralToken => K::NumericLiteralExpression,
    K::NullKeyword => K::NullLiteralExpression,
    K::TrueKeyword => K::TrueLiteralExpression,
    K::FalseKeyword => K::FalseLiteralExpression,
    K::ArgListKeyword => K::ArgListExpression,
    _ => K::None,
  }
}

/// Roslyn's `IsTokenStartOfNewQueryClause` and the like: the contextual keywords of queries.
pub(super) fn is_ordering_direction(kind: K) -> bool {
  matches!(kind, K::AscendingKeyword | K::DescendingKeyword)
}

impl Parser<'_> {
  // ───────────────────────────── predicates ─────────────────────────────

  /// Roslyn's `IsExpectedBinaryOperator`.
  pub(super) fn is_expected_binary_operator(&self, kind: K) -> bool {
    binary_expression(kind) != K::None
  }

  /// Roslyn's `IsExpectedAssignmentOperator`.
  pub(super) fn is_expected_assignment_operator(&self, kind: K) -> bool {
    assignment_expression(kind) != K::None
  }

  /// Roslyn's `CanStartExpression`.
  pub(super) fn can_start_expression(&mut self) -> bool {
    self.is_possible_expression_with(false, false)
  }

  /// Roslyn's `IsPossibleExpression`.
  pub(super) fn is_possible_expression(&mut self) -> bool {
    self.is_possible_expression_with(true, true)
  }

  fn is_possible_expression_with(&mut self, binary: bool, assignment: bool) -> bool {
    let kind = self.kind();
    match kind {
      K::TypeOfKeyword
      | K::DefaultKeyword
      | K::SizeOfKeyword
      | K::MakeRefKeyword
      | K::RefTypeKeyword
      | K::CheckedKeyword
      | K::UncheckedKeyword
      | K::UnsafeKeyword
      | K::RefValueKeyword
      | K::ArgListKeyword
      | K::BaseKeyword
      | K::FalseKeyword
      | K::ThisKeyword
      | K::TrueKeyword
      | K::NullKeyword
      | K::OpenParenToken
      | K::NumericLiteralToken
      | K::StringLiteralToken
      | K::Utf8StringLiteralToken
      | K::SingleLineRawStringLiteralToken
      | K::Utf8SingleLineRawStringLiteralToken
      | K::MultiLineRawStringLiteralToken
      | K::Utf8MultiLineRawStringLiteralToken
      | K::InterpolatedStringToken
      | K::InterpolatedStringStartToken
      | K::InterpolatedVerbatimStringStartToken
      | K::InterpolatedSingleLineRawStringStartToken
      | K::InterpolatedMultiLineRawStringStartToken
      | K::CharacterLiteralToken
      | K::NewKeyword
      | K::DelegateKeyword
      | K::ColonColonToken
      | K::ThrowKeyword
      | K::StackAllocKeyword
      | K::RefKeyword
      | K::OpenBracketToken => true,
      K::DotToken if self.is_at_dot_dot() => true,
      K::StaticKeyword => {
        self.is_possible_anonymous_method_expression()
          || self.is_possible_lambda_expression(Precedence::Expression)
      }
      K::IdentifierToken => self.is_true_identifier() || self.ckind() == K::FromKeyword,
      _ => {
        is_predefined_type(kind)
          || prefix_unary_expression(kind) != K::None
          || matches!(kind, K::PlusPlusToken | K::MinusMinusToken | K::ExclamationToken)
          || (binary && binary_expression(kind) != K::None)
          || (assignment && assignment_expression(kind) != K::None)
      }
    }
  }

  /// Roslyn's `IsPossibleAwaitExpressionStatement`, out of scripts.
  pub(super) fn is_possible_await_expression_statement(&self) -> bool {
    self.in_async && self.ckind() == K::AwaitKeyword
  }

  /// Roslyn's `IsAwaitExpression`.
  pub(super) fn is_await_expression(&self) -> bool {
    if self.ckind() != K::AwaitKeyword {
      return false;
    }
    if self.in_async {
      return true;
    }
    let next = self.peek(1);
    match next.kind {
      K::IdentifierToken => next.contextual != K::WithKeyword,
      K::NewKeyword
      | K::ThisKeyword
      | K::BaseKeyword
      | K::DelegateKeyword
      | K::TypeOfKeyword
      | K::CheckedKeyword
      | K::UncheckedKeyword
      | K::DefaultKeyword
      | K::TrueKeyword
      | K::FalseKeyword
      | K::StringLiteralToken
      | K::SingleLineRawStringLiteralToken
      | K::Utf8SingleLineRawStringLiteralToken
      | K::MultiLineRawStringLiteralToken
      | K::Utf8MultiLineRawStringLiteralToken
      | K::InterpolatedStringToken
      | K::Utf8StringLiteralToken
      | K::InterpolatedStringStartToken
      | K::InterpolatedVerbatimStringStartToken
      | K::InterpolatedSingleLineRawStringStartToken
      | K::InterpolatedMultiLineRawStringStartToken
      | K::NumericLiteralToken
      | K::NullKeyword
      | K::CharacterLiteralToken => true,
      _ => false,
    }
  }

  /// Roslyn's `IsAtDotDotToken`.
  pub(super) fn is_at_dot_dot(&self) -> bool {
    let first = self.cur();
    if first.kind != K::DotToken {
      return false;
    }
    let second = self.peek(1);
    second.kind == K::DotToken && no_trivia_between(first, second)
  }

  /// Roslyn's `EatDotDotToken`.
  pub(super) fn eat_dot_dot(&mut self) -> PResult<Elem> {
    let first = *self.cur();
    let second = *self.peek(1);
    self.seek(self.pos() + 2);
    let token = Lexed {
      follows_type: false,
      kind: K::DotDotToken,
      contextual: K::DotDotToken,
      start: first.start,
      len: second.start + second.len - first.start,
      leading: first.leading,
      leading_count: first.leading_count,
      end: second.end,
      flags: (first.flags & crate::csharp::syntax::token_flags::LEADING_NON_WS)
        | (second.flags & crate::csharp::syntax::token_flags::TRAILING_COMMENT),
    };
    let elem = self.add_token(token, K::DotDotToken);
    let third = *self.cur();
    if third.kind == K::DotToken && no_trivia_between(&second, &third) {
      self.error("Unexpected '...'")?;
    }
    Ok(elem)
  }

  /// Whether a token's trailing trivia end its line.
  fn ends_line(&self, token: &Lexed) -> bool {
    (token.trailing(&self.tree.trivia)..token.end)
      .any(|at| self.tree.trivia[at as usize].kind == K::EndOfLineTrivia)
  }

  // ───────────────────────────── operators ─────────────────────────────

  /// Roslyn's `ParseExpressionCore`.
  pub(super) fn parse_expression_core(&mut self) -> PResult<Elem> {
    self.parse_sub_expression(Precedence::Expression)
  }

  /// Roslyn's `ParseSubExpression`.
  pub(super) fn parse_sub_expression(&mut self, precedence: Precedence) -> PResult<Elem> {
    self.enter()?;
    let result = self.parse_sub_expression_core(precedence);
    self.leave();
    result
  }

  fn parse_sub_expression_core(&mut self, precedence: Precedence) -> PResult<Elem> {
    let kind = self.kind();
    // The most common complete arguments and right-hand sides. A plain identifier
    // or literal followed by a terminator has neither a postfix nor an operator.
    let next = self.peek_kind(1);
    if matches!(
      next,
      K::CommaToken
        | K::SemicolonToken
        | K::CloseParenToken
        | K::CloseBracketToken
        | K::CloseBraceToken
    ) {
      let leaf = if self.ckind() == K::IdentifierToken {
        K::IdentifierName
      } else {
        literal_expression(kind)
      };
      if leaf != K::None {
        return Ok(self.leaf(leaf));
      }
    }
    // An ordinary name followed by a call or a member can start a lambda
    // only as its return type. Reuse the same lookahead as the general case.
    if self.ckind() == K::IdentifierToken
      && matches!(next, K::DotToken | K::OpenParenToken)
      && !self.pending_error()
      && (precedence > Precedence::Expression
        || !super::lambdas::possible_return_type(&self.tokens[self.pos() + 1..]))
    {
      let name = self.leaf(K::IdentifierName);
      let expression = self.parse_postfix_expression(name)?;
      return self.parse_expression_continued(expression, precedence);
    }
    if is_invalid_sub_expression(kind) {
      self.error("Invalid expression term")?;
      return self.missing_identifier_name();
    }
    let left = self.parse_unary_or_primary_expression(precedence, kind)?;
    self.parse_expression_continued(left, precedence)
  }

  fn parse_unary_or_primary_expression(
    &mut self,
    precedence: Precedence,
    kind: K,
  ) -> PResult<Elem> {
    let unary = prefix_unary_expression(kind);
    if unary != K::None {
      let operator = self.eat();
      let operand = self.parse_sub_expression(precedence_of(unary))?;
      return Ok(self.node(unary, &[operator, operand]));
    }
    if self.is_at_dot_dot() {
      let operator = self.eat_dot_dot()?;
      let right = if self.can_start_expression() {
        self.parse_sub_expression(Precedence::Range)?
      } else {
        Elem::ABSENT
      };
      return Ok(self.node(K::RangeExpression, &[Elem::ABSENT, operator, right]));
    }
    if self.is_await_expression() {
      let keyword = self.eat_as(K::AwaitKeyword);
      let operand = self.parse_sub_expression(Precedence::Unary)?;
      return Ok(self.node(K::AwaitExpression, &[keyword, operand]));
    }
    if self.is_query_expression(false, false) {
      return self.parse_query_expression(precedence);
    }
    if self.ckind() == K::FromKeyword && self.in_query {
      self.error("Invalid expression term")?;
      self.eat();
      return self.missing_identifier_name();
    }
    if kind == K::ThrowKeyword {
      let keyword = self.eat();
      let operand = self.parse_sub_expression(Precedence::Coalescing)?;
      if precedence > Precedence::Coalescing {
        self.error("Invalid expression term 'throw'")?;
      }
      return Ok(self.node(K::ThrowExpression, &[keyword, operand]));
    }
    if self.is_possible_deconstruction_left(precedence) {
      return self.parse_declaration_expression(ParseTypeMode::Normal, false);
    }
    self.parse_primary_expression(precedence)
  }

  /// Roslyn's `ParseExpressionContinued`.
  pub(super) fn parse_expression_continued(
    &mut self,
    left: Elem,
    precedence: Precedence,
  ) -> PResult<Elem> {
    let mut current = left;
    loop {
      if matches!(
        self.kind(),
        K::CommaToken
          | K::SemicolonToken
          | K::CloseParenToken
          | K::CloseBracketToken
          | K::CloseBraceToken
      ) {
        return Ok(current);
      }
      let (token, kind) = self.operator_kinds();
      if token == K::None {
        break;
      }
      let new = precedence_of(kind);
      if new < precedence || (new == precedence && !is_right_associative(kind)) {
        break;
      }
      let operator = self.eat_operator(token)?;
      let left_kind = self.kind_of(current);
      if new > precedence_of(left_kind) && left_kind == K::IsPatternExpression {
        self.error("Unexpected token")?;
      }
      current = match kind {
        K::AsExpression => {
          let ty = self.parse_type_mode(ParseTypeMode::AsExpression, 0)?;
          self.node(K::AsExpression, &[current, operator, ty])
        }
        K::IsExpression => self.parse_is_expression(current, operator)?,
        K::SwitchExpression => self.parse_switch_expression(current, operator)?,
        K::WithExpression => self.parse_with_expression(current, operator)?,
        K::RangeExpression => {
          let right = if self.can_start_expression() {
            self.parse_sub_expression(Precedence::Range)?
          } else {
            Elem::ABSENT
          };
          self.node(K::RangeExpression, &[current, operator, right])
        }
        kind if is_assignment_expression(kind) => {
          self.parse_assignment_expression(kind, current, operator)?
        }
        kind => {
          let right = self.parse_sub_expression(new)?;
          self.node(kind, &[current, operator, right])
        }
      };
    }
    if self.kind() == K::QuestionToken && precedence <= Precedence::Conditional {
      return self.parse_conditional_expression(current);
    }
    Ok(current)
  }

  /// Roslyn's `GetExpressionOperatorTokenKindAndExpressionKind`.
  fn operator_kinds(&self) -> (K, K) {
    if self.is_at_dot_dot() {
      return (K::DotDotToken, K::RangeExpression);
    }
    let mut token = self.ckind();
    if token == K::GreaterThanToken {
      token = self.merged_operator_kind();
    }
    let binary = binary_expression(token);
    if binary != K::None {
      return (token, binary);
    }
    let assignment = assignment_expression(token);
    if assignment != K::None {
      return (token, assignment);
    }
    if token == K::SwitchKeyword && self.peek_kind(1) == K::OpenBraceToken {
      return (token, K::SwitchExpression);
    }
    if token == K::WithKeyword && self.peek_kind(1) == K::OpenBraceToken {
      return (token, K::WithExpression);
    }
    (K::None, K::None)
  }

  /// Roslyn's `EatExpressionOperatorToken`.
  fn eat_operator(&mut self, token: K) -> PResult<Elem> {
    if token == K::DotDotToken {
      return self.eat_dot_dot();
    }
    Ok(self.eat_merged(token))
  }

  /// Roslyn's `ParseAssignmentExpression`.
  fn parse_assignment_expression(&mut self, kind: K, left: Elem, operator: Elem) -> PResult<Elem> {
    let right = if kind == K::SimpleAssignmentExpression
      && self.kind() == K::RefKeyword
      && !self.is_possible_lambda_expression(Precedence::Expression)
    {
      let keyword = self.eat();
      let expression = self.parse_expression_core()?;
      self.node(K::RefExpression, &[keyword, expression])
    } else {
      self.parse_sub_expression(Precedence::Expression)?
    };
    Ok(self.node(kind, &[left, operator, right]))
  }

  /// The `consumeConditionalExpression` of `ParseExpressionContinued`.
  fn parse_conditional_expression(&mut self, condition: Elem) -> PResult<Elem> {
    let question = self.eat();
    let after_question = self.reset_point();
    let first_node = self.tree.nodes.len();
    let mut when_true = self.parse_possible_ref_expression()?;
    if self.kind() != K::ColonToken
      && !self.force_conditional_access
      && self.contains_ternary_collection(first_node)
    {
      self.reset(&after_question);
      self.force_conditional_access = true;
      let retry = self.parse_possible_ref_expression();
      self.force_conditional_access = false;
      when_true = retry?;
      if self.kind() != K::ColonToken {
        self.reset(&after_question);
        when_true = self.parse_possible_ref_expression()?;
      }
    }
    let colon = self.expect(K::ColonToken)?;
    let when_false = self.parse_possible_ref_expression()?;
    self.release(after_question)?;
    Ok(self.node(K::ConditionalExpression, &[condition, question, when_true, colon, when_false]))
  }

  /// The `containsTernaryCollectionToReinterpret` of `ParseExpressionContinued`, over the nodes made since `first`.
  fn contains_ternary_collection(&self, first: usize) -> bool {
    (first..self.tree.nodes.len()).any(|node| {
      let data = &self.tree.nodes[node];
      if data.kind != K::ConditionalExpression {
        return false;
      }
      let when_true = self.tree.slots[data.first_slot as usize + 2];
      self
        .first_token(when_true)
        .is_some_and(|token| self.tree.tokens[token as usize].kind == K::OpenBracketToken)
    })
  }

  /// Roslyn's `ParseDeclarationExpression`.
  fn parse_declaration_expression(&mut self, mode: ParseTypeMode, scoped: bool) -> PResult<Elem> {
    let scoped = if scoped { self.expect_contextual(K::ScopedKeyword)? } else { Elem::ABSENT };
    let mut ty = self.parse_type_mode(mode, 0)?;
    if !scoped.is_absent() {
      ty = self.node(K::ScopedType, &[scoped, ty]);
    }
    let designation = self.parse_designation(false)?;
    Ok(self.node(K::DeclarationExpression, &[ty, designation]))
  }

  /// Roslyn's `ParseIsExpression`.
  fn parse_is_expression(&mut self, left: Elem, operator: Elem) -> PResult<Elem> {
    let node = self.parse_type_or_pattern_for_is_operator()?;
    if super::patterns::is_pattern_kind(self.kind_of(node)) {
      return Ok(self.node(K::IsPatternExpression, &[left, operator, node]));
    }
    Ok(self.node(K::IsExpression, &[left, operator, node]))
  }

  // ───────────────────────────── declarations ─────────────────────────────

  /// Roslyn's `ParseExpressionOrDeclaration`.
  pub(super) fn parse_expression_or_declaration(
    &mut self,
    mode: ParseTypeMode,
    permit_tuple: bool,
  ) -> PResult<Elem> {
    match self.is_possible_declaration_expression(mode, permit_tuple) {
      Some(scoped) => self.parse_declaration_expression(mode, scoped),
      None => self.parse_sub_expression(Precedence::Expression),
    }
  }

  /// Roslyn's `IsPossibleDeclarationExpression`: whether it is, and is scoped.
  fn is_possible_declaration_expression(
    &mut self,
    mode: ParseTypeMode,
    permit_tuple: bool,
  ) -> Option<bool> {
    if self.in_async && self.ckind() == K::AwaitKeyword {
      return None;
    }
    self.lookahead(|p| {
      if p.ckind() == K::ScopedKeyword {
        let start = p.checkpoint();
        p.skip();
        if p.scan_type(false) != ScanTypeFlags::NotType && p.kind() == K::IdentifierToken {
          match mode {
            ParseTypeMode::FirstElementOfPossibleTupleLiteral => {
              if p.peek_kind(1) == K::CommaToken {
                return Some(true);
              }
            }
            ParseTypeMode::AfterTupleComma => {
              if matches!(p.peek_kind(1), K::CommaToken | K::CloseParenToken) {
                return Some(true);
              }
            }
            _ => return Some(true),
          }
        }
        p.rewind(&start);
      }
      let var = p.is_var_type();
      let (scan, last) = p.scan_type_last(mode);
      if scan == ScanTypeFlags::NotType {
        return None;
      }
      if !p.scan_designation(permit_tuple && (var || is_predefined_type(last))) {
        return None;
      }
      let possible = match mode {
        ParseTypeMode::FirstElementOfPossibleTupleLiteral => p.kind() == K::CommaToken,
        ParseTypeMode::AfterTupleComma => matches!(p.kind(), K::CommaToken | K::CloseParenToken),
        _ => true,
      };
      possible.then_some(false)
    })
  }

  /// Roslyn's `IsVarType`.
  fn is_var_type(&self) -> bool {
    self.kind() == K::IdentifierToken
      && self.ckind() == K::VarKeyword
      && !matches!(
        self.peek_kind(1),
        K::DotToken
          | K::ColonColonToken
          | K::OpenBracketToken
          | K::AsteriskToken
          | K::QuestionToken
          | K::LessThanToken
      )
  }

  /// Roslyn's `ScanDesignation`.
  pub(super) fn scan_designation(&mut self, permit_tuple: bool) -> bool {
    if self.out_of_stack() {
      return false;
    }
    match self.kind() {
      K::IdentifierToken => {
        let result = self.is_true_identifier();
        self.skip();
        result
      }
      K::OpenParenToken if permit_tuple => {
        let mut comma = false;
        loop {
          self.skip();
          if !self.scan_designation(true) {
            return false;
          }
          match self.kind() {
            K::CloseParenToken => {
              self.skip();
              return comma;
            }
            K::CommaToken => comma = true,
            _ => return false,
          }
        }
      }
      _ => false,
    }
  }

  /// Roslyn's `ParseDesignation`.
  pub(super) fn parse_designation(&mut self, for_pattern: bool) -> PResult<Elem> {
    if self.kind() != K::OpenParenToken {
      return self.parse_simple_designation();
    }
    self.enter()?;
    let result = (|| {
      let open = self.eat();
      let mark = self.mark();
      let done = if for_pattern {
        self.kind() == K::CloseParenToken
      } else {
        let designation = self.parse_designation(false)?;
        self.push(designation);
        let comma = self.expect(K::CommaToken)?;
        self.push(comma);
        false
      };
      if !done {
        loop {
          let designation = self.parse_designation(for_pattern)?;
          self.push(designation);
          if self.kind() != K::CommaToken {
            break;
          }
          let comma = self.eat();
          self.push(comma);
        }
      }
      let variables = self.list(mark);
      let close = self.expect(K::CloseParenToken)?;
      Ok(self.node(K::ParenthesizedVariableDesignation, &[open, variables, close]))
    })();
    self.leave();
    result
  }

  /// Roslyn's `ParseSimpleDesignation`.
  pub(super) fn parse_simple_designation(&mut self) -> PResult<Elem> {
    if self.ckind() == K::UnderscoreToken {
      let underscore = self.eat_as(K::UnderscoreToken);
      return Ok(self.node(K::DiscardDesignation, &[underscore]));
    }
    let identifier = self.expect(K::IdentifierToken)?;
    Ok(self.node(K::SingleVariableDesignation, &[identifier]))
  }

  /// Roslyn's `ParseWhenClause`.
  pub(super) fn parse_when_clause(&mut self, precedence: Precedence) -> PResult<Elem> {
    if self.ckind() != K::WhenKeyword {
      return Ok(Elem::ABSENT);
    }
    let when = self.eat_as(K::WhenKeyword);
    let condition = self.parse_sub_expression(precedence)?;
    Ok(self.node(K::WhenClause, &[when, condition]))
  }

  /// Roslyn's `IsPossibleDeconstructionLeft`.
  fn is_possible_deconstruction_left(&mut self, precedence: Precedence) -> bool {
    if precedence > Precedence::Expression
      || (self.peek_kind(1) != K::OpenParenToken && !self.pending_error())
      || !((self.kind() == K::IdentifierToken && self.ckind() == K::VarKeyword)
        || is_predefined_type(self.kind()))
    {
      return false;
    }
    self.lookahead(|p| {
      p.skip();
      p.kind() == K::OpenParenToken && p.scan_designator() && p.kind() == K::EqualsToken
    })
  }

  /// Roslyn's `ScanDesignator`.
  fn scan_designator(&mut self) -> bool {
    if self.out_of_stack() {
      return false;
    }
    match self.kind() {
      K::IdentifierToken => {
        if !self.is_true_identifier() {
          return false;
        }
        self.skip();
        true
      }
      K::OpenParenToken => loop {
        self.skip();
        if !self.scan_designator() {
          return false;
        }
        match self.kind() {
          K::CommaToken => {}
          K::CloseParenToken => {
            self.skip();
            return true;
          }
          _ => return false,
        }
      },
      _ => false,
    }
  }

  // ───────────────────────────── primary expressions ─────────────────────────────

  /// Roslyn's `ParsePrimaryExpression`.
  fn parse_primary_expression(&mut self, precedence: Precedence) -> PResult<Elem> {
    let expression = self.parse_primary_expression_without_postfix(precedence)?;
    self.parse_postfix_expression(expression)
  }

  fn parse_primary_expression_without_postfix(&mut self, precedence: Precedence) -> PResult<Elem> {
    let kind = self.kind();
    match kind {
      K::TypeOfKeyword => {
        let keyword = self.eat();
        let open = self.expect(K::OpenParenToken)?;
        let ty = self.parse_type_or_void()?;
        let close = self.expect(K::CloseParenToken)?;
        Ok(self.node(K::TypeOfExpression, &[keyword, open, ty, close]))
      }
      K::DefaultKeyword => {
        let keyword = self.eat();
        if self.kind() != K::OpenParenToken {
          return Ok(self.node(K::DefaultLiteralExpression, &[keyword]));
        }
        let open = self.eat();
        let ty = self.parse_type(0)?;
        let close = self.expect(K::CloseParenToken)?;
        Ok(self.node(K::DefaultExpression, &[keyword, open, ty, close]))
      }
      K::SizeOfKeyword => {
        let keyword = self.eat();
        let open = self.expect(K::OpenParenToken)?;
        let ty = self.parse_type(0)?;
        let close = self.expect(K::CloseParenToken)?;
        Ok(self.node(K::SizeOfExpression, &[keyword, open, ty, close]))
      }
      K::MakeRefKeyword
      | K::RefTypeKeyword
      | K::CheckedKeyword
      | K::UncheckedKeyword
      | K::UnsafeKeyword => {
        let node = match kind {
          K::MakeRefKeyword => K::MakeRefExpression,
          K::RefTypeKeyword => K::RefTypeExpression,
          K::CheckedKeyword => K::CheckedExpression,
          K::UncheckedKeyword => K::UncheckedExpression,
          _ => K::UnsafeExpression,
        };
        let keyword = self.eat();
        let open = self.expect(K::OpenParenToken)?;
        let expression = self.parse_expression_core()?;
        let close = self.expect(K::CloseParenToken)?;
        Ok(self.node(node, &[keyword, open, expression, close]))
      }
      K::RefValueKeyword => {
        let keyword = self.eat();
        let open = self.expect(K::OpenParenToken)?;
        let expression = self.parse_sub_expression(Precedence::Expression)?;
        let comma = self.expect(K::CommaToken)?;
        let ty = self.parse_type(0)?;
        let close = self.expect(K::CloseParenToken)?;
        Ok(self.node(K::RefValueExpression, &[keyword, open, expression, comma, ty, close]))
      }
      K::ColonColonToken => {
        self.error("Identifier expected")?;
        self.parse_alias_qualified_name(name_options::IN_EXPRESSION)
      }
      K::EqualsGreaterThanToken => self.parse_lambda_expression(),
      K::StaticKeyword => {
        if self.is_possible_anonymous_method_expression() {
          self.parse_anonymous_method_expression()
        } else if self.is_possible_lambda_expression(precedence) {
          self.parse_lambda_expression()
        } else {
          self.error("Invalid expression term 'static'")?;
          self.eat();
          self.missing_identifier_name()
        }
      }
      K::IdentifierToken => {
        if !self.is_true_identifier() {
          self.error("Invalid expression term")?;
          self.eat();
          return self.missing_identifier_name();
        }
        if self.ckind() == K::AsyncKeyword && self.is_possible_anonymous_method_expression() {
          return self.parse_anonymous_method_expression();
        }
        if self.is_possible_lambda_expression(precedence) {
          let lambda = self.try_parse_lambda_expression()?;
          if !lambda.is_absent() {
            return Ok(lambda);
          }
        }
        if self.ckind() == K::FieldKeyword
          && self.in_field_keyword
          && self.peek_kind(1) != K::ColonColonToken
        {
          let keyword = self.eat_as(K::FieldKeyword);
          return Ok(self.node(K::FieldExpression, &[keyword]));
        }
        self.parse_alias_qualified_name(name_options::IN_EXPRESSION)
      }
      K::OpenBracketToken => {
        if self.is_possible_lambda_expression(precedence) {
          self.parse_lambda_expression()
        } else {
          self.parse_collection_expression()
        }
      }
      K::ThisKeyword => Ok(self.leaf(K::ThisExpression)),
      K::BaseKeyword => Ok(self.leaf(K::BaseExpression)),
      K::ArgListKeyword
      | K::FalseKeyword
      | K::TrueKeyword
      | K::NullKeyword
      | K::NumericLiteralToken
      | K::StringLiteralToken
      | K::Utf8StringLiteralToken
      | K::CharacterLiteralToken
      | K::SingleLineRawStringLiteralToken
      | K::Utf8SingleLineRawStringLiteralToken
      | K::MultiLineRawStringLiteralToken
      | K::Utf8MultiLineRawStringLiteralToken => Ok(self.leaf(literal_expression(kind))),
      K::InterpolatedStringToken => self.parse_interpolated_string(),
      K::OpenParenToken => {
        if self.is_possible_lambda_expression(precedence) {
          let lambda = self.try_parse_lambda_expression()?;
          if !lambda.is_absent() {
            return Ok(lambda);
          }
        }
        self.parse_cast_or_paren_expression_or_tuple()
      }
      K::NewKeyword => self.parse_new_expression(),
      K::StackAllocKeyword => self.parse_stackalloc_expression(),
      K::DelegateKeyword => {
        if self.is_possible_lambda_expression(precedence) {
          self.parse_lambda_expression()
        } else {
          self.parse_anonymous_method_expression()
        }
      }
      K::RefKeyword => {
        if self.is_possible_lambda_expression(precedence) {
          return self.parse_lambda_expression();
        }
        self.error("Invalid expression term 'ref'")?;
        let keyword = self.eat();
        let expression = self.parse_expression_core()?;
        Ok(self.node(K::RefExpression, &[keyword, expression]))
      }
      _ => {
        if is_predefined_type(kind) {
          if self.is_possible_lambda_expression(precedence) {
            return self.parse_lambda_expression();
          }
          let token = self.eat();
          let ty = self.node(K::PredefinedType, &[token]);
          if self.kind() != K::DotToken || kind == K::VoidKeyword {
            self.error("Invalid expression term")?;
          }
          return Ok(ty);
        }
        self.error(if kind == K::EndOfFileToken {
          "Expression expected"
        } else {
          "Invalid expression term"
        })?;
        self.missing_identifier_name()
      }
    }
  }

  /// The `parsePostFixExpression` of `ParsePrimaryExpression`.
  fn parse_postfix_expression(&mut self, expression: Elem) -> PResult<Elem> {
    let mut expression = expression;
    loop {
      expression = match self.kind() {
        K::OpenParenToken => {
          let arguments = self.parse_parenthesized_argument_list()?;
          self.node(K::InvocationExpression, &[expression, arguments])
        }
        K::OpenBracketToken => {
          let arguments = self.parse_bracketed_argument_list()?;
          self.node(K::ElementAccessExpression, &[expression, arguments])
        }
        K::PlusPlusToken => {
          let operator = self.eat();
          self.node(K::PostIncrementExpression, &[expression, operator])
        }
        K::MinusMinusToken => {
          let operator = self.eat();
          self.node(K::PostDecrementExpression, &[expression, operator])
        }
        K::ColonColonToken => {
          self.error("Unexpected '::'")?;
          self.eat();
          expression
        }
        K::MinusGreaterThanToken => {
          let operator = self.eat();
          let name = self.parse_simple_name(name_options::IN_EXPRESSION)?;
          self.node(K::PointerMemberAccessExpression, &[expression, operator, name])
        }
        K::DotToken if !self.is_at_dot_dot() => {
          let dot = *self.cur();
          if self.ends_line(&dot)
            && self.peek_kind(1) == K::IdentifierToken
            && self.peek_ckind(2) == K::IdentifierToken
          {
            let operator = self.eat();
            self.error("Identifier expected")?;
            let name = self.missing_identifier_name()?;
            return Ok(self.node(K::SimpleMemberAccessExpression, &[expression, operator, name]));
          }
          let operator = self.eat();
          let name = self.parse_simple_name(name_options::IN_EXPRESSION)?;
          self.node(K::SimpleMemberAccessExpression, &[expression, operator, name])
        }
        K::QuestionToken => match self.try_parse_conditional_access(expression)? {
          Some(access) => access,
          None => return Ok(expression),
        },
        K::ExclamationToken => {
          let operator = self.eat();
          self.node(K::SuppressNullableWarningExpression, &[expression, operator])
        }
        _ => return Ok(expression),
      };
    }
  }

  /// Roslyn's `TryParseConditionalAccessExpression`.
  fn try_parse_conditional_access(&mut self, expression: Elem) -> PResult<Option<Elem>> {
    if self.kind() != K::QuestionToken {
      return Ok(None);
    }
    let next = *self.peek(1);
    let binding = if next.kind == K::DotToken
      && !(self.peek_kind(2) == K::DotToken && no_trivia_between(&next, self.peek(2)))
    {
      let question = self.eat();
      let dot = self.eat();
      let name = self.parse_simple_name(name_options::IN_EXPRESSION)?;
      (question, self.node(K::MemberBindingExpression, &[dot, name]))
    } else if next.kind == K::OpenBracketToken
      && (self.force_conditional_access
        || self.lookahead(|p| {
          p.skip();
          p.parse_possible_ref_expression().is_ok() && p.kind() != K::ColonToken
        }))
    {
      let question = self.eat();
      let arguments = self.parse_bracketed_argument_list()?;
      (question, self.node(K::ElementBindingExpression, &[arguments]))
    } else {
      return Ok(None);
    };
    let (question, binding) = binding;
    let when_not_null = self.parse_when_not_null(binding)?;
    Ok(Some(self.node(K::ConditionalAccessExpression, &[expression, question, when_not_null])))
  }

  /// The `parseWhenNotNull` of `TryParseConditionalAccessExpression`.
  fn parse_when_not_null(&mut self, expression: Elem) -> PResult<Elem> {
    let mut expression = expression;
    loop {
      let point = self.checkpoint();
      let before = expression;
      while self.kind() == K::ExclamationToken {
        let operator = self.eat();
        expression = self.node(K::SuppressNullableWarningExpression, &[expression, operator]);
      }
      match self.kind() {
        K::OpenParenToken => {
          let arguments = self.parse_parenthesized_argument_list()?;
          expression = self.node(K::InvocationExpression, &[expression, arguments]);
          continue;
        }
        K::OpenBracketToken => {
          let arguments = self.parse_bracketed_argument_list()?;
          expression = self.node(K::ElementAccessExpression, &[expression, arguments]);
          continue;
        }
        K::DotToken => {
          let operator = self.eat();
          let name = self.parse_simple_name(name_options::IN_EXPRESSION)?;
          expression = self.node(K::SimpleMemberAccessExpression, &[expression, operator, name]);
          continue;
        }
        _ => {}
      }
      if let Some(access) = self.try_parse_conditional_access(expression)? {
        return Ok(access);
      }
      let (token, kind) = self.operator_kinds();
      if assignment_expression(token) != K::None {
        let operator = self.eat_operator(token)?;
        return self.parse_assignment_expression(kind, expression, operator);
      }
      self.rewind(&point);
      return Ok(before);
    }
  }

  // ───────────────────────────── arguments ─────────────────────────────

  /// Roslyn's `ParseParenthesizedArgumentList`.
  pub(super) fn parse_parenthesized_argument_list(&mut self) -> PResult<Elem> {
    if self.kind() == K::OpenParenToken && self.peek_kind(1) == K::CloseParenToken {
      let open = self.eat();
      let close = self.eat();
      return Ok(self.node(K::ArgumentList, &[open, Elem::ABSENT, close]));
    }
    let (open, arguments, close) =
      self.parse_argument_list(K::OpenParenToken, K::CloseParenToken)?;
    Ok(self.node(K::ArgumentList, &[open, arguments, close]))
  }

  /// Roslyn's `ParseBracketedArgumentList`.
  pub(super) fn parse_bracketed_argument_list(&mut self) -> PResult<Elem> {
    let (open, arguments, close) =
      self.parse_argument_list(K::OpenBracketToken, K::CloseBracketToken)?;
    Ok(self.node(K::BracketedArgumentList, &[open, arguments, close]))
  }

  fn parse_argument_list(&mut self, open: K, close: K) -> PResult<(Elem, Elem, Elem)> {
    let indexer = open == K::OpenBracketToken;
    let open = self.eat_bracket(open)?;
    let save = self.term;
    self.term |= term::IS_END_OF_ARGUMENT_LIST;
    let arguments = if self.kind() != close && self.kind() != K::SemicolonToken {
      self.parse_comma_list(
        close,
        false,
        false,
        |p| p.is_possible_argument_expression(),
        move |p| p.parse_argument_expression(indexer),
      )
    } else if indexer && self.kind() == close {
      let mark = self.mark();
      self.parse_argument_expression(indexer).map(|argument| {
        self.push(argument);
        self.list(mark)
      })
    } else {
      Ok(Elem::ABSENT)
    };
    self.term = save;
    let arguments = arguments?;
    let close = self.eat_bracket(close)?;
    Ok((open, arguments, close))
  }

  /// A `(` or `[`, or `)` or `]`, as `kind`: an error if it is the other.
  fn eat_bracket(&mut self, kind: K) -> PResult<Elem> {
    let current = self.kind();
    let other = matches!(
      (kind, current),
      (K::OpenParenToken, K::OpenBracketToken)
        | (K::OpenBracketToken, K::OpenParenToken)
        | (K::CloseParenToken, K::CloseBracketToken)
        | (K::CloseBracketToken, K::CloseParenToken)
    );
    if other {
      self.error("Unexpected token")?;
      return Ok(self.eat_as(kind));
    }
    self.expect(kind)
  }

  /// Roslyn's `IsPossibleArgumentExpression`.
  fn is_possible_argument_expression(&mut self) -> bool {
    matches!(self.kind(), K::RefKeyword | K::OutKeyword | K::InKeyword)
      || self.is_possible_expression()
  }

  /// Roslyn's `ParseArgumentExpression`.
  fn parse_argument_expression(&mut self, indexer: bool) -> PResult<Elem> {
    let name_colon = if self.kind() == K::IdentifierToken && self.peek_kind(1) == K::ColonToken {
      let name = self.parse_identifier_name()?;
      let colon = self.eat();
      self.node(K::NameColon, &[name, colon])
    } else {
      Elem::ABSENT
    };
    let ref_kind = if matches!(self.kind(), K::RefKeyword | K::OutKeyword | K::InKeyword)
      && !(self.kind() == K::RefKeyword
        && self.is_possible_lambda_expression(Precedence::Expression))
    {
      self.eat()
    } else {
      Elem::ABSENT
    };
    let expression = if (indexer && matches!(self.kind(), K::CommaToken | K::CloseBracketToken))
      || self.kind() == K::CommaToken
    {
      self.error("Value expected")?;
      self.missing_identifier_name()?
    } else if self.kind_of(ref_kind) == K::OutKeyword {
      self.parse_expression_or_declaration(ParseTypeMode::Normal, false)?
    } else {
      self.parse_sub_expression(Precedence::Expression)?
    };
    Ok(self.node(K::Argument, &[name_colon, ref_kind, expression]))
  }

  // ───────────────────────────── casts, parentheses and tuples ─────────────────────────────

  /// Roslyn's `ParseCastOrParenExpressionOrTuple`.
  fn parse_cast_or_paren_expression_or_tuple(&mut self) -> PResult<Elem> {
    let cast =
      self.lookahead(|p| p.scan_cast(false, false) && !p.is_current_token_query_keyword_in_query());
    if cast {
      let open = self.eat();
      let ty = self.parse_type(0)?;
      let close = self.expect(K::CloseParenToken)?;
      let expression = self.parse_sub_expression(Precedence::Cast)?;
      return Ok(self.node(K::CastExpression, &[open, ty, close, expression]));
    }
    let open = self.eat();
    let expression = self
      .parse_expression_or_declaration(ParseTypeMode::FirstElementOfPossibleTupleLiteral, true)?;
    if self.kind() == K::CommaToken {
      let argument = self.node(K::Argument, &[Elem::ABSENT, Elem::ABSENT, expression]);
      return self.parse_tuple_expression_tail(open, argument);
    }
    if self.kind_of(expression) == K::IdentifierName && self.kind() == K::ColonToken {
      let colon = self.eat();
      let name_colon = self.node(K::NameColon, &[expression, colon]);
      let value = self
        .parse_expression_or_declaration(ParseTypeMode::FirstElementOfPossibleTupleLiteral, true)?;
      let argument = self.node(K::Argument, &[name_colon, Elem::ABSENT, value]);
      return self.parse_tuple_expression_tail(open, argument);
    }
    let close = self.expect(K::CloseParenToken)?;
    Ok(self.node(K::ParenthesizedExpression, &[open, expression, close]))
  }

  /// Roslyn's `ParseTupleExpressionTail`.
  fn parse_tuple_expression_tail(&mut self, open: Elem, first: Elem) -> PResult<Elem> {
    let mark = self.mark();
    self.push(first);
    let mut count = 1;
    while self.kind() == K::CommaToken {
      let comma = self.eat();
      self.push(comma);
      let expression =
        self.parse_expression_or_declaration(ParseTypeMode::AfterTupleComma, true)?;
      let argument =
        if self.kind_of(expression) == K::IdentifierName && self.kind() == K::ColonToken {
          let colon = self.eat();
          let name_colon = self.node(K::NameColon, &[expression, colon]);
          let value = self.parse_expression_or_declaration(ParseTypeMode::AfterTupleComma, true)?;
          self.node(K::Argument, &[name_colon, Elem::ABSENT, value])
        } else {
          self.node(K::Argument, &[Elem::ABSENT, Elem::ABSENT, expression])
        };
      self.push(argument);
      count += 1;
    }
    if count < 2 {
      self.error("Tuple must contain at least two elements")?;
    }
    let arguments = self.list(mark);
    let close = self.expect(K::CloseParenToken)?;
    Ok(self.node(K::TupleExpression, &[open, arguments, close]))
  }

  /// Roslyn's `ScanCast`, which moves on.
  pub(super) fn scan_cast(&mut self, for_pattern: bool, in_switch_arm: bool) -> bool {
    if self.kind() != K::OpenParenToken {
      return false;
    }
    self.skip();
    let ty = self.scan_type(for_pattern);
    if ty == ScanTypeFlags::NotType || self.kind() != K::CloseParenToken {
      return false;
    }
    self.skip();
    if for_pattern && self.kind() == K::IdentifierToken {
      if self.is_binary_pattern() {
        return false;
      }
      return !(in_switch_arm && self.ckind() == K::WhenKeyword);
    }
    match ty {
      ScanTypeFlags::PointerOrMultiplication
      | ScanTypeFlags::NullableType
      | ScanTypeFlags::MustBeType
      | ScanTypeFlags::AliasQualifiedName => {
        !for_pattern
          || match self.kind() {
            K::PlusToken | K::MinusToken | K::AmpersandToken | K::AsteriskToken => true,
            K::DotToken if self.is_at_dot_dot() => true,
            kind => can_follow_cast(kind),
          }
      }
      ScanTypeFlags::GenericTypeOrMethod | ScanTypeFlags::TupleType => {
        self.kind() == K::OpenBracketToken || can_follow_cast(self.kind())
      }
      ScanTypeFlags::GenericTypeOrExpression | ScanTypeFlags::NonGenericTypeOrExpression => {
        (self.kind() == K::OpenBracketToken && self.peek_kind(1) == K::CloseBracketToken)
          || can_follow_cast(self.kind())
      }
      ScanTypeFlags::NotType => false,
    }
  }

  /// The `isBinaryPattern` of `ScanCast`.
  fn is_binary_pattern(&mut self) -> bool {
    let is_keyword = |p: &Self| matches!(p.ckind(), K::OrKeyword | K::AndKeyword);
    if !is_keyword(self) {
      return false;
    }
    let mut operator = true;
    self.skip();
    while is_keyword(self) {
      operator = !operator;
      self.skip();
    }
    operator == self.is_possible_subpattern_element()
  }
}
