//! `createUtilities`, from `mask-image` to `@container`.

use super::helpers::{
  DefaultValue, Functional, color_utility, decls, functional_utility, spacing_utility,
  static_decls, static_utility,
};
use super::masks::type_of;
use super::shadows::{alpha_decl, alpha_of, drop_shadow_properties, drop_shadows};
use super::{Out, Utilities, as_color, resolve_theme_color, with_alpha};
use crate::tailwind::ast::{Node, at_root, at_rule, decl, empty_decl, property, style_rule};
use crate::tailwind::candidate::{Candidate, Modifier, UtilityValue};
use crate::tailwind::design::Design;
use crate::tailwind::infer::{DataType, is_multiple_of_quarter, is_positive_integer, js_to_number};
use crate::tailwind::theme::Theme;

const FILTER: &str = "var(--tw-blur, ) var(--tw-brightness, ) var(--tw-contrast, ) var(--tw-grayscale, ) var(--tw-hue-rotate, ) var(--tw-invert, ) var(--tw-saturate, ) var(--tw-sepia, ) var(--tw-drop-shadow, )";
const BACKDROP_FILTER: &str = "var(--tw-backdrop-blur, ) var(--tw-backdrop-brightness, ) var(--tw-backdrop-contrast, ) var(--tw-backdrop-grayscale, ) var(--tw-backdrop-hue-rotate, ) var(--tw-backdrop-invert, ) var(--tw-backdrop-opacity, ) var(--tw-backdrop-saturate, ) var(--tw-backdrop-sepia, )";
const CONTAIN: &str = "var(--tw-contain-size, ) var(--tw-contain-layout, ) var(--tw-contain-paint, ) var(--tw-contain-style, )";
const FONT_VARIANT_NUMERIC: &str = "var(--tw-ordinal, ) var(--tw-slashed-zero, ) var(--tw-numeric-figure, ) var(--tw-numeric-spacing, ) var(--tw-numeric-fraction, )";
const TRANSITION: &str = "color, background-color, border-color, outline-color, text-decoration-color, fill, stroke, --tw-gradient-from, --tw-gradient-via, --tw-gradient-to, opacity, box-shadow, transform, translate, scale, rotate, filter, -webkit-backdrop-filter, backdrop-filter, display, content-visibility, overlay, pointer-events";
const TRANSITION_COLORS: &str = "color, background-color, border-color, outline-color, text-decoration-color, fill, stroke, --tw-gradient-from, --tw-gradient-via, --tw-gradient-to";

/// `@property` rules without initial values.
fn properties(names: &[&str]) -> Node {
  at_root(names.iter().map(|it| property(it, None, None)).collect())
}

/// `filterProperties`
fn filter_properties() -> Node {
  at_root(vec![
    property("--tw-blur", None, None),
    property("--tw-brightness", None, None),
    property("--tw-contrast", None, None),
    property("--tw-grayscale", None, None),
    property("--tw-hue-rotate", None, None),
    property("--tw-invert", None, None),
    property("--tw-opacity", None, None),
    property("--tw-saturate", None, None),
    property("--tw-sepia", None, None),
    property("--tw-drop-shadow", None, None),
    property("--tw-drop-shadow-color", None, None),
    property("--tw-drop-shadow-alpha", Some("100%"), Some("<percentage>")),
    property("--tw-drop-shadow-size", None, None),
  ])
}

/// `backdropFilterProperties`
fn backdrop_filter_properties() -> Node {
  properties(&[
    "--tw-backdrop-blur",
    "--tw-backdrop-brightness",
    "--tw-backdrop-contrast",
    "--tw-backdrop-grayscale",
    "--tw-backdrop-hue-rotate",
    "--tw-backdrop-invert",
    "--tw-backdrop-opacity",
    "--tw-backdrop-saturate",
    "--tw-backdrop-sepia",
  ])
}

/// The declarations of a filter function, like `--tw-blur: blur(..)`, or of a backdrop filter function.
fn filter_nodes(backdrop: bool, custom: &str, value: String) -> Vec<Node> {
  match backdrop {
    true => vec![
      backdrop_filter_properties(),
      decl(custom, value),
      decl("-webkit-backdrop-filter", BACKDROP_FILTER),
      decl("backdrop-filter", BACKDROP_FILTER),
    ],
    false => vec![filter_properties(), decl(custom, value), decl("filter", FILTER)],
  }
}

/// A filter function: its name, its theme key and its backdrop's, the unit of its bare values, its default value, and
/// whether it can be negative.
type FilterFunction = (&'static str, [&'static str; 2], &'static str, Option<&'static str>, bool);

/// A filter function utility, like `brightness-*` or `backdrop-brightness-*`, whose bare values have `unit`.
fn filter_function(
  utilities: &mut Utilities,
  (name, keys, unit): (&'static str, &[&'static str], &'static str),
  backdrop: bool,
  default_value: Option<&str>,
  negative: bool,
) {
  let (root, custom) = match backdrop {
    true => (format!("backdrop-{name}"), format!("--tw-backdrop-{name}")),
    false => (name.to_owned(), format!("--tw-{name}")),
  };
  let mut desc = Functional::new(keys, move |value, _, _| {
    Some(filter_nodes(backdrop, &custom, format!("{name}({value})")))
  })
  .bare(move |bare, _| is_positive_integer(bare.value).then(|| format!("{}{unit}", bare.value)));
  if let Some(value) = default_value {
    desc = desc.default_value(DefaultValue::Value(value.to_owned()));
  }
  if negative {
    desc = desc.negative();
  }
  functional_utility(utilities, &root, desc);
}

