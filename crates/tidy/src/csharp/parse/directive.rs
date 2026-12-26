//! Directives: Roslyn's `DirectiveParser`, its `DirectiveStack`, and the lexer's `LexDirectiveAndExcludedTrivia`.
//!
//! The structures of directives are built in a tree of their own, whose nodes and tokens go after the text's when
//! the parse is done.

use super::lexer::{LResult, Lexer};
use crate::csharp::syntax::{Elem, NONE, SyntaxKind, Tree};
use crate::csharp::syntax::{TriviaData, flags};

/// A directive on the stack: Roslyn's `Directive`.
#[derive(Clone, Copy, Debug)]
struct Directive {
  kind: SyntaxKind,
  branch_taken: bool,
  /// The name of a `#define` or `#undef`, in `Directives::names`.
  name: (u32, u32),
}

/// The state of the directives: Roslyn's `DirectiveStack`, and the structures read so far.
pub(super) struct Directives<'t> {
  symbols: &'t [&'t str],
  stack: Vec<Directive>,
  seen_if: bool,
  names: String,
  /// The structures, with absolute positions.
  pub(super) tree: Tree,
  /// The trivia of each structure, in the text's trivia, and the structure's node in `tree`.
  pub(super) placed: Vec<(u32, u32)>,
}

impl<'t> Directives<'t> {
  pub(super) fn new(symbols: &'t [&'t str]) -> Self {
    let mut tree = Tree::default();
    tree.clear();
    Directives {
      symbols,
      stack: Vec::new(),
      seen_if: false,
      names: String::new(),
      tree,
      placed: Vec::new(),
    }
  }

  fn name(&self, name: (u32, u32)) -> &str {
    &self.names[name.0 as usize..(name.0 + name.1) as usize]
  }

  /// The closest `#if`, `#elif`, `#else` or `#region`: Roslyn's `GetPreviousIfElifElseOrRegion`.
  fn previous_branch_or_region(&self) -> Option<SyntaxKind> {
    self.stack.iter().rev().map(|it| it.kind).find(|it| {
      matches!(
        it,
        SyntaxKind::IfDirectiveTrivia
          | SyntaxKind::ElifDirectiveTrivia
          | SyntaxKind::ElseDirectiveTrivia
          | SyntaxKind::RegionDirectiveTrivia
      )
    })
  }

  fn has_unfinished_if(&self) -> bool {
    self.previous_branch_or_region().is_some_and(|it| it != SyntaxKind::RegionDirectiveTrivia)
  }

  fn has_previous_if_or_elif(&self) -> bool {
    matches!(
      self.previous_branch_or_region(),
      Some(SyntaxKind::IfDirectiveTrivia | SyntaxKind::ElifDirectiveTrivia)
    )
  }

  fn has_unfinished_region(&self) -> bool {
    self.previous_branch_or_region() == Some(SyntaxKind::RegionDirectiveTrivia)
  }

  /// Roslyn's `PreviousBranchTaken`.
  fn previous_branch_taken(&self) -> bool {
    for it in self.stack.iter().rev() {
      if it.branch_taken {
        return true;
      }
      if it.kind == SyntaxKind::IfDirectiveTrivia {
        return false;
      }
    }
    false
  }

  /// Roslyn's `IsDefined`, then the symbols of the parse.
  fn is_defined(&self, id: &str) -> bool {
    let mut at = self.stack.len();
    while at > 0 {
      at -= 1;
      let it = self.stack[at];
      match it.kind {
        SyntaxKind::DefineDirectiveTrivia if self.name(it.name) == id => return true,
        SyntaxKind::UndefDirectiveTrivia if self.name(it.name) == id => return false,
        SyntaxKind::ElifDirectiveTrivia | SyntaxKind::ElseDirectiveTrivia => loop {
          if at == 0 {
            return self.symbols.contains(&id);
          }
          at -= 1;
          if self.stack[at].kind == SyntaxKind::IfDirectiveTrivia {
            break;
          }
        },
        _ => {}
      }
    }
    self.symbols.contains(&id)
  }

  /// Roslyn's `DirectiveStack.Add`.
  fn add(&mut self, directive: Directive) {
    match directive.kind {
      SyntaxKind::EndIfDirectiveTrivia => {
        if let Some(at) = self.stack.iter().rposition(|it| it.kind == SyntaxKind::IfDirectiveTrivia)
        {
          // Roslyn's `CompleteIf`: drops the `#if` and its branches, but keeps what the taken branch defined.
          let mut include = self.stack[at].branch_taken;
          let mut keep = at;
          for index in at + 1..self.stack.len() {
            let it = self.stack[index];
            match it.kind {
              SyntaxKind::ElifDirectiveTrivia | SyntaxKind::ElseDirectiveTrivia => {
                include = it.branch_taken
              }
              _ if include => {
                self.stack[keep] = it;
                keep += 1;
              }
              _ => {}
            }
          }
          self.stack.truncate(keep);
          return;
        }
      }
      SyntaxKind::EndRegionDirectiveTrivia => {
        if let Some(at) =
          self.stack.iter().rposition(|it| it.kind == SyntaxKind::RegionDirectiveTrivia)
        {
          self.stack.remove(at);
          return;
        }
      }
      _ => {}
    }
    self.seen_if |= directive.kind == SyntaxKind::IfDirectiveTrivia;
    self.stack.push(directive);
  }

  /// Fails if an `#if` or `#region` is left open at the end of the text.
  pub(super) fn check_end(&self, at: usize) -> LResult<()> {
    if self.has_unfinished_if() {
      return Err(super::Fail::Syntax { at: at as u32, message: "#endif directive expected" });
    }
    if self.has_unfinished_region() {
      return Err(super::Fail::Syntax { at: at as u32, message: "#endregion directive expected" });
    }
    Ok(())
  }
}

