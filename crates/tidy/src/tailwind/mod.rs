//! Sorts Tailwind CSS classes as `prettier-plugin-tailwindcss` 0.8.1 does with Tailwind CSS 4.3.5: into the order in
//! which Tailwind emits their rules. The order comes from a port of the parts of Tailwind that decide it, with no
//! JavaScript: its candidate parser, its variants and utilities, and its theme, read from the project's style sheet.

mod ast;
mod candidate;
mod css_parser;
mod design;
pub(crate) mod expression;
mod functions;
mod infer;
#[cfg(feature = "config")]
mod load;
pub(crate) mod matcher;
mod order;
mod stylesheet;
mod theme;
mod utilities;
mod value;
mod variants;

use design::{Design, Key};
use rustc_hash::FxHashSet;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::sync::Arc;

#[cfg(feature = "config")]
pub use load::load;
pub use stylesheet::{Load, Loaded};

/// A design system: the classes that a style sheet defines, and the order they sort in.
pub struct Tailwind {
  design: Design,
  scripts: Vec<String>,
}

/// It's immutable once built, but for its cache of keys, which a mutex guards.
impl std::panic::RefUnwindSafe for Tailwind {}

impl std::fmt::Debug for Tailwind {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.debug_struct("Tailwind").field("scripts", &self.scripts).finish_non_exhaustive()
  }
}

impl Default for Tailwind {
  /// Tailwind's own theme, which the plugin reads without a style sheet.
  fn default() -> Tailwind {
    let mut load = |id: &str, _: &str| Err(format!("Can't resolve '{id}'"));
    Tailwind::from_css(stylesheet::THEME, "", &mut load).unwrap_or_else(|_| Tailwind {
      design: Design::new(theme::Theme::default()),
      scripts: Vec::new(),
    })
  }
}

impl Tailwind {
  /// The design system of the style sheet `css`, whose imports `load` reads, relative to the directory `base`.
  pub fn from_css(css: &str, base: &str, load: Load) -> Result<Tailwind, String> {
    let built = stylesheet::build(css, base, load)?;
    Ok(Tailwind { design: built.design, scripts: built.scripts })
  }

  /// The `@plugin` and `@config` paths of the style sheet. Their JavaScript doesn't run, so the classes they add sort
  /// as classes that Tailwind doesn't know.
  pub fn scripts(&self) -> &[String] {
    &self.scripts
  }

  /// The file that `@import "<id>"` loads, if `id` is one of the `tailwindcss` package.
  pub fn bundled(id: &str) -> Option<&'static str> {
    stylesheet::bundled(id)
  }
}

/// Names and name patterns, like `"clsx"` or `"/^tw/"`. Empty, it has no list, so that cloning it costs nothing.
#[derive(Clone, Debug, Default)]
pub struct Names(Option<Arc<NameList>>);

#[derive(Debug, Default)]
struct NameList {
  /// The entries as written.
  source: Vec<String>,
  names: Vec<String>,
  patterns: Vec<regress::Regex>,
}

impl PartialEq for Names {
  fn eq(&self, other: &Names) -> bool {
    self.list().source == other.list().source
  }
}

impl Eq for Names {}

impl Names {
  /// The plugin's `parseRegex`: an entry written `/pattern/flags` is a regular expression.
  pub fn new(list: &[String]) -> Names {
    let mut all = NameList { source: list.to_vec(), ..NameList::default() };
    for it in list {
      let pattern = it.strip_prefix('/').and_then(|rest| {
        let slash = rest.rfind('/')?;
        regress::Regex::with_flags(&rest[..slash], &rest[slash + 1..]).ok()
      });
      match pattern {
        Some(pattern) => all.patterns.push(pattern),
        None => all.names.push(it.clone()),
      }
    }
    Names((!list.is_empty()).then(|| Arc::new(all)))
  }

  fn list(&self) -> &NameList {
    static EMPTY: NameList =
      NameList { source: Vec::new(), names: Vec::new(), patterns: Vec::new() };
    self.0.as_deref().unwrap_or(&EMPTY)
  }

  pub fn is_empty(&self) -> bool {
    self.list().names.is_empty() && self.list().patterns.is_empty()
  }

  /// The plugin's `hasMatch`
  pub fn has(&self, name: &str) -> bool {
    self.list().names.iter().any(|it| it == name) || self.matches_pattern(name)
  }

