//! Tailwind's `Utilities`: the registry of utilities, and the declarations that each one compiles a candidate to.

mod create;
pub(crate) mod css;
mod helpers;
mod legacy;
mod masks;
mod part1;
mod part2;
mod shadows;

use super::ast::Node;
use super::candidate::{Candidate, Kind, Modifier};
use super::design::Design;
use super::infer::{is_multiple_of_quarter, js_number_text, js_to_number};
use super::theme::Theme;
use rustc_hash::FxHashMap;

pub(crate) use create::create;

/// What a utility compiles a candidate to.
pub(crate) enum Out {
  /// `undefined`: the utility doesn't handle the candidate.
  Skip,
  /// `null`: the candidate is invalid, and with `types`, no other utility of the root may handle it.
  Null,
  Nodes(Vec<Node>),
}

impl From<Vec<Node>> for Out {
  fn from(nodes: Vec<Node>) -> Out {
    Out::Nodes(nodes)
  }
}

impl From<Option<Vec<Node>>> for Out {
  fn from(nodes: Option<Vec<Node>>) -> Out {
    nodes.map_or(Out::Skip, Out::Nodes)
  }
}

pub(crate) type CompileFn = Box<dyn Fn(&Candidate, &Design) -> Out + Send + Sync>;

pub(crate) struct Utility {
  pub(crate) kind: Kind,
  pub(crate) compile: CompileFn,
  /// `options.types`
  pub(crate) types: Vec<String>,
}

impl Utility {
  /// `isFallbackUtility`: it takes any value, so it only runs if no other utility of the root does.
  pub(crate) fn is_fallback(&self) -> bool {
    self.types.len() > 1 && self.types.iter().any(|it| it == "any")
  }
}

#[derive(Default)]
pub(crate) struct Utilities {
  utilities: FxHashMap<String, Vec<Utility>>,
}

impl Utilities {
  pub(crate) fn add_static(
    &mut self,
    name: &str,
    compile: impl Fn(&Candidate, &Design) -> Out + Send + Sync + 'static,
  ) {
    let utility = Utility { kind: Kind::Static, compile: Box::new(compile), types: Vec::new() };
    self.utilities.entry(name.to_owned()).or_default().push(utility);
  }

  pub(crate) fn add_functional(
    &mut self,
    name: &str,
    compile: impl Fn(&Candidate, &Design) -> Out + Send + Sync + 'static,
    types: &[&str],
  ) {
    let types = types.iter().map(|it| (*it).to_owned()).collect();
    let utility = Utility { kind: Kind::Functional, compile: Box::new(compile), types };
    self.utilities.entry(name.to_owned()).or_default().push(utility);
  }

  pub(crate) fn has(&self, name: &str, kind: Kind) -> bool {
    self.utilities.get(name).is_some_and(|it| it.iter().any(|it| it.kind == kind))
  }

  pub(crate) fn get(&self, name: &str) -> &[Utility] {
    self.utilities.get(name).map_or(&[], Vec::as_slice)
  }
}

/// `withAlpha`
pub(crate) fn with_alpha(value: &str, alpha: &str) -> String {
  let number = js_to_number(alpha);
  let alpha = match number.is_nan() {
    true => alpha.to_owned(),
    false => format!("{}%", js_number_text(number * 100.0)),
  };
  match alpha.as_str() {
    "100%" => value.to_owned(),
    _ => format!("color-mix(in oklab, {value} {alpha}, transparent)"),
  }
}

/// `replaceAlpha`
pub(crate) fn replace_alpha(value: &str, alpha: &str) -> String {
  let number = js_to_number(alpha);
  let alpha = match number.is_nan() {
    true => alpha.to_owned(),
    false => format!("{}%", js_number_text(number * 100.0)),
  };
  format!("oklab(from {value} l a b / {alpha})")
}

/// `asColor`: `value` with the opacity of `modifier`, or `None` if the modifier isn't an opacity.
pub(crate) fn as_color(value: &str, modifier: Option<&Modifier>, theme: &Theme) -> Option<String> {
  match modifier {
    None => Some(value.to_owned()),
    Some(Modifier::Arbitrary(alpha)) => Some(with_alpha(value, alpha)),
    Some(Modifier::Named(name)) => {
      if let Some(alpha) = theme.resolve(Some(name), &["--opacity"]) {
        return Some(with_alpha(value, &alpha));
      }
      is_multiple_of_quarter(name).then(|| with_alpha(value, &format!("{name}%")))
    }
  }
}

/// `resolveThemeColor`: the color that a named value means.
pub(crate) fn resolve_theme_color(
  candidate: &Candidate,
  theme: &Theme,
  namespaces: &[&str],
) -> Option<String> {
  let value = candidate.named_value()?;
  let color = match value {
    "inherit" => "inherit".to_owned(),
    "transparent" => "transparent".to_owned(),
    "current" => "currentcolor".to_owned(),
    _ => theme.resolve(Some(value), namespaces)?,
  };
  as_color(&color, candidate.modifier(), theme)
}