/// A token of a directive, read but not yet in the tree.
#[derive(Clone, Copy, Debug)]
struct DirectiveToken {
  kind: SyntaxKind,
  contextual: SyntaxKind,
  start: u32,
  len: u32,
  /// Its trivia in the structures' trivia: leading, then trailing from `trailing`.
  leading: u32,
  trailing: u32,
  end: u32,
}

/// What a directive's parse found.
struct Parsed {
  node: u32,
  kind: SyntaxKind,
  branch_taken: bool,
  name: (u32, u32),
}

impl Lexer<'_> {
  /// Roslyn's `LexDirectiveAndExcludedTrivia`, at a `#`.
  pub(super) fn lex_directive_and_excluded(&mut self, following: bool) -> LResult<()> {
    let directive = self.lex_single_directive(true, true, following)?;
    if is_branching(directive.kind) && !directive.branch_taken {
      self.lex_excluded(true)?;
    }
    Ok(())
  }

  /// Roslyn's `LexExcludedDirectivesAndTrivia`.
  fn lex_excluded(&mut self, end_is_active: bool) -> LResult<()> {
    loop {
      let followed = self.lex_disabled_text();
      if !followed {
        return Ok(());
      }
      let directive = self.lex_single_directive(false, end_is_active, false)?;
      if directive.kind == SyntaxKind::EndIfDirectiveTrivia
        || (is_branching(directive.kind) && directive.branch_taken)
      {
        return Ok(());
      }
      if directive.kind == SyntaxKind::IfDirectiveTrivia {
        self.lex_excluded(false)?;
      }
    }
  }

  /// Roslyn's `LexDisabledText`: the text up to the next line that starts with a `#`, as `DisabledTextTrivia`.
  /// Tells whether a directive follows.
  fn lex_disabled_text(&mut self) -> bool {
    let start = self.pos;
    // Only a # preceded by indentation can end disabled text. Skip straight to each
    // candidate, then walk back over its indentation, including Roslyn's Unicode spaces.
    self.pos = self.limit;
    for offset in memchr::memchr_iter(b'#', &self.bytes[start..self.limit]) {
      let mut at = start + offset;
      while at > start {
        let prev = self.text[start..at].chars().next_back().unwrap();
        if self.whitespace_at(at - prev.len_utf8()) == 0 {
          break;
        }
        at -= prev.len_utf8();
      }
      if at == start || self.is_line_break_before(at) {
        self.pos = at;
        break;
      }
    }
    if self.pos > start {
      self.add_trivia(SyntaxKind::DisabledTextTrivia, start, NONE);
    }
    self.pos < self.limit
  }

  /// Roslyn's `LexSingleDirective`: the whitespace before a directive, and the directive, applied to the stack.
  fn lex_single_directive(
    &mut self,
    active: bool,
    end_is_active: bool,
    following: bool,
  ) -> LResult<Parsed> {
    let start = self.pos;
    if self.whitespace_at(start) > 0 {
      self.skip_whitespace();
      self.add_trivia(SyntaxKind::WhitespaceTrivia, start, NONE);
    }
    let start = self.pos;
    let parsed = self.parse_directive(active, end_is_active, following)?;
    let trivia = self.trivia.len() as u32;
    self.add_trivia(parsed.kind, start, NONE);
    self.dirs.placed.push((trivia, parsed.node));
    self.dirs.add(Directive {
      kind: parsed.kind,
      branch_taken: parsed.branch_taken,
      name: parsed.name,
    });
    Ok(parsed)
  }

  // ───────────────────────────── directive tokens ─────────────────────────────

  /// Roslyn's `ScanDirectiveToken` and `LexDirectiveTrailingTrivia`.
  fn lex_directive_token(&mut self) -> LResult<DirectiveToken> {
    use SyntaxKind as K;
    let start = self.pos;
    let byte = self.peek(0);
    let (kind, contextual) = if self.at_end() || self.is_newline(start) {
      (K::EndOfDirectiveToken, K::EndOfDirectiveToken)
    } else {
      let simple = |kind| (kind, kind);
      match byte {
        b'#' => {
          self.pos += 1;
          simple(K::HashToken)
        }
        b'(' => {
          self.pos += 1;
          simple(K::OpenParenToken)
        }
        b')' => {
          self.pos += 1;
          simple(K::CloseParenToken)
        }
        b',' => {
          self.pos += 1;
          simple(K::CommaToken)
        }
        b'-' => {
          self.pos += 1;
          simple(K::MinusToken)
        }
        b':' => {
          self.pos += 1;
          simple(K::ColonToken)
        }
        b'!' => {
          self.pos += 1;
          if self.peek(0) == b'=' && !self.at_end() {
            self.pos += 1;
            simple(K::ExclamationEqualsToken)
          } else {
            simple(K::ExclamationToken)
          }
        }
        b'=' => {
          self.pos += 1;
          if self.peek(0) == b'=' && !self.at_end() {
            self.pos += 1;
            simple(K::EqualsEqualsToken)
          } else {
            simple(K::EqualsToken)
          }
        }
        b'&' if self.peek(1) == b'&' => {
          self.pos += 2;
          simple(K::AmpersandAmpersandToken)
        }
        b'|' if self.peek(1) == b'|' => {
          self.pos += 2;
          simple(K::BarBarToken)
        }
        b'0'..=b'9' => {
          while self.peek(0).is_ascii_digit() && !self.at_end() {
            self.pos += 1;
          }
          if self.text[start..self.pos].parse::<i32>().is_err() {
            return self.fail(start, "Integral constant is too large");
          }
          simple(K::NumericLiteralToken)
        }
        b'"' => simple(self.scan_string_literal(true)?),
        _ => {
          let identifier = if byte == b'\\' {
            self.peek_unicode_escape(start).is_some_and(|(char, _)| {
              matches!(self.peek(1), b'u' | b'U') && super::lexer::is_identifier_start(char)
            })
          } else {
            super::lexer::is_identifier_start(self.char_at(start).0)
          };
          if identifier {
            let plain = self.scan_identifier()?.unwrap_or(false);
            let keyword =
              if plain { preprocessor_keyword_kind(&self.text[start..self.pos]) } else { K::None };
            match keyword {
              K::None => (K::IdentifierToken, K::None),
              keyword if is_preprocessor_contextual(keyword) => (K::IdentifierToken, keyword),
              keyword => (keyword, keyword),
            }
          } else {
            self.pos += self.char_at(start).1.max(1);
            simple(K::None)
          }
        }
      }
    };
    let len = (self.pos - start) as u32;
    let trailing = self.dirs.tree.trivia.len() as u32;
    self.lex_directive_trailing_trivia(kind == K::EndOfDirectiveToken);
    Ok(DirectiveToken {
      kind,
      contextual,
      start: start as u32,
      len,
      leading: trailing,
      trailing,
      end: self.dirs.tree.trivia.len() as u32,
    })
  }

  /// Roslyn's `LexDirectiveTrailingTrivia`: whitespace and `//` comments, and the line break if `newline`.
  fn lex_directive_trailing_trivia(&mut self, newline: bool) {
    loop {
      let start = self.pos;
      let kind = if self.peek(0) == b'/' && self.peek(1) == b'/' && !self.at_end() {
        self.skip_to_end_of_line();
        SyntaxKind::SingleLineCommentTrivia
      } else if self.whitespace_at(start) > 0 {
        self.skip_whitespace();
        SyntaxKind::WhitespaceTrivia
      } else if self.is_newline(start) {
        if !newline {
          return;
        }
        self.pos += self.newline_at(start);
        self.push_structure_trivia(SyntaxKind::EndOfLineTrivia, start);
        return;
      } else {
        return;
      };
      self.push_structure_trivia(kind, start);
    }
  }

  fn push_structure_trivia(&mut self, kind: SyntaxKind, start: usize) {
    self.dirs.tree.trivia.push(TriviaData {
      kind,
      start: start as u32,
      len: (self.pos - start) as u32,
      structure: NONE,
    });
  }

  // ───────────────────────────── the directive parser ─────────────────────────────

  /// Roslyn's `DirectiveParser.ParseDirective`, at a `#`.
  fn parse_directive(
    &mut self,
    active: bool,
    end_is_active: bool,
    following: bool,
  ) -> LResult<Parsed> {
    use SyntaxKind as K;
    let at = self.pos;
    let mut p = DirectiveParser { current: None, active, at };
    let hash_token = p.cur(self)?;
    let hash = p.eat(self, K::HashToken)?;
    let hash_trailing = hash_token.end > hash_token.trailing;
    let contextual = p.cur(self)?.contextual;
    let mut name = (0, 0);
    let mut branch_taken = false;
    let mut condition = false;
    let (kind, slots): (K, Vec<Elem>) = match contextual {
      K::IfKeyword | K::ElifKeyword => {
        let keyword = p.take_as(self, contextual)?;
        let (expression, value) = p.parse_or(self)?;
        let end = p.end_of_directive(self, false)?;
        condition = value;
        if contextual == K::IfKeyword {
          branch_taken = active && value;
          (K::IfDirectiveTrivia, vec![hash, keyword, expression, end])
        } else if self.dirs.has_previous_if_or_elif() {
          branch_taken = end_is_active && value && !self.dirs.previous_branch_taken();
          (K::ElifDirectiveTrivia, vec![hash, keyword, expression, end])
        } else {
          return self.fail(at, "Unexpected preprocessor directive");
        }
      }
      K::ElseKeyword => {
        let keyword = p.take_as(self, contextual)?;
        let end = p.end_of_directive(self, false)?;
        if !self.dirs.has_previous_if_or_elif() {
          return self.fail(at, "Unexpected preprocessor directive");
        }
        branch_taken = end_is_active && !self.dirs.previous_branch_taken();
        (K::ElseDirectiveTrivia, vec![hash, keyword, end])
      }
      K::EndIfKeyword => {
        let keyword = p.take_as(self, contextual)?;
        let end = p.end_of_directive(self, false)?;
        if !self.dirs.has_unfinished_if() {
          return self.fail(at, "Unexpected preprocessor directive");
        }
        (K::EndIfDirectiveTrivia, vec![hash, keyword, end])
      }
      K::RegionKeyword | K::EndRegionKeyword => {
        let keyword = p.take_as(self, contextual)?;
        let end = p.end_with_message(self)?;
        if contextual == K::RegionKeyword {
          (K::RegionDirectiveTrivia, vec![hash, keyword, end])
        } else if self.dirs.has_unfinished_region() {
          (K::EndRegionDirectiveTrivia, vec![hash, keyword, end])
        } else {
          return self.fail(at, "Unexpected preprocessor directive");
        }
      }
      K::DefineKeyword | K::UndefKeyword => {
        if following {
          return self
            .fail(at, "Cannot define/undefine preprocessor symbols after first token in file");
        }
        let keyword = p.take_as(self, contextual)?;
        let identifier = p.cur(self)?;
        if identifier.kind != K::IdentifierToken {
          return self.fail(at, "Identifier expected");
        }
        name = self
          .directive_name(identifier.start as usize, (identifier.start + identifier.len) as usize);
        let identifier = p.take(self)?;
        let end = p.end_of_directive(self, false)?;
        let kind = if contextual == K::DefineKeyword {
          K::DefineDirectiveTrivia
        } else {
          K::UndefDirectiveTrivia
        };
        (kind, vec![hash, keyword, identifier, end])
      }
      K::ErrorKeyword | K::WarningKeyword => {
        let keyword = p.take_as(self, contextual)?;
        let end = p.end_with_message(self)?;
        let kind = if contextual == K::ErrorKeyword {
          K::ErrorDirectiveTrivia
        } else {
          K::WarningDirectiveTrivia
        };
        (kind, vec![hash, keyword, end])
      }
      K::LineKeyword => {
        let keyword = p.take_as(self, contextual)?;
        if p.cur(self)?.kind == K::OpenParenToken {
          let keyword_trailing = self
            .dirs
            .tree
            .tokens
            .last()
            .is_some_and(|it| it.end > it.trailing(&self.dirs.tree.trivia));
          p.parse_line_span(self, hash, keyword, keyword_trailing)?
        } else {
          p.parse_line(self, hash, keyword)?
        }
      }
      K::PragmaKeyword => {
        let keyword = p.take_as(self, contextual)?;
        p.parse_pragma(self, hash, keyword)?
      }
      K::ReferenceKeyword | K::LoadKeyword => {
        if active {
          return self.fail(at, "#r and #load are only allowed in scripts");
        }
        let keyword = p.take_as(self, contextual)?;
        let file = p.eat_or_missing(self, K::StringLiteralToken, false)?;
        let missing = p.was_missing(self, file);
        let end = p.end_of_directive(self, missing || !active)?;
        let kind = if contextual == K::ReferenceKeyword {
          K::ReferenceDirectiveTrivia
        } else {
          K::LoadDirectiveTrivia
        };
        (kind, vec![hash, keyword, file, end])
      }
      K::NullableKeyword => {
        let keyword = p.take_as(self, contextual)?;
        let setting = match p.cur(self)?.kind {
          K::EnableKeyword | K::DisableKeyword | K::RestoreKeyword => p.take(self)?,
          _ => p.eat_or_missing(self, K::DisableKeyword, active)?,
        };
        let setting_missing = p.was_missing(self, setting);
        let target = match p.cur(self)?.kind {
          K::WarningsKeyword | K::AnnotationsKeyword => p.take(self)?,
          K::EndOfDirectiveToken | K::EndOfFileToken => Elem::ABSENT,
          _ => p.eat_or_missing(self, K::WarningsKeyword, !setting_missing && active)?,
        };
        let target_missing = !target.is_absent() && p.was_missing(self, target);
        let end = p.end_of_directive(self, setting_missing || target_missing || !active)?;
        (K::NullableDirectiveTrivia, vec![hash, keyword, setting, target, end])
      }
      K::ExclamationToken => {
        if at != 0 || hash_trailing {
          return self.fail(at, "'#!' directives can be only used in scripts or file-based programs, and only on the first line");
        }
        let exclamation = p.take(self)?;
        let end = p.end_with_message(self)?;
        (K::ShebangDirectiveTrivia, vec![hash, exclamation, end])
      }
      K::ColonToken if !hash_trailing => {
        if active && (following || self.dirs.seen_if) {
          return self.fail(
            at,
            "'#:' directives cannot be after the first token in the file or after '#if'",
          );
        }
        let colon = p.take(self)?;
        let (content, end) = p.end_with_content(self)?;
        (K::IgnoredDirectiveTrivia, vec![hash, colon, content, end])
      }
      _ => return self.fail(at, "Preprocessor directive expected"),
    };
    let mut flags = 0;
    let is_active = match kind {
      K::ElifDirectiveTrivia | K::ElseDirectiveTrivia | K::EndIfDirectiveTrivia => end_is_active,
      _ => active,
    };
    if is_active {
      flags |= flags::IS_ACTIVE;
    }
    if branch_taken {
      flags |= flags::BRANCH_TAKEN;
    }
    if condition && matches!(kind, K::IfDirectiveTrivia | K::ElifDirectiveTrivia) {
      flags |= flags::CONDITION_VALUE;
    }
    let node = self.dirs.tree.add_node(kind, &slots, flags);
    Ok(Parsed { node, kind, branch_taken, name })
  }

  /// The value of an identifier in a directive, without escapes, stored in the directives' names.
  fn directive_name(&mut self, start: usize, end: usize) -> (u32, u32) {
    let at = self.dirs.names.len();
    let text = &self.text[start..end];
    if !text.contains('\\') && !text.starts_with('@') && text.is_ascii() {
      self.dirs.names.push_str(text);
    } else {
      let mut index = start;
      while index < end && self.bytes[index] == b'@' {
        index += 1;
      }
      while index < end {
        let (char, len) = match self.peek_unicode_escape(index) {
          Some(it) if self.bytes[index + 1] != b'x' => it,
          _ => self.char_at(index),
        };
        if super::unicode::flags(char) & super::unicode::FORMAT == 0 {
          self.dirs.names.push(char);
        }
        index += len.max(1);
      }
    }
    let value = &self.dirs.names[at..];
    // Roslyn keeps the first 128 characters of a long name.
    let len = value.char_indices().nth(128).map_or(value.len(), |(at, _)| at);
    (at as u32, len as u32)
  }
}