  /// The entries that aren't patterns.
  pub(crate) fn plain(&self) -> &[String] {
    &self.list().names
  }

  /// True if one of the patterns matches `name`.
  pub(crate) fn matches_pattern(&self, name: &str) -> bool {
    self.list().patterns.iter().any(|it| it.find(name).is_some())
  }
}

/// How to sort the classes in a file: `prettier-plugin-tailwindcss`'s options.
#[derive(Clone, Debug)]
pub struct Sort {
  pub tailwind: Arc<Tailwind>,
  /// The attributes whose values are classes, besides each language's own, like `class` and `className`.
  pub attributes: Names,
  /// The functions whose arguments are classes, like `clsx`.
  pub functions: Names,
  pub preserve_whitespace: bool,
  pub preserve_duplicates: bool,
}

/// How to treat the two ends of a text with classes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ends {
  /// The first class is attached to whatever precedes the text, so it stays in place.
  pub(crate) ignores_first: bool,
  /// The last class is attached to whatever follows the text.
  pub(crate) ignores_last: bool,
  /// White space at the start can be removed. If false, it collapses to one space.
  pub(crate) collapses_start: bool,
  pub(crate) collapses_end: bool,
}

impl Ends {
  /// Nothing significant on either side.
  pub(crate) const FREE: Ends =
    Ends { ignores_first: false, ignores_last: false, collapses_start: true, collapses_end: true };
}

/// The cleanups applied to a class list besides sorting.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tidies {
  pub(crate) collapses_white_space: bool,
  pub(crate) removes_duplicates: bool,
}

/// True for `...` and `…`, which stand for more classes.
fn is_rest(class: &str) -> bool {
  class == "..." || class == "…"
}

/// What JavaScript's `/[\t\r\f\n ]+/` splits on.
fn is_separator(char: char) -> bool {
  matches!(char, '\t' | '\r' | '\u{c}' | '\n' | ' ')
}

/// Suffixes that can follow the classes after `@apply`.
const IMPORTANT: [&str; 4] =
  ["!important", "#{!important}", "#{'!important'}", "#{\"!important\"}"];

impl PartialEq for Sort {
  fn eq(&self, other: &Sort) -> bool {
    Arc::ptr_eq(&self.tailwind, &other.tailwind)
      && self.attributes == other.attributes
      && self.functions == other.functions
      && self.preserve_whitespace == other.preserve_whitespace
      && self.preserve_duplicates == other.preserve_duplicates
  }
}

impl Eq for Sort {}

impl Sort {
  pub fn new(tailwind: Arc<Tailwind>) -> Sort {
    Sort {
      tailwind,
      attributes: Names::default(),
      functions: Names::default(),
      preserve_whitespace: false,
      preserve_duplicates: false,
    }
  }

