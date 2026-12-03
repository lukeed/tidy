//! Tailwind's `Theme`: the custom properties of the `@theme` blocks, in the order they were added.

use rustc_hash::FxHashMap;

/// `ThemeOptions`
pub(crate) mod options {
  pub(crate) const NONE: u8 = 0;
  pub(crate) const INLINE: u8 = 1 << 0;
  pub(crate) const REFERENCE: u8 = 1 << 1;
  pub(crate) const DEFAULT: u8 = 1 << 2;
  pub(crate) const STATIC: u8 = 1 << 3;
}

#[derive(Clone, Debug)]
struct Entry {
  key: String,
  value: String,
  options: u8,
}

/// The keys under a namespace that belong to another namespace: `--font-weight-*` isn't a `--font-*`.
fn ignored_keys(namespace: &str) -> &'static [&'static str] {
  match namespace {
    "--font" => &["--font-weight", "--font-size"],
    "--inset" => &["--inset-shadow", "--inset-ring"],
    "--text" => &[
      "--text-color",
      "--text-decoration-color",
      "--text-decoration-thickness",
      "--text-indent",
      "--text-shadow",
      "--text-underline-offset",
    ],
    "--grid-column" => &["--grid-column-start", "--grid-column-end"],
    "--grid-row" => &["--grid-row-start", "--grid-row-end"],
    _ => &[],
  }
}