fn is_branching(kind: SyntaxKind) -> bool {
  matches!(
    kind,
    SyntaxKind::IfDirectiveTrivia
      | SyntaxKind::ElifDirectiveTrivia
      | SyntaxKind::ElseDirectiveTrivia
  )
}

/// Roslyn's `SyntaxFacts.GetPreprocessorKeywordKind`.
fn preprocessor_keyword_kind(text: &str) -> SyntaxKind {
  use SyntaxKind as K;
  match text {
    "true" => K::TrueKeyword,
    "false" => K::FalseKeyword,
    "default" => K::DefaultKeyword,
    "if" => K::IfKeyword,
    "else" => K::ElseKeyword,
    "elif" => K::ElifKeyword,
    "endif" => K::EndIfKeyword,
    "region" => K::RegionKeyword,
    "endregion" => K::EndRegionKeyword,
    "define" => K::DefineKeyword,
    "undef" => K::UndefKeyword,
    "warning" => K::WarningKeyword,
    "error" => K::ErrorKeyword,
    "line" => K::LineKeyword,
    "pragma" => K::PragmaKeyword,
    "hidden" => K::HiddenKeyword,
    "checksum" => K::ChecksumKeyword,
    "disable" => K::DisableKeyword,
    "restore" => K::RestoreKeyword,
    "r" => K::ReferenceKeyword,
    "load" => K::LoadKeyword,
    "nullable" => K::NullableKeyword,
    "enable" => K::EnableKeyword,
    "warnings" => K::WarningsKeyword,
    "annotations" => K::AnnotationsKeyword,
    _ => K::None,
  }
}

