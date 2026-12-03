//! `registerLegacyUtilities`: the utilities of Tailwind 3 that Tailwind 4 still accepts.

use super::helpers::static_decls;
use super::{Out, Utilities};
use crate::tailwind::ast::decl;
use crate::tailwind::candidate::{Candidate, UtilityValue};
use crate::tailwind::design::Design;
use crate::tailwind::infer::{is_multiple_of_quarter, is_positive_integer};
use crate::tailwind::theme::Theme;
use crate::tailwind::value::segment;

pub(super) fn register(utilities: &mut Utilities, theme: &Theme) {
  let _ = theme;
  for (value, direction) in [
    ("t", "top"),
    ("tr", "top right"),
    ("r", "right"),
    ("br", "bottom right"),
    ("b", "bottom"),
    ("bl", "bottom left"),
    ("l", "left"),
    ("tl", "top left"),
  ] {
    let position = format!("to {direction} in oklab");
    static_decls(
      utilities,
      &format!("bg-gradient-to-{value}"),
      &[
        ("--tw-gradient-position", &position),
        ("background-image", "linear-gradient(var(--tw-gradient-stops))"),
      ],
    );
  }

  static_decls(utilities, "bg-left-top", &[("background-position", "left top")]);
  static_decls(utilities, "bg-right-top", &[("background-position", "right top")]);
  static_decls(utilities, "bg-left-bottom", &[("background-position", "left bottom")]);
  static_decls(utilities, "bg-right-bottom", &[("background-position", "right bottom")]);

  static_decls(utilities, "object-left-top", &[("object-position", "left top")]);
  static_decls(utilities, "object-right-top", &[("object-position", "right top")]);
  static_decls(utilities, "object-left-bottom", &[("object-position", "left bottom")]);
  static_decls(utilities, "object-right-bottom", &[("object-position", "right bottom")]);

  utilities.add_functional(
    "max-w-screen",
    |candidate, design| {
      let Some(value) = candidate.named_value() else { return Out::Skip };
      match design.theme.resolve(Some(value), &["--breakpoint"]).filter(|it| !it.is_empty()) {
        Some(value) => Out::Nodes(vec![decl("max-width", value)]),
        None => Out::Skip,
      }
    },
    &[],
  );

  static_decls(utilities, "overflow-ellipsis", &[("text-overflow", "ellipsis")]);

  static_decls(
    utilities,
    "decoration-slice",
    &[("-webkit-box-decoration-break", "slice"), ("box-decoration-break", "slice")],
  );
  static_decls(
    utilities,
    "decoration-clone",
    &[("-webkit-box-decoration-break", "clone"), ("box-decoration-break", "clone")],
  );

  for (name, property) in [("flex-shrink", "flex-shrink"), ("flex-grow", "flex-grow")] {
    utilities.add_functional(
      name,
      move |candidate, _| {
        if candidate.modifier().is_some() {
          return Out::Skip;
        }
        match candidate.value() {
          None => Out::Nodes(vec![decl(property, "1")]),
          Some(UtilityValue::Arbitrary { value, .. }) => {
            Out::Nodes(vec![decl(property, value.clone())])
          }
          Some(UtilityValue::Named { value, .. }) if is_positive_integer(value) => {
            Out::Nodes(vec![decl(property, value.clone())])
          }
          Some(UtilityValue::Named { .. }) => Out::Skip,
        }
      },
      &[],
    );
  }

  static_decls(utilities, "order-none", &[("order", "0")]);
  static_decls(utilities, "break-words", &[("overflow-wrap", "break-word")]);

  for (name, property) in [("start", "inset-inline-start"), ("end", "inset-inline-end")] {
    static_decls(utilities, &format!("{name}-auto"), &[(property, "auto")]);
    static_decls(utilities, &format!("{name}-full"), &[(property, "100%")]);
    static_decls(utilities, &format!("-{name}-full"), &[(property, "-100%")]);
    static_decls(utilities, &format!("{name}-px"), &[(property, "1px")]);
    static_decls(utilities, &format!("-{name}-px"), &[(property, "-1px")]);
    utilities.add_functional(
      &format!("-{name}"),
      move |candidate, design| inset(candidate, design, property, true),
      &[],
    );
    utilities.add_functional(
      name,
      move |candidate, design| inset(candidate, design, property, false),
      &[],
    );
  }
}

/// `handleInset`
fn inset(candidate: &Candidate, design: &Design, property: &str, negative: bool) -> Out {
  let theme = &design.theme;
  let negated = |value: String| match negative {
    true => format!("calc({value} * -1)"),
    false => value,
  };
  let (named, fraction) = match candidate.value() {
    None => return Out::Skip,
    Some(UtilityValue::Arbitrary { value, .. }) => {
      if candidate.modifier().is_some() {
        return Out::Skip;
      }
      return Out::Nodes(vec![decl(property, negated(value.clone()))]);
    }
    Some(UtilityValue::Named { value, fraction }) => (value, fraction),
  };
  let mut value =
    theme.resolve(Some(fraction.as_deref().unwrap_or(named)), &["--inset", "--spacing"]);
  if value.is_none()
    && let Some(fraction) = fraction
  {
    let parts = segment(fraction, b'/');
    let (lhs, rhs) = (parts[0], parts.get(1).copied().unwrap_or_default());
    if !is_positive_integer(lhs) || !is_positive_integer(rhs) {
      return Out::Skip;
    }
    value = Some(format!("calc({fraction} * 100%)"));
  }
  let multiplier = || theme.resolve(None, &["--spacing"]).filter(|it| !it.is_empty());
  if value.is_none()
    && negative
    && let Some(multiplier) = multiplier()
    && is_multiple_of_quarter(named)
  {
    return Out::Nodes(vec![decl(property, format!("calc({multiplier} * -{named})"))]);
  }
  if value.is_none()
    && let Some(multiplier) = multiplier()
    && is_multiple_of_quarter(named)
  {
    value = Some(format!("calc({multiplier} * {named})"));
  }
  match value {
    Some(value) => Out::Nodes(vec![decl(property, negated(value))]),
    None => Out::Skip,
  }
}