/// The leading of a `text-*` modifier: `text-sm/6`.
fn leading(modifier: &Modifier, theme: &Theme) -> Result<Option<String>, ()> {
  let mut leading = match modifier {
    Modifier::Arbitrary(value) => Some(value.clone()),
    Modifier::Named(value) => theme.resolve(Some(value), &["--leading"]),
  }
  .filter(|it| !it.is_empty());
  if leading.is_none() && is_multiple_of_quarter(modifier.value()) {
    if theme.resolve(None, &["--spacing"]).is_none_or(|it| it.is_empty()) {
      return Err(());
    }
    leading = Some(format!("--spacing({})", modifier.value()));
  }
  if leading.is_none() && modifier.value() == "none" {
    leading = Some("1".to_owned());
  }
  Ok(leading)
}

/// `text-*`
fn text(candidate: &Candidate, design: &Design) -> Out {
  let theme = &design.theme;
  let modifier = candidate.modifier();
  let named = match candidate.value() {
    None => return Out::Skip,
    Some(UtilityValue::Arbitrary { data_type, value }) => {
      let types = [
        DataType::Color,
        DataType::Length,
        DataType::Percentage,
        DataType::AbsoluteSize,
        DataType::RelativeSize,
      ];
      return match type_of(data_type.as_deref(), value, &types).as_deref() {
        Some("size" | "length" | "percentage" | "absolute-size" | "relative-size") => {
          match modifier {
            None => Out::Nodes(vec![decl("font-size", value.as_str())]),
            Some(modifier) => match leading(modifier, theme) {
              Ok(Some(leading)) => {
                Out::Nodes(vec![decl("font-size", value.as_str()), decl("line-height", leading)])
              }
              _ => Out::Null,
            },
          }
        }
        _ => match as_color(value, modifier, theme) {
          Some(value) => Out::Nodes(vec![decl("color", value)]),
          None => Out::Skip,
        },
      };
    }
    Some(UtilityValue::Named { value, .. }) => value,
  };
  if let Some(color) =
    resolve_theme_color(candidate, theme, &["--text-color", "--color"]).filter(|it| !it.is_empty())
  {
    return Out::Nodes(vec![decl("color", color)]);
  }
  let Some((size, options)) =
    theme.resolve_with(named, &["--text"], &["--line-height", "--letter-spacing", "--font-weight"])
  else {
    return Out::Skip;
  };
  if let Some(modifier) = modifier {
    return match leading(modifier, theme) {
      Ok(Some(leading)) => Out::Nodes(vec![decl("font-size", size), decl("line-height", leading)]),
      _ => Out::Null,
    };
  }
  let option = |name: &str, property: &str, variable: &str| match options
    .iter()
    .find(|(key, _)| key == name)
    .map(|(_, value)| value)
    .filter(|it| !it.is_empty())
  {
    Some(value) => decl(property, format!("var({variable}, {value})")),
    None => empty_decl(property),
  };
  Out::Nodes(vec![
    decl("font-size", size),
    option("--line-height", "line-height", "--tw-leading"),
    option("--letter-spacing", "letter-spacing", "--tw-tracking"),
    option("--font-weight", "font-weight", "--tw-font-weight"),
  ])
}

/// `font-*`
fn font(candidate: &Candidate, design: &Design) -> Out {
  let theme = &design.theme;
  let weight = |value: &str| {
    vec![
      properties(&["--tw-font-weight"]),
      decl("--tw-font-weight", value),
      decl("font-weight", value),
    ]
  };
  if candidate.modifier().is_some() {
    return Out::Skip;
  }
  let named = match candidate.value() {
    None => return Out::Skip,
    Some(UtilityValue::Arbitrary { data_type, value }) => {
      let types = [DataType::Number, DataType::GenericName, DataType::FamilyName];
      return match type_of(data_type.as_deref(), value, &types).as_deref() {
        Some("generic-name" | "family-name") => {
          Out::Nodes(vec![decl("font-family", value.as_str())])
        }
        _ => Out::Nodes(weight(value)),
      };
    }
    Some(UtilityValue::Named { value, .. }) => value,
  };
  if let Some((families, options)) = theme.resolve_with(
    named,
    &["--font"],
    &["--font-feature-settings", "--font-variation-settings"],
  ) {
    let option = |name: &str| match options.iter().find(|(key, _)| key == name) {
      Some((_, value)) => decl(name.trim_start_matches("--"), value.as_str()),
      None => empty_decl(name.trim_start_matches("--")),
    };
    return Out::Nodes(vec![
      decl("font-family", families),
      option("--font-feature-settings"),
      option("--font-variation-settings"),
    ]);
  }
  match theme.resolve(Some(named), &["--font-weight"]).filter(|it| !it.is_empty()) {
    Some(value) => Out::Nodes(weight(&value)),
    None => Out::Skip,
  }
}