/// Roslyn's `SyntaxFacts.IsPreprocessorContextualKeyword`: the keywords that are only keywords after `#`.
fn is_preprocessor_contextual(kind: SyntaxKind) -> bool {
  use SyntaxKind as K;
  !matches!(
    kind,
    K::TrueKeyword
      | K::FalseKeyword
      | K::DefaultKeyword
      | K::HiddenKeyword
      | K::ChecksumKeyword
      | K::DisableKeyword
      | K::RestoreKeyword
      | K::EnableKeyword
      | K::WarningsKeyword
      | K::AnnotationsKeyword
  )
}

/// The parser of a directive, which reads its tokens as it needs them.
struct DirectiveParser {
  current: Option<DirectiveToken>,
  active: bool,
  /// Where the directive starts, for errors.
  at: usize,
}

impl DirectiveParser {
  fn cur(&mut self, lexer: &mut Lexer<'_>) -> LResult<DirectiveToken> {
    if let Some(token) = self.current {
      return Ok(token);
    }
    let token = lexer.lex_directive_token()?;
    self.current = Some(token);
    Ok(token)
  }

  /// Adds the current token to the structures' tree as `kind`.
  fn take_as(&mut self, lexer: &mut Lexer<'_>, kind: SyntaxKind) -> LResult<Elem> {
    let token = self.cur(lexer)?;
    let id = push_token(
      &mut lexer.dirs.tree,
      kind,
      token.start,
      token.len,
      token.leading,
      token.trailing,
      token.end,
    );
    self.current = None;
    Ok(Elem::token(id))
  }

