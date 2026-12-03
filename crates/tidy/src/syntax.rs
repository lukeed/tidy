//! Syntax errors of the parsers: a message and an offset. Ported from bun's `syntax_error.rs` (MIT).

use std::cell::Cell;

/// A syntax error: its message, and the byte offset in the text.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) struct SyntaxError(pub(crate) Message, pub(crate) u32);

/// Where a parser records its syntax error. The error that it propagates, [`Rejected`], is zero-sized, so the success
/// path doesn't pay for carrying the reason.
pub(crate) struct Rejection(Cell<SyntaxError>);

impl Default for Rejection {
  fn default() -> Self {
    Rejection(Cell::new(SyntaxError(Message::UnexpectedToken, 0)))
  }
}

/// The input was rejected, and the reason was recorded in a [`Rejection`].
#[derive(Debug, Copy, Clone)]
pub(crate) struct Rejected(());

impl Rejection {
  #[cold]
  pub(crate) fn note(&self, message: Message, offset: u32) -> Rejected {
    self.0.set(SyntaxError(message, offset));
    Rejected(())
  }

  /// The most recently recorded error.
  #[cold]
  pub(crate) fn reason(&self) -> SyntaxError {
    self.0.get()
  }
}

macro_rules! messages {
  ($($(#[$meta:meta])* $name:ident = $text:literal,)*) => {
    #[derive(Debug, Copy, Clone, PartialEq, Eq)]
    pub(crate) enum Message {
      $($(#[$meta])* $name,)*
    }

    impl Message {
      pub(crate) fn text(self) -> &'static str {
        match self {
          $($(#[$meta])* Message::$name => $text,)*
        }
      }
    }
  };
}

messages! {
  // Style sheets
  AtRuleWithoutName = "Expected a name after \"@\"",
  ExpectedColon = "Expected \":\"",
  NeitherDeclarationNorRule = "Expected a declaration or a rule",
  PropertyWithoutName = "Expected a property name",
  RuleWithoutSelector = "Expected a selector",
  UnclosedInterpolation = "Unclosed interpolation",
  UnexpectedClosingBrace = "Unexpected \"}\"",
  UnexpectedColon = "Unexpected \":\"",
  UnreadableAtRule = "Invalid at-rule parameters",
  UnreadableValue = "Invalid value",
  // Sass
  IndentedDocument = "Indenting at the beginning of the document is illegal",
  InconsistentIndent = "Inconsistent indentation",
  MixedIndent = "Tabs and spaces may not be mixed",
  NothingMayBeIndented = "Nothing may be indented beneath this",
  // Handlebars
  AttributeInEndTag = "An end tag cannot have attributes",
  EndTagOfVoidElement = "This element cannot have an end tag",
  EndTagWithoutStartTag = "This end tag has no start tag",
  ExpectedClosingParenthesis = "Expected \")\"",
  ExpectedEndOfMustache = "Expected \"}}\"",
  ExpectedName = "Expected a name",
  InvalidBlockParameters = "Invalid block parameters",
  InvalidDoctype = "Invalid doctype",
  InvalidPath = "\"..\", \".\" and \"this\" can only be at the start of a path",
  InvalidTagName = "Invalid element name",
  MisplacedBlock = "A block can only be inside an element or another block",
  MisplacedComment = "A comment is not allowed here",
  MisplacedBranch = "\"elif\" and \"else\" can only be in an \"if\" block, before its \"else\"",
  MisplacedMustache = "A mustache is not allowed here",
  SelfClosingEndTag = "An end tag cannot be self-closing",
  TooLarge = "The file is too large",
  UnclosedBlock = "Unclosed block",
  UnclosedBracket = "Unclosed bracket",
  UnclosedComment = "Unclosed comment",
  UnclosedElement = "Unclosed element",
  UnclosedString = "Unclosed string",
  UnexpectedCharacter = "Unexpected character",
  UnexpectedClose = "This closing tag has no open block",
  UnexpectedEnd = "Unexpected end of file",
  UnexpectedToken = "Unexpected token",
  UnquotedValueWithMustache = "An attribute value that mixes text and a mustache needs quotes",
  UnsupportedMustache = "Partials, decorators and raw blocks are not supported",
  WrongEndTag = "This end tag does not match the open element",
  WrongNameAtEndOfBlock = "This name does not match the open block",
  // JSON
  CommentInJson = "Comments are not allowed in JSON",
  DuplicateProto = "Redefinition of __proto__ property",
  ArrayHole = "An array can't have holes",
  InvalidEscape = "Invalid escape sequence",
  InvalidNumber = "Invalid number",
  NotJson = "This is not allowed in JSON",
  // TOML
  ExpectedBrace = "Expected \"{\" or \"}\"",
  ExpectedBracket = "Expected \"[\" or \"]\"",
  ExpectedComma = "Expected \",\"",
  ExpectedLineBreak = "Expected a line break",
  ExpectedValue = "Expected a value",
  InvalidCharacter = "Invalid character",
  LineBreakInInlineTable = "An inline table cannot have line breaks",
  // YAML
  AliasWithProperties = "An alias cannot have a tag or an anchor",
  BadAnchor = "An anchor or alias needs a name",
  BadDirective = "Invalid directive",
  BadIndent = "Bad indentation",
  BadScalarStart = "A plain scalar cannot start with this character",
  BadTag = "Invalid tag",
  BlockAfterDocumentStart = "A block collection cannot start on the line of ---",
  BlockInFlow = "A block collection cannot be in a flow collection",
  CommentWithoutSpace = "A comment needs white space before it",
  ExpectedDocumentStart = "Expected ---",
  KeyTooLong = "An implicit key must be shorter than 1024 characters",
  MissingNewlineAfterProps = "Expected a line break after the tag or anchor of a block sequence",
  MultilineImplicitKey = "An implicit key must be on one line",
  MultipleAnchors = "A node can have one anchor",
  MultipleTags = "A node can have one tag",
  PropertyWithoutSpace = "A tag or anchor needs white space after it",
  TabIndent = "Tabs are not allowed as indentation",
  // GraphQL
  EmptyExtension = "This extension is empty",
  ExpectedClosingBracket = "Expected \"]\"",
  ExpectedDefinition = "Expected a definition",
  ExpectedDigit = "Expected a digit",
  ExpectedDirectiveLocation = "Expected a directive location",
  ExpectedOpeningBrace = "Expected \"{\"",
  // Svelte
  #[cfg(feature = "svelte")]
  ChildrenNotAllowed = "This element cannot have children",
  #[cfg(feature = "svelte")]
  DeprecatedTagOption = "The \"tag\" option is called \"customElement\" now",
  #[cfg(feature = "svelte")]
  DirectiveWithoutName = "Expected a name after \":\"",
  #[cfg(feature = "svelte")]
  ElseIfInOneWord = "\"elseif\" is written \"else if\"",
  #[cfg(feature = "svelte")]
  EndTagOfClosedElement = "Another element has already closed the element this end tag is for",
  #[cfg(feature = "svelte")]
  ExpectedClosingBrace = "Expected \"}\"",
  #[cfg(feature = "svelte")]
  ExpectedEndOfTag = "Expected \">\"",
  #[cfg(feature = "svelte")]
  ExpectedOpeningParenthesis = "Expected \"(\"",
  #[cfg(feature = "svelte")]
  ExpectedPattern = "Expected a name or a destructuring pattern",
  #[cfg(feature = "svelte")]
  ExpectedWhiteSpace = "Expected white space",
  #[cfg(feature = "svelte")]
  InvalidCustomElementName = "Invalid custom element name",
  #[cfg(feature = "svelte")]
  InvalidCustomElementOption = "\"customElement\" must be a string or an object",
  #[cfg(feature = "svelte")]
  InvalidDebugTag = "{@debug} takes names separated by commas",
  #[cfg(feature = "svelte")]
  InvalidDeclarationTag = "Only \"let\" and \"const\" can be declared here",
  #[cfg(feature = "svelte")]
  InvalidDirectiveValue = "The value of a directive must be one expression in braces",
  #[cfg(feature = "svelte")]
  InvalidOptionValue = "Invalid value for this option",
  #[cfg(feature = "svelte")]
  InvalidRenderTag = "{@render} takes a function call",
  #[cfg(feature = "svelte")]
  InvalidScriptContext = "\"context\" can only be \"module\"",
  #[cfg(feature = "svelte")]
  InvalidThis = "\"this\" must be an expression in braces",
  #[cfg(feature = "svelte")]
  MisplacedClause = "This clause is not directly inside a block that can have it",
  #[cfg(feature = "svelte")]
  MisplacedTag = "A {@...} tag is not allowed here",
  #[cfg(feature = "svelte")]
  MissingThis = "This element needs a \"this\" attribute with a value",
  #[cfg(feature = "svelte")]
  NeedsEmbeddedFormatting = "Svelte cannot be formatted with embeddedLanguageFormatting set to \"off\"",
  #[cfg(feature = "svelte")]
  NotAtTopLevel = "This element must be at the top level of the component",
  #[cfg(feature = "svelte")]
  NotStaticOption = "<svelte:options> can only have plain attributes",
  #[cfg(feature = "svelte")]
  RepeatedAttribute = "An element can have this attribute only once",
  #[cfg(feature = "svelte")]
  RepeatedClause = "A block can have this clause only once",
  #[cfg(feature = "svelte")]
  RepeatedElement = "A component can have this element only once",
  #[cfg(feature = "svelte")]
  ReservedCustomElementName = "This custom element name is reserved",
  #[cfg(feature = "svelte")]
  ReservedScriptAttribute = "This attribute is reserved on <script>",
  #[cfg(feature = "svelte")]
  ReservedWord = "A reserved word cannot be a name here",
  #[cfg(feature = "svelte")]
  SequenceInConstTag = "A comma expression needs parentheses here",
  #[cfg(feature = "svelte")]
  UnexpectedEndOfBlock = "There is no open block to end here",
  #[cfg(feature = "svelte")]
  UnknownBlock = "There is no such {#...} block",
  #[cfg(feature = "svelte")]
  UnknownOption = "<svelte:options> has no such option",
  #[cfg(feature = "svelte")]
  UnknownSvelteElement = "There is no such <svelte:...> element",
  #[cfg(feature = "svelte")]
  UnknownTag = "There is no such {@...} tag",
  #[cfg(feature = "svelte")]
  ValueOfModuleAttribute = "\"module\" cannot have a value",
  #[cfg(feature = "svelte")]
  TypeScriptInJavaScript = "This is TypeScript, which needs <script lang=\"ts\">",
  // XML
  ExpectedClose = "Expected \">\"",
  ExpectedDeclarationEnd = "Expected \"?>\"",
  ExpectedElement = "Expected an element",
  ExpectedEndOfInput = "Expected the end of the file",
  ExpectedEndTag = "Expected an end tag",
  ExpectedEquals = "Expected \"=\"",
  ExpectedExternalId = "Expected SYSTEM or PUBLIC",
  ExpectedString = "Expected a quoted value",
  ExpectedTagEnd = "Expected \">\" or \"/>\"",
}
