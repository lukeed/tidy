//! Interpolated strings: Roslyn's `ParseInterpolatedStringToken`, over the parts the lexer read.

use super::parser::{K, PResult, Parser, term};
use crate::csharp::syntax::Elem;

impl Parser<'_> {
  /// Roslyn's `ParseInterpolatedStringToken`: the parts the lexer read, from the start of the string to its end.
  pub(super) fn parse_interpolated_string(&mut self) -> PResult<Elem> {
    let token = *self.cur();
    let after = self.pos() + 1;
    let mut at = self.outer + self.lexer.first_part(token);
    let start = self.tokens[at];
    let start = self.add_token(start, start.kind);
    at += 1;
    let mark = self.mark();
    loop {
      let part = self.tokens[at];
      match part.kind {
        K::InterpolatedStringTextToken => {
          let text = self.add_token(part, part.kind);
          let text = self.node(K::InterpolatedStringText, &[text]);
          self.push(text);
          at += 1;
        }
        K::OpenBraceToken => {
          self.seek(at);
          let interpolation = self.parse_interpolation()?;
          self.push(interpolation);
          at = self.pos();
        }
        _ => break,
      }
    }
    let contents = self.list(mark);
    let end = self.tokens[at];
    let end = self.add_token(end, end.kind);
    self.seek(after);
    Ok(self.node(K::InterpolatedStringExpression, &[start, contents, end]))
  }

  /// Roslyn's `ParseInterpolation`, at the `{`, as a parser of its own does it: leaves `pos` after the `}`.
  fn parse_interpolation(&mut self) -> PResult<Elem> {
    let saved = (self.term, self.in_query, self.force_conditional_access);
    self.term = 0;
    self.in_query = false;
    self.force_conditional_access = false;
    let result = (|| {
      let open = self.eat();
      let expression = self.parse_expression_core()?;
      let alignment = if self.kind() == K::CommaToken {
        let comma = self.eat();
        let value = self.parse_expression_core()?;
        self.node(K::InterpolationAlignmentClause, &[comma, value])
      } else {
        Elem::ABSENT
      };
      if self.kind() != K::EndOfFileToken {
        self.error("Unexpected token")?;
        while self.kind() != K::EndOfFileToken {
          self.seek(self.pos() + 1);
        }
      }
      Ok((open, expression, alignment))
    })();
    (self.term, self.in_query, self.force_conditional_access) = saved;
    let (open, expression, alignment) = result?;
    let end = self.tokens[self.pos()];
    self.seek(self.pos() + 1);
    let mut next = self.tokens[self.pos()];
    let format = if next.kind == K::ColonToken {
      next.leading = end.leading;
      next.leading_count = end.leading_count;
      next.end = end.trailing(&self.tree.trivia);
      next.flags = end.flags & crate::csharp::syntax::token_flags::LEADING_NON_WS;
      let colon = self.add_token(next, K::ColonToken);
      self.seek(self.pos() + 1);
      let text = self.tokens[self.pos()];
      let text = self.add_token(text, text.kind);
      self.seek(self.pos() + 1);
      next = self.tokens[self.pos()];
      self.node(K::InterpolationFormatClause, &[colon, text])
    } else {
      next.leading = end.leading;
      next.leading_count = end.leading_count;
      next.end = end.trailing(&self.tree.trivia);
      next.flags = end.flags & crate::csharp::syntax::token_flags::LEADING_NON_WS;
      Elem::ABSENT
    };
    let close = self.add_token(next, K::CloseBraceToken);
    self.seek(self.pos() + 1);
    Ok(self.node(K::Interpolation, &[open, expression, alignment, format, close]))
  }

  // ───────────────────────────── terminators ─────────────────────────────

  /// Roslyn's `IsTerminator`.
  pub(super) fn is_terminator(&mut self) -> bool {
    if self.kind() == K::EndOfFileToken {
      return true;
    }
    let state = self.term;
    let mut bit = 1;
    while bit <= term::IS_PATTERN_IN_SWITCH_EXPRESSION_ARM {
      if state & bit != 0 {
        let stop = match bit {
          term::IS_NAMESPACE_MEMBER_START_OR_STOP => self.is_namespace_member_start_or_stop(),
          term::IS_ATTRIBUTE_DECLARATION_TERMINATOR => self.is_attribute_declaration_terminator(),
          term::IS_POSSIBLE_AGGREGATE_CLAUSE_START_OR_STOP => {
            self.is_possible_aggregate_clause_start_or_stop()
          }
          term::IS_POSSIBLE_MEMBER_START_OR_STOP => {
            super::decls::can_start_member(self.kind()) || self.kind() == K::CloseBraceToken
          }
          term::IS_END_OF_RETURN_TYPE => self.is_end_of_return_type(),
          term::IS_END_OF_PARAMETER_LIST => self.is_end_of_parameter_list(),
          term::IS_END_OF_FIELD_DECLARATION => self.kind() == K::SemicolonToken,
          term::IS_POSSIBLE_END_OF_VARIABLE_DECLARATION => {
            self.is_possible_end_of_variable_declaration()
          }
          term::IS_END_OF_TYPE_ARGUMENT_LIST => self.is_end_of_type_argument_list(),
          term::IS_POSSIBLE_STATEMENT_START_OR_STOP => self.is_possible_statement_start_or_stop(),
          term::IS_END_OF_FIXED_STATEMENT => self.is_end_of_fixed_statement(),
          term::IS_END_OF_TRY_BLOCK => self.is_end_of_try_block(),
          term::IS_END_OF_CATCH_CLAUSE | term::IS_END_OF_FILTER_CLAUSE => {
            self.is_end_of_catch_clause()
          }
          term::IS_END_OF_CATCH_BLOCK => self.is_end_of_catch_block(),
          term::IS_END_OF_DO_WHILE_EXPRESSION => self.is_end_of_do_while_expression(),
          term::IS_END_OF_FOR_STATEMENT_ARGUMENT => self.is_end_of_for_statement_argument(),
          term::IS_END_OF_DECLARATION_CLAUSE => self.is_end_of_declaration_clause(),
          term::IS_END_OF_ARGUMENT_LIST => {
            matches!(self.kind(), K::CloseParenToken | K::CloseBracketToken)
          }
          term::IS_SWITCH_SECTION_START => self.is_possible_switch_section(),
          term::IS_END_OF_TYPE_PARAMETER_LIST => self.is_end_of_type_parameter_list(),
          term::IS_END_OF_METHOD_SIGNATURE => {
            matches!(self.kind(), K::SemicolonToken | K::OpenBraceToken)
          }
          term::IS_END_OF_NAME_IN_EXPLICIT_INTERFACE => self.is_end_of_name_in_explicit_interface(),
          term::IS_END_OF_FUNCTION_POINTER_PARAMETER_LIST => self.kind() == K::GreaterThanToken,
          term::IS_END_OF_FUNCTION_POINTER_PARAMETER_LIST_ERRORED => {
            matches!(self.kind(), K::GreaterThanToken | K::CloseParenToken)
          }
          term::IS_END_OF_FUNCTION_POINTER_CALLING_CONVENTION => {
            self.kind() == K::CloseBracketToken
          }
          term::IS_END_OF_TYPE_SIGNATURE => {
            matches!(self.kind(), K::SemicolonToken | K::OpenBraceToken)
          }
          _ => false,
        };
        if stop {
          return true;
        }
      }
      bit <<= 1;
    }
    false
  }
}
