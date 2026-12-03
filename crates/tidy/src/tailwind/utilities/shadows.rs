//! The shadow and ring utilities of `createUtilities`, and the helpers that put a color into a shadow.

use super::helpers::static_utility;
use super::masks::type_of;
use super::{Out, Utilities, as_color, replace_alpha, resolve_theme_color, with_alpha};
use crate::tailwind::ast::{Node, at_root, decl, empty_decl, property, rule};
use crate::tailwind::candidate::{Candidate, Modifier, UtilityValue};
use crate::tailwind::design::Design;
use crate::tailwind::infer::{
  DataType, is_multiple_of_quarter, is_named_color, is_positive_integer,
};
use crate::tailwind::theme::Theme;
use crate::tailwind::value::{self, is_js_space, segment};

const KEYWORDS: [&str; 5] = ["inset", "inherit", "initial", "revert", "unset"];
const LENGTH_FUNCTIONS: [&str; 5] = ["calc", "clamp", "max", "min", "--spacing"];
const COLOR_FUNCTIONS: [&str; 15] = [
  "color",
  "color-mix",
  "contrast-color",
  "device-cmyk",
  "hsl",
  "hsla",
  "hwb",
  "lab",
  "lch",
  "light-dark",
  "oklab",
  "oklch",
  "rgb",
  "rgba",
  "--alpha",
];

/// `LENGTH`: `^-?(\d+|\.\d+)(.*?)$`
fn is_length_word(word: &str) -> bool {
  let rest = word.strip_prefix('-').unwrap_or(word);
  let starts = rest.starts_with(|it: char| it.is_ascii_digit())
    || rest.strip_prefix('.').is_some_and(|it| it.starts_with(|it: char| it.is_ascii_digit()));
  starts && !rest.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
}

/// `replaceShadowColors`: the shadows of `input`, with each one's color replaced.
pub(super) fn replace_shadow_colors(
  input: &str,
  replacement: &mut dyn FnMut(&str) -> String,
) -> String {
  let shadows: Vec<String> = segment(input, b',')
    .into_iter()
    .map(|shadow| replace_shadow_color(shadow, replacement))
    .collect();
  shadows.join(", ")
}

/// Replaces the node at `at` with what `replacement` makes of its text.
fn replace_node(
  ast: &mut Vec<value::Node>,
  at: usize,
  replacement: &mut dyn FnMut(&str) -> String,
) -> String {
  let color = value::to_css(std::slice::from_ref(&ast[at]));
  let nodes = value::parse(&replacement(&color));
  ast.splice(at..at + 1, nodes);
  value::to_css(ast)
}

/// The color of one shadow, replaced.
fn replace_shadow_color(shadow: &str, replacement: &mut dyn FnMut(&str) -> String) -> String {
  let shadow = shadow.trim_matches(is_js_space);
  let mut ast = value::parse(shadow);
  let (mut unknown, mut unknowns, mut lengths) = (None, 0, 0);
  for at in 0..ast.len() {
    match &ast[at] {
      value::Node::Word(word) => {
        let lower = word.to_lowercase();
        if KEYWORDS.contains(&lower.as_str()) {
          continue;
        }
        if is_length_word(&lower) {
          lengths += 1;
          continue;
        }
        if word.starts_with('#') || is_named_color(word) {
          return replace_node(&mut ast, at, replacement);
        }
        unknown = Some(at);
        unknowns += 1;
      }
      value::Node::Function(name, _) => {
        let lower = name.to_lowercase();
        if COLOR_FUNCTIONS.contains(&lower.as_str()) {
          return replace_node(&mut ast, at, replacement);
        }
        if LENGTH_FUNCTIONS.contains(&lower.as_str()) {
          lengths += 1;
          continue;
        }
        unknown = Some(at);
        unknowns += 1;
      }
      value::Node::Separator(_) => {}
    }
  }
  if lengths < 2 {
    return shadow.to_owned();
  }
  if unknowns == 0 {
    return format!("{shadow} {}", replacement("currentcolor"));
  }
  match (unknowns, unknown) {
    (1, Some(at)) => replace_node(&mut ast, at, replacement),
    _ => shadow.to_owned(),
  }
}