/// `drop-shadow-*`
fn drop_shadow(candidate: &Candidate, design: &Design) -> Out {
  let theme = &design.theme;
  let modifier = candidate.modifier();
  let alpha = alpha_of(candidate);
  let alpha = alpha.as_deref();
  let inject = |color: &str| format!("var(--tw-drop-shadow-color, {color})");
  let shadows = |value: &str, shadow: String| {
    let mut nodes = vec![filter_properties(), alpha_decl("--tw-drop-shadow-alpha", alpha)];
    nodes.extend(drop_shadow_properties("--tw-drop-shadow-size", value, alpha, &inject));
    nodes.push(decl("--tw-drop-shadow", shadow));
    nodes.push(decl("filter", FILTER));
    nodes
  };
  let colored = |value: String| {
    vec![
      filter_properties(),
      decl("--tw-drop-shadow-color", value),
      decl("--tw-drop-shadow", "var(--tw-drop-shadow-size)"),
    ]
  };
  let named = match candidate.value() {
    None => {
      let (Some(value), Some(resolved)) =
        (theme.get(&["--drop-shadow"]), theme.resolve(None, &["--drop-shadow"]))
      else {
        return Out::Skip;
      };
      if modifier.is_some() && alpha.is_none() {
        return Out::Skip;
      }
      return Out::Nodes(shadows(value, drop_shadows(&resolved)));
    }
    Some(UtilityValue::Arbitrary { data_type, value }) => {
      if type_of(data_type.as_deref(), value, &[DataType::Color]).as_deref() == Some("color") {
        return match as_color(value, modifier, theme) {
          Some(value) => Out::Nodes(colored(with_alpha(&value, "var(--tw-drop-shadow-alpha)"))),
          None => Out::Skip,
        };
      }
      if modifier.is_some() && alpha.is_none() {
        return Out::Skip;
      }
      return Out::Nodes(shadows(value, "var(--tw-drop-shadow-size)".to_owned()));
    }
    Some(UtilityValue::Named { value, .. }) => value,
  };
  let value = theme.get(&[&format!("--drop-shadow-{named}")]).filter(|it| !it.is_empty());
  let resolved = theme.resolve(Some(named), &["--drop-shadow"]).filter(|it| !it.is_empty());
  if let (Some(value), Some(resolved)) = (value, resolved) {
    if modifier.is_some() && alpha.is_none() {
      return Out::Skip;
    }
    return Out::Nodes(match alpha {
      Some(_) => shadows(value, "var(--tw-drop-shadow-size)".to_owned()),
      None => shadows(value, drop_shadows(&resolved)),
    });
  }
  match resolve_theme_color(candidate, theme, &["--drop-shadow-color", "--color"])
    .filter(|it| !it.is_empty())
  {
    Some(value) if value == "inherit" => Out::Nodes(colored("inherit".to_owned())),
    Some(value) => Out::Nodes(colored(with_alpha(&value, "var(--tw-drop-shadow-alpha)"))),
    None => Out::Skip,
  }
}

/// The width of `outline-*`.
fn outline_width(value: &str) -> Vec<Node> {
  vec![
    at_root(vec![property("--tw-outline-style", Some("solid"), None)]),
    decl("outline-style", "var(--tw-outline-style)"),
    decl("outline-width", value),
  ]
}

/// `outline-*`
fn outline(candidate: &Candidate, design: &Design) -> Out {
  let theme = &design.theme;
  let modifier = candidate.modifier();
  let named = match candidate.value() {
    None if modifier.is_some() => return Out::Skip,
    None => {
      return Out::Nodes(outline_width(theme.get(&["--default-outline-width"]).unwrap_or("1px")));
    }
    Some(UtilityValue::Arbitrary { data_type, value }) => {
      let types = [DataType::Color, DataType::Length, DataType::Number, DataType::Percentage];
      return match type_of(data_type.as_deref(), value, &types).as_deref() {
        Some("length" | "number" | "percentage") if modifier.is_some() => Out::Skip,
        Some("length" | "number" | "percentage") => Out::Nodes(outline_width(value)),
        _ => match as_color(value, modifier, theme) {
          Some(value) => Out::Nodes(vec![decl("outline-color", value)]),
          None => Out::Skip,
        },
      };
    }
    Some(UtilityValue::Named { value, .. }) => value,
  };
  if let Some(value) = resolve_theme_color(candidate, theme, &["--outline-color", "--color"])
    .filter(|it| !it.is_empty())
  {
    return Out::Nodes(vec![decl("outline-color", value)]);
  }
  if modifier.is_some() {
    return Out::Skip;
  }
  if let Some(value) = theme.resolve(Some(named), &["--outline-width"]).filter(|it| !it.is_empty())
  {
    return Out::Nodes(outline_width(&value));
  }
  match is_positive_integer(named) {
    true => Out::Nodes(outline_width(&format!("{named}px"))),
    false => Out::Skip,
  }
}

/// `fill-*`
fn fill(candidate: &Candidate, design: &Design) -> Out {
  let theme = &design.theme;
  let value = match candidate.value() {
    None => return Out::Skip,
    Some(UtilityValue::Arbitrary { value, .. }) => as_color(value, candidate.modifier(), theme),
    Some(UtilityValue::Named { .. }) => {
      resolve_theme_color(candidate, theme, &["--fill", "--color"]).filter(|it| !it.is_empty())
    }
  };
  value.map_or(Out::Skip, |value| Out::Nodes(vec![decl("fill", value)]))
}

