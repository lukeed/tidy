//! Roslyn's `SyntaxFacts` that the lexer and parser use: keywords and the kinds of tokens.

use crate::csharp::syntax::SyntaxKind;

/// The keywords: their text, the kind of their token, and their contextual kind. A contextual keyword's token is an
/// identifier.
static WORDS: [(&[u8], SyntaxKind, SyntaxKind); 132] = [
  (b"bool", SyntaxKind::BoolKeyword, SyntaxKind::BoolKeyword),
  (b"byte", SyntaxKind::ByteKeyword, SyntaxKind::ByteKeyword),
  (b"sbyte", SyntaxKind::SByteKeyword, SyntaxKind::SByteKeyword),
  (b"short", SyntaxKind::ShortKeyword, SyntaxKind::ShortKeyword),
  (b"ushort", SyntaxKind::UShortKeyword, SyntaxKind::UShortKeyword),
  (b"int", SyntaxKind::IntKeyword, SyntaxKind::IntKeyword),
  (b"uint", SyntaxKind::UIntKeyword, SyntaxKind::UIntKeyword),
  (b"long", SyntaxKind::LongKeyword, SyntaxKind::LongKeyword),
  (b"ulong", SyntaxKind::ULongKeyword, SyntaxKind::ULongKeyword),
  (b"double", SyntaxKind::DoubleKeyword, SyntaxKind::DoubleKeyword),
  (b"float", SyntaxKind::FloatKeyword, SyntaxKind::FloatKeyword),
  (b"decimal", SyntaxKind::DecimalKeyword, SyntaxKind::DecimalKeyword),
  (b"string", SyntaxKind::StringKeyword, SyntaxKind::StringKeyword),
  (b"char", SyntaxKind::CharKeyword, SyntaxKind::CharKeyword),
  (b"void", SyntaxKind::VoidKeyword, SyntaxKind::VoidKeyword),
  (b"object", SyntaxKind::ObjectKeyword, SyntaxKind::ObjectKeyword),
  (b"typeof", SyntaxKind::TypeOfKeyword, SyntaxKind::TypeOfKeyword),
  (b"sizeof", SyntaxKind::SizeOfKeyword, SyntaxKind::SizeOfKeyword),
  (b"null", SyntaxKind::NullKeyword, SyntaxKind::NullKeyword),
  (b"true", SyntaxKind::TrueKeyword, SyntaxKind::TrueKeyword),
  (b"false", SyntaxKind::FalseKeyword, SyntaxKind::FalseKeyword),
  (b"if", SyntaxKind::IfKeyword, SyntaxKind::IfKeyword),
  (b"else", SyntaxKind::ElseKeyword, SyntaxKind::ElseKeyword),
  (b"while", SyntaxKind::WhileKeyword, SyntaxKind::WhileKeyword),
  (b"for", SyntaxKind::ForKeyword, SyntaxKind::ForKeyword),
  (b"foreach", SyntaxKind::ForEachKeyword, SyntaxKind::ForEachKeyword),
  (b"do", SyntaxKind::DoKeyword, SyntaxKind::DoKeyword),
  (b"switch", SyntaxKind::SwitchKeyword, SyntaxKind::SwitchKeyword),
  (b"case", SyntaxKind::CaseKeyword, SyntaxKind::CaseKeyword),
  (b"default", SyntaxKind::DefaultKeyword, SyntaxKind::DefaultKeyword),
  (b"try", SyntaxKind::TryKeyword, SyntaxKind::TryKeyword),
  (b"catch", SyntaxKind::CatchKeyword, SyntaxKind::CatchKeyword),
  (b"finally", SyntaxKind::FinallyKeyword, SyntaxKind::FinallyKeyword),
  (b"lock", SyntaxKind::LockKeyword, SyntaxKind::LockKeyword),
  (b"goto", SyntaxKind::GotoKeyword, SyntaxKind::GotoKeyword),
  (b"break", SyntaxKind::BreakKeyword, SyntaxKind::BreakKeyword),
  (b"continue", SyntaxKind::ContinueKeyword, SyntaxKind::ContinueKeyword),
  (b"return", SyntaxKind::ReturnKeyword, SyntaxKind::ReturnKeyword),
  (b"throw", SyntaxKind::ThrowKeyword, SyntaxKind::ThrowKeyword),
  (b"public", SyntaxKind::PublicKeyword, SyntaxKind::PublicKeyword),
  (b"private", SyntaxKind::PrivateKeyword, SyntaxKind::PrivateKeyword),
  (b"internal", SyntaxKind::InternalKeyword, SyntaxKind::InternalKeyword),
  (b"protected", SyntaxKind::ProtectedKeyword, SyntaxKind::ProtectedKeyword),
  (b"static", SyntaxKind::StaticKeyword, SyntaxKind::StaticKeyword),
  (b"readonly", SyntaxKind::ReadOnlyKeyword, SyntaxKind::ReadOnlyKeyword),
  (b"sealed", SyntaxKind::SealedKeyword, SyntaxKind::SealedKeyword),
  (b"const", SyntaxKind::ConstKeyword, SyntaxKind::ConstKeyword),
  (b"fixed", SyntaxKind::FixedKeyword, SyntaxKind::FixedKeyword),
  (b"stackalloc", SyntaxKind::StackAllocKeyword, SyntaxKind::StackAllocKeyword),
  (b"volatile", SyntaxKind::VolatileKeyword, SyntaxKind::VolatileKeyword),
  (b"new", SyntaxKind::NewKeyword, SyntaxKind::NewKeyword),
  (b"override", SyntaxKind::OverrideKeyword, SyntaxKind::OverrideKeyword),
  (b"abstract", SyntaxKind::AbstractKeyword, SyntaxKind::AbstractKeyword),
  (b"virtual", SyntaxKind::VirtualKeyword, SyntaxKind::VirtualKeyword),
  (b"event", SyntaxKind::EventKeyword, SyntaxKind::EventKeyword),
  (b"extern", SyntaxKind::ExternKeyword, SyntaxKind::ExternKeyword),
  (b"ref", SyntaxKind::RefKeyword, SyntaxKind::RefKeyword),
  (b"out", SyntaxKind::OutKeyword, SyntaxKind::OutKeyword),
  (b"in", SyntaxKind::InKeyword, SyntaxKind::InKeyword),
  (b"is", SyntaxKind::IsKeyword, SyntaxKind::IsKeyword),
  (b"as", SyntaxKind::AsKeyword, SyntaxKind::AsKeyword),
  (b"params", SyntaxKind::ParamsKeyword, SyntaxKind::ParamsKeyword),
  (b"__arglist", SyntaxKind::ArgListKeyword, SyntaxKind::ArgListKeyword),
  (b"__makeref", SyntaxKind::MakeRefKeyword, SyntaxKind::MakeRefKeyword),
  (b"__reftype", SyntaxKind::RefTypeKeyword, SyntaxKind::RefTypeKeyword),
  (b"__refvalue", SyntaxKind::RefValueKeyword, SyntaxKind::RefValueKeyword),
  (b"this", SyntaxKind::ThisKeyword, SyntaxKind::ThisKeyword),
  (b"base", SyntaxKind::BaseKeyword, SyntaxKind::BaseKeyword),
  (b"namespace", SyntaxKind::NamespaceKeyword, SyntaxKind::NamespaceKeyword),
  (b"using", SyntaxKind::UsingKeyword, SyntaxKind::UsingKeyword),
  (b"class", SyntaxKind::ClassKeyword, SyntaxKind::ClassKeyword),
  (b"struct", SyntaxKind::StructKeyword, SyntaxKind::StructKeyword),
  (b"interface", SyntaxKind::InterfaceKeyword, SyntaxKind::InterfaceKeyword),
  (b"enum", SyntaxKind::EnumKeyword, SyntaxKind::EnumKeyword),
  (b"delegate", SyntaxKind::DelegateKeyword, SyntaxKind::DelegateKeyword),
  (b"checked", SyntaxKind::CheckedKeyword, SyntaxKind::CheckedKeyword),
  (b"unchecked", SyntaxKind::UncheckedKeyword, SyntaxKind::UncheckedKeyword),
  (b"unsafe", SyntaxKind::UnsafeKeyword, SyntaxKind::UnsafeKeyword),
  (b"operator", SyntaxKind::OperatorKeyword, SyntaxKind::OperatorKeyword),
  (b"explicit", SyntaxKind::ExplicitKeyword, SyntaxKind::ExplicitKeyword),
  (b"implicit", SyntaxKind::ImplicitKeyword, SyntaxKind::ImplicitKeyword),
  (b"yield", SyntaxKind::IdentifierToken, SyntaxKind::YieldKeyword),
  (b"partial", SyntaxKind::IdentifierToken, SyntaxKind::PartialKeyword),
  (b"from", SyntaxKind::IdentifierToken, SyntaxKind::FromKeyword),
  (b"group", SyntaxKind::IdentifierToken, SyntaxKind::GroupKeyword),
  (b"join", SyntaxKind::IdentifierToken, SyntaxKind::JoinKeyword),
  (b"into", SyntaxKind::IdentifierToken, SyntaxKind::IntoKeyword),
  (b"let", SyntaxKind::IdentifierToken, SyntaxKind::LetKeyword),
  (b"by", SyntaxKind::IdentifierToken, SyntaxKind::ByKeyword),
  (b"where", SyntaxKind::IdentifierToken, SyntaxKind::WhereKeyword),
  (b"select", SyntaxKind::IdentifierToken, SyntaxKind::SelectKeyword),
  (b"get", SyntaxKind::IdentifierToken, SyntaxKind::GetKeyword),
  (b"set", SyntaxKind::IdentifierToken, SyntaxKind::SetKeyword),
  (b"add", SyntaxKind::IdentifierToken, SyntaxKind::AddKeyword),
  (b"remove", SyntaxKind::IdentifierToken, SyntaxKind::RemoveKeyword),
  (b"orderby", SyntaxKind::IdentifierToken, SyntaxKind::OrderByKeyword),
  (b"alias", SyntaxKind::IdentifierToken, SyntaxKind::AliasKeyword),
  (b"on", SyntaxKind::IdentifierToken, SyntaxKind::OnKeyword),
  (b"equals", SyntaxKind::IdentifierToken, SyntaxKind::EqualsKeyword),
  (b"ascending", SyntaxKind::IdentifierToken, SyntaxKind::AscendingKeyword),
  (b"descending", SyntaxKind::IdentifierToken, SyntaxKind::DescendingKeyword),
  (b"assembly", SyntaxKind::IdentifierToken, SyntaxKind::AssemblyKeyword),
  (b"module", SyntaxKind::IdentifierToken, SyntaxKind::ModuleKeyword),
  (b"type", SyntaxKind::IdentifierToken, SyntaxKind::TypeKeyword),
  (b"global", SyntaxKind::IdentifierToken, SyntaxKind::GlobalKeyword),
  (b"field", SyntaxKind::IdentifierToken, SyntaxKind::FieldKeyword),
  (b"method", SyntaxKind::IdentifierToken, SyntaxKind::MethodKeyword),
  (b"param", SyntaxKind::IdentifierToken, SyntaxKind::ParamKeyword),
  (b"property", SyntaxKind::IdentifierToken, SyntaxKind::PropertyKeyword),
  (b"typevar", SyntaxKind::IdentifierToken, SyntaxKind::TypeVarKeyword),
  (b"nameof", SyntaxKind::IdentifierToken, SyntaxKind::NameOfKeyword),
  (b"async", SyntaxKind::IdentifierToken, SyntaxKind::AsyncKeyword),
  (b"await", SyntaxKind::IdentifierToken, SyntaxKind::AwaitKeyword),
  (b"when", SyntaxKind::IdentifierToken, SyntaxKind::WhenKeyword),
  (b"_", SyntaxKind::IdentifierToken, SyntaxKind::UnderscoreToken),
  (b"var", SyntaxKind::IdentifierToken, SyntaxKind::VarKeyword),
  (b"or", SyntaxKind::IdentifierToken, SyntaxKind::OrKeyword),
  (b"and", SyntaxKind::IdentifierToken, SyntaxKind::AndKeyword),
  (b"not", SyntaxKind::IdentifierToken, SyntaxKind::NotKeyword),
  (b"with", SyntaxKind::IdentifierToken, SyntaxKind::WithKeyword),
  (b"init", SyntaxKind::IdentifierToken, SyntaxKind::InitKeyword),
  (b"record", SyntaxKind::IdentifierToken, SyntaxKind::RecordKeyword),
  (b"managed", SyntaxKind::IdentifierToken, SyntaxKind::ManagedKeyword),
  (b"unmanaged", SyntaxKind::IdentifierToken, SyntaxKind::UnmanagedKeyword),
  (b"required", SyntaxKind::IdentifierToken, SyntaxKind::RequiredKeyword),
  (b"scoped", SyntaxKind::IdentifierToken, SyntaxKind::ScopedKeyword),
  (b"file", SyntaxKind::IdentifierToken, SyntaxKind::FileKeyword),
  (b"allows", SyntaxKind::IdentifierToken, SyntaxKind::AllowsKeyword),
  (b"extension", SyntaxKind::IdentifierToken, SyntaxKind::ExtensionKeyword),
  (b"union", SyntaxKind::IdentifierToken, SyntaxKind::UnionKeyword),
  (b"closed", SyntaxKind::IdentifierToken, SyntaxKind::ClosedKeyword),
  (b"safe", SyntaxKind::IdentifierToken, SyntaxKind::SafeKeyword),
];