  fn take(&mut self, lexer: &mut Lexer<'_>) -> LResult<Elem> {
    let kind = self.cur(lexer)?.kind;
    self.take_as(lexer, kind)
  }

  fn eat(&mut self, lexer: &mut Lexer<'_>, kind: SyntaxKind) -> LResult<Elem> {
    if self.cur(lexer)?.kind != kind {
      return lexer.fail(self.at, "Unexpected token in a directive");
    }
    self.take_as(lexer, kind)
  }

  /// A token of `kind` that isn't there.
  fn missing(&mut self, lexer: &mut Lexer<'_>, kind: SyntaxKind) -> LResult<Elem> {
    let start = self.cur(lexer)?.start;
    let trivia = lexer.dirs.tree.trivia.len() as u32;
    let id = push_token(&mut lexer.dirs.tree, kind, start, 0, trivia, trivia, trivia);
    Ok(Elem::token(id))
  }

  fn was_missing(&self, lexer: &Lexer<'_>, elem: Elem) -> bool {
    elem.as_token().is_some_and(|it| {
      let token = lexer.dirs.tree.tokens[it as usize];
      token.len == 0 && token.kind != SyntaxKind::EndOfDirectiveToken
    })
  }

  /// Roslyn's `EatToken(kind, reportError)`: a missing token if it isn't there, which fails if `report`.
  fn eat_or_missing(
    &mut self,
    lexer: &mut Lexer<'_>,
    kind: SyntaxKind,
    report: bool,
  ) -> LResult<Elem> {
    if self.cur(lexer)?.kind == kind {
      return self.take(lexer);
    }
    if report {
      return lexer.fail(self.at, "Unexpected token in a directive");
    }
    self.missing(lexer, kind)
  }

  /// Roslyn's `ParseEndOfDirective`: the tokens before the end of the line are skipped, which fails unless
  /// `ignore`.
  fn end_of_directive(&mut self, lexer: &mut Lexer<'_>, ignore: bool) -> LResult<Elem> {
    if self.cur(lexer)?.kind != SyntaxKind::EndOfDirectiveToken {
      if !ignore {
        return lexer.fail(self.at, "Single-line comment or end-of-line expected");
      }
      let start = self.cur(lexer)?.start;
      let mut end = start;
      while self.cur(lexer)?.kind != SyntaxKind::EndOfDirectiveToken {
        end = self.cur(lexer)?.full_end(&lexer.dirs.tree);
        self.current = None;
      }
      self.lead_end(lexer, SyntaxKind::SkippedTokensTrivia, start, end)?;
    }
    self.take_as(lexer, SyntaxKind::EndOfDirectiveToken)
  }

