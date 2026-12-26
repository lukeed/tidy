//! Names and types: Roslyn's `ParseQualifiedName`, `ParseSimpleName`, `ScanTypeArgumentList`, `ScanType`,
//! `ParseType` and the like, and identifiers.

use super::lexer::Lexed;
use super::member_parts::is_query_contextual_keyword;
use super::members::is_predefined_type;
use super::parser::{K, PResult, Parser, term};
use crate::csharp::syntax::Elem;

/// Roslyn's `NameOptions`.
pub(super) mod name_options {
  pub(in super::super) const IN_EXPRESSION: u32 = 1 << 0;
  pub(in super::super) const IN_TYPE_LIST: u32 = 1 << 1;
  pub(in super::super) const POSSIBLE_PATTERN: u32 = 1 << 2;
  pub(in super::super) const AFTER_IS: u32 = 1 << 3;
  pub(in super::super) const DEFINITE_PATTERN: u32 = 1 << 4;
  pub(in super::super) const AFTER_OUT: u32 = 1 << 5;
  pub(in super::super) const AFTER_TUPLE_COMMA: u32 = 1 << 6;
  pub(in super::super) const FIRST_ELEMENT_OF_POSSIBLE_TUPLE_LITERAL: u32 = 1 << 7;
}

use name_options as opt;

/// Roslyn's `ScanTypeFlags`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ScanTypeFlags {
  NotType,
  MustBeType,
  GenericTypeOrMethod,
  GenericTypeOrExpression,
  NonGenericTypeOrExpression,
  AliasQualifiedName,
  NullableType,
  PointerOrMultiplication,
  TupleType,
}

/// Roslyn's `ParseTypeMode`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ParseTypeMode {
  Normal,
  Parameter,
  AfterIs,
  DefinitePattern,
  AfterRef,
  AfterTupleComma,
  AsExpression,
  NewExpression,
  FirstElementOfPossibleTupleLiteral,
}

/// Roslyn's `ScanTypeArgumentListKind`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeArguments {
  Not,
  Possible,
  Definite,
}