/// The color of a shadow with `alpha`, and whether it needs a fallback without relative colors.
fn alpha_replaced(
  color: &str,
  alpha: Option<&str>,
  inject: &dyn Fn(&str) -> String,
  fallback: &mut bool,
) -> String {
  let Some(alpha) = alpha else { return inject(color) };
  if color.starts_with("current") {
    return inject(&with_alpha(color, alpha));
  }
  if color.starts_with("var(") || alpha.starts_with("var(") {
    *fallback = true;
  }
  inject(&replace_alpha(color, alpha))
}

/// `alphaReplacedShadowProperties`
fn alpha_replaced_shadow_properties(
  property: &str,
  value: &str,
  alpha: Option<&str>,
  inject: &dyn Fn(&str) -> String,
  prefix: &str,
) -> Vec<Node> {
  let mut fallback = false;
  let replaced =
    replace_shadow_colors(value, &mut |color| alpha_replaced(color, alpha, inject, &mut fallback));
  let prefixed = |value: String| match prefix.is_empty() {
    true => value,
    false => (segment(&value, b','))
      .iter()
      .map(|it| format!("{} {}", prefix.trim_matches(is_js_space), it.trim_matches(is_js_space)))
      .collect::<Vec<_>>()
      .join(", "),
  };
  if !fallback {
    return vec![decl(property, prefixed(replaced))];
  }
  let plain = replace_shadow_colors(value, &mut |color| inject(color));
  vec![
    decl(property, prefixed(plain)),
    Node::Rule(rule(
      "@supports (color: lab(from red l a b))",
      vec![decl(property, prefixed(replaced))],
    )),
  ]
}

/// `alphaReplacedDropShadowProperties`
pub(super) fn drop_shadow_properties(
  property: &str,
  value: &str,
  alpha: Option<&str>,
  inject: &dyn Fn(&str) -> String,
) -> Vec<Node> {
  let mut fallback = false;
  let replaced: Vec<String> = (segment(value, b','))
    .into_iter()
    .map(|it| {
      let shadow =
        replace_shadow_colors(it, &mut |color| alpha_replaced(color, alpha, inject, &mut fallback));
      format!("drop-shadow({shadow})")
    })
    .collect();
  let replaced = replaced.join(" ");
  if !fallback {
    return vec![decl(property, replaced)];
  }
  let plain: Vec<String> = (segment(value, b','))
    .into_iter()
    .map(|it| format!("drop-shadow({})", replace_shadow_colors(it, &mut |color| inject(color))))
    .collect();
  vec![
    decl(property, plain.join(" ")),
    Node::Rule(rule("@supports (color: lab(from red l a b))", vec![decl(property, replaced)])),
  ]
}

/// The opacity of a shadow utility's modifier, if it's one.
pub(super) fn alpha_of(candidate: &Candidate) -> Option<String> {
  match candidate.modifier()? {
    Modifier::Arbitrary(value) => Some(value.clone()),
    Modifier::Named(value) => is_multiple_of_quarter(value).then(|| format!("{value}%")),
  }
}

/// `decl(property, alpha)`, which has no value without an alpha.
pub(super) fn alpha_decl(property: &str, alpha: Option<&str>) -> Node {
  match alpha {
    Some(alpha) => decl(property, alpha),
    None => empty_decl(property),
  }
}

/// `drop-shadow`: the shadows of a theme value, each in `drop-shadow()`.
pub(super) fn drop_shadows(resolved: &str) -> String {
  (segment(resolved, b','))
    .iter()
    .map(|it| format!("drop-shadow({it})"))
    .collect::<Vec<_>>()
    .join(" ")
}

/// A shadow utility: `text-shadow`, `shadow` or `inset-shadow`.
struct Shadow {
  /// The theme namespace of the shadows: `--shadow`.
  namespace: &'static str,
  /// The property that the shadow goes into: `--tw-shadow`.
  property: &'static str,
  /// The custom property of its color: `--tw-shadow-color`.
  color: &'static str,
  /// The custom property of its opacity: `--tw-shadow-alpha`.
  alpha: &'static str,
  color_keys: [&'static str; 2],
  properties: fn() -> Node,
  /// What follows the shadow, like `box-shadow: ..`.
  tail: fn() -> Vec<Node>,
  /// The value of `-none`.
  none: fn() -> Vec<Node>,
  /// The prefix of an arbitrary shadow: `inset`.
  prefix: &'static str,
}

impl Shadow {
  fn inject(&self) -> impl Fn(&str) -> String + '_ {
    move |color| format!("var({}, {color})", self.color)
  }