  /// Gives the end of the directive leading trivia of `kind` from `start` to `end`.
  fn lead_end(
    &mut self,
    lexer: &mut Lexer<'_>,
    kind: SyntaxKind,
    start: u32,
    end: u32,
  ) -> LResult<()> {
    let mut eod = self.cur(lexer)?;
    let trivia = &mut lexer.dirs.tree.trivia;
    let leading = trivia.len() as u32;
    trivia.push(TriviaData { kind, start, len: end - start, structure: NONE });
    let trailing = trivia.len() as u32;
    for at in eod.trailing..eod.end {
      let it = trivia[at as usize];
      trivia.push(it);
    }
    eod.leading = leading;
    eod.trailing = trailing;
    eod.end = trivia.len() as u32;
    self.current = Some(eod);
    Ok(())
  }

  /// Roslyn's `LexEndOfDirectiveWithOptionalPreprocessingMessage`: the rest of the line is a message.
  fn end_with_message(&mut self, lexer: &mut Lexer<'_>) -> LResult<Elem> {
    let (start, end) = self.message(lexer);
    let eod = self.cur(lexer)?;
    debug_assert_eq!(eod.kind, SyntaxKind::EndOfDirectiveToken);
    if end > start {
      self.lead_end(lexer, SyntaxKind::PreprocessingMessageTrivia, start, end)?;
    }
    self.take_as(lexer, SyntaxKind::EndOfDirectiveToken)
  }

  /// Roslyn's `LexEndOfDirectiveWithOptionalContent`: the rest of the line is a string token.
  fn end_with_content(&mut self, lexer: &mut Lexer<'_>) -> LResult<(Elem, Elem)> {
    let (start, end) = self.message(lexer);
    let content = if end > start {
      let trivia = lexer.dirs.tree.trivia.len() as u32;
      let id = push_token(
        &mut lexer.dirs.tree,
        SyntaxKind::StringLiteralToken,
        start,
        end - start,
        trivia,
        trivia,
        trivia,
      );
      Elem::token(id)
    } else {
      Elem::ABSENT
    };
    let end = self.take_as(lexer, SyntaxKind::EndOfDirectiveToken)?;
    Ok((content, end))
  }

  /// Reads the rest of the line, up to its break.
  fn message(&mut self, lexer: &mut Lexer<'_>) -> (u32, u32) {
    debug_assert!(self.current.is_none());
    let start = lexer.pos;
    lexer.skip_to_end_of_line();
    (start as u32, lexer.pos as u32)
  }

  fn parse_or(&mut self, lexer: &mut Lexer<'_>) -> LResult<(Elem, bool)> {
    let (mut left, mut value) = self.parse_and(lexer)?;
    while self.cur(lexer)?.kind == SyntaxKind::BarBarToken {
      let op = self.take(lexer)?;
      let (right, other) = self.parse_and(lexer)?;
      left = Elem::node(lexer.dirs.tree.add_node(
        SyntaxKind::LogicalOrExpression,
        &[left, op, right],
        0,
      ));
      value = value || other;
    }
    Ok((left, value))
  }

  fn parse_and(&mut self, lexer: &mut Lexer<'_>) -> LResult<(Elem, bool)> {
    let (mut left, mut value) = self.parse_equality(lexer)?;
    while self.cur(lexer)?.kind == SyntaxKind::AmpersandAmpersandToken {
      let op = self.take(lexer)?;
      let (right, other) = self.parse_equality(lexer)?;
      left = Elem::node(lexer.dirs.tree.add_node(
        SyntaxKind::LogicalAndExpression,
        &[left, op, right],
        0,
      ));
      value = value && other;
    }
    Ok((left, value))
  }

  fn parse_equality(&mut self, lexer: &mut Lexer<'_>) -> LResult<(Elem, bool)> {
    let (mut left, mut value) = self.parse_not(lexer)?;
    loop {
      let kind = match self.cur(lexer)?.kind {
        SyntaxKind::EqualsEqualsToken => SyntaxKind::EqualsExpression,
        SyntaxKind::ExclamationEqualsToken => SyntaxKind::NotEqualsExpression,
        _ => break,
      };
      let op = self.take(lexer)?;
      let (right, other) = self.parse_equality(lexer)?;
      left = Elem::node(lexer.dirs.tree.add_node(kind, &[left, op, right], 0));
      value = (value == other) == (kind == SyntaxKind::EqualsExpression);
    }
    Ok((left, value))
  }

  fn parse_not(&mut self, lexer: &mut Lexer<'_>) -> LResult<(Elem, bool)> {
    lexer.check_stack()?;
    if self.cur(lexer)?.kind == SyntaxKind::ExclamationToken {
      let op = self.take(lexer)?;
      let (operand, value) = self.parse_not(lexer)?;
      let node = lexer.dirs.tree.add_node(SyntaxKind::LogicalNotExpression, &[op, operand], 0);
      return Ok((Elem::node(node), !value));
    }
    self.parse_primary(lexer)
  }

