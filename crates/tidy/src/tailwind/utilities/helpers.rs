//! The helpers that `createUtilities` registers most utilities with: `staticUtility`, `functionalUtility`,
//! `colorUtility` and `spacingUtility`.

use super::{Out, Utilities, as_color, resolve_theme_color};
use crate::tailwind::ast::{Node, decl};
use crate::tailwind::candidate::{Candidate, UtilityValue};
use crate::tailwind::design::Design;
use crate::tailwind::infer::{is_multiple_of_quarter, is_positive_integer};
use crate::tailwind::value::{add_whitespace_around_math_operators, segment};
use std::sync::Arc;

/// Declarations from `(property, value)` pairs.
pub(crate) fn decls(pairs: &[(&str, &str)]) -> Vec<Node> {
  pairs.iter().map(|(property, value)| decl(*property, *value)).collect()
}

/// `staticUtility`
pub(crate) fn static_utility(utilities: &mut Utilities, name: &str, nodes: Vec<Node>) {
  utilities.add_static(name, move |_, _| Out::Nodes(nodes.clone()));
}

/// `staticUtility` with plain declarations.
pub(crate) fn static_decls(utilities: &mut Utilities, name: &str, pairs: &[(&str, &str)]) {
  static_utility(utilities, name, decls(pairs));
}

/// Turns a value into declarations: `handle(value, dataType)`.
pub(crate) type Handle =
  Arc<dyn Fn(&str, Option<&str>, &Design) -> Option<Vec<Node>> + Send + Sync>;

/// Turns a bare value, like the `4` of `p-4`, into a value: `handleBareValue(value)`.
pub(crate) type Bare = Arc<dyn Fn(&BareValue, &Design) -> Option<String> + Send + Sync>;

/// A `NamedUtilityValue`.
pub(crate) struct BareValue<'v> {
  pub(crate) value: &'v str,
  pub(crate) fraction: Option<&'v str>,
}

/// `defaultValue`
#[derive(Clone)]
pub(crate) enum DefaultValue {
  /// `undefined`: the value of the theme keys themselves.
  FromTheme,
  /// `null`: a value is required.
  Null,
  Value(String),
}

/// `UtilityDescription`
#[derive(Clone)]
pub(crate) struct Functional {
  pub(crate) supports_negative: bool,
  pub(crate) supports_fractions: bool,
  pub(crate) theme_keys: Vec<&'static str>,
  pub(crate) default_value: DefaultValue,
  pub(crate) static_values: Vec<(String, Vec<Node>)>,
  pub(crate) bare: Option<Bare>,
  pub(crate) negative_bare: Option<Bare>,
  pub(crate) handle: Handle,
}