  fn shadows(&self, value: &str, alpha: Option<&str>, prefix: &str) -> Vec<Node> {
    let mut nodes = vec![(self.properties)(), alpha_decl(self.alpha, alpha)];
    nodes.extend(alpha_replaced_shadow_properties(
      self.property,
      value,
      alpha,
      &self.inject(),
      prefix,
    ));
    nodes.extend((self.tail)());
    nodes
  }

  fn colored(&self, value: &str) -> Vec<Node> {
    vec![(self.properties)(), decl(self.color, with_alpha(value, &format!("var({})", self.alpha)))]
  }

  fn compile(&self, candidate: &Candidate, theme: &Theme) -> Out {
    let alpha = alpha_of(candidate);
    let modifier = candidate.modifier();
    let Some(value) = candidate.value() else {
      let Some(value) = theme.get(&[self.namespace]) else { return Out::Skip };
      if modifier.is_some() && alpha.is_none() {
        return Out::Skip;
      }
      return Out::Nodes(self.shadows(value, alpha.as_deref(), ""));
    };
    let named = match value {
      UtilityValue::Arbitrary { data_type, value } => {
        if type_of(data_type.as_deref(), value, &[DataType::Color]).as_deref() == Some("color") {
          return match as_color(value, modifier, theme) {
            Some(value) => Out::Nodes(self.colored(&value)),
            None => Out::Skip,
          };
        }
        if modifier.is_some() && alpha.is_none() {
          return Out::Skip;
        }
        return Out::Nodes(self.shadows(value, alpha.as_deref(), self.prefix));
      }
      UtilityValue::Named { value, .. } => value,
    };
    match named.as_str() {
      "none" if modifier.is_some() => return Out::Skip,
      "none" => return Out::Nodes((self.none)()),
      "inherit" if modifier.is_some() => return Out::Skip,
      "inherit" => return Out::Nodes(vec![(self.properties)(), decl(self.color, "inherit")]),
      _ => {}
    }
    if let Some(value) =
      theme.get(&[&format!("{}-{named}", self.namespace)]).filter(|it| !it.is_empty())
    {
      if modifier.is_some() && alpha.is_none() {
        return Out::Skip;
      }
      return Out::Nodes(self.shadows(value, alpha.as_deref(), ""));
    }
    match resolve_theme_color(candidate, theme, &self.color_keys).filter(|it| !it.is_empty()) {
      Some(value) => Out::Nodes(self.colored(&value)),
      None => Out::Skip,
    }
  }
}

const BOX_SHADOW: &str = "var(--tw-inset-shadow), var(--tw-inset-ring-shadow), var(--tw-ring-offset-shadow), var(--tw-ring-shadow), var(--tw-shadow)";
const NULL_SHADOW: &str = "0 0 #0000";
const RING_OFFSET_SHADOW: &str =
  "var(--tw-ring-inset, ) 0 0 0 var(--tw-ring-offset-width) var(--tw-ring-offset-color)";

/// `textShadowProperties`
fn text_shadow_properties() -> Node {
  at_root(vec![
    property("--tw-text-shadow-color", None, None),
    property("--tw-text-shadow-alpha", Some("100%"), Some("<percentage>")),
  ])
}

/// `boxShadowProperties`
fn box_shadow_properties() -> Node {
  at_root(vec![
    property("--tw-shadow", Some(NULL_SHADOW), None),
    property("--tw-shadow-color", None, None),
    property("--tw-shadow-alpha", Some("100%"), Some("<percentage>")),
    property("--tw-inset-shadow", Some(NULL_SHADOW), None),
    property("--tw-inset-shadow-color", None, None),
    property("--tw-inset-shadow-alpha", Some("100%"), Some("<percentage>")),
    property("--tw-ring-color", None, None),
    property("--tw-ring-shadow", Some(NULL_SHADOW), None),
    property("--tw-inset-ring-color", None, None),
    property("--tw-inset-ring-shadow", Some(NULL_SHADOW), None),
    property("--tw-ring-inset", None, None),
    property("--tw-ring-offset-width", Some("0px"), Some("<length>")),
    property("--tw-ring-offset-color", Some("#fff"), None),
    property("--tw-ring-offset-shadow", Some(NULL_SHADOW), None),
  ])
}