  fn parse_primary(&mut self, lexer: &mut Lexer<'_>) -> LResult<(Elem, bool)> {
    let token = self.cur(lexer)?;
    match token.kind {
      SyntaxKind::OpenParenToken => {
        let open = self.take(lexer)?;
        let (expression, value) = self.parse_or(lexer)?;
        let close = self.eat(lexer, SyntaxKind::CloseParenToken)?;
        let node = lexer.dirs.tree.add_node(
          SyntaxKind::ParenthesizedExpression,
          &[open, expression, close],
          0,
        );
        Ok((Elem::node(node), value))
      }
      SyntaxKind::IdentifierToken => {
        let name = lexer.directive_name(token.start as usize, (token.start + token.len) as usize);
        let id = &lexer.dirs.names[name.0 as usize..(name.0 + name.1) as usize];
        let value = if id.eq_ignore_ascii_case("true") {
          true
        } else if id.eq_ignore_ascii_case("false") {
          false
        } else {
          lexer.dirs.is_defined(id)
        };
        lexer.dirs.names.truncate(name.0 as usize);
        let identifier = self.take(lexer)?;
        let node = lexer.dirs.tree.add_node(SyntaxKind::IdentifierName, &[identifier], 0);
        Ok((Elem::node(node), value))
      }
      SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword => {
        let kind = if token.kind == SyntaxKind::TrueKeyword {
          SyntaxKind::TrueLiteralExpression
        } else {
          SyntaxKind::FalseLiteralExpression
        };
        let literal = self.take(lexer)?;
        let node = lexer.dirs.tree.add_node(kind, &[literal], 0);
        Ok((Elem::node(node), token.kind == SyntaxKind::TrueKeyword))
      }
      _ => lexer.fail(self.at, "Invalid preprocessor expression"),
    }
  }

  /// Roslyn's `ParseLineDirective`.
  fn parse_line(
    &mut self,
    lexer: &mut Lexer<'_>,
    hash: Elem,
    keyword: Elem,
  ) -> LResult<(SyntaxKind, Vec<Elem>)> {
    use SyntaxKind as K;
    let mut file = Elem::ABSENT;
    let mut saw_line_but_not_file = false;
    let line = match self.cur(lexer)?.kind {
      K::DefaultKeyword | K::HiddenKeyword => self.take(lexer)?,
      _ => {
        let line = self.eat_or_missing(lexer, K::NumericLiteralToken, self.active)?;
        saw_line_but_not_file = true;
        if self.active && !self.was_missing(lexer, line) {
          let token = lexer.dirs.tree.tokens[line.as_token().unwrap_or(0) as usize];
          let text = &lexer.text[token.start as usize..(token.start + token.len) as usize];
          if text.parse::<i32>().is_ok_and(|it| it < 1) {
            return lexer.fail(self.at, "Invalid line number");
          }
        }
        let missing = self.was_missing(lexer, line);
        let separated = missing
          || lexer
            .dirs
            .tree
            .tokens
            .last()
            .is_some_and(|it| it.end > it.trailing(&lexer.dirs.tree.trivia));
        if self.cur(lexer)?.kind == K::StringLiteralToken && separated {
          file = self.take(lexer)?;
          saw_line_but_not_file = false;
        }
        line
      }
    };
    let ignore = self.was_missing(lexer, line) || !self.active;
    if !ignore && saw_line_but_not_file && self.cur(lexer)?.kind != K::EndOfDirectiveToken {
      return lexer.fail(self.at, "Filename, single-line comment or end-of-line expected");
    }
    let end = self.end_of_directive(lexer, ignore)?;
    Ok((K::LineDirectiveTrivia, vec![hash, keyword, line, file, end]))
  }

  /// Roslyn's `ParseLineSpanDirective`.
  fn parse_line_span(
    &mut self,
    lexer: &mut Lexer<'_>,
    hash: Elem,
    keyword: Elem,
    keyword_trailing: bool,
  ) -> LResult<(SyntaxKind, Vec<Elem>)> {
    use SyntaxKind as K;
    let mut report = self.active;
    if !keyword_trailing {
      return lexer.fail(self.at, "The #line directive requires a space");
    }
    let (start, start_line, start_char) = self.line_position(lexer, &mut report)?;
    let minus = self.eat_or_missing(lexer, K::MinusToken, report)?;
    if self.was_missing(lexer, minus) {
      report = false;
    }
    let (end, end_line, end_char) = self.line_position(lexer, &mut report)?;
    if report && (end_line < start_line || (end_line == start_line && end_char < start_char)) {
      return lexer.fail(
        self.at,
        "The #line directive end position must be greater than or equal to the start position",
      );
    }
    let offset = if self.cur(lexer)?.kind == K::NumericLiteralToken {
      self.line_number(lexer, &mut report, 0x10000)?.0
    } else {
      Elem::ABSENT
    };
    let file = self.eat_or_missing(lexer, K::StringLiteralToken, report)?;
    if self.was_missing(lexer, file) {
      report = false;
    }
    // The tokens must be apart, but for missing ones.
    let tokens = &lexer.dirs.tree.tokens;
    let close = tokens.len() - if offset.is_absent() { 2 } else { 3 };
    let apart = |a: usize, b: usize| {
      let (a, b) = (tokens[a], tokens[b]);
      a.len == 0
        || b.len == 0
        || a.end > a.trailing(&lexer.dirs.tree.trivia)
        || b.trailing(&lexer.dirs.tree.trivia) > b.leading
    };
    if !offset.is_absent() && !apart(close, close + 1) {
      return lexer.fail(self.at, "The #line directive requires a space");
    }
    if !apart(tokens.len() - 2, tokens.len() - 1) {
      return lexer.fail(self.at, "The #line directive requires a space");
    }
    let eod = self.end_of_directive(lexer, !report)?;
    Ok((K::LineSpanDirectiveTrivia, vec![hash, keyword, start, minus, end, offset, file, eod]))
  }