/// `stroke-*`
fn stroke(candidate: &Candidate, design: &Design) -> Out {
  let theme = &design.theme;
  let modifier = candidate.modifier();
  let named = match candidate.value() {
    None => return Out::Skip,
    Some(UtilityValue::Arbitrary { data_type, value }) => {
      let types = [DataType::Color, DataType::Number, DataType::Length, DataType::Percentage];
      return match type_of(data_type.as_deref(), value, &types).as_deref() {
        Some("number" | "length" | "percentage") if modifier.is_some() => Out::Skip,
        Some("number" | "length" | "percentage") => {
          Out::Nodes(vec![decl("stroke-width", value.as_str())])
        }
        _ => match as_color(value, modifier, theme) {
          Some(value) => Out::Nodes(vec![decl("stroke", value)]),
          None => Out::Skip,
        },
      };
    }
    Some(UtilityValue::Named { value, .. }) => value,
  };
  if let Some(value) =
    resolve_theme_color(candidate, theme, &["--stroke", "--color"]).filter(|it| !it.is_empty())
  {
    return Out::Nodes(vec![decl("stroke", value)]);
  }
  if modifier.is_some() {
    return Out::Skip;
  }
  if let Some(value) = theme.resolve(Some(named), &["--stroke-width"]).filter(|it| !it.is_empty()) {
    return Out::Nodes(vec![decl("stroke-width", value)]);
  }
  match is_positive_integer(named) {
    true => Out::Nodes(vec![decl("stroke-width", named.as_str())]),
    false => Out::Skip,
  }
}

/// `decoration-*`
fn decoration(candidate: &Candidate, design: &Design) -> Out {
  let theme = &design.theme;
  let modifier = candidate.modifier();
  let named = match candidate.value() {
    None => return Out::Skip,
    Some(UtilityValue::Arbitrary { data_type, value }) => {
      let types = [DataType::Color, DataType::Length, DataType::Percentage];
      return match type_of(data_type.as_deref(), value, &types).as_deref() {
        Some("length" | "percentage") if modifier.is_some() => Out::Skip,
        Some("length" | "percentage") => {
          Out::Nodes(vec![decl("text-decoration-thickness", value.as_str())])
        }
        _ => match as_color(value, modifier, theme) {
          Some(value) => Out::Nodes(vec![decl("text-decoration-color", value)]),
          None => Out::Skip,
        },
      };
    }
    Some(UtilityValue::Named { value, .. }) => value,
  };
  if let Some(value) =
    theme.resolve(Some(named), &["--text-decoration-thickness"]).filter(|it| !it.is_empty())
  {
    return match modifier {
      Some(_) => Out::Skip,
      None => Out::Nodes(vec![decl("text-decoration-thickness", value)]),
    };
  }
  if is_positive_integer(named) {
    return match modifier {
      Some(_) => Out::Skip,
      None => Out::Nodes(vec![decl("text-decoration-thickness", format!("{named}px"))]),
    };
  }
  match resolve_theme_color(candidate, theme, &["--text-decoration-color", "--color"])
    .filter(|it| !it.is_empty())
  {
    Some(value) => Out::Nodes(vec![decl("text-decoration-color", value)]),
    None => Out::Skip,
  }
}

/// `duration-*`
fn duration(candidate: &Candidate, design: &Design) -> Out {
  if candidate.modifier().is_some() {
    return Out::Skip;
  }
  let value = match candidate.value() {
    None => return Out::Skip,
    Some(UtilityValue::Arbitrary { value, .. }) => Some(value.clone()),
    Some(UtilityValue::Named { value, fraction }) => design
      .theme
      .resolve(Some(fraction.as_deref().unwrap_or(value)), &["--transition-duration"])
      .or_else(|| is_positive_integer(value).then(|| format!("{value}ms"))),
  };
  let Some(value) = value else { return Out::Skip };
  Out::Nodes(vec![
    properties(&["--tw-duration"]),
    decl("--tw-duration", value.as_str()),
    decl("transition-duration", value),
  ])
}

/// `@container`
fn container(candidate: &Candidate, _: &Design) -> Out {
  let value = match candidate.value() {
    None => "inline-size",
    Some(UtilityValue::Arbitrary { value, .. }) => value,
    Some(UtilityValue::Named { value, .. }) if value == "normal" => "normal",
    Some(UtilityValue::Named { value, .. }) if value == "size" => "size",
    Some(UtilityValue::Named { .. }) => return Out::Skip,
  };
  match candidate.modifier() {
    Some(modifier) => {
      Out::Nodes(vec![decl("container-type", value), decl("container-name", modifier.value())])
    }
    None => Out::Nodes(vec![decl("container-type", value)]),
  }
}

fn statics(utilities: &mut Utilities, prefix: &str, property: &str, values: &[(&str, &str)]) {
  for (name, value) in values {
    static_decls(utilities, &format!("{prefix}{name}"), &[(property, value)]);
  }
}

fn functional(utilities: &mut Utilities, root: &str, desc: Functional) {
  functional_utility(utilities, root, desc);
}

