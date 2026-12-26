//! CSharpier's path rules, at migration time only.

use super::{CSHARPIER, Draft, options};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn local(path: &Path) -> bool {
  path.parent().is_some_and(|dir| {
    dir.as_os_str().is_empty()
      || dir == Path::new(".")
      || dir.canonicalize().is_ok_and(|dir| Some(dir) == Path::new(".").canonicalize().ok())
  })
}

fn literal(part: &str) -> bool {
  !matches!(part, "" | "." | "..")
    && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"._- ".contains(&b))
}

/// A nearest config can express a whole subtree. Don't cross a symlink or an existing config.
fn directory(files: &str) -> Option<PathBuf> {
  let prefix = files.strip_prefix('/').unwrap_or(files).strip_suffix("/**/*.cs")?;
  let mut dir = PathBuf::new();
  for part in prefix.split('/') {
    if !literal(part) || part.starts_with('.') || part.trim() != part || part.ends_with('.') {
      return None;
    }
    dir.push(part);
    if !dir.symlink_metadata().ok()?.is_dir()
      || tidy::config::NAMES
        .iter()
        .chain(&CSHARPIER)
        .any(|name| dir.join(name).symlink_metadata().is_ok())
    {
      return None;
    }
  }
  Some(dir)
}

/// CSharpier takes the last matching override in full, including defaults for omitted options.
pub(super) fn overrides(
  path: &Path,
  rules: Value,
  root: &mut Draft,
  nested: &mut Vec<(PathBuf, Draft)>,
  notes: &mut Vec<String>,
) {
  let Value::Array(rules) = rules else {
    notes.push("`overrides`: expected a list of path rules".into());
    return;
  };
  let here = local(path);
  for (i, mut rule) in rules.into_iter().enumerate() {
    let files = rule["files"].as_str().unwrap_or_default();
    let review = format!(
      "`overrides` #{} ({files:?}): review manually, expected a local C# subtree like src/**/*.cs without an existing config",
      i + 1
    );
    if !here || !rule["formatter"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("csharp")) {
      notes.push(review);
      continue;
    }
    let dir = match files {
      "*.cs" | "**/*.cs" | "/**/*.cs" => Some(PathBuf::new()),
      _ => directory(files),
    };
    let Some(dir) = dir else {
      notes.push(review);
      continue;
    };
    let map = rule.as_object_mut().unwrap();
    map.remove("files");
    map.remove("formatter");
    let (mut draft, unread) = options::csharpier(map);
    if !unread.is_empty() {
      notes.push(format!("{review} ({})", unread.join(", ")));
      continue;
    }
    draft.sort();
    nested.retain(|(old, _)| !old.starts_with(&dir));
    if dir.as_os_str().is_empty() {
      *root = draft;
    } else {
      nested.push((dir, draft));
    }
  }
}

/// Emit flags for the CLI's gitignore globs. A negation can undo any earlier rule, so
/// don't suggest a partial command in that case.
pub(crate) fn exclusions(source: Option<&Path>) {
  let name = ".csharpierignore";
  if let Some(path) = source.filter(|path| !local(path) && path.with_file_name(name).is_file()) {
    eprintln!(
      "tidy: {}: review --exclude paths relative to the new root",
      path.with_file_name(name).display()
    );
  }
  let text = match std::fs::read_to_string(name) {
    Ok(text) => text,
    Err(err) if err.kind() == std::io::ErrorKind::NotFound => return,
    Err(err) => {
      eprintln!("tidy: {name}: {err}, review --exclude rules manually");
      return;
    }
  };
  let mut flags = String::new();
  let mut negated = false;
  for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
    let rule = line.trim();
    if rule.is_empty() || rule.starts_with('#') {
      continue;
    }
    if let Some(glob) = exclusion(rule) {
      flags.push_str(&format!(" --exclude '{glob}'"));
    } else {
      negated |= rule.starts_with('!');
      eprintln!(
        "tidy: {name}:{}: review {rule:?} manually, --exclude cannot safely translate this rule",
        i + 1
      );
    }
  }
  if !negated && !flags.is_empty() {
    eprintln!("tidy: {name}: add these flags to check and up from this directory:{flags}");
  }
}

fn exclusion(rule: &str) -> Option<String> {
  let dir = rule.ends_with('/');
  let path = rule.strip_suffix('/').unwrap_or(rule);
  let relative = path.strip_prefix('/').unwrap_or(path);
  if !relative
    .split('/')
    .all(|part| part == "**" || literal(&part.replace('*', "x")) && !part.contains("**"))
  {
    return None;
  }
  if !dir {
    return Some(path.to_owned());
  }
  let prefix = if path.contains('/') { "" } else { "**/" };
  Some(format!("{prefix}{path}/**"))
}