fn box_shadow() -> Vec<Node> {
  vec![decl("box-shadow", BOX_SHADOW)]
}

/// A ring utility: `ring` or `inset-ring`.
fn ring(
  utilities: &mut Utilities,
  root: &str,
  property: &'static str,
  color: &'static str,
  shadow: impl Fn(&str) -> String + Send + Sync + 'static,
  default: impl Fn(&Theme) -> String + Send + Sync + 'static,
) {
  let width = move |value: &str| {
    vec![box_shadow_properties(), decl(property, shadow(value)), decl("box-shadow", BOX_SHADOW)]
  };
  utilities.add_functional(
    root,
    move |candidate, design: &Design| {
      let theme = &design.theme;
      let modifier = candidate.modifier();
      let named = match candidate.value() {
        None if modifier.is_some() => return Out::Skip,
        None => return Out::Nodes(width(&default(theme))),
        Some(UtilityValue::Arbitrary { data_type, value }) => {
          return match type_of(data_type.as_deref(), value, &[DataType::Color, DataType::Length])
            .as_deref()
          {
            Some("length") if modifier.is_some() => Out::Skip,
            Some("length") => Out::Nodes(width(value)),
            _ => match as_color(value, modifier, theme) {
              Some(value) => Out::Nodes(vec![decl(color, value)]),
              None => Out::Skip,
            },
          };
        }
        Some(UtilityValue::Named { value, .. }) => value,
      };
      if let Some(value) = resolve_theme_color(candidate, theme, &["--ring-color", "--color"])
        .filter(|it| !it.is_empty())
      {
        return Out::Nodes(vec![decl(color, value)]);
      }
      if modifier.is_some() {
        return Out::Skip;
      }
      let value = theme
        .resolve(Some(named), &["--ring-width"])
        .or_else(|| is_positive_integer(named).then(|| format!("{named}px")));
      match value.filter(|it| !it.is_empty()) {
        Some(value) => Out::Nodes(width(&value)),
        None => Out::Skip,
      }
    },
    &[],
  );
}