pub(super) fn register(utilities: &mut Utilities, theme: &Theme) {
  super::masks::register(utilities);
  for value in ["slice", "clone"] {
    static_decls(
      utilities,
      &format!("box-decoration-{value}"),
      &[("-webkit-box-decoration-break", value), ("box-decoration-break", value)],
    );
  }
  statics(
    utilities,
    "bg-clip-",
    "background-clip",
    &[
      ("text", "text"),
      ("border", "border-box"),
      ("padding", "padding-box"),
      ("content", "content-box"),
    ],
  );
  statics(
    utilities,
    "bg-origin-",
    "background-origin",
    &[("border", "border-box"), ("padding", "padding-box"), ("content", "content-box")],
  );
  for value in [
    "normal",
    "multiply",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "color-dodge",
    "color-burn",
    "hard-light",
    "soft-light",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
  ] {
    static_decls(utilities, &format!("bg-blend-{value}"), &[("background-blend-mode", value)]);
    static_decls(utilities, &format!("mix-blend-{value}"), &[("mix-blend-mode", value)]);
  }
  static_decls(utilities, "mix-blend-plus-darker", &[("mix-blend-mode", "plus-darker")]);
  static_decls(utilities, "mix-blend-plus-lighter", &[("mix-blend-mode", "plus-lighter")]);
  static_decls(utilities, "fill-none", &[("fill", "none")]);
  utilities.add_functional("fill", fill, &[]);
  static_decls(utilities, "stroke-none", &[("stroke", "none")]);
  utilities.add_functional("stroke", stroke, &[]);
  statics(
    utilities,
    "object-",
    "object-fit",
    &[
      ("contain", "contain"),
      ("cover", "cover"),
      ("fill", "fill"),
      ("none", "none"),
      ("scale-down", "scale-down"),
    ],
  );
  let object_positions = [
    ("top", "top"),
    ("top-left", "left top"),
    ("top-right", "right top"),
    ("bottom", "bottom"),
    ("bottom-left", "left bottom"),
    ("bottom-right", "right bottom"),
    ("left", "left"),
    ("right", "right"),
    ("center", "center"),
  ];
  let object = Functional::new(&["--object-position"], |value, _, _| {
    Some(vec![decl("object-position", value)])
  })
  .static_values(
    object_positions
      .iter()
      .map(|(name, value)| ((*name).to_owned(), vec![decl("object-position", *value)]))
      .collect(),
  );
  functional(utilities, "object", object);
  for (name, property) in [
    ("p", "padding"),
    ("px", "padding-inline"),
    ("py", "padding-block"),
    ("ps", "padding-inline-start"),
    ("pe", "padding-inline-end"),
    ("pbs", "padding-block-start"),
    ("pbe", "padding-block-end"),
    ("pt", "padding-top"),
    ("pr", "padding-right"),
    ("pb", "padding-bottom"),
    ("pl", "padding-left"),
  ] {
    spacing_utility(
      utilities,
      name,
      &["--padding", "--spacing"],
      move |value, _| Some(vec![decl(property, value)]),
      false,
      false,
      Vec::new(),
    );
  }
  statics(
    utilities,
    "text-",
    "text-align",
    &[
      ("left", "left"),
      ("center", "center"),
      ("right", "right"),
      ("justify", "justify"),
      ("start", "start"),
      ("end", "end"),
    ],
  );
  spacing_utility(
    utilities,
    "indent",
    &["--text-indent", "--spacing"],
    |value, _| Some(vec![decl("text-indent", value)]),
    true,
    false,
    Vec::new(),
  );
  statics(
    utilities,
    "align-",
    "vertical-align",
    &[
      ("baseline", "baseline"),
      ("top", "top"),
      ("middle", "middle"),
      ("bottom", "bottom"),
      ("text-top", "text-top"),
      ("text-bottom", "text-bottom"),
      ("sub", "sub"),
      ("super", "super"),
    ],
  );
  functional(
    utilities,
    "align",
    Functional::new(&[], |value, _, _| Some(vec![decl("vertical-align", value)])),
  );
  utilities.add_functional("font", font, &[]);
  functional(
    utilities,
    "font-features",
    Functional::new(&[], |value, _, _| Some(vec![decl("font-feature-settings", value)])),
  );
  statics(
    utilities,
    "",
    "text-transform",
    &[
      ("uppercase", "uppercase"),
      ("lowercase", "lowercase"),
      ("capitalize", "capitalize"),
      ("normal-case", "none"),
    ],
  );
  static_decls(utilities, "italic", &[("font-style", "italic")]);
  static_decls(utilities, "not-italic", &[("font-style", "normal")]);
  statics(
    utilities,
    "",
    "text-decoration-line",
    &[
      ("underline", "underline"),
      ("overline", "overline"),
      ("line-through", "line-through"),
      ("no-underline", "none"),
    ],
  );
  for value in [
    "normal",
    "ultra-condensed",
    "extra-condensed",
    "condensed",
    "semi-condensed",
    "semi-expanded",
    "expanded",
    "extra-expanded",
    "ultra-expanded",
  ] {
    static_decls(utilities, &format!("font-stretch-{value}"), &[("font-stretch", value)]);
  }
  let stretch =
    Functional::new(&[], |value, _, _| Some(vec![decl("font-stretch", value)])).bare(|bare, _| {
      let percent = bare.value.strip_suffix('%')?;
      let number = js_to_number(percent);
      let is_integer = number.is_finite() && number.fract() == 0.0 && number >= 0.0;
      (is_integer && (50.0..=200.0).contains(&number)).then(|| bare.value.to_owned())
    });
  functional(utilities, "font-stretch", stretch);
  color_utility(utilities, "placeholder", &["--placeholder-color", "--color"], |value, _| {
    Some(vec![Node::Rule(style_rule(
      "&::placeholder",
      vec![decl("--tw-sort", "placeholder-color"), decl("color", value)],
    ))])
  });
  statics(
    utilities,
    "decoration-",
    "text-decoration-style",
    &[
      ("solid", "solid"),
      ("double", "double"),
      ("dotted", "dotted"),
      ("dashed", "dashed"),
      ("wavy", "wavy"),
    ],
  );
  static_decls(utilities, "decoration-auto", &[("text-decoration-thickness", "auto")]);
  static_decls(utilities, "decoration-from-font", &[("text-decoration-thickness", "from-font")]);
  utilities.add_functional("decoration", decoration, &[]);
  let animate = Functional::new(&["--animate"], |value, _, _| Some(vec![decl("animation", value)]))
    .static_values(vec![("none".to_owned(), vec![decl("animation", "none")])]);
  functional(utilities, "animate", animate);
  utilities.add_functional(
    "filter",
    |candidate, _| {
      if candidate.modifier().is_some() {
        return Out::Skip;
      }
      match candidate.value() {
        None => Out::Nodes(vec![filter_properties(), decl("filter", FILTER)]),
        Some(UtilityValue::Arbitrary { value, .. }) => {
          Out::Nodes(vec![decl("filter", value.as_str())])
        }
        Some(UtilityValue::Named { value, .. }) if value == "none" => {
          Out::Nodes(vec![decl("filter", "none")])
        }
        Some(UtilityValue::Named { .. }) => Out::Skip,
      }
    },
    &[],
  );
  utilities.add_functional(
    "backdrop-filter",
    |candidate, _| {
      if candidate.modifier().is_some() {
        return Out::Skip;
      }
      let both =
        |value: &str| vec![decl("-webkit-backdrop-filter", value), decl("backdrop-filter", value)];
      match candidate.value() {
        None => {
          let mut nodes = vec![backdrop_filter_properties()];
          nodes.extend(both(BACKDROP_FILTER));
          Out::Nodes(nodes)
        }
        Some(UtilityValue::Arbitrary { value, .. }) => Out::Nodes(both(value)),
        Some(UtilityValue::Named { value, .. }) if value == "none" => Out::Nodes(both("none")),
        Some(UtilityValue::Named { .. }) => Out::Skip,
      }
    },
    &[],
  );
  let blur = Functional::new(&["--blur"], |value, _, _| {
    Some(filter_nodes(false, "--tw-blur", format!("blur({value})")))
  })
  .static_values(vec![("none".to_owned(), filter_nodes(false, "--tw-blur", " ".to_owned()))]);
  functional(utilities, "blur", blur);
  let backdrop_blur = Functional::new(&["--backdrop-blur", "--blur"], |value, _, _| {
    Some(filter_nodes(true, "--tw-backdrop-blur", format!("blur({value})")))
  })
  .static_values(vec![(
    "none".to_owned(),
    filter_nodes(true, "--tw-backdrop-blur", " ".to_owned()),
  )]);
  functional(utilities, "backdrop-blur", backdrop_blur);
  let functions: [FilterFunction; 7] = [
    ("brightness", ["--brightness", "--backdrop-brightness"], "%", None, false),
    ("contrast", ["--contrast", "--backdrop-contrast"], "%", None, false),
    ("grayscale", ["--grayscale", "--backdrop-grayscale"], "%", Some("100%"), false),
    ("hue-rotate", ["--hue-rotate", "--backdrop-hue-rotate"], "deg", None, true),
    ("invert", ["--invert", "--backdrop-invert"], "%", Some("100%"), false),
    ("saturate", ["--saturate", "--backdrop-saturate"], "%", None, false),
    ("sepia", ["--sepia", "--backdrop-sepia"], "%", Some("100%"), false),
  ];
  for (name, [key, backdrop_key], unit, default_value, negative) in functions {
    filter_function(utilities, (name, &[key], unit), false, default_value, negative);
    filter_function(utilities, (name, &[backdrop_key, key], unit), true, default_value, negative);
  }
  let mut drop_shadow_none = vec![filter_properties()];
  drop_shadow_none.extend(decls(&[("--tw-drop-shadow", " "), ("filter", FILTER)]));
  static_utility(utilities, "drop-shadow-none", drop_shadow_none);
  utilities.add_functional("drop-shadow", drop_shadow, &[]);
  let backdrop_opacity = Functional::new(&["--backdrop-opacity", "--opacity"], |value, _, _| {
    Some(filter_nodes(true, "--tw-backdrop-opacity", format!("opacity({value})")))
  })
  .bare(|bare, _| is_multiple_of_quarter(bare.value).then(|| format!("{}%", bare.value)));
  functional(utilities, "backdrop-opacity", backdrop_opacity);
  let timing = format!(
    "var(--tw-ease, {})",
    theme
      .resolve(None, &["--default-transition-timing-function"])
      .unwrap_or_else(|| "ease".to_owned())
  );
  let duration_value = format!(
    "var(--tw-duration, {})",
    theme.resolve(None, &["--default-transition-duration"]).unwrap_or_else(|| "0s".to_owned())
  );
  let transition_nodes = {
    let (timing, duration_value) = (timing.clone(), duration_value.clone());
    move |property: &str| {
      vec![
        decl("transition-property", property),
        decl("transition-timing-function", timing.as_str()),
        decl("transition-duration", duration_value.as_str()),
      ]
    }
  };
  let static_values = vec![
    ("none".to_owned(), vec![decl("transition-property", "none")]),
    ("all".to_owned(), transition_nodes("all")),
    ("colors".to_owned(), transition_nodes(TRANSITION_COLORS)),
    ("opacity".to_owned(), transition_nodes("opacity")),
    ("shadow".to_owned(), transition_nodes("box-shadow")),
    ("transform".to_owned(), transition_nodes("transform, translate, scale, rotate")),
  ];
  let transition =
    Functional::new(&["--transition-property"], move |value, _, _| Some(transition_nodes(value)))
      .default_value(DefaultValue::Value(TRANSITION.to_owned()))
      .static_values(static_values);
  functional(utilities, "transition", transition);
  static_decls(utilities, "transition-discrete", &[("transition-behavior", "allow-discrete")]);
  static_decls(utilities, "transition-normal", &[("transition-behavior", "normal")]);
  let delay = Functional::new(&["--transition-delay"], |value, _, _| {
    Some(vec![decl("transition-delay", value)])
  })
  .bare(|bare, _| is_positive_integer(bare.value).then(|| format!("{}ms", bare.value)));
  functional(utilities, "delay", delay);
  static_utility(
    utilities,
    "duration-initial",
    vec![properties(&["--tw-duration"]), decl("--tw-duration", "initial")],
  );
  utilities.add_functional("duration", duration, &[]);
  let ease_property = || properties(&["--tw-ease"]);
  let ease = Functional::new(&["--ease"], move |value, _, _| {
    Some(vec![ease_property(), decl("--tw-ease", value), decl("transition-timing-function", value)])
  })
  .static_values(vec![
    ("initial".to_owned(), vec![ease_property(), decl("--tw-ease", "initial")]),
    (
      "linear".to_owned(),
      vec![
        ease_property(),
        decl("--tw-ease", "linear"),
        decl("transition-timing-function", "linear"),
      ],
    ),
  ]);
  functional(utilities, "ease", ease);
  statics(
    utilities,
    "will-change-",
    "will-change",
    &[
      ("auto", "auto"),
      ("scroll", "scroll-position"),
      ("contents", "contents"),
      ("transform", "transform"),
    ],
  );
  functional(
    utilities,
    "will-change",
    Functional::new(&[], |value, _, _| Some(vec![decl("will-change", value)])),
  );
  static_decls(utilities, "content-none", &[("--tw-content", "none"), ("content", "none")]);
  let content = Functional::new(&["--content"], |value, _, _| {
    Some(vec![
      at_root(vec![property("--tw-content", Some("\"\""), None)]),
      decl("--tw-content", value),
      decl("content", "var(--tw-content)"),
    ])
  });
  functional(utilities, "content", content);
  let contain_properties = || {
    properties(&[
      "--tw-contain-size",
      "--tw-contain-layout",
      "--tw-contain-paint",
      "--tw-contain-style",
    ])
  };
  statics(
    utilities,
    "contain-",
    "contain",
    &[("none", "none"), ("content", "content"), ("strict", "strict")],
  );
  for (name, property, value) in [
    ("size", "--tw-contain-size", "size"),
    ("inline-size", "--tw-contain-size", "inline-size"),
    ("layout", "--tw-contain-layout", "layout"),
    ("paint", "--tw-contain-paint", "paint"),
    ("style", "--tw-contain-style", "style"),
  ] {
    static_utility(
      utilities,
      &format!("contain-{name}"),
      vec![contain_properties(), decl(property, value), decl("contain", CONTAIN)],
    );
  }
  functional(
    utilities,
    "contain",
    Functional::new(&[], |value, _, _| Some(vec![decl("contain", value)])),
  );
  static_decls(utilities, "forced-color-adjust-none", &[("forced-color-adjust", "none")]);
  static_decls(utilities, "forced-color-adjust-auto", &[("forced-color-adjust", "auto")]);
  let leading_nodes = |value: &str| {
    vec![properties(&["--tw-leading"]), decl("--tw-leading", value), decl("line-height", value)]
  };
  spacing_utility(
    utilities,
    "leading",
    &["--leading", "--spacing"],
    move |value, _| Some(leading_nodes(value)),
    false,
    false,
    vec![("none".to_owned(), leading_nodes("1"))],
  );
  let tracking = Functional::new(&["--tracking"], |value, _, _| {
    Some(vec![
      properties(&["--tw-tracking"]),
      decl("--tw-tracking", value),
      decl("letter-spacing", value),
    ])
  })
  .negative();
  functional(utilities, "tracking", tracking);
  static_decls(
    utilities,
    "antialiased",
    &[("-webkit-font-smoothing", "antialiased"), ("-moz-osx-font-smoothing", "grayscale")],
  );
  static_decls(
    utilities,
    "subpixel-antialiased",
    &[("-webkit-font-smoothing", "auto"), ("-moz-osx-font-smoothing", "auto")],
  );
  let numeric_properties = || {
    properties(&[
      "--tw-ordinal",
      "--tw-slashed-zero",
      "--tw-numeric-figure",
      "--tw-numeric-spacing",
      "--tw-numeric-fraction",
    ])
  };
  static_decls(utilities, "normal-nums", &[("font-variant-numeric", "normal")]);
  for (name, property) in [
    ("ordinal", "--tw-ordinal"),
    ("slashed-zero", "--tw-slashed-zero"),
    ("lining-nums", "--tw-numeric-figure"),
    ("oldstyle-nums", "--tw-numeric-figure"),
    ("proportional-nums", "--tw-numeric-spacing"),
    ("tabular-nums", "--tw-numeric-spacing"),
    ("diagonal-fractions", "--tw-numeric-fraction"),
    ("stacked-fractions", "--tw-numeric-fraction"),
  ] {
    static_utility(
      utilities,
      name,
      vec![
        numeric_properties(),
        decl(property, name),
        decl("font-variant-numeric", FONT_VARIANT_NUMERIC),
      ],
    );
  }
  let mut outline_hidden = decls(&[("--tw-outline-style", "none"), ("outline-style", "none")]);
  outline_hidden.push(Node::Rule(at_rule(
    "@media",
    "(forced-colors: active)",
    decls(&[("outline", "2px solid transparent"), ("outline-offset", "2px")]),
  )));
  static_utility(utilities, "outline-hidden", outline_hidden);
  for value in ["none", "solid", "dashed", "dotted", "double"] {
    static_decls(
      utilities,
      &format!("outline-{value}"),
      &[("--tw-outline-style", value), ("outline-style", value)],
    );
  }
  utilities.add_functional("outline", outline, &[]);
  let outline_offset =
    Functional::new(&["--outline-offset"], |value, _, _| Some(vec![decl("outline-offset", value)]))
      .negative()
      .bare(|bare, _| is_positive_integer(bare.value).then(|| format!("{}px", bare.value)));
  functional(utilities, "outline-offset", outline_offset);
  let opacity = Functional::new(&["--opacity"], |value, _, _| Some(vec![decl("opacity", value)]))
    .bare(|bare, _| is_multiple_of_quarter(bare.value).then(|| format!("{}%", bare.value)));
  functional(utilities, "opacity", opacity);
  let underline_offset = Functional::new(&["--text-underline-offset"], |value, _, _| {
    Some(vec![decl("text-underline-offset", value)])
  })
  .negative()
  .bare(|bare, _| is_positive_integer(bare.value).then(|| format!("{}px", bare.value)))
  .static_values(vec![("auto".to_owned(), vec![decl("text-underline-offset", "auto")])]);
  functional(utilities, "underline-offset", underline_offset);
  utilities.add_functional("text", text, &[]);
  super::shadows::register(utilities, theme);
  utilities.add_functional("@container", container, &[]);
}