  /// Roslyn's `ParseLineDirectivePosition`: `(line, character)`.
  fn line_position(
    &mut self,
    lexer: &mut Lexer<'_>,
    report: &mut bool,
  ) -> LResult<(Elem, i64, i64)> {
    use SyntaxKind as K;
    let open = self.eat_or_missing(lexer, K::OpenParenToken, *report)?;
    if self.was_missing(lexer, open) {
      *report = false;
    }
    let (line, line_value) = self.line_number(lexer, report, 0xfeefed)?;
    let comma = self.eat_or_missing(lexer, K::CommaToken, *report)?;
    if self.was_missing(lexer, comma) {
      *report = false;
    }
    let (character, character_value) = self.line_number(lexer, report, 0x10000)?;
    let close = self.eat_or_missing(lexer, K::CloseParenToken, *report)?;
    if self.was_missing(lexer, close) {
      *report = false;
    }
    let node =
      lexer.dirs.tree.add_node(K::LineDirectivePosition, &[open, line, comma, character, close], 0);
    Ok((Elem::node(node), line_value, character_value))
  }

  /// Roslyn's `ParseLineDirectiveNumericLiteral`.
  fn line_number(
    &mut self,
    lexer: &mut Lexer<'_>,
    report: &mut bool,
    most: i64,
  ) -> LResult<(Elem, i64)> {
    let token = self.eat_or_missing(lexer, SyntaxKind::NumericLiteralToken, *report)?;
    if self.was_missing(lexer, token) {
      *report = false;
      return Ok((token, 0));
    }
    let data = lexer.dirs.tree.tokens[token.as_token().unwrap_or(0) as usize];
    let value: i64 =
      lexer.text[data.start as usize..(data.start + data.len) as usize].parse().unwrap_or(0);
    if !(1..=most).contains(&value) {
      return lexer.fail(self.at, "The #line directive value is missing or out of range");
    }
    Ok((token, value))
  }

  /// Roslyn's `ParsePragmaDirective`, whose problems are all warnings.
  fn parse_pragma(
    &mut self,
    lexer: &mut Lexer<'_>,
    hash: Elem,
    pragma: Elem,
  ) -> LResult<(SyntaxKind, Vec<Elem>)> {
    use SyntaxKind as K;
    if self.cur(lexer)?.contextual == K::WarningKeyword {
      let warning = self.take_as(lexer, K::WarningKeyword)?;
      if matches!(self.cur(lexer)?.kind, K::DisableKeyword | K::RestoreKeyword) {
        let style = self.take(lexer)?;
        let mut ids = Vec::new();
        while self.cur(lexer)?.kind != K::EndOfDirectiveToken {
          let id = match self.cur(lexer)?.kind {
            K::NumericLiteralToken => {
              let token = self.take(lexer)?;
              lexer.dirs.tree.add_node(K::NumericLiteralExpression, &[token], 0)
            }
            K::IdentifierToken => {
              let token = self.take(lexer)?;
              lexer.dirs.tree.add_node(K::IdentifierName, &[token], 0)
            }
            _ => {
              let token = self.missing(lexer, K::NumericLiteralToken)?;
              lexer.dirs.tree.add_node(K::NumericLiteralExpression, &[token], 0)
            }
          };
          ids.push(Elem::node(id));
          if self.cur(lexer)?.kind != K::CommaToken {
            break;
          }
          ids.push(self.take(lexer)?);
        }
        let list = if ids.is_empty() {
          Elem::ABSENT
        } else {
          Elem::node(lexer.dirs.tree.add_node(K::List, &ids, 0))
        };
        let end = self.end_of_directive(lexer, true)?;
        return Ok((
          K::PragmaWarningDirectiveTrivia,
          vec![hash, pragma, warning, style, list, end],
        ));
      }
      let style = self.eat_or_missing(lexer, K::DisableKeyword, false)?;
      let end = self.end_of_directive(lexer, true)?;
      return Ok((
        K::PragmaWarningDirectiveTrivia,
        vec![hash, pragma, warning, style, Elem::ABSENT, end],
      ));
    }
    if self.cur(lexer)?.kind == K::ChecksumKeyword {
      let checksum = self.take(lexer)?;
      let file = self.eat_or_missing(lexer, K::StringLiteralToken, false)?;
      let guid = self.eat_or_missing(lexer, K::StringLiteralToken, false)?;
      let bytes = self.eat_or_missing(lexer, K::StringLiteralToken, false)?;
      let end = self.end_of_directive(lexer, true)?;
      return Ok((
        K::PragmaChecksumDirectiveTrivia,
        vec![hash, pragma, checksum, file, guid, bytes, end],
      ));
    }
    let warning = self.eat_or_missing(lexer, K::WarningKeyword, false)?;
    let style = self.eat_or_missing(lexer, K::DisableKeyword, false)?;
    let end = self.end_of_directive(lexer, true)?;
    Ok((K::PragmaWarningDirectiveTrivia, vec![hash, pragma, warning, style, Elem::ABSENT, end]))
  }
}

impl DirectiveToken {
  /// Where its trailing trivia ends.
  fn full_end(&self, tree: &Tree) -> u32 {
    if self.end > self.trailing {
      let last = tree.trivia[self.end as usize - 1];
      last.start + last.len
    } else {
      self.start + self.len
    }
  }
}

fn push_token(
  tree: &mut Tree,
  kind: SyntaxKind,
  start: u32,
  len: u32,
  leading: u32,
  trailing: u32,
  end: u32,
) -> u32 {
  tree.add_token(kind, start, len, leading, trailing, end)
}