impl Parser<'_> {
  // ───────────────────────────── identifiers ─────────────────────────────

  /// Roslyn's `IsTrueIdentifier()`: an identifier that isn't a contextual keyword where it would be one.
  #[inline]
  pub(super) fn is_true_identifier(&mut self) -> bool {
    if self.kind() != K::IdentifierToken {
      return false;
    }
    // Only contextual keywords can be anything but identifiers.
    self.ckind() == K::IdentifierToken
      || (!self.is_current_token_definitely_partial_modifier(false)
        && !self.is_current_token_query_keyword_in_query()
        && !self.is_current_token_where_of_constraint_clause())
  }

  pub(super) fn is_current_token_query_keyword_in_query(&self) -> bool {
    self.in_query && is_query_contextual_keyword(self.ckind())
  }

  /// Roslyn's `ParseIdentifierToken`.
  pub(super) fn parse_identifier_token(&mut self) -> PResult<Elem> {
    if self.kind() != K::IdentifierToken {
      return self.missing(K::IdentifierToken);
    }
    if self.ckind() == K::IdentifierToken {
      return Ok(self.eat());
    }
    if self.is_current_token_definitely_partial_modifier(false)
      || self.is_current_token_query_keyword_in_query()
    {
      self.error("Invalid expression term")?;
      return self.zero_width(K::IdentifierToken);
    }
    if self.in_async && self.ckind() == K::AwaitKeyword {
      self
        .error("Cannot use 'await' as an identifier within an async method or lambda expression")?;
    }
    Ok(self.eat_as(K::IdentifierToken))
  }

  /// Roslyn's `ParseIdentifierName`.
  pub(super) fn parse_identifier_name(&mut self) -> PResult<Elem> {
    let identifier = self.parse_identifier_token()?;
    Ok(self.node(K::IdentifierName, &[identifier]))
  }

  /// Roslyn's `CreateMissingIdentifierName`, for errors.
  pub(super) fn missing_identifier_name(&mut self) -> PResult<Elem> {
    let identifier = self.zero_width(K::IdentifierToken)?;
    Ok(self.node(K::IdentifierName, &[identifier]))
  }

  /// A token of no width and no trivia before the current token's trivia: Roslyn's `SyntaxFactory.Token(kind)`.
  pub(super) fn zero_width(&mut self, kind: K) -> PResult<Elem> {
    Ok(self.zero_width_token(kind))
  }

  pub(super) fn zero_width_token(&mut self, kind: K) -> Elem {
    let token = *self.cur();
    let start = if token.trailing > token.leading {
      self.tree.trivia[token.leading as usize].start
    } else {
      token.start
    };
    let empty = token.leading;
    Elem::token(self.tree.add_token(kind, start, 0, empty, empty, empty))
  }

  /// Roslyn's `IsDefiniteScopedModifier`.
  pub(super) fn is_definite_scoped_modifier(
    &mut self,
    function_pointer: bool,
    lambda: bool,
  ) -> bool {
    if self.ckind() != K::ScopedKeyword {
      return false;
    }
    if lambda {
      return true;
    }
    self.lookahead(|p| {
      p.skip();
      if super::member_parts::is_parameter_modifier_excluding_scoped(p.kind()) {
        return true;
      }
      if p.scan_type(false) == ScanTypeFlags::NotType {
        return false;
      }
      if function_pointer {
        matches!(p.kind(), K::CommaToken | K::GreaterThanToken)
      } else {
        p.kind() == K::IdentifierToken
      }
    })
  }

  /// Roslyn's `ParsePossibleScopedKeyword`.
  pub(super) fn parse_possible_scoped_keyword(
    &mut self,
    function_pointer: bool,
    lambda: bool,
  ) -> PResult<Elem> {
    if self.is_definite_scoped_modifier(function_pointer, lambda) {
      return self.expect_contextual(K::ScopedKeyword);
    }
    Ok(Elem::ABSENT)
  }

  /// Moves past the current token without adding it to the tree: for scans, which go back.
  pub(super) fn skip(&mut self) {
    if self.kind() != K::EndOfFileToken {
      self.seek(self.pos() + 1);
    }
  }

  // ───────────────────────────── names ─────────────────────────────

  /// Roslyn's `ParseSimpleName`.
  pub(super) fn parse_simple_name(&mut self, options: u32) -> PResult<Elem> {
    if self.ckind() == K::IdentifierToken && self.peek_kind(1) != K::LessThanToken {
      let id = self.eat();
      return Ok(self.node(K::IdentifierName, &[id]));
    }
    let id = self.parse_identifier_token()?;
    if self.is_missing_token(id) {
      return Ok(self.node(K::IdentifierName, &[id]));
    }
    if self.kind() == K::LessThanToken {
      let kind = self.lookahead(|p| p.scan_type_argument_list(options));
      if kind == TypeArguments::Definite
        || (kind == TypeArguments::Possible && options & opt::IN_TYPE_LIST != 0)
      {
        let arguments = self.parse_type_argument_list()?;
        return Ok(self.node(K::GenericName, &[id, arguments]));
      }
    }
    Ok(self.node(K::IdentifierName, &[id]))
  }

  /// Whether a token in the tree is missing: of no width, where it should have one.
  pub(super) fn is_missing_token(&self, elem: Elem) -> bool {
    elem.as_token().is_some_and(|it| {
      let data = &self.tree.tokens[it as usize];
      data.len == 0
        && !matches!(
          data.kind,
          K::EndOfFileToken | K::OmittedTypeArgumentToken | K::OmittedArraySizeExpressionToken
        )
    })
  }

  /// Roslyn's `ScanTypeArgumentList`.
  fn scan_type_argument_list(&mut self, options: u32) -> TypeArguments {
    if self.kind() != K::LessThanToken {
      return TypeArguments::Not;
    }
    if options & opt::IN_EXPRESSION == 0 {
      return TypeArguments::Definite;
    }
    let (flags, definite) = self.scan_possible_type_argument_list();
    if flags == ScanTypeFlags::NotType {
      return TypeArguments::Not;
    }
    if definite {
      return TypeArguments::Definite;
    }
    match self.kind() {
      K::OpenParenToken
      | K::CloseParenToken
      | K::CloseBracketToken
      | K::CloseBraceToken
      | K::ColonToken
      | K::SemicolonToken
      | K::CommaToken
      | K::DotToken
      | K::QuestionToken
      | K::EqualsEqualsToken
      | K::ExclamationEqualsToken
      | K::BarToken
      | K::CaretToken
      | K::AmpersandAmpersandToken
      | K::BarBarToken
      | K::AmpersandToken
      | K::OpenBracketToken
      | K::LessThanToken
      | K::LessThanEqualsToken
      | K::GreaterThanEqualsToken
      | K::IsKeyword
      | K::AsKeyword
      | K::OpenBraceToken
      | K::EndOfFileToken
      | K::EqualsGreaterThanToken => TypeArguments::Definite,
      K::GreaterThanToken
        if options & opt::AFTER_IS != 0 && self.peek_kind(1) != K::GreaterThanToken =>
      {
        TypeArguments::Definite
      }
      K::IdentifierToken => {
        if options & (opt::AFTER_IS | opt::DEFINITE_PATTERN | opt::AFTER_OUT) != 0
          || (options & opt::AFTER_TUPLE_COMMA != 0
            && matches!(self.peek_kind(1), K::CommaToken | K::CloseParenToken))
          || (options & opt::FIRST_ELEMENT_OF_POSSIBLE_TUPLE_LITERAL != 0
            && self.peek_kind(1) == K::CommaToken)
        {
          TypeArguments::Definite
        } else {
          TypeArguments::Possible
        }
      }
      _ => TypeArguments::Possible,
    }
  }

  /// Roslyn's `IsOpenName`: `<>`, `<,>`, ...
  fn is_open_name(&self) -> bool {
    let mut n = 1;
    while self.peek_kind(n) == K::CommaToken {
      n += 1;
    }
    self.peek_kind(n) == K::GreaterThanToken
  }

  /// Roslyn's `ScanPossibleTypeArgumentList`: the flags, and whether it is definitely a type argument list.
  pub(super) fn scan_possible_type_argument_list(&mut self) -> (ScanTypeFlags, bool) {
    if self.is_open_name() {
      self.skip();
      while self.kind() == K::CommaToken {
        self.skip();
      }
      self.skip();
      return (ScanTypeFlags::GenericTypeOrMethod, true);
    }
    let mut result = ScanTypeFlags::GenericTypeOrExpression;
    let mut definite = false;
    let mut last;
    loop {
      self.skip();
      if self.kind() == K::OpenBracketToken {
        return (ScanTypeFlags::NotType, definite);
      }
      if self.kind() == K::GreaterThanToken {
        self.skip();
        return (result, definite);
      }
      if self.kind() == K::CommaToken {
        continue;
      }
      last = self.scan_type_mode(ParseTypeMode::Normal);
      match last {
        ScanTypeFlags::NotType => return (ScanTypeFlags::NotType, definite),
        ScanTypeFlags::MustBeType => {
          definite = definite || matches!(self.kind(), K::CommaToken | K::GreaterThanToken);
          result = ScanTypeFlags::GenericTypeOrMethod;
        }
        ScanTypeFlags::NullableType => {
          definite = definite || matches!(self.kind(), K::CommaToken | K::GreaterThanToken);
          if definite {
            result = ScanTypeFlags::GenericTypeOrMethod;
          }
        }
        ScanTypeFlags::GenericTypeOrExpression => {
          if !definite {
            definite = self.kind() == K::CommaToken;
            result = ScanTypeFlags::GenericTypeOrMethod;
          }
        }
        ScanTypeFlags::GenericTypeOrMethod => result = ScanTypeFlags::GenericTypeOrMethod,
        _ => {}
      }
      if self.kind() != K::CommaToken {
        break;
      }
    }
    if self.kind() != K::GreaterThanToken {
      if self.kind() == K::IdentifierToken
        || (last == ScanTypeFlags::TupleType && self.kind() == K::OpenParenToken)
      {
        // Roslyn assumes a missing `>`.
        return (result, definite);
      }
      return (ScanTypeFlags::NotType, definite);
    }
    self.skip();
    definite = definite || self.kind() == K::CloseParenToken;
    if definite {
      result = ScanTypeFlags::GenericTypeOrMethod;
    }
    (result, definite)
  }

  /// Roslyn's `ParseTypeArgumentList`: the `TypeArgumentList` node.
  pub(super) fn parse_type_argument_list(&mut self) -> PResult<Elem> {
    let open_name = self.is_open_name();
    let open = self.expect(K::LessThanToken)?;
    let mark = self.mark();
    if open_name {
      let omitted = self.zero_width_token(K::OmittedTypeArgumentToken);
      let argument = self.node(K::OmittedTypeArgument, &[omitted]);
      self.push(argument);
      while self.kind() == K::CommaToken {
        let comma = self.eat();
        self.push(comma);
        let omitted = self.zero_width_token(K::OmittedTypeArgumentToken);
        let argument = self.node(K::OmittedTypeArgument, &[omitted]);
        self.push(argument);
      }
    } else {
      let argument = self.parse_type_argument()?;
      self.push(argument);
      while self.kind() != K::GreaterThanToken {
        let cur = *self.cur();
        if breaks_type_argument_list(&cur, self.text_of(&cur)) {
          break;
        }
        if self.kind() == K::IdentifierToken {
          let next = *self.peek(1);
          if breaks_type_argument_list(&next, self.text_of(&next))
            || next.kind == K::CloseBracketToken
          {
            break;
          }
        }
        if self.kind() == K::CommaToken || self.is_possible_type() {
          let comma = self.expect(K::CommaToken)?;
          self.push(comma);
          let argument = self.parse_type_argument()?;
          self.push(argument);
        } else {
          if self.kind() != K::GreaterThanToken && !self.is_terminator() {
            self.error("',' expected")?;
          }
          break;
        }
      }
    }
    let arguments = self.list(mark);
    let close = self.expect(K::GreaterThanToken)?;
    Ok(self.node(K::TypeArgumentList, &[open, arguments, close]))
  }

  /// The text of a token of the text.
  pub(super) fn text_of(&self, token: &Lexed) -> &str {
    &self.tree.text[token.start as usize..(token.start + token.len) as usize]
  }

  /// Roslyn's `ParseTypeArgument`.
  fn parse_type_argument(&mut self) -> PResult<Elem> {
    if self.kind() == K::OpenBracketToken && self.peek_kind(1) != K::CloseBracketToken {
      self.error("Type expected")?;
      let save = self.term;
      self.term = term::IS_END_OF_TYPE_ARGUMENT_LIST;
      let attributes = self.parse_attribute_declarations(false);
      self.term = save;
      attributes?;
    }
    if matches!(self.kind(), K::InKeyword | K::OutKeyword) {
      self.error("Invalid variance specifier")?;
      self.eat();
    }
    self.parse_type(0)
  }

  /// Roslyn's `IsEndOfTypeArgumentList`.
  pub(super) fn is_end_of_type_argument_list(&self) -> bool {
    self.kind() == K::GreaterThanToken
  }

  /// Roslyn's `ParseAliasQualifiedName`.
  pub(super) fn parse_alias_qualified_name(&mut self, options: u32) -> PResult<Elem> {
    let name = self.parse_simple_name(options)?;
    if self.kind() == K::ColonColonToken {
      let separator = self.eat();
      return self.parse_qualified_name_right(options, name, separator);
    }
    Ok(name)
  }

  /// Roslyn's `ParseQualifiedName`.
  pub(super) fn parse_qualified_name(&mut self, options: u32) -> PResult<Elem> {
    let mut name = self.parse_alias_qualified_name(options)?;
    while self.is_dot_or_colon_colon() {
      if self.peek_kind(1) == K::ThisKeyword {
        break;
      }
      let separator = self.eat();
      name = self.parse_qualified_name_right(options, name, separator)?;
    }
    Ok(name)
  }

  /// Roslyn's `ParseQualifiedNameRight`.
  pub(super) fn parse_qualified_name_right(
    &mut self,
    options: u32,
    left: Elem,
    separator: Elem,
  ) -> PResult<Elem> {
    let right = self.parse_simple_name(options)?;
    if self.kind_of(separator) == K::DotToken {
      return Ok(self.node(K::QualifiedName, &[left, separator, right]));
    }
    if self.kind_of(left) != K::IdentifierName {
      self.error("Unexpected use of an aliased name")?;
      return Ok(self.node(K::QualifiedName, &[left, separator, right]));
    }
    let identifier = self.slot(left, 0);
    if let Some(token) = identifier.as_token()
      && self.token_text(token) == "global"
    {
      self.retype_token(identifier, K::GlobalKeyword);
    }
    Ok(self.node(K::AliasQualifiedName, &[left, separator, right]))
  }

  // ───────────────────────────── scanning types ─────────────────────────────

  /// Roslyn's `IsPossibleType`.
  pub(super) fn is_possible_type(&mut self) -> bool {
    is_predefined_type(self.kind()) || self.is_true_identifier()
  }

  /// Roslyn's `ScanType(forPattern)`.
  pub(super) fn scan_type(&mut self, for_pattern: bool) -> ScanTypeFlags {
    self.scan_type_mode(if for_pattern {
      ParseTypeMode::DefinitePattern
    } else {
      ParseTypeMode::Normal
    })
  }

  /// Roslyn's `ScanNamedTypePart`.
  pub(super) fn scan_named_type_part(&mut self) -> ScanTypeFlags {
    self.scan_named_type_part_last().0
  }

  /// Roslyn's `ScanNamedTypePart`, with the kind of the last token of the type.
  fn scan_named_type_part_last(&mut self) -> (ScanTypeFlags, K) {
    if self.kind() != K::IdentifierToken || !self.is_true_identifier() {
      return (ScanTypeFlags::NotType, K::None);
    }
    self.skip();
    if self.kind() == K::LessThanToken {
      let (flags, _) = self.scan_possible_type_argument_list();
      return (flags, K::GreaterThanToken);
    }
    (ScanTypeFlags::NonGenericTypeOrExpression, K::IdentifierToken)
  }

  /// Roslyn's `ScanType(mode, out lastTokenOfType)`.
  pub(super) fn scan_type_mode(&mut self, mode: ParseTypeMode) -> ScanTypeFlags {
    self.scan_type_last(mode).0
  }

  /// Roslyn's `ScanType(mode, out lastTokenOfType)`, with the kind of the last token of the type.
  pub(super) fn scan_type_last(&mut self, mode: ParseTypeMode) -> (ScanTypeFlags, K) {
    if self.out_of_stack() {
      return (ScanTypeFlags::NotType, K::None);
    }
    let mut result;
    let mut last;
    if self.kind() == K::RefKeyword {
      self.skip();
      if self.kind() == K::ReadOnlyKeyword {
        self.skip();
      }
    }
    if matches!(self.kind(), K::IdentifierToken | K::ColonColonToken) {
      let mut alias;
      if self.kind() == K::ColonColonToken {
        result = ScanTypeFlags::NonGenericTypeOrExpression;
        alias = true;
        last = K::None;
      } else {
        alias = self.peek_kind(1) == K::ColonColonToken;
        (result, last) = self.scan_named_type_part_last();
        if result == ScanTypeFlags::NotType {
          return (ScanTypeFlags::NotType, K::None);
        }
      }
      let mut first = true;
      while self.is_dot_or_colon_colon() {
        if !first {
          alias = false;
        }
        first = false;
        self.skip();
        (result, last) = self.scan_named_type_part_last();
        if result == ScanTypeFlags::NotType {
          return (ScanTypeFlags::NotType, K::None);
        }
      }
      if alias {
        result = ScanTypeFlags::AliasQualifiedName;
      }
    } else if is_predefined_type(self.kind()) {
      last = self.kind();
      self.skip();
      result = ScanTypeFlags::MustBeType;
    } else if self.kind() == K::OpenParenToken {
      self.skip();
      result = self.scan_tuple_type();
      last = K::CloseParenToken;
      if result == ScanTypeFlags::NotType
        || (mode == ParseTypeMode::DefinitePattern && self.kind() != K::OpenBracketToken)
      {
        return (ScanTypeFlags::NotType, K::None);
      }
    } else if self.is_function_pointer_start() {
      (result, last) = self.scan_function_pointer_type();
    } else {
      return (ScanTypeFlags::NotType, K::None);
    }
    loop {
      let before = self.pos();
      match self.kind() {
        K::QuestionToken if !matches!(last, K::QuestionToken | K::AsteriskToken) => {
          last = K::QuestionToken;
          self.skip();
          result = ScanTypeFlags::NullableType;
        }
        K::AsteriskToken => match mode {
          ParseTypeMode::FirstElementOfPossibleTupleLiteral | ParseTypeMode::AfterTupleComma
            if !self.pointer_type_mods_followed_by_rank_and_dimension_specifier() =>
          {
            break;
          }
          ParseTypeMode::DefinitePattern => break,
          _ => {
            last = K::AsteriskToken;
            self.skip();
            if matches!(
              result,
              ScanTypeFlags::GenericTypeOrExpression | ScanTypeFlags::NonGenericTypeOrExpression
            ) {
              result = ScanTypeFlags::PointerOrMultiplication;
            } else if result == ScanTypeFlags::GenericTypeOrMethod {
              result = ScanTypeFlags::MustBeType;
            }
          }
        },
        K::OpenBracketToken => {
          self.skip();
          while self.kind() == K::CommaToken {
            self.skip();
          }
          if self.kind() != K::CloseBracketToken {
            return (ScanTypeFlags::NotType, K::None);
          }
          last = K::CloseBracketToken;
          self.skip();
          result = ScanTypeFlags::MustBeType;
        }
        _ => break,
      }
      if self.pos() == before {
        break;
      }
    }
    (result, last)
  }

  /// Roslyn's `ScanTupleType`, after the `(`.
  pub(super) fn scan_tuple_type(&mut self) -> ScanTypeFlags {
    if self.scan_type(false) != ScanTypeFlags::NotType {
      if self.is_true_identifier() {
        self.skip();
      }
      if self.kind() == K::CommaToken {
        while self.kind() == K::CommaToken {
          self.skip();
          if self.scan_type(false) == ScanTypeFlags::NotType {
            self.skip();
            return ScanTypeFlags::NotType;
          }
          if self.is_true_identifier() {
            self.skip();
          }
        }
        if self.kind() == K::CloseParenToken {
          self.skip();
          return ScanTypeFlags::TupleType;
        }
      }
    }
    ScanTypeFlags::NotType
  }

  /// Roslyn's `ScanFunctionPointerType`.
  fn scan_function_pointer_type(&mut self) -> (ScanTypeFlags, K) {
    self.skip();
    self.skip();
    if self.kind() == K::IdentifierToken {
      let next = self.peek_kind(1);
      let take = matches!(self.ckind(), K::ManagedKeyword | K::UnmanagedKeyword)
        || matches!(next, K::LessThanToken | K::OpenParenToken | K::OpenBracketToken);
      if !take {
        return (ScanTypeFlags::MustBeType, K::AsteriskToken);
      }
      self.skip();
      if self.kind() == K::OpenBracketToken {
        self.skip();
        let save = self.term;
        self.term |= term::IS_END_OF_FUNCTION_POINTER_CALLING_CONVENTION;
        loop {
          if self.kind() == K::IdentifierToken {
            self.skip();
          }
          if !self.skip_bad_function_pointer_tokens() {
            break;
          }
          self.skip();
        }
        if self.kind() == K::CloseBracketToken {
          self.skip();
        }
        self.term = save;
      }
    }
    if !matches!(self.kind(), K::LessThanToken | K::OpenParenToken) {
      return (ScanTypeFlags::MustBeType, K::AsteriskToken);
    }
    let valid = self.kind() == K::LessThanToken;
    self.skip();
    let save = self.term;
    self.term |= if valid {
      term::IS_END_OF_FUNCTION_POINTER_PARAMETER_LIST
    } else {
      term::IS_END_OF_FUNCTION_POINTER_PARAMETER_LIST_ERRORED
    };
    loop {
      let mark = self.mark();
      let _ = self.parse_parameter_modifiers(true, false);
      self.scratch.truncate(mark);
      self.scan_type(false);
      if !self.skip_bad_function_pointer_tokens() {
        break;
      }
      self.skip();
    }
    self.term = save;
    if matches!(self.kind(), K::GreaterThanToken) || (!valid && self.kind() == K::CloseParenToken) {
      self.skip();
    }
    (ScanTypeFlags::MustBeType, K::GreaterThanToken)
  }

  /// The `skipBadFunctionPointerTokens` of the scan: skips to a comma and tells if there's one, or stops at a
  /// terminator.
  fn skip_bad_function_pointer_tokens(&mut self) -> bool {
    while self.kind() != K::CommaToken {
      if self.is_terminator() {
        return false;
      }
      self.skip();
    }
    true
  }

  /// Roslyn's `IsFunctionPointerStart`.
  pub(super) fn is_function_pointer_start(&self) -> bool {
    self.kind() == K::DelegateKeyword && self.peek_kind(1) == K::AsteriskToken
  }

  /// Roslyn's `PointerTypeModsFollowedByRankAndDimensionSpecifier`.
  fn pointer_type_mods_followed_by_rank_and_dimension_specifier(&self) -> bool {
    let mut i = 0;
    loop {
      match self.peek_kind(i) {
        K::AsteriskToken => i += 1,
        K::OpenBracketToken => return true,
        _ => return false,
      }
    }
  }

  // ───────────────────────────── parsing types ─────────────────────────────

  /// Roslyn's `ParseTypeOrVoid`.
  pub(super) fn parse_type_or_void(&mut self) -> PResult<Elem> {
    if self.kind() == K::VoidKeyword && self.peek_kind(1) != K::AsteriskToken {
      let token = self.eat();
      return Ok(self.node(K::PredefinedType, &[token]));
    }
    self.parse_type(0)
  }

  /// Roslyn's `ParseType()`, in the normal mode. The options are ignored: the mode decides them.
  pub(super) fn parse_type(&mut self, _options: u32) -> PResult<Elem> {
    self.parse_type_mode(ParseTypeMode::Normal, 0)
  }

  /// Roslyn's `ParseType(mode)`.
  pub(super) fn parse_type_mode(&mut self, mode: ParseTypeMode, _options: u32) -> PResult<Elem> {
    self.enter()?;
    let result = if self.kind() == K::RefKeyword {
      (|| {
        let ref_keyword = self.eat();
        let readonly = self.try_eat(K::ReadOnlyKeyword);
        let ty = self.parse_type_core(ParseTypeMode::AfterRef)?;
        Ok(self.node(K::RefType, &[ref_keyword, readonly, ty]))
      })()
    } else {
      self.parse_type_core(mode)
    };
    self.leave();
    result
  }

  /// Roslyn's `ParseTypeCore`.
  fn parse_type_core(&mut self, mode: ParseTypeMode) -> PResult<Elem> {
    let options = match mode {
      ParseTypeMode::AfterIs => opt::IN_EXPRESSION | opt::AFTER_IS | opt::POSSIBLE_PATTERN,
      ParseTypeMode::DefinitePattern => {
        opt::IN_EXPRESSION | opt::DEFINITE_PATTERN | opt::POSSIBLE_PATTERN
      }
      ParseTypeMode::AfterTupleComma => opt::IN_EXPRESSION | opt::AFTER_TUPLE_COMMA,
      ParseTypeMode::FirstElementOfPossibleTupleLiteral => {
        opt::IN_EXPRESSION | opt::FIRST_ELEMENT_OF_POSSIBLE_TUPLE_LITERAL
      }
      _ => 0,
    };
    let mut ty = self.parse_underlying_type(mode, options)?;
    loop {
      match self.kind() {
        K::QuestionToken => {
          if let Some(question) = self.try_eat_nullable_qualifier(ty, mode)? {
            ty = self.node(K::NullableType, &[ty, question]);
            continue;
          }
        }
        K::AsteriskToken => match mode {
          ParseTypeMode::AfterIs
          | ParseTypeMode::DefinitePattern
          | ParseTypeMode::AfterTupleComma
          | ParseTypeMode::FirstElementOfPossibleTupleLiteral => {
            if self.pointer_type_mods_followed_by_rank_and_dimension_specifier() {
              ty = self.parse_pointer_type_mods(ty);
              continue;
            }
          }
          _ => {
            ty = self.parse_pointer_type_mods(ty);
            continue;
          }
        },
        K::OpenBracketToken => {
          let mark = self.mark();
          loop {
            let (rank, _) = self.parse_array_rank_specifier()?;
            self.push(rank);
            if self.kind() != K::OpenBracketToken {
              break;
            }
          }
          let ranks = self.list(mark);
          ty = self.node(K::ArrayType, &[ty, ranks]);
          continue;
        }
        _ => {}
      }
      break;
    }
    Ok(ty)
  }

  /// Roslyn's `TryEatNullableQualifierIfApplicable`.
  fn try_eat_nullable_qualifier(&mut self, ty: Elem, mode: ParseTypeMode) -> PResult<Option<Elem>> {
    if matches!(self.kind_of(ty), K::NullableType | K::PointerType) {
      return Ok(None);
    }
    let point = self.checkpoint();
    let question = self.eat();
    if !self.can_follow_nullable_type(mode) {
      self.rewind(&point);
      return Ok(None);
    }
    Ok(Some(question))
  }

  /// The `canFollowNullableType` of `TryEatNullableQualifierIfApplicable`.
  fn can_follow_nullable_type(&mut self, mode: ParseTypeMode) -> bool {
    if mode == ParseTypeMode::AfterIs && self.kind() == K::OpenBracketToken {
      return match self.peek_kind(1) {
        K::CommaToken => true,
        K::CloseBracketToken => self.lookahead(|p| {
          let _ = p.parse_possible_ref_expression();
          p.kind() != K::ColonToken
        }),
        _ => false,
      };
    }
    match mode {
      ParseTypeMode::AfterIs | ParseTypeMode::DefinitePattern | ParseTypeMode::AsExpression => {
        let cur = *self.cur();
        if self.is_true_identifier_token(&cur) {
          if matches!(cur.contextual, K::AsyncKeyword | K::AwaitKeyword | K::FromKeyword) {
            return false;
          }
          let next = *self.peek(1);
          if next.contextual == K::WithKeyword {
            return false;
          }
          return is_literal(next.kind)
            || is_predefined_type(next.kind)
            || matches!(
              next.kind,
              K::CloseParenToken
                | K::CloseBracketToken
                | K::CloseBraceToken
                | K::OpenBraceToken
                | K::CommaToken
                | K::SemicolonToken
                | K::EndOfFileToken
            );
        }
        if self.kind() == K::OpenBracketToken {
          return true;
        }
        !self.can_start_expression()
      }
      ParseTypeMode::NewExpression => {
        matches!(self.kind(), K::OpenParenToken | K::OpenBracketToken | K::OpenBraceToken)
      }
      _ => true,
    }
  }

  /// Roslyn's `ParseArrayRankSpecifier`: the specifier, and whether it had a size.
  pub(super) fn parse_array_rank_specifier(&mut self) -> PResult<(Elem, bool)> {
    let (mut saw_size, mut saw_omitted) = (false, false);
    let open = self.expect(K::OpenBracketToken)?;
    let mark = self.mark();
    let mut count = 0;
    while self.kind() != K::CloseBracketToken {
      let before = self.pos();
      if self.kind() == K::CommaToken {
        saw_omitted = true;
        let omitted = self.zero_width_token(K::OmittedArraySizeExpressionToken);
        let size = self.node(K::OmittedArraySizeExpression, &[omitted]);
        self.push(size);
        let comma = self.eat();
        self.push(comma);
        count += 2;
      } else if self.is_possible_expression() {
        let size = self.parse_expression_core()?;
        saw_size = true;
        self.push(size);
        count += 1;
        if self.kind() != K::CloseBracketToken {
          let comma = self.expect(K::CommaToken)?;
          self.push(comma);
          count += 1;
        }
      } else {
        if !self.is_terminator() {
          self.error("',' expected")?;
        }
        break;
      }
      if self.pos() == before {
        break;
      }
    }
    if count % 2 == 0 {
      saw_omitted = true;
      let omitted = self.zero_width_token(K::OmittedArraySizeExpressionToken);
      let size = self.node(K::OmittedArraySizeExpression, &[omitted]);
      self.push(size);
    }
    if saw_omitted && saw_size {
      self.error("Value expected")?;
    }
    let sizes = self.list(mark);
    let close = self.expect(K::CloseBracketToken)?;
    Ok((self.node(K::ArrayRankSpecifier, &[open, sizes, close]), saw_size))
  }

  /// Roslyn's `ParseTupleType`.
  fn parse_tuple_type(&mut self) -> PResult<Elem> {
    let open = self.expect(K::OpenParenToken)?;
    let mark = self.mark();
    let mut count = 0;
    if self.kind() != K::CloseParenToken {
      let element = self.parse_tuple_element()?;
      self.push(element);
      count += 1;
      while self.kind() == K::CommaToken {
        let comma = self.eat();
        self.push(comma);
        let element = self.parse_tuple_element()?;
        self.push(element);
        count += 1;
      }
    }
    if count < 2 {
      self.error("Tuple must contain at least two elements")?;
    }
    let elements = self.list(mark);
    let close = self.expect(K::CloseParenToken)?;
    Ok(self.node(K::TupleType, &[open, elements, close]))
  }

  fn parse_tuple_element(&mut self) -> PResult<Elem> {
    let ty = self.parse_type(0)?;
    let name =
      if self.is_true_identifier() { self.parse_identifier_token()? } else { Elem::ABSENT };
    Ok(self.node(K::TupleElement, &[ty, name]))
  }

  /// Roslyn's `ParseUnderlyingType`.
  fn parse_underlying_type(&mut self, mode: ParseTypeMode, options: u32) -> PResult<Elem> {
    if is_predefined_type(self.kind()) {
      let token = self.eat();
      if self.kind_of(token) == K::VoidKeyword && self.kind() != K::AsteriskToken {
        self.error("Keyword 'void' cannot be used in this context")?;
      }
      return Ok(self.node(K::PredefinedType, &[token]));
    }
    if self.is_true_identifier() || self.kind() == K::ColonColonToken {
      return self.parse_qualified_name(options);
    }
    if self.kind() == K::OpenParenToken {
      return self.parse_tuple_type();
    }
    if self.is_function_pointer_start() {
      return self.parse_function_pointer_type();
    }
    self.error(if mode == ParseTypeMode::NewExpression {
      "A new expression requires an argument list"
    } else {
      "Type expected"
    })?;
    self.missing_identifier_name()
  }

  /// Roslyn's `ParseFunctionPointerTypeSyntax`.
  fn parse_function_pointer_type(&mut self) -> PResult<Elem> {
    let delegate = self.expect(K::DelegateKeyword)?;
    let asterisk = self.expect(K::AsteriskToken)?;
    let convention = self.parse_calling_convention()?;
    if !matches!(self.kind(), K::LessThanToken | K::OpenParenToken) {
      self.error("< expected")?;
      let less = self.zero_width(K::LessThanToken)?;
      let mark = self.mark();
      let name = self.missing_identifier_name()?;
      let parameter = self.node(K::FunctionPointerParameter, &[Elem::ABSENT, Elem::ABSENT, name]);
      self.push(parameter);
      let parameters = self.list(mark);
      let greater = if self.kind() == K::GreaterThanToken {
        self.eat()
      } else {
        self.zero_width(K::GreaterThanToken)?
      };
      let list = self.node(K::FunctionPointerParameterList, &[less, parameters, greater]);
      return Ok(self.node(K::FunctionPointerType, &[delegate, asterisk, convention, list]));
    }
    let valid = self.kind() == K::LessThanToken;
    if !valid {
      self.error("< expected")?;
    }
    let less = self.eat_as(K::LessThanToken);
    let save = self.term;
    self.term |= if valid {
      term::IS_END_OF_FUNCTION_POINTER_PARAMETER_LIST
    } else {
      term::IS_END_OF_FUNCTION_POINTER_PARAMETER_LIST_ERRORED
    };
    let result = (|| {
      let mark = self.mark();
      loop {
        let modifiers = self.mark();
        self.parse_parameter_modifiers(true, false)?;
        let ty = self.parse_type_or_void()?;
        let modifiers = self.list(modifiers);
        let parameter = self.node(K::FunctionPointerParameter, &[Elem::ABSENT, modifiers, ty]);
        self.push(parameter);
        if !self.skip_bad_function_pointer_list_tokens()? {
          break;
        }
        let comma = self.expect(K::CommaToken)?;
        self.push(comma);
      }
      let parameters = self.list(mark);
      let greater = if !valid && self.kind() == K::CloseParenToken {
        self.error("> expected")?;
        self.eat_as(K::GreaterThanToken)
      } else {
        self.expect(K::GreaterThanToken)?
      };
      Ok(self.node(K::FunctionPointerParameterList, &[less, parameters, greater]))
    })();
    self.term = save;
    let list = result?;
    Ok(self.node(K::FunctionPointerType, &[delegate, asterisk, convention, list]))
  }

  /// The `skipBadFunctionPointerTokens` of the parse: skips to a comma, with an error, and tells if there's one, or
  /// stops at a terminator.
  fn skip_bad_function_pointer_list_tokens(&mut self) -> PResult<bool> {
    let mut first = true;
    while self.kind() != K::CommaToken {
      if self.is_terminator() {
        return Ok(false);
      }
      if first {
        self.error("',' expected")?;
        first = false;
      }
      self.eat();
    }
    Ok(true)
  }

  /// The `parseCallingConvention` of `ParseFunctionPointerTypeSyntax`.
  fn parse_calling_convention(&mut self) -> PResult<Elem> {
    if self.kind() != K::IdentifierToken {
      return Ok(Elem::ABSENT);
    }
    let next = self.peek_kind(1);
    let specifier = match self.ckind() {
      K::ManagedKeyword | K::UnmanagedKeyword => self.eat_keyword(),
      _ if matches!(next, K::LessThanToken | K::OpenParenToken) => {
        self.error("'managed' expected")?;
        self.eat_as(K::ManagedKeyword)
      }
      _ if next == K::OpenBracketToken => {
        self.error("'unmanaged' expected")?;
        self.eat_as(K::UnmanagedKeyword)
      }
      _ => return Ok(Elem::ABSENT),
    };
    let mut conventions = Elem::ABSENT;
    if self.kind() == K::OpenBracketToken {
      let open = self.eat();
      let save = self.term;
      self.term |= term::IS_END_OF_FUNCTION_POINTER_CALLING_CONVENTION;
      let result = (|| {
        let mark = self.mark();
        loop {
          let name = self.expect(K::IdentifierToken)?;
          let convention = self.node(K::FunctionPointerUnmanagedCallingConvention, &[name]);
          self.push(convention);
          if !self.skip_bad_function_pointer_list_tokens()? {
            break;
          }
          let comma = self.expect(K::CommaToken)?;
          self.push(comma);
        }
        let list = self.list(mark);
        let close = self.expect(K::CloseBracketToken)?;
        Ok(self.node(K::FunctionPointerUnmanagedCallingConventionList, &[open, list, close]))
      })();
      self.term = save;
      conventions = result?;
      if self.kind_of(specifier) == K::ManagedKeyword {
        self.error("'managed' calling convention cannot be combined with unmanaged calling convention specifiers")?;
      }
    }
    Ok(self.node(K::FunctionPointerCallingConvention, &[specifier, conventions]))
  }

  /// Roslyn's `ParsePointerTypeMods`.
  fn parse_pointer_type_mods(&mut self, ty: Elem) -> Elem {
    let mut ty = ty;
    while self.kind() == K::AsteriskToken {
      let asterisk = self.eat();
      ty = self.node(K::PointerType, &[ty, asterisk]);
    }
    ty
  }
}

/// The `tokenBreaksTypeArgumentList` of `ParseTypeArgumentList`.
fn breaks_type_argument_list(token: &Lexed, text: &str) -> bool {
  if matches!(text, "or" | "and")
    || (token.kind == K::IdentifierToken
      && matches!(token.contextual, K::OrKeyword | K::AndKeyword))
  {
    return true;
  }
  matches!(
    token.kind,
    K::OpenParenToken
      | K::LessThanToken
      | K::CloseParenToken
      | K::SemicolonToken
      | K::OpenBraceToken
      | K::CloseBraceToken
      | K::EqualsToken
      | K::EqualsGreaterThanToken
      | K::ThisKeyword
      | K::OperatorKeyword
  )
}

/// Roslyn's `SyntaxFacts.IsLiteral`.
fn is_literal(kind: K) -> bool {
  matches!(
    kind,
    K::IdentifierToken
      | K::StringLiteralToken
      | K::Utf8StringLiteralToken
      | K::SingleLineRawStringLiteralToken
      | K::Utf8SingleLineRawStringLiteralToken
      | K::MultiLineRawStringLiteralToken
      | K::Utf8MultiLineRawStringLiteralToken
      | K::CharacterLiteralToken
      | K::NumericLiteralToken
  )
}