  /// `sortClasses(text)`: the classes of `text` in Tailwind's order.
  pub fn sorted<'t>(&self, text: &'t str) -> Cow<'t, str> {
    self.sorted_between(text, Ends::FREE)
  }

  /// `sortClasses(text, { ignoreFirst, ignoreLast, collapseWhitespace })`
  pub(crate) fn sorted_between<'t>(&self, text: &'t str, ends: Ends) -> Cow<'t, str> {
    self.sorted_with(text, ends, self.tidies())
  }

  /// The cleanups that the options allow.
  pub(crate) fn tidies(&self) -> Tidies {
    Tidies {
      collapses_white_space: !self.preserve_whitespace,
      removes_duplicates: !self.preserve_duplicates,
    }
  }

  /// Returns `params`, the text after `@apply`, with its classes sorted, or `None` if it has no classes. oxfmt's
  /// `write_apply_prelude`, which follows the plugin's `transformCss`.
  pub(crate) fn sorted_apply_params(&self, params: &str) -> Option<String> {
    let params = params.trim_matches(value::is_js_space);
    let escaped = ['"', '\''].into_iter().find_map(|quote| {
      let inner = params.strip_prefix('~')?.strip_prefix(quote)?.strip_suffix(quote)?;
      Some((quote, inner))
    });
    let important = IMPORTANT.into_iter().find_map(|tail| {
      let classes = params.strip_suffix(tail)?;
      (classes.trim_end_matches(value::is_js_space).len() < classes.len())
        .then_some((classes, tail))
    });
    let (classes, tail) = match (escaped, important) {
      (Some((_, inner)), _) => (inner, None),
      (None, Some((classes, tail))) => (classes, Some(tail)),
      (None, None) => (params, None),
    };
    let classes = classes.trim_matches(value::is_js_space);
    if classes.is_empty() {
      return None;
    }
    let mut sorted = String::with_capacity(params.len());
    if let Some((quote, _)) = escaped {
      sorted.push('~');
      sorted.push(quote);
    }
    sorted.push_str(&self.sorted(classes));
    if let Some((quote, _)) = escaped {
      sorted.push(quote);
    }
    if let Some(tail) = tail {
      sorted.push(' ');
      sorted.push_str(tail);
    }
    Some(sorted)
  }

  /// `sortClasses` with fewer cleanups than the options allow.
  pub(crate) fn sorted_with<'t>(&self, text: &'t str, ends: Ends, tidies: Tidies) -> Cow<'t, str> {
    if text.is_empty() || text.contains("{{") {
      return Cow::Borrowed(text);
    }
    let collapses = tidies.collapses_white_space;
    if collapses && text.chars().all(is_separator) {
      return Cow::Borrowed(" ");
    }
    let (mut classes, mut white_space): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    let mut rest = text;
    loop {
      let end = rest.find(is_separator).unwrap_or(rest.len());
      classes.push(&rest[..end]);
      let after = &rest[end..];
      if after.is_empty() {
        break;
      }
      let end = after.find(|it| !is_separator(it)).unwrap_or(after.len());
      white_space.push(if collapses { " " } else { &after[..end] });
      rest = &after[end..];
    }
    if classes.last().is_some_and(|it| it.is_empty()) {
      classes.pop();
    }
    let (mut classes, mut white_space) = (&classes[..], &white_space[..]);
    let (mut prefix, mut suffix) = (String::new(), String::new());
    if ends.ignores_first {
      if let [first, rest @ ..] = classes {
        prefix.push_str(first);
        classes = rest;
      }
      if let [first, rest @ ..] = white_space {
        prefix.push_str(first);
        white_space = rest;
      }
    }
    if ends.ignores_last {
      if let [rest @ .., last] = white_space {
        suffix.push_str(last);
        white_space = rest;
      }
      if let [rest @ .., last] = classes {
        suffix.push_str(last);
        classes = rest;
      }
    }
    let design = &self.tailwind.design;
    let mut ordered: Vec<(&str, Option<Arc<Key>>)> =
      classes.iter().map(|it| (*it, design.key(it))).collect();
    ordered.sort_by(|(a, a_key), (z, z_key)| {
      is_rest(a).cmp(&is_rest(z)).then_with(|| match (a_key, z_key) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(a), Some(z)) => design.compare_keys(a, z),
      })
    });
    let mut seen = FxHashSet::default();
    let is_removed: Vec<bool> = ordered
      .iter()
      .map(|(class, key)| {
        let is_seen = tidies.removes_duplicates && seen.contains(class);
        if key.is_some() && tidies.removes_duplicates {
          seen.insert(*class);
        }
        is_seen
      })
      .collect();
    let mut white_space = (white_space.iter().copied().enumerate())
      .filter(|(index, _)| is_removed.get(index + 1) != Some(&true))
      .map(|(_, separator)| separator);
    let mut result = String::with_capacity(text.len());
    for ((class, _), _) in ordered.iter().zip(&is_removed).filter(|it| !*it.1) {
      result.push_str(class);
      result.push_str(white_space.next().unwrap_or_default());
    }
    if !collapses {
      return Cow::Owned(format!("{prefix}{result}{suffix}"));
    }
    let space = value::is_js_space;
    let mut sorted = prefix.trim_end_matches(space).to_owned();
    if sorted.len() < prefix.len() {
      sorted.push(' ');
    }
    let start = result.trim_start_matches(space);
    if start.len() < result.len() {
      result = format!("{}{start}", if ends.collapses_start { "" } else { " " });
    }
    let end = result.trim_end_matches(space);
    if end.len() < result.len() {
      result = format!("{end}{}", if ends.collapses_end { "" } else { " " });
    }
    sorted.push_str(&result);
    let trimmed_suffix = suffix.trim_start_matches(space);
    if trimmed_suffix.len() < suffix.len() {
      sorted.push(' ');
    }
    sorted.push_str(trimmed_suffix);
    Cow::Owned(sorted)
  }
}
