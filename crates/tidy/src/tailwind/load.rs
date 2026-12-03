//! Reads a style sheet and the files it imports from the disk, resolving packages as `prettier-plugin-tailwindcss`
//! does: from `node_modules`, by the `style` condition of their `exports`.

use super::{Loaded, Tailwind};
use std::path::{Path, PathBuf};

impl Tailwind {
  /// The design system of the style sheet at `path`.
  pub fn from_file(path: &Path) -> Result<Tailwind, String> {
    let css =
      std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let base = path.parent().unwrap_or(Path::new("")).to_string_lossy().into_owned();
    Tailwind::from_css(&css, &base, &mut load)
  }

  /// Tailwind's own theme: the `theme.css` of the `tailwindcss` package that `directory` uses, or the bundled one.
  pub fn from_directory(directory: &Path) -> Tailwind {
    let installed = package_root("tailwindcss", directory).map(|it| it.join("theme.css"));
    match installed.and_then(|it| std::fs::read_to_string(&it).ok().map(|css| (it, css))) {
      Some((path, css)) => {
        let base = path.parent().unwrap_or(Path::new("")).to_string_lossy().into_owned();
        Tailwind::from_css(&css, &base, &mut load).unwrap_or_default()
      }
      None => Tailwind::default(),
    }
  }
}

/// Loads `@import "<id>"` from the directory `base`.
pub fn load(id: &str, base: &str) -> Result<Loaded, String> {
  if let Some(path) = resolve(id, Path::new(base)) {
    let content =
      std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let base = path.parent().unwrap_or(Path::new("")).to_string_lossy().into_owned();
    return Ok(Loaded { content, base });
  }
  match Tailwind::bundled(id) {
    Some(content) => Ok(Loaded { content: content.to_owned(), base: base.to_owned() }),
    None => Err(format!("Can't resolve '{id}' in '{base}'")),
  }
}

/// The file itself, or with `.css` appended.
fn with_ending(file: &Path) -> Option<PathBuf> {
  let css = PathBuf::from(format!("{}.css", file.display()));
  [file.to_path_buf(), css].into_iter().find(|it| it.is_file())
}

/// The file that `@import "<id>"` means in the directory `base`.
fn resolve(id: &str, base: &Path) -> Option<PathBuf> {
  if id.starts_with('.') || Path::new(id).is_absolute() {
    return with_ending(&base.join(id));
  }
  let (name, rest) = split_package(id)?;
  for directory in base.ancestors() {
    let root = directory.join("node_modules").join(name);
    let Ok(text) = std::fs::read_to_string(root.join("package.json")) else { continue };
    let description: serde_json::Value = serde_json::from_str(&text).ok()?;
    let target = match description.get("exports") {
      Some(exports) => exports_target(exports, rest),
      None => Some(match rest.is_empty() {
        true => description.get("style").and_then(|it| it.as_str()).unwrap_or("index").to_owned(),
        false => rest.to_owned(),
      }),
    };
    if let Some(file) = target.and_then(|it| with_ending(&root.join(it))) {
      return Some(file);
    }
  }
  None
}

/// The directory of the package `name`, as `node_modules` above `directory` has it.
fn package_root(name: &str, directory: &Path) -> Option<PathBuf> {
  directory
    .ancestors()
    .map(|it| it.join("node_modules").join(name))
    .find(|it| it.join("package.json").is_file())
}

/// `@scope/name/rest` or `name/rest`.
fn split_package(id: &str) -> Option<(&str, &str)> {
  let end = match id.starts_with('@') {
    true => id.find('/').and_then(|at| id[at + 1..].find('/').map(|it| at + 1 + it)),
    false => id.find('/'),
  };
  let (name, rest) = match end {
    Some(at) => (&id[..at], &id[at + 1..]),
    None => (id, ""),
  };
  (!name.is_empty()).then_some((name, rest))
}

/// What an `exports` entry means for a style sheet.
fn with_conditions(target: &serde_json::Value) -> Option<String> {
  match target {
    serde_json::Value::String(it) => Some(it.clone()),
    serde_json::Value::Array(items) => items.iter().find_map(with_conditions),
    serde_json::Value::Object(conditions) => conditions
      .iter()
      .filter(|(condition, _)| matches!(condition.as_str(), "style" | "default"))
      .find_map(|(_, value)| with_conditions(value)),
    _ => None,
  }
}

/// The target of `exports` for the subpath `rest`, with `*` patterns.
fn exports_target(exports: &serde_json::Value, rest: &str) -> Option<String> {
  let is_map = matches!(exports, serde_json::Value::Object(map) if map.keys().next().is_some_and(|it| it.starts_with('.')));
  if !is_map {
    return match rest.is_empty() {
      true => with_conditions(exports),
      false => None,
    };
  }
  let map = exports.as_object()?;
  let key = match rest.is_empty() {
    true => ".".to_owned(),
    false => format!("./{rest}"),
  };
  if let Some(value) = map.get(&key) {
    return with_conditions(value);
  }
  map.iter().find_map(|(pattern, value)| {
    let (before, after) = pattern.split_once('*')?;
    let middle = key.strip_prefix(before)?.strip_suffix(after)?;
    with_conditions(value).map(|it| it.replace('*', middle))
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn splits_packages() {
    assert_eq!(split_package("tailwindcss"), Some(("tailwindcss", "")));
    assert_eq!(split_package("tailwindcss/theme.css"), Some(("tailwindcss", "theme.css")));
    assert_eq!(split_package("@scope/name/a/b"), Some(("@scope/name", "a/b")));
  }

  #[test]
  fn reads_exports() {
    let exports = serde_json::json!({ ".": { "style": "./index.css", "import": "./a.mjs" }, "./*": "./src/*.css" });
    assert_eq!(exports_target(&exports, "").as_deref(), Some("./index.css"));
    assert_eq!(exports_target(&exports, "theme").as_deref(), Some("./src/theme.css"));
  }
}