pub(super) fn register(utilities: &mut Utilities, theme: &Theme) {
  static_utility(
    utilities,
    "text-shadow-initial",
    vec![text_shadow_properties(), decl("--tw-text-shadow-color", "initial")],
  );
  let text_shadow = Shadow {
    namespace: "--text-shadow",
    property: "text-shadow",
    color: "--tw-text-shadow-color",
    alpha: "--tw-text-shadow-alpha",
    color_keys: ["--text-shadow-color", "--color"],
    properties: text_shadow_properties,
    tail: Vec::new,
    none: || vec![text_shadow_properties(), decl("text-shadow", "none")],
    prefix: "",
  };
  utilities.add_functional(
    "text-shadow",
    move |candidate, design| text_shadow.compile(candidate, &design.theme),
    &[],
  );
  static_utility(
    utilities,
    "shadow-initial",
    vec![box_shadow_properties(), decl("--tw-shadow-color", "initial")],
  );
  let shadow = Shadow {
    namespace: "--shadow",
    property: "--tw-shadow",
    color: "--tw-shadow-color",
    alpha: "--tw-shadow-alpha",
    color_keys: ["--box-shadow-color", "--color"],
    properties: box_shadow_properties,
    tail: box_shadow,
    none: || {
      vec![
        box_shadow_properties(),
        decl("--tw-shadow", NULL_SHADOW),
        decl("box-shadow", BOX_SHADOW),
      ]
    },
    prefix: "",
  };
  utilities.add_functional(
    "shadow",
    move |candidate, design| shadow.compile(candidate, &design.theme),
    &[],
  );
  static_utility(
    utilities,
    "inset-shadow-initial",
    vec![box_shadow_properties(), decl("--tw-inset-shadow-color", "initial")],
  );
  let inset_shadow = Shadow {
    namespace: "--inset-shadow",
    property: "--tw-inset-shadow",
    color: "--tw-inset-shadow-color",
    alpha: "--tw-inset-shadow-alpha",
    color_keys: ["--box-shadow-color", "--color"],
    properties: box_shadow_properties,
    tail: box_shadow,
    none: || {
      vec![
        box_shadow_properties(),
        decl("--tw-inset-shadow", format!("inset {NULL_SHADOW}")),
        decl("box-shadow", BOX_SHADOW),
      ]
    },
    prefix: "inset",
  };
  utilities.add_functional(
    "inset-shadow",
    move |candidate, design| inset_shadow.compile(candidate, &design.theme),
    &[],
  );
  static_utility(
    utilities,
    "ring-inset",
    vec![box_shadow_properties(), decl("--tw-ring-inset", "inset")],
  );
  let default_ring_color =
    theme.get(&["--default-ring-color"]).unwrap_or("currentcolor").to_owned();
  ring(
    utilities,
    "ring",
    "--tw-ring-shadow",
    "--tw-ring-color",
    move |value| {
      format!(
        "var(--tw-ring-inset, ) 0 0 0 calc({value} + var(--tw-ring-offset-width)) var(--tw-ring-color, {default_ring_color})"
      )
    },
    |theme| theme.get(&["--default-ring-width"]).unwrap_or("1px").to_owned(),
  );
  ring(
    utilities,
    "inset-ring",
    "--tw-inset-ring-shadow",
    "--tw-inset-ring-color",
    |value| format!("inset 0 0 0 {value} var(--tw-inset-ring-color, currentcolor)"),
    |_| "1px".to_owned(),
  );
  utilities.add_functional(
    "ring-offset",
    |candidate, design| {
      let theme = &design.theme;
      let modifier = candidate.modifier();
      let width = |value: String| {
        vec![
          decl("--tw-ring-offset-width", value),
          decl("--tw-ring-offset-shadow", RING_OFFSET_SHADOW),
        ]
      };
      let named = match candidate.value() {
        None => return Out::Skip,
        Some(UtilityValue::Arbitrary { data_type, value }) => {
          return match type_of(data_type.as_deref(), value, &[DataType::Color, DataType::Length])
            .as_deref()
          {
            Some("length") if modifier.is_some() => Out::Skip,
            Some("length") => Out::Nodes(width(value.clone())),
            _ => match as_color(value, modifier, theme) {
              Some(value) => Out::Nodes(vec![decl("--tw-ring-offset-color", value)]),
              None => Out::Skip,
            },
          };
        }
        Some(UtilityValue::Named { value, .. }) => value,
      };
      if let Some(value) =
        theme.resolve(Some(named), &["--ring-offset-width"]).filter(|it| !it.is_empty())
      {
        return match modifier {
          Some(_) => Out::Skip,
          None => Out::Nodes(width(value)),
        };
      }
      if is_positive_integer(named) {
        return match modifier {
          Some(_) => Out::Skip,
          None => Out::Nodes(width(format!("{named}px"))),
        };
      }
      match resolve_theme_color(candidate, theme, &["--ring-offset-color", "--color"])
        .filter(|it| !it.is_empty())
      {
        Some(value) => Out::Nodes(vec![decl("--tw-ring-offset-color", value)]),
        None => Out::Skip,
      }
    },
    &[],
  );
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn replaces_shadow_colors() {
    let mut paint = |color: &str| format!("var(--c, {color})");
    assert_eq!(replace_shadow_colors("0 1px 2px #000", &mut paint), "0 1px 2px var(--c, #000)");
    assert_eq!(
      replace_shadow_colors("0 1px rgb(0 0 0 / 0.1)", &mut paint),
      "0 1px var(--c, rgb(0 0 0 / 0.1))"
    );
    assert_eq!(replace_shadow_colors("0 1px 2px", &mut paint), "0 1px 2px var(--c, currentcolor)");
    assert_eq!(
      replace_shadow_colors("inset 0 1px", &mut paint),
      "inset 0 1px var(--c, currentcolor)"
    );
    assert_eq!(replace_shadow_colors("1px", &mut paint), "1px");
    assert_eq!(
      replace_shadow_colors("0 0 blue, 1px 1px red", &mut paint),
      "0 0 var(--c, blue), 1px 1px var(--c, red)"
    );
  }

  #[test]
  fn prefixes_arbitrary_shadows() {
    let nodes = alpha_replaced_shadow_properties(
      "--s",
      "0 1px red, 0 2px blue",
      None,
      &|it| it.to_owned(),
      "inset",
    );
    assert_eq!(nodes, vec![decl("--s", "inset 0 1px red, inset 0 2px blue")]);
  }
}