#[cfg(test)]
mod tests {
  use crate::tailwind::design::Design;
  use crate::tailwind::theme::{Theme, options};

  fn design() -> Design {
    let mut theme = Theme::default();
    theme.add("--spacing", "0.25rem", options::NONE).unwrap();
    theme.add("--color-red-500", "red", options::NONE).unwrap();
    theme.add("--text-sm", "0.875rem", options::NONE).unwrap();
    theme.add("--text-sm--line-height", "1.25", options::NONE).unwrap();
    theme.add("--leading-tight", "1.25", options::NONE).unwrap();
    theme.add("--shadow-sm", "0 1px 2px #000", options::NONE).unwrap();
    theme.add("--blur", "8px", options::NONE).unwrap();
    Design::new(theme)
  }

  fn compiles(class: &str) -> bool {
    design().key(class).is_some()
  }

  #[test]
  fn compiles_the_utilities_of_part_two() {
    for class in [
      "mask-none",
      "mask-[url(a.png)]",
      "mask-x-from-50%",
      "mask-linear-45",
      "-mask-linear-45",
      "p-4",
      "px-px",
      "text-sm/6",
      "text-sm/tight",
      "text-red-500",
      "text-[12px]",
      "font-[500]",
      "font-stretch-75%",
      "blur",
      "brightness-50",
      "-hue-rotate-15",
      "drop-shadow-[0_1px_red]",
      "transition",
      "duration-150",
      "ease-linear",
      "outline-2",
      "shadow-sm",
      "shadow-sm/50",
      "shadow-red-500",
      "inset-shadow-[0_1px_red]",
      "ring",
      "ring-2",
      "ring-offset-2",
      "@container/main",
      "placeholder-red-500",
    ] {
      assert!(compiles(class), "{class}");
    }
    for class in [
      "mask-x-from-49.5%",
      "font-stretch-300%",
      "text-sm/foo",
      "shadow-sm/foo",
      "outline-foo",
      "@container-foo",
    ] {
      assert!(!compiles(class), "{class}");
    }
  }
}