/// The size of [`TABLE`], a power of two.
const SIZE: usize = 1024;

/// The only possible slot for this word in the keyword table.
const fn slot(text: &[u8]) -> usize {
  let len = text.len();
  // Distinct slots for all the keywords, checked when building the table.
  (len * 9 + text[0] as usize * 33 + text[len - 1] as usize * 14 + text[len / 2] as usize)
    & (SIZE - 1)
}

/// The words, by [`slot`], an index into [`WORDS`] plus one, or 0 for none.
static TABLE: [u8; SIZE] = {
  let mut table = [0u8; SIZE];
  let mut word = 0;
  while word < WORDS.len() {
    let at = slot(WORDS[word].0);
    assert!(table[at] == 0, "two C# keywords have the same slot");
    table[at] = word as u8 + 1;
    word += 1;
  }
  table
};

/// The kind and contextual kind of the identifier or keyword `text`: `SyntaxFacts.GetKeywordKind` and
/// `GetContextualKeywordKind`, with `IdentifierToken` for neither.
#[inline]
pub(super) fn word_kind(text: &[u8]) -> (SyntaxKind, SyntaxKind) {
  const NEITHER: (SyntaxKind, SyntaxKind) =
    (SyntaxKind::IdentifierToken, SyntaxKind::IdentifierToken);
  if text.is_empty() || text.len() > 10 || !(text[0].is_ascii_lowercase() || text[0] == b'_') {
    return NEITHER;
  }
  let index = TABLE[slot(text)];
  if index == 0 {
    return NEITHER;
  }
  let (word, kind, contextual) = WORDS[index as usize - 1];
  if word == text { (kind, contextual) } else { NEITHER }
}

/// The contextual keyword `text` is, or `None`: `SyntaxFacts.GetContextualKeywordKind`.
pub(super) fn contextual_keyword_kind(text: &[u8]) -> SyntaxKind {
  match word_kind(text) {
    (SyntaxKind::IdentifierToken, SyntaxKind::IdentifierToken) => SyntaxKind::None,
    (SyntaxKind::IdentifierToken, contextual) => contextual,
    _ => SyntaxKind::None,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn finds_every_keyword() {
    for (text, kind, contextual) in WORDS {
      assert_eq!(word_kind(text), (kind, contextual), "{}", String::from_utf8_lossy(text));
    }
    assert_eq!(word_kind(b"x"), (SyntaxKind::IdentifierToken, SyntaxKind::IdentifierToken));
    assert_eq!(word_kind(b"classy"), (SyntaxKind::IdentifierToken, SyntaxKind::IdentifierToken));
    assert_eq!(contextual_keyword_kind(b"var"), SyntaxKind::VarKeyword);
    assert_eq!(word_kind(b"class"), (SyntaxKind::ClassKeyword, SyntaxKind::ClassKeyword));
  }
}