impl Functional {
  /// A description with only theme keys and a handler.
  pub(crate) fn new(
    theme_keys: &[&'static str],
    handle: impl Fn(&str, Option<&str>, &Design) -> Option<Vec<Node>> + Send + Sync + 'static,
  ) -> Functional {
    Functional {
      supports_negative: false,
      supports_fractions: false,
      theme_keys: theme_keys.to_vec(),
      default_value: DefaultValue::FromTheme,
      static_values: Vec::new(),
      bare: None,
      negative_bare: None,
      handle: Arc::new(handle),
    }
  }

  pub(crate) fn negative(mut self) -> Functional {
    self.supports_negative = true;
    self
  }

  pub(crate) fn fractions(mut self) -> Functional {
    self.supports_fractions = true;
    self
  }

  pub(crate) fn default_value(mut self, value: DefaultValue) -> Functional {
    self.default_value = value;
    self
  }

  pub(crate) fn bare(
    mut self,
    bare: impl Fn(&BareValue, &Design) -> Option<String> + Send + Sync + 'static,
  ) -> Functional {
    self.bare = Some(Arc::new(bare));
    self
  }

  pub(crate) fn negative_bare(
    mut self,
    bare: impl Fn(&BareValue, &Design) -> Option<String> + Send + Sync + 'static,
  ) -> Functional {
    self.negative_bare = Some(Arc::new(bare));
    self
  }

  pub(crate) fn static_values(mut self, values: Vec<(String, Vec<Node>)>) -> Functional {
    self.static_values = values;
    self
  }
}

/// `functionalUtility`
pub(crate) fn functional_utility(utilities: &mut Utilities, root: &str, desc: Functional) {
  let desc = Arc::new(desc);
  if desc.supports_negative {
    let negative = desc.clone();
    utilities.add_functional(
      &format!("-{root}"),
      move |candidate, design| compile(candidate, design, &negative, true),
      &[],
    );
  }
  utilities.add_functional(
    root,
    move |candidate, design| compile(candidate, design, &desc, false),
    &[],
  );
}

/// `handleFunctionalUtility`
fn compile(candidate: &Candidate, design: &Design, desc: &Functional, negative: bool) -> Out {
  let theme = &design.theme;
  let modifier = candidate.modifier();
  let mut data_type = None;
  let value = match candidate.value() {
    None => {
      if modifier.is_some() {
        return Out::Skip;
      }
      match &desc.default_value {
        DefaultValue::FromTheme => theme.resolve(None, &desc.theme_keys),
        DefaultValue::Null => None,
        DefaultValue::Value(value) => Some(value.clone()),
      }
    }
    Some(UtilityValue::Arbitrary { data_type: hint, value }) => {
      if modifier.is_some() {
        return Out::Skip;
      }
      data_type = hint.as_deref();
      Some(value.clone())
    }
    Some(UtilityValue::Named { value: named, fraction }) => {
      let mut value = theme.resolve(Some(fraction.as_deref().unwrap_or(named)), &desc.theme_keys);
      if value.is_some() && modifier.is_some() && fraction.is_none() {
        return Out::Skip;
      }
      if value.is_none()
        && desc.supports_fractions
        && let Some(fraction) = fraction
      {
        let parts = segment(fraction, b'/');
        let (lhs, rhs) = (parts[0], parts.get(1).copied().unwrap_or_default());
        if !is_positive_integer(lhs) || !is_positive_integer(rhs) {
          return Out::Skip;
        }
        value = Some(format!("calc({lhs} / {rhs} * 100%)"));
      }
      let bare_value = BareValue { value: named, fraction: fraction.as_deref() };
      if value.is_none()
        && negative
        && let Some(bare) = &desc.negative_bare
      {
        value = bare(&bare_value, design);
        if !value.as_ref().is_some_and(|it| it.contains('/')) && modifier.is_some() {
          return Out::Skip;
        }
        if let Some(value) = value {
          return (desc.handle)(&value, None, design).into();
        }
      }
      if value.is_none()
        && let Some(bare) = &desc.bare
      {
        value = bare(&bare_value, design);
        if !value.as_ref().is_some_and(|it| it.contains('/')) && modifier.is_some() {
          return Out::Skip;
        }
      }
      if value.is_none()
        && !negative
        && modifier.is_none()
        && let Some((_, nodes)) = desc.static_values.iter().find(|(name, _)| name == named)
      {
        return Out::Nodes(nodes.clone());
      }
      value
    }
  };
  let Some(value) = value else { return Out::Skip };
  let value = match negative {
    true => add_whitespace_around_math_operators(&format!("calc({value} * -1)")),
    false => value,
  };
  (desc.handle)(&value, data_type, design).into()
}

/// `colorUtility`: a utility whose value is a color, with an opacity modifier.
pub(crate) fn color_utility(
  utilities: &mut Utilities,
  root: &str,
  theme_keys: &[&'static str],
  handle: impl Fn(&str, &Design) -> Option<Vec<Node>> + Send + Sync + 'static,
) {
  let theme_keys = theme_keys.to_vec();
  utilities.add_functional(
    root,
    move |candidate, design| {
      let value = match candidate.value() {
        None => return Out::Skip,
        Some(UtilityValue::Arbitrary { value, .. }) => {
          as_color(value, candidate.modifier(), &design.theme)
        }
        Some(UtilityValue::Named { .. }) => {
          resolve_theme_color(candidate, &design.theme, &theme_keys)
        }
      };
      match value {
        Some(value) => handle(&value, design).into(),
        None => Out::Skip,
      }
    },
    &[],
  );
}

/// Turns a value into declarations, for `spacingUtility`.
type Spacing = Arc<dyn Fn(&str, &Design) -> Option<Vec<Node>> + Send + Sync>;

/// `spacingUtility`: a utility whose bare values are multiples of `--spacing`.
pub(crate) fn spacing_utility(
  utilities: &mut Utilities,
  name: &str,
  theme_keys: &[&'static str],
  handle: impl Fn(&str, &Design) -> Option<Vec<Node>> + Send + Sync + 'static,
  supports_negative: bool,
  supports_fractions: bool,
  static_values: Vec<(String, Vec<Node>)>,
) {
  let handle: Spacing = Arc::new(handle);
  if supports_negative {
    let handle = handle.clone();
    utilities.add_static(&format!("-{name}-px"), move |_, design| handle("-1px", design).into());
  }
  let px = handle.clone();
  utilities.add_static(&format!("{name}-px"), move |_, design| px("1px", design).into());
  let has_multiplier = |design: &Design, value: &str| {
    design.theme.resolve(None, &["--spacing"]).is_some() && is_multiple_of_quarter(value)
  };
  let mut desc = Functional::new(theme_keys, move |value, _, design| handle(value, design))
    .default_value(DefaultValue::Null)
    .bare(move |bare, design| {
      has_multiplier(design, bare.value).then(|| format!("--spacing({})", bare.value))
    })
    .negative_bare(move |bare, design| {
      has_multiplier(design, bare.value).then(|| format!("--spacing(-{})", bare.value))
    })
    .static_values(static_values);
  desc.supports_negative = supports_negative;
  desc.supports_fractions = supports_fractions;
  functional_utility(utilities, name, desc);
}
