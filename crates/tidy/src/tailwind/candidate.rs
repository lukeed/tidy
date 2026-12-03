//! Tailwind's candidate parser: what a class means, as a utility with its variants.

use super::design::Design;
use super::value::{
  decode_arbitrary_value, decode_valid_arbitrary_value, is_js_space, is_valid_arbitrary, segment,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Modifier {
  Arbitrary(String),
  Named(String),
}

impl Modifier {
  pub(crate) fn value(&self) -> &str {
    match self {
      Modifier::Arbitrary(value) | Modifier::Named(value) => value,
    }
  }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum UtilityValue {
  /// `bg-[#0088cc]`, with its type hint: `bg-[color:var(--a)]`.
  Arbitrary { data_type: Option<String>, value: String },
  /// `bg-red-500`, and `w-1/2` with its fraction.
  Named { value: String, fraction: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum VariantValue {
  Arbitrary(String),
  Named(String),
}

impl VariantValue {
  pub(crate) fn value(&self) -> &str {
    match self {
      VariantValue::Arbitrary(value) | VariantValue::Named(value) => value,
    }
  }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Variant {
  /// `[&_p]`
  Arbitrary { selector: String, relative: bool },
  /// `hover`
  Static { root: String },
  /// `aria-disabled`, `@container-[inline-size]`
  Functional { root: String, value: Option<VariantValue>, modifier: Option<Modifier> },
  /// `group-hover`, `has-[&_p]`
  Compound { root: String, modifier: Option<Modifier>, variant: Box<Variant> },
}

impl Variant {
  pub(crate) fn root(&self) -> Option<&str> {
    match self {
      Variant::Arbitrary { .. } => None,
      Variant::Static { root }
      | Variant::Functional { root, .. }
      | Variant::Compound { root, .. } => Some(root),
    }
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
  Static,
  Functional,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Base {
  /// `[color:red]`
  Arbitrary { property: String, value: String, modifier: Option<Modifier> },
  /// `underline`
  Static { root: String },
  /// `bg-red-500`
  Functional { root: String, value: Option<UtilityValue>, modifier: Option<Modifier> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
  pub(crate) base: Base,
  /// From the innermost to the outermost: `hover:` of `md:hover:a` comes first.
  pub(crate) variants: Vec<Variant>,
  pub(crate) important: bool,
  pub(crate) raw: String,
}

/// `IS_VALID_NAMED_VALUE`: `^[a-zA-Z0-9_.%-]+$`
fn is_valid_named_value(value: &str) -> bool {
  !value.is_empty()
    && value.bytes().all(|it| it.is_ascii_alphanumeric() || matches!(it, b'_' | b'.' | b'%' | b'-'))
}

fn is_blank(value: &str) -> bool {
  value.chars().all(is_js_space)
}

/// `parseCandidate`: every utility that `input` can mean.
pub(crate) fn parse_candidate(input: &str, design: &Design) -> Vec<Candidate> {
  let mut found = Vec::new();
  let mut raw_variants = segment(input, b':');
  if let Some(prefix) = &design.theme.prefix {
    if raw_variants.len() == 1 || raw_variants[0] != prefix {
      return found;
    }
    raw_variants.remove(0);
  }
  let Some(mut base) = raw_variants.pop() else { return found };
  let mut variants = Vec::with_capacity(raw_variants.len());
  for raw in raw_variants.iter().rev() {
    match design.parse_variant(raw) {
      Some(variant) => variants.push(variant),
      None => return found,
    }
  }
  let mut important = false;
  if let Some(rest) = base.strip_suffix('!') {
    important = true;
    base = rest;
  } else if let Some(rest) = base.strip_prefix('!') {
    important = true;
    base = rest;
  }
  let candidate =
    |base: Base| Candidate { base, variants: variants.clone(), important, raw: input.to_owned() };
  if design.utilities.has(base, Kind::Static) && !base.contains('[') {
    found.push(candidate(Base::Static { root: base.to_owned() }));
  }
  let parts = segment(base, b'/');
  if parts.len() > 2 {
    return found;
  }
  let (without_modifier, modifier_segment) = (parts[0], parts.get(1).copied());
  let modifier = modifier_segment.map(parse_modifier);
  if modifier == Some(None) {
    return found;
  }
  let modifier = modifier.flatten();
  if let Some(inner) = without_modifier.strip_prefix('[') {
    let Some(inner) = inner.strip_suffix(']') else { return found };
    if !inner.starts_with(|it: char| it == '-' || it.is_ascii_lowercase()) {
      return found;
    }
    let Some(colon) = inner.find(':').filter(|&at| at > 0 && at < inner.len() - 1) else {
      return found;
    };
    let Some(value) = decode_valid_arbitrary_value(&inner[colon + 1..]) else { return found };
    found.push(candidate(Base::Arbitrary { property: inner[..colon].to_owned(), value, modifier }));
    return found;
  }
  let roots: Vec<(String, Option<String>)> = if without_modifier.ends_with(']') {
    let Some(at) = without_modifier.find("-[") else { return found };
    let root = &without_modifier[..at];
    if !design.utilities.has(root, Kind::Functional) {
      return found;
    }
    vec![(root.to_owned(), Some(without_modifier[at + 1..].to_owned()))]
  } else if without_modifier.ends_with(')') {
    let Some(at) = without_modifier.find("-(") else { return found };
    let root = &without_modifier[..at];
    if !design.utilities.has(root, Kind::Functional) {
      return found;
    }
    let mut value = &without_modifier[at + 2..without_modifier.len() - 1];
    let parts = segment(value, b':');
    let mut data_type = None;
    if parts.len() == 2 {
      data_type = Some(parts[0]);
      value = parts[1];
    }
    if !value.starts_with("--") || !is_valid_arbitrary(value) {
      return found;
    }
    let value = match data_type {
      Some(data_type) => format!("[{data_type}:var({value})]"),
      None => format!("[var({value})]"),
    };
    vec![(root.to_owned(), Some(value))]
  } else {
    find_roots(without_modifier, |root| design.utilities.has(root, Kind::Functional))
  };
  for (root, value) in roots {
    let Some(value) = value else {
      found.push(candidate(Base::Functional { root, value: None, modifier: modifier.clone() }));
      continue;
    };
    let value = if let Some(start) = value.find('[') {
      if !value.ends_with(']') {
        return found;
      }
      let Some(mut arbitrary) = decode_valid_arbitrary_value(&value[start + 1..value.len() - 1])
      else {
        continue;
      };
      let mut hint = None;
      for (at, byte) in arbitrary.bytes().enumerate() {
        if byte == b':' {
          hint = Some(arbitrary[..at].to_owned());
          arbitrary = arbitrary[at + 1..].to_owned();
          break;
        }
        if byte != b'-' && !byte.is_ascii_lowercase() {
          break;
        }
      }
      if is_blank(&arbitrary) || hint.as_deref() == Some("") {
        continue;
      }
      UtilityValue::Arbitrary { data_type: hint, value: arbitrary }
    } else {
      let fraction = match (modifier_segment, &modifier) {
        (Some(segment), Some(Modifier::Named(_))) => Some(format!("{value}/{segment}")),
        _ => None,
      };
      if !is_valid_named_value(&value) {
        continue;
      }
      UtilityValue::Named { value, fraction }
    };
    found.push(candidate(Base::Functional {
      root,
      value: Some(value),
      modifier: modifier.clone(),
    }));
  }
  found
}

/// `parseModifier`
fn parse_modifier(modifier: &str) -> Option<Modifier> {
  if let Some(inner) = modifier.strip_prefix('[').and_then(|it| it.strip_suffix(']')) {
    let value = decode_valid_arbitrary_value(inner)?;
    return (!is_blank(&value)).then_some(Modifier::Arbitrary(value));
  }
  if let Some(inner) = modifier.strip_prefix('(').and_then(|it| it.strip_suffix(')')) {
    if !inner.starts_with("--") || !is_valid_arbitrary(inner) {
      return None;
    }
    return Some(Modifier::Arbitrary(decode_arbitrary_value(&format!("var({inner})"))));
  }
  is_valid_named_value(modifier).then(|| Modifier::Named(modifier.to_owned()))
}

/// `parseVariant`
pub(crate) fn parse_variant(variant: &str, design: &Design) -> Option<Variant> {
  if let Some(inner) = variant.strip_prefix('[').and_then(|it| it.strip_suffix(']')) {
    if inner.starts_with('@') && variant.contains('&') {
      return None;
    }
    let mut selector = decode_valid_arbitrary_value(inner)?;
    if is_blank(&selector) {
      return None;
    }
    let relative = selector.starts_with(['>', '+', '~']);
    if !relative && !selector.starts_with('@') && !selector.contains('&') {
      selector = format!("&:is({selector})");
    }
    return Some(Variant::Arbitrary { selector, relative });
  }
  let parts = segment(variant, b'/');
  if parts.len() > 2 {
    return None;
  }
  let (without_modifier, mut modifier) = (parts[0], parts.get(1).copied());
  for (root, value) in find_roots(without_modifier, |root| design.variants.has(root)) {
    match design.variants.kind(&root)? {
      VariantKind::Static => {
        if value.is_some() || modifier.is_some() {
          return None;
        }
        return Some(Variant::Static { root });
      }
      VariantKind::Functional => {
        let parsed = match modifier {
          Some(modifier) => Some(parse_modifier(modifier)?),
          None => None,
        };
        let Some(value) = value else {
          return Some(Variant::Functional { root, value: None, modifier: parsed });
        };
        if value.ends_with(']') {
          let Some(inner) = value.strip_prefix('[') else { continue };
          let inner = decode_valid_arbitrary_value(&inner[..inner.len() - 1])?;
          if is_blank(&inner) {
            return None;
          }
          return Some(Variant::Functional {
            root,
            value: Some(VariantValue::Arbitrary(inner)),
            modifier: parsed,
          });
        }
        if value.ends_with(')') {
          let Some(inner) = value.strip_prefix('(') else { continue };
          let inner = decode_valid_arbitrary_value(&inner[..inner.len() - 1])?;
          if is_blank(&inner) || !inner.starts_with("--") {
            return None;
          }
          let value = Some(VariantValue::Arbitrary(format!("var({inner})")));
          return Some(Variant::Functional { root, value, modifier: parsed });
        }
        if !is_valid_named_value(&value) {
          continue;
        }
        return Some(Variant::Functional {
          root,
          value: Some(VariantValue::Named(value)),
          modifier: parsed,
        });
      }
      VariantKind::Compound => {
        let mut value = value?;
        if let Some(inner) = modifier
          && matches!(root.as_str(), "not" | "has" | "in")
        {
          value = format!("{value}/{inner}");
          modifier = None;
        }
        let inner = design.parse_variant(&value)?;
        if !design.variants.compounds_with(&root, &inner) {
          return None;
        }
        let parsed = match modifier {
          Some(modifier) => Some(parse_modifier(modifier)?),
          None => None,
        };
        return Some(Variant::Compound { root, modifier: parsed, variant: Box::new(inner) });
      }
    }
  }
  None
}

/// The kind of a variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VariantKind {
  Static,
  Functional,
  Compound,
}

/// `findRoots`: the ways to split `input` into a root that `exists` and a value, longest root first.
fn find_roots(input: &str, exists: impl Fn(&str) -> bool) -> Vec<(String, Option<String>)> {
  let mut roots = Vec::new();
  if exists(input) {
    roots.push((input.to_owned(), None));
  }
  let mut end = input.rfind('-');
  while let Some(at) = end.filter(|&it| it > 0) {
    let root = &input[..at];
    if exists(root) {
      let value = &input[at + 1..];
      if value.is_empty() || (root == "@" && exists("@")) {
        break;
      }
      roots.push((root.to_owned(), Some(value.to_owned())));
    }
    end = input[..at].rfind('-');
  }
  if input.starts_with('@') && exists("@") {
    roots.push(("@".to_owned(), Some(input[1..].to_owned())));
  }
  roots
}

impl Candidate {
  /// The value of a functional candidate, if any.
  pub(crate) fn value(&self) -> Option<&UtilityValue> {
    match &self.base {
      Base::Functional { value, .. } => value.as_ref(),
      _ => None,
    }
  }

  /// The value of a functional candidate, if it's named.
  pub(crate) fn named_value(&self) -> Option<&str> {
    match self.value() {
      Some(UtilityValue::Named { value, .. }) => Some(value),
      _ => None,
    }
  }

  pub(crate) fn modifier(&self) -> Option<&Modifier> {
    match &self.base {
      Base::Functional { modifier, .. } | Base::Arbitrary { modifier, .. } => modifier.as_ref(),
      Base::Static { .. } => None,
    }
  }

  pub(crate) fn root(&self) -> &str {
    match &self.base {
      Base::Functional { root, .. } | Base::Static { root } => root,
      Base::Arbitrary { .. } => "",
    }
  }
}