fn is_ignored_key(key: &str, namespace: &str) -> bool {
  ignored_keys(namespace).iter().any(|ignored| {
    key == *ignored || key.strip_prefix(ignored).is_some_and(|rest| rest.starts_with('-'))
  })
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Theme {
  pub(crate) prefix: Option<String>,
  entries: Vec<Option<Entry>>,
  index: FxHashMap<String, usize>,
}

impl Theme {
  fn entry(&self, key: &str) -> Option<&Entry> {
    self.index.get(key).and_then(|&at| self.entries[at].as_ref())
  }

  /// The entries in the order they were added.
  fn values(&self) -> impl Iterator<Item = &Entry> {
    self.entries.iter().flatten()
  }

  fn delete(&mut self, key: &str) {
    if let Some(at) = self.index.remove(key) {
      self.entries[at] = None;
    }
  }

  fn clear(&mut self) {
    self.entries.clear();
    self.index.clear();
  }

  /// `add`. Returns an error for a namespace reset to anything but `initial`.
  pub(crate) fn add(&mut self, key: &str, value: &str, options: u8) -> Result<(), String> {
    if let Some(namespace) = key.strip_suffix("-*") {
      if value != "initial" {
        return Err(format!("Invalid theme value `{value}` for namespace `{key}`"));
      }
      match key {
        "--*" => self.clear(),
        _ => self.clear_namespace(namespace),
      }
    }
    if options & options::DEFAULT != 0
      && let Some(existing) = self.entry(key)
      && existing.options & options::DEFAULT == 0
    {
      return Ok(());
    }
    if value == "initial" {
      self.delete(key);
      return Ok(());
    }
    let entry = Entry { key: key.to_owned(), value: value.to_owned(), options };
    match self.index.get(key) {
      Some(&at) => self.entries[at] = Some(entry),
      None => {
        self.index.insert(key.to_owned(), self.entries.len());
        self.entries.push(Some(entry));
      }
    }
    Ok(())
  }

  fn clear_namespace(&mut self, namespace: &str) {
    let ignored = ignored_keys(namespace);
    let keys: Vec<String> = (self.values())
      .filter(|it| {
        it.key.starts_with(namespace) && !ignored.iter().any(|ignored| it.key.starts_with(ignored))
      })
      .map(|it| it.key.clone())
      .collect();
    for key in keys {
      self.delete(&key);
    }
  }

  /// `get`: the value of the first of `keys` that has one.
  pub(crate) fn get(&self, keys: &[&str]) -> Option<&str> {
    keys.iter().find_map(|key| self.entry(key)).map(|it| it.value.as_str())
  }

  /// `getOptions`
  pub(crate) fn options_of(&self, key: &str) -> u8 {
    let key = unescape(&self.unprefixed(key));
    self.entry(&key).map_or(options::NONE, |it| it.options)
  }

  pub(crate) fn has_default(&self, key: &str) -> bool {
    self.options_of(key) & options::DEFAULT != 0
  }

  /// `prefixKey`
  pub(crate) fn prefixed(&self, key: &str) -> String {
    match &self.prefix {
      Some(prefix) => format!("--{prefix}-{}", &key[2..]),
      None => key.to_owned(),
    }
  }

  fn unprefixed(&self, key: &str) -> String {
    match &self.prefix {
      Some(prefix) => format!("--{}", key.get(3 + prefix.len()..).unwrap_or_default()),
      None => key.to_owned(),
    }
  }

  /// `keysInNamespaces`
  pub(crate) fn keys_in_namespaces(&self, namespaces: &[&str]) -> Vec<String> {
    let mut keys = Vec::new();
    for namespace in namespaces {
      let prefix = format!("{namespace}-");
      for entry in self.values() {
        let Some(rest) = entry.key.strip_prefix(&prefix) else { continue };
        if entry.key.get(2..).is_some_and(|it| it.contains("--"))
          || is_ignored_key(&entry.key, namespace)
        {
          continue;
        }
        keys.push(rest.to_owned());
      }
    }
    keys
  }

  /// `#resolveKey`
  fn resolve_key(&self, value: Option<&str>, namespaces: &[&str]) -> Option<String> {
    for namespace in namespaces {
      let mut key = match value {
        Some(value) => format!("{namespace}-{value}"),
        None => (*namespace).to_owned(),
      };
      if self.entry(&key).is_none() {
        match value {
          Some(value) if value.contains('.') => {
            key = format!("{namespace}-{}", value.replace('.', "_"));
            if self.entry(&key).is_none() {
              continue;
            }
          }
          _ => continue,
        }
      }
      if is_ignored_key(&key, namespace) {
        continue;
      }
      return Some(key);
    }
    None
  }

  /// `#var`
  fn var(&self, key: &str) -> Option<String> {
    let entry = self.entry(key)?;
    let name = escape(&self.prefixed(key));
    Some(match entry.options & options::REFERENCE != 0 {
      true => format!("var({name}, {})", entry.value),
      false => format!("var({name})"),
    })
  }

  /// `resolve`: a `var()` of the theme key, or its value if it's inline.
  pub(crate) fn resolve(&self, value: Option<&str>, namespaces: &[&str]) -> Option<String> {
    self.resolve_with_options(value, namespaces, options::NONE)
  }

  pub(crate) fn resolve_with_options(
    &self,
    value: Option<&str>,
    namespaces: &[&str],
    with: u8,
  ) -> Option<String> {
    let key = self.resolve_key(value, namespaces)?;
    let entry = self.entry(&key)?;
    match (with | entry.options) & options::INLINE != 0 {
      true => Some(entry.value.clone()),
      false => self.var(&key),
    }
  }

  /// `resolveValue`: the value itself.
  pub(crate) fn resolve_value(&self, value: Option<&str>, namespaces: &[&str]) -> Option<String> {
    let key = self.resolve_key(value, namespaces)?;
    self.entry(&key).map(|it| it.value.clone())
  }

  /// `resolveWith`: the value, and the values of the `nested` keys under it that exist.
  pub(crate) fn resolve_with(
    &self,
    value: &str,
    namespaces: &[&str],
    nested: &[&str],
  ) -> Option<(String, Vec<(String, String)>)> {
    let key = self.resolve_key(Some(value), namespaces)?;
    let mut extra = Vec::new();
    for name in nested {
      let nested_key = format!("{key}{name}");
      let Some(entry) = self.entry(&nested_key) else { continue };
      let value = match entry.options & options::INLINE != 0 {
        true => entry.value.clone(),
        false => self.var(&nested_key)?,
      };
      extra.push(((*name).to_owned(), value));
    }
    let entry = self.entry(&key)?;
    let value = match entry.options & options::INLINE != 0 {
      true => entry.value.clone(),
      false => self.var(&key)?,
    };
    Some((value, extra))
  }

  /// `namespace`: the values under `namespace`, by the rest of their key. `None` is the namespace's own value.
  pub(crate) fn namespace(&self, namespace: &str) -> Vec<(Option<String>, String)> {
    let prefix = format!("{namespace}-");
    let mut values: Vec<(Option<String>, String)> = Vec::new();
    let mut set = |key: Option<String>, value: &str| match values.iter_mut().find(|it| it.0 == key)
    {
      Some(found) => found.1 = value.to_owned(),
      None => values.push((key, value.to_owned())),
    };
    for entry in self.values() {
      if entry.key == namespace {
        set(None, &entry.value);
      } else if entry.key.starts_with(&format!("{prefix}-")) {
        set(Some(entry.key[namespace.len()..].to_owned()), &entry.value);
      } else if let Some(rest) = entry.key.strip_prefix(&prefix) {
        set(Some(rest.to_owned()), &entry.value);
      }
    }
    values
  }
}

/// `CSS.escape`
pub(crate) fn escape(value: &str) -> String {
  let units: Vec<u16> = value.encode_utf16().collect();
  if units.len() == 1 && units[0] == 0x2d {
    return format!("\\{value}");
  }
  let first = units.first().copied().unwrap_or_default();
  let mut result = String::with_capacity(value.len());
  let mut offset = 0;
  for char in value.chars() {
    let unit = char as u32;
    let index = offset;
    offset += char.len_utf16();
    if unit == 0 {
      result.push('\u{fffd}');
    } else if (0x1..=0x1f).contains(&unit)
      || unit == 0x7f
      || (index == 0 && char.is_ascii_digit())
      || (index == 1 && char.is_ascii_digit() && first == 0x2d)
    {
      result.push_str(&format!("\\{unit:x} "));
    } else if unit >= 0x80 || char == '-' || char == '_' || char.is_ascii_alphanumeric() {
      result.push(char);
    } else {
      result.push('\\');
      result.push(char);
    }
  }
  result
}

/// `unescape`
pub(crate) fn unescape(escaped: &str) -> String {
  if !escaped.contains('\\') {
    return escaped.to_owned();
  }
  let mut result = String::with_capacity(escaped.len());
  let mut chars = escaped.chars().peekable();
  while let Some(char) = chars.next() {
    if char != '\\' {
      result.push(char);
      continue;
    }
    let mut hex = String::new();
    while hex.len() < 6 && chars.peek().is_some_and(char::is_ascii_hexdigit) {
      hex.extend(chars.next());
    }
    if hex.is_empty() {
      result.push(chars.next().unwrap_or('\\'));
      continue;
    }
    if chars.peek().is_some_and(|it| matches!(it, '\t' | '\n' | '\u{c}' | '\r' | ' ')) {
      chars.next();
    }
    let code = u32::from_str_radix(&hex, 16).unwrap_or(0);
    result.push(match code {
      0 | 0xd800..=0xdfff => '\u{fffd}',
      code => char::from_u32(code).unwrap_or('\u{fffd}'),
    });
  }
  result
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn resolves_keys() {
    let mut theme = Theme::default();
    theme.add("--color-red-500", "red", options::NONE).unwrap();
    theme.add("--spacing-1_5", "6px", options::INLINE).unwrap();
    theme.add("--text-xs", "12px", options::NONE).unwrap();
    theme.add("--text-xs--line-height", "1", options::NONE).unwrap();
    assert_eq!(
      theme.resolve(Some("red-500"), &["--color"]).as_deref(),
      Some("var(--color-red-500)")
    );
    assert_eq!(theme.resolve(Some("1.5"), &["--spacing"]).as_deref(), Some("6px"));
    let (value, extra) = theme.resolve_with("xs", &["--text"], &["--line-height"]).unwrap();
    assert_eq!(value, "var(--text-xs)");
    assert_eq!(extra, [("--line-height".into(), "var(--text-xs--line-height)".into())]);
    assert_eq!(theme.keys_in_namespaces(&["--text"]), ["xs"]);
  }

  #[test]
  fn keeps_defaults_below_values() {
    let mut theme = Theme::default();
    theme.add("--a", "1", options::NONE).unwrap();
    theme.add("--a", "2", options::DEFAULT).unwrap();
    assert_eq!(theme.get(&["--a"]), Some("1"));
    theme.add("--a-*", "initial", options::NONE).unwrap();
    theme.add("--a", "3", options::NONE).unwrap();
    assert_eq!(theme.get(&["--a"]), Some("3"));
  }

  #[test]
  fn escapes_as_css_does() {
    assert_eq!(escape("--spacing-1.5"), "--spacing-1\\.5");
    assert_eq!(escape("1a"), "\\31 a");
    assert_eq!(unescape("--spacing-1\\.5"), "--spacing-1.5");
    assert_eq!(unescape("\\31 a"), "1a");
  }
}
