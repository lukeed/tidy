//! The first part of `createUtilities`: from `sr-only` to the gradient stops.

use super::helpers::{
  BareValue, DefaultValue, Functional, color_utility, decls, functional_utility, spacing_utility,
  static_decls, static_utility,
};
use super::{Out, Utilities, as_color, resolve_theme_color};
use crate::tailwind::ast::{Node, at_root, at_rule, decl, property, rule, style_rule};
use crate::tailwind::candidate::{Candidate, Modifier, UtilityValue};
use crate::tailwind::design::Design;
use crate::tailwind::infer::{
  DataType, infer_data_type, is_length, is_multiple_of_quarter, is_positive_integer,
  is_strict_positive_integer, js_to_number,
};
use crate::tailwind::theme::Theme;
use crate::tailwind::value::segment;
use crate::tailwind::variants::js_cmp;
use std::cmp::Ordering;

type Nodes = Option<Vec<Node>>;

/// Static values from `(value, nodes)` pairs.
fn named(values: Vec<(&str, Vec<Node>)>) -> Vec<(String, Vec<Node>)> {
  values.into_iter().map(|(name, nodes)| (name.to_owned(), nodes)).collect()
}

/// A bare value that is a positive integer, as it is.
fn positive_integer(bare: &BareValue, _: &Design) -> Option<String> {
  is_positive_integer(bare.value).then(|| bare.value.to_owned())
}

/// A handler that sets one property to the value.
fn one(property: &'static str) -> impl Fn(&str, Option<&str>, &Design) -> Nodes + Send + Sync {
  move |value, _, _| Some(vec![decl(property, value)])
}

/// A JavaScript value that is truthy: present and not empty.
fn truthy(value: Option<String>) -> Option<String> {
  value.filter(|it| !it.is_empty())
}

/// The name of a data type, as a type hint writes it.
fn type_name(data_type: DataType) -> &'static str {
  match data_type {
    DataType::Color => "color",
    DataType::Length => "length",
    DataType::Percentage => "percentage",
    DataType::Ratio => "ratio",
    DataType::Number => "number",
    DataType::Integer => "integer",
    DataType::Url => "url",
    DataType::Position => "position",
    DataType::BgSize => "bg-size",
    DataType::LineWidth => "line-width",
    DataType::Image => "image",
    DataType::FamilyName => "family-name",
    DataType::GenericName => "generic-name",
    DataType::AbsoluteSize => "absolute-size",
    DataType::RelativeSize => "relative-size",
    DataType::Angle => "angle",
    DataType::Vector => "vector",
  }
}

/// The type hint of an arbitrary value, or the first of `types` that it is.
fn type_of(data_type: Option<&str>, value: &str, types: &[DataType]) -> Option<String> {
  match data_type {
    Some(hint) => Some(hint.to_owned()),
    None => infer_data_type(value, types).map(|it| type_name(it).to_owned()),
  }
}

/// JavaScript's `parseFloat`.
fn parse_float(text: &str) -> f64 {
  let text = text.trim_start_matches(crate::tailwind::value::is_js_space);
  let bytes = text.as_bytes();
  let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
  if text[end..].starts_with("Infinity") {
    return match bytes[0] {
      b'-' => f64::NEG_INFINITY,
      _ => f64::INFINITY,
    };
  }
  let digits = |from: usize| bytes[from..].iter().take_while(|it| it.is_ascii_digit()).count();
  let whole = digits(end);
  end += whole;
  let mut fraction = 0;
  if bytes.get(end) == Some(&b'.') {
    fraction = digits(end + 1);
    if whole > 0 || fraction > 0 {
      end += 1 + fraction;
    }
  }
  if whole == 0 && fraction == 0 {
    return f64::NAN;
  }
  if matches!(bytes.get(end), Some(b'e' | b'E')) {
    let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
    let exponent = digits(end + 1 + sign);
    if exponent > 0 {
      end += 1 + sign + exponent;
    }
  }
  text[..end].parse().unwrap_or(f64::NAN)
}

/// `compareBreakpoints(a, z, 'asc')`
fn compare_breakpoints(a: &str, z: &str) -> Ordering {
  if a == z {
    return Ordering::Equal;
  }
  let bucket = |value: &str| match value.find('(') {
    Some(at) => value[..at].to_owned(),
    None => value.chars().filter(|it| !it.is_ascii_digit() && *it != '.').collect(),
  };
  let (a_bucket, z_bucket) = (bucket(a), bucket(z));
  if a_bucket != z_bucket {
    return js_cmp(&a_bucket, &z_bucket);
  }
  let order = parse_float(a) - parse_float(z);
  match order.partial_cmp(&0.0) {
    Some(Ordering::Equal) => Ordering::Equal,
    Some(order) => order,
    None => match js_cmp(a, z) {
      Ordering::Less => Ordering::Less,
      _ => Ordering::Greater,
    },
  }
}

/// `dimensions.get(value)`: a number and its unit.
fn dimension(value: &str) -> Option<(f64, Option<&str>)> {
  let bytes = value.as_bytes();
  let mut end = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
  let digits = |from: usize| bytes[from..].iter().take_while(|it| it.is_ascii_digit()).count();
  let whole = digits(end);
  end += whole;
  if bytes.get(end) == Some(&b'.') && digits(end + 1) > 0 {
    end += 1 + digits(end + 1);
  } else if whole == 0 {
    return None;
  }
  let unit = &value[end..];
  let is_unit = unit.is_empty() || unit == "%" || unit.bytes().all(|it| it.is_ascii_alphabetic());
  if !is_unit {
    return None;
  }
  let number = js_to_number(&value[..end]);
  if number.is_nan() {
    return None;
  }
  Some((number, (!unit.is_empty()).then_some(unit)))
}

/// True if a `space-*` value is zero.
fn is_zero_space(value: &str) -> bool {
  if value == "--spacing(0)" || value == "--spacing(-0)" {
    return true;
  }
  dimension(value)
    .is_some_and(|(number, unit)| number == 0.0 && (unit.is_none() || is_length(value)))
}

pub(super) fn register(utilities: &mut Utilities, theme: &Theme) {
  static_decls(
    utilities,
    "sr-only",
    &[
      ("position", "absolute"),
      ("width", "1px"),
      ("height", "1px"),
      ("padding", "0"),
      ("margin", "-1px"),
      ("overflow", "hidden"),
      ("clip-path", "inset(50%)"),
      ("white-space", "nowrap"),
      ("border-width", "0"),
    ],
  );
  static_decls(
    utilities,
    "not-sr-only",
    &[
      ("position", "static"),
      ("width", "auto"),
      ("height", "auto"),
      ("padding", "0"),
      ("margin", "0"),
      ("overflow", "visible"),
      ("clip-path", "none"),
      ("white-space", "normal"),
    ],
  );

  static_decls(utilities, "pointer-events-none", &[("pointer-events", "none")]);
  static_decls(utilities, "pointer-events-auto", &[("pointer-events", "auto")]);

  static_decls(utilities, "visible", &[("visibility", "visible")]);
  static_decls(utilities, "invisible", &[("visibility", "hidden")]);
  static_decls(utilities, "collapse", &[("visibility", "collapse")]);

  for value in ["static", "fixed", "absolute", "relative", "sticky"] {
    static_decls(utilities, value, &[("position", value)]);
  }

  for (name, prop) in [
    ("inset", "inset"),
    ("inset-x", "inset-inline"),
    ("inset-y", "inset-block"),
    ("inset-s", "inset-inline-start"),
    ("inset-e", "inset-inline-end"),
    ("inset-bs", "inset-block-start"),
    ("inset-be", "inset-block-end"),
    ("top", "top"),
    ("right", "right"),
    ("bottom", "bottom"),
    ("left", "left"),
  ] {
    static_decls(utilities, &format!("{name}-auto"), &[(prop, "auto")]);
    static_decls(utilities, &format!("{name}-full"), &[(prop, "100%")]);
    static_decls(utilities, &format!("-{name}-full"), &[(prop, "-100%")]);
    spacing_utility(
      utilities,
      name,
      &["--inset", "--spacing"],
      move |value, _| Some(vec![decl(prop, value)]),
      true,
      true,
      Vec::new(),
    );
  }

  static_decls(utilities, "isolate", &[("isolation", "isolate")]);
  static_decls(utilities, "isolation-auto", &[("isolation", "auto")]);

  functional_utility(
    utilities,
    "z",
    Functional::new(&["--z-index"], one("z-index"))
      .negative()
      .bare(positive_integer)
      .static_values(named(vec![("auto", vec![decl("z-index", "auto")])])),
  );

  functional_utility(
    utilities,
    "order",
    Functional::new(&["--order"], one("order")).negative().bare(positive_integer).static_values(
      named(vec![("first", vec![decl("order", "-9999")]), ("last", vec![decl("order", "9999")])]),
    ),
  );

  for (root, keys, prop, negative) in
    [("col", "--grid-column", "grid-column", true), ("row", "--grid-row", "grid-row", true)]
  {
    let span = format!("{root}-span");
    let start = format!("{root}-start");
    let end = format!("{root}-end");
    let desc = Functional::new(&[keys], one(prop))
      .bare(positive_integer)
      .static_values(named(vec![("auto", vec![decl(prop, "auto")])]));
    functional_utility(utilities, root, if negative { desc.negative() } else { desc });
    functional_utility(
      utilities,
      &span,
      Functional::new(&[], move |value, _, _| {
        Some(vec![decl(prop, format!("span {value} / span {value}"))])
      })
      .bare(positive_integer)
      .static_values(named(vec![("full", vec![decl(prop, "1 / -1")])])),
    );
    let (start_keys, start_prop, end_keys, end_prop): (&'static str, _, &'static str, _) =
      match root {
        "col" => {
          ("--grid-column-start", "grid-column-start", "--grid-column-end", "grid-column-end")
        }
        _ => ("--grid-row-start", "grid-row-start", "--grid-row-end", "grid-row-end"),
      };
    functional_utility(
      utilities,
      &start,
      Functional::new(&[start_keys], one(start_prop))
        .negative()
        .bare(positive_integer)
        .static_values(named(vec![("auto", vec![decl(start_prop, "auto")])])),
    );
    functional_utility(
      utilities,
      &end,
      Functional::new(&[end_keys], one(end_prop))
        .negative()
        .bare(positive_integer)
        .static_values(named(vec![("auto", vec![decl(end_prop, "auto")])])),
    );
  }

  for (name, value) in [
    ("float-start", "inline-start"),
    ("float-end", "inline-end"),
    ("float-right", "right"),
    ("float-left", "left"),
    ("float-none", "none"),
  ] {
    static_decls(utilities, name, &[("float", value)]);
  }

  for (name, value) in [
    ("clear-start", "inline-start"),
    ("clear-end", "inline-end"),
    ("clear-right", "right"),
    ("clear-left", "left"),
    ("clear-both", "both"),
    ("clear-none", "none"),
  ] {
    static_decls(utilities, name, &[("clear", value)]);
  }

  for (namespace, prop) in [
    ("m", "margin"),
    ("mx", "margin-inline"),
    ("my", "margin-block"),
    ("ms", "margin-inline-start"),
    ("me", "margin-inline-end"),
    ("mbs", "margin-block-start"),
    ("mbe", "margin-block-end"),
    ("mt", "margin-top"),
    ("mr", "margin-right"),
    ("mb", "margin-bottom"),
    ("ml", "margin-left"),
  ] {
    static_decls(utilities, &format!("{namespace}-auto"), &[(prop, "auto")]);
    spacing_utility(
      utilities,
      namespace,
      &["--margin", "--spacing"],
      move |value, _| Some(vec![decl(prop, value)]),
      true,
      false,
      Vec::new(),
    );
  }

  static_decls(utilities, "box-border", &[("box-sizing", "border-box")]);
  static_decls(utilities, "box-content", &[("box-sizing", "content-box")]);

  functional_utility(
    utilities,
    "line-clamp",
    Functional::new(&["--line-clamp"], |value, _, _| {
      Some(vec![
        decl("overflow", "hidden"),
        decl("display", "-webkit-box"),
        decl("-webkit-box-orient", "vertical"),
        decl("-webkit-line-clamp", value),
      ])
    })
    .bare(positive_integer)
    .static_values(named(vec![(
      "none",
      decls(&[
        ("overflow", "visible"),
        ("display", "block"),
        ("-webkit-box-orient", "horizontal"),
        ("-webkit-line-clamp", "unset"),
      ]),
    )])),
  );

  for (name, value) in [
    ("block", "block"),
    ("inline-block", "inline-block"),
    ("inline", "inline"),
    ("hidden", "none"),
    ("inline-flex", "inline-flex"),
    ("table", "table"),
    ("inline-table", "inline-table"),
    ("table-caption", "table-caption"),
    ("table-cell", "table-cell"),
    ("table-column", "table-column"),
    ("table-column-group", "table-column-group"),
    ("table-footer-group", "table-footer-group"),
    ("table-header-group", "table-header-group"),
    ("table-row-group", "table-row-group"),
    ("table-row", "table-row"),
    ("flow-root", "flow-root"),
    ("flex", "flex"),
    ("grid", "grid"),
    ("inline-grid", "inline-grid"),
    ("contents", "contents"),
    ("list-item", "list-item"),
  ] {
    static_decls(utilities, name, &[("display", value)]);
  }

  static_decls(utilities, "field-sizing-content", &[("field-sizing", "content")]);
  static_decls(utilities, "field-sizing-fixed", &[("field-sizing", "fixed")]);

  functional_utility(
    utilities,
    "aspect",
    Functional::new(&["--aspect"], one("aspect-ratio"))
      .bare(|bare, _| {
        let fraction = bare.fraction?;
        let parts = segment(fraction, b'/');
        let (lhs, rhs) = (parts[0], parts.get(1).copied().unwrap_or_default());
        (is_multiple_of_quarter(lhs) && is_multiple_of_quarter(rhs)).then(|| fraction.to_owned())
      })
      .static_values(named(vec![
        ("auto", vec![decl("aspect-ratio", "auto")]),
        ("square", vec![decl("aspect-ratio", "1 / 1")]),
      ])),
  );

  for (key, value) in [
    ("full", "100%"),
    ("svw", "100svw"),
    ("lvw", "100lvw"),
    ("dvw", "100dvw"),
    ("svh", "100svh"),
    ("lvh", "100lvh"),
    ("dvh", "100dvh"),
    ("min", "min-content"),
    ("max", "max-content"),
    ("fit", "fit-content"),
  ] {
    static_decls(
      utilities,
      &format!("size-{key}"),
      &[("--tw-sort", "size"), ("width", value), ("height", value)],
    );
    static_decls(utilities, &format!("w-{key}"), &[("width", value)]);
    static_decls(utilities, &format!("h-{key}"), &[("height", value)]);
    static_decls(utilities, &format!("min-w-{key}"), &[("min-width", value)]);
    static_decls(utilities, &format!("min-h-{key}"), &[("min-height", value)]);
    static_decls(utilities, &format!("max-w-{key}"), &[("max-width", value)]);
    static_decls(utilities, &format!("max-h-{key}"), &[("max-height", value)]);
  }

  static_decls(
    utilities,
    "size-auto",
    &[("--tw-sort", "size"), ("width", "auto"), ("height", "auto")],
  );
  static_decls(utilities, "w-auto", &[("width", "auto")]);
  static_decls(utilities, "h-auto", &[("height", "auto")]);
  static_decls(utilities, "min-w-auto", &[("min-width", "auto")]);
  static_decls(utilities, "min-h-auto", &[("min-height", "auto")]);

  static_decls(utilities, "h-lh", &[("height", "1lh")]);
  static_decls(utilities, "min-h-lh", &[("min-height", "1lh")]);
  static_decls(utilities, "max-h-lh", &[("max-height", "1lh")]);

  static_decls(utilities, "w-screen", &[("width", "100vw")]);
  static_decls(utilities, "min-w-screen", &[("min-width", "100vw")]);
  static_decls(utilities, "max-w-screen", &[("max-width", "100vw")]);
  static_decls(utilities, "h-screen", &[("height", "100vh")]);
  static_decls(utilities, "min-h-screen", &[("min-height", "100vh")]);
  static_decls(utilities, "max-h-screen", &[("max-height", "100vh")]);

  static_decls(utilities, "max-w-none", &[("max-width", "none")]);
  static_decls(utilities, "max-h-none", &[("max-height", "none")]);

  spacing_utility(
    utilities,
    "size",
    &["--size", "--spacing"],
    |value, _| Some(vec![decl("--tw-sort", "size"), decl("width", value), decl("height", value)]),
    false,
    true,
    Vec::new(),
  );

  for (name, namespaces, prop) in [
    ("w", &["--width", "--spacing", "--container"][..], "width"),
    ("min-w", &["--min-width", "--spacing", "--container"], "min-width"),
    ("max-w", &["--max-width", "--spacing", "--container"], "max-width"),
    ("h", &["--height", "--spacing"], "height"),
    ("min-h", &["--min-height", "--height", "--spacing"], "min-height"),
    ("max-h", &["--max-height", "--height", "--spacing"], "max-height"),
  ] {
    spacing_utility(
      utilities,
      name,
      namespaces,
      move |value, _| Some(vec![decl(prop, value)]),
      false,
      true,
      Vec::new(),
    );
  }

  for (key, value) in
    [("full", "100%"), ("min", "min-content"), ("max", "max-content"), ("fit", "fit-content")]
  {
    static_decls(utilities, &format!("inline-{key}"), &[("inline-size", value)]);
    static_decls(utilities, &format!("block-{key}"), &[("block-size", value)]);
    static_decls(utilities, &format!("min-inline-{key}"), &[("min-inline-size", value)]);
    static_decls(utilities, &format!("min-block-{key}"), &[("min-block-size", value)]);
    static_decls(utilities, &format!("max-inline-{key}"), &[("max-inline-size", value)]);
    static_decls(utilities, &format!("max-block-{key}"), &[("max-block-size", value)]);
  }

  for (key, value) in [("svw", "100svw"), ("lvw", "100lvw"), ("dvw", "100dvw")] {
    static_decls(utilities, &format!("inline-{key}"), &[("inline-size", value)]);
    static_decls(utilities, &format!("min-inline-{key}"), &[("min-inline-size", value)]);
    static_decls(utilities, &format!("max-inline-{key}"), &[("max-inline-size", value)]);
  }

  for (key, value) in [("svh", "100svh"), ("lvh", "100lvh"), ("dvh", "100dvh")] {
    static_decls(utilities, &format!("block-{key}"), &[("block-size", value)]);
    static_decls(utilities, &format!("min-block-{key}"), &[("min-block-size", value)]);
    static_decls(utilities, &format!("max-block-{key}"), &[("max-block-size", value)]);
  }

  static_decls(utilities, "inline-auto", &[("inline-size", "auto")]);
  static_decls(utilities, "block-auto", &[("block-size", "auto")]);
  static_decls(utilities, "min-inline-auto", &[("min-inline-size", "auto")]);
  static_decls(utilities, "min-block-auto", &[("min-block-size", "auto")]);

  static_decls(utilities, "block-lh", &[("block-size", "1lh")]);
  static_decls(utilities, "min-block-lh", &[("min-block-size", "1lh")]);
  static_decls(utilities, "max-block-lh", &[("max-block-size", "1lh")]);

  static_decls(utilities, "inline-screen", &[("inline-size", "100vw")]);
  static_decls(utilities, "min-inline-screen", &[("min-inline-size", "100vw")]);
  static_decls(utilities, "max-inline-screen", &[("max-inline-size", "100vw")]);
  static_decls(utilities, "block-screen", &[("block-size", "100vh")]);
  static_decls(utilities, "min-block-screen", &[("min-block-size", "100vh")]);
  static_decls(utilities, "max-block-screen", &[("max-block-size", "100vh")]);

  static_decls(utilities, "max-inline-none", &[("max-inline-size", "none")]);
  static_decls(utilities, "max-block-none", &[("max-block-size", "none")]);

  for (name, namespaces, prop) in [
    ("inline", &["--spacing", "--container"][..], "inline-size"),
    ("min-inline", &["--spacing", "--container"], "min-inline-size"),
    ("max-inline", &["--spacing", "--container"], "max-inline-size"),
    ("block", &["--spacing"], "block-size"),
    ("min-block", &["--spacing"], "min-block-size"),
    ("max-block", &["--spacing"], "max-block-size"),
  ] {
    spacing_utility(
      utilities,
      name,
      namespaces,
      move |value, _| Some(vec![decl(prop, value)]),
      false,
      true,
      Vec::new(),
    );
  }

  utilities.add_static("container", |_, design| {
    let mut breakpoints: Vec<String> =
      design.theme.namespace("--breakpoint").into_iter().map(|(_, value)| value).collect();
    sort_by(&mut breakpoints, |a, z| compare_breakpoints(a, z));
    let mut nodes = vec![decl("--tw-sort", "--tw-container-component"), decl("width", "100%")];
    for breakpoint in breakpoints {
      let media = vec![decl("max-width", breakpoint.clone())];
      nodes.push(at_rule("@media", format!("(width >= {breakpoint})"), media).into());
    }
    Out::Nodes(nodes)
  });

  static_decls(utilities, "flex-auto", &[("flex", "auto")]);
  static_decls(utilities, "flex-initial", &[("flex", "0 auto")]);
  static_decls(utilities, "flex-none", &[("flex", "none")]);

  utilities.add_functional(
    "flex",
    |candidate, _| match candidate.value() {
      None => Out::Skip,
      Some(UtilityValue::Arbitrary { value, .. }) => match candidate.modifier() {
        Some(_) => Out::Skip,
        None => Out::Nodes(vec![decl("flex", value.clone())]),
      },
      Some(UtilityValue::Named { value, fraction }) => {
        if let Some(fraction) = fraction {
          let parts = segment(fraction, b'/');
          let (lhs, rhs) = (parts[0], parts.get(1).copied().unwrap_or_default());
          if !is_positive_integer(lhs) || !is_positive_integer(rhs) {
            return Out::Skip;
          }
          return Out::Nodes(vec![decl("flex", format!("calc({fraction} * 100%)"))]);
        }
        if is_positive_integer(value) && candidate.modifier().is_none() {
          return Out::Nodes(vec![decl("flex", value.clone())]);
        }
        Out::Skip
      }
    },
    &[],
  );

  for (name, prop) in [("shrink", "flex-shrink"), ("grow", "flex-grow")] {
    functional_utility(
      utilities,
      name,
      Functional::new(&[], one(prop))
        .default_value(DefaultValue::Value("1".into()))
        .bare(positive_integer),
    );
  }

  static_decls(utilities, "basis-auto", &[("flex-basis", "auto")]);
  static_decls(utilities, "basis-full", &[("flex-basis", "100%")]);
  spacing_utility(
    utilities,
    "basis",
    &["--flex-basis", "--spacing", "--container"],
    |value, _| Some(vec![decl("flex-basis", value)]),
    false,
    true,
    Vec::new(),
  );

  static_decls(utilities, "table-auto", &[("table-layout", "auto")]);
  static_decls(utilities, "table-fixed", &[("table-layout", "fixed")]);

  static_decls(utilities, "caption-top", &[("caption-side", "top")]);
  static_decls(utilities, "caption-bottom", &[("caption-side", "bottom")]);

  static_decls(utilities, "border-collapse", &[("border-collapse", "collapse")]);
  static_decls(utilities, "border-separate", &[("border-collapse", "separate")]);

  let border_spacing_properties = || {
    at_root(vec![
      property("--tw-border-spacing-x", Some("0"), Some("<length>")),
      property("--tw-border-spacing-y", Some("0"), Some("<length>")),
    ])
  };
  let spacing = "var(--tw-border-spacing-x) var(--tw-border-spacing-y)";
  spacing_utility(
    utilities,
    "border-spacing",
    &["--border-spacing", "--spacing"],
    move |value, _| {
      Some(vec![
        border_spacing_properties(),
        decl("--tw-border-spacing-x", value),
        decl("--tw-border-spacing-y", value),
        decl("border-spacing", spacing),
      ])
    },
    false,
    false,
    Vec::new(),
  );
  for axis in ["x", "y"] {
    spacing_utility(
      utilities,
      &format!("border-spacing-{axis}"),
      &["--border-spacing", "--spacing"],
      move |value, _| {
        Some(vec![
          border_spacing_properties(),
          decl(format!("--tw-border-spacing-{axis}"), value),
          decl("border-spacing", spacing),
        ])
      },
      false,
      false,
      Vec::new(),
    );
  }

  for (name, keys) in
    [("origin", "--transform-origin"), ("perspective-origin", "--perspective-origin")]
  {
    let prop = match name {
      "origin" => "transform-origin",
      _ => "perspective-origin",
    };
    functional_utility(
      utilities,
      name,
      Functional::new(&[keys], one(prop)).static_values(named(vec![
        ("center", vec![decl(prop, "center")]),
        ("top", vec![decl(prop, "top")]),
        ("top-right", vec![decl(prop, "100% 0")]),
        ("right", vec![decl(prop, "100%")]),
        ("bottom-right", vec![decl(prop, "100% 100%")]),
        ("bottom", vec![decl(prop, "bottom")]),
        ("bottom-left", vec![decl(prop, "0 100%")]),
        ("left", vec![decl(prop, "0")]),
        ("top-left", vec![decl(prop, "0 0")]),
      ])),
    );
  }

  functional_utility(
    utilities,
    "perspective",
    Functional::new(&["--perspective"], one("perspective"))
      .static_values(named(vec![("none", vec![decl("perspective", "none")])])),
  );

  register_transforms(utilities);

  for value in [
    "auto",
    "default",
    "pointer",
    "wait",
    "text",
    "move",
    "help",
    "not-allowed",
    "none",
    "context-menu",
    "progress",
    "cell",
    "crosshair",
    "vertical-text",
    "alias",
    "copy",
    "no-drop",
    "grab",
    "grabbing",
    "all-scroll",
    "col-resize",
    "row-resize",
    "n-resize",
    "e-resize",
    "s-resize",
    "w-resize",
    "ne-resize",
    "nw-resize",
    "se-resize",
    "sw-resize",
    "ew-resize",
    "ns-resize",
    "nesw-resize",
    "nwse-resize",
    "zoom-in",
    "zoom-out",
  ] {
    static_decls(utilities, &format!("cursor-{value}"), &[("cursor", value)]);
  }

  functional_utility(utilities, "cursor", Functional::new(&["--cursor"], one("cursor")));

  for value in ["auto", "none", "manipulation"] {
    static_decls(utilities, &format!("touch-{value}"), &[("touch-action", value)]);
  }

  let touch_properties = || {
    at_root(vec![
      property("--tw-pan-x", None, None),
      property("--tw-pan-y", None, None),
      property("--tw-pinch-zoom", None, None),
    ])
  };
  let touch = "var(--tw-pan-x, ) var(--tw-pan-y, ) var(--tw-pinch-zoom, )";
  for (values, variable) in
    [(["x", "left", "right"], "--tw-pan-x"), (["y", "up", "down"], "--tw-pan-y")]
  {
    for value in values {
      static_utility(
        utilities,
        &format!("touch-pan-{value}"),
        vec![
          touch_properties(),
          decl(variable, format!("pan-{value}")),
          decl("touch-action", touch),
        ],
      );
    }
  }
  static_utility(
    utilities,
    "touch-pinch-zoom",
    vec![touch_properties(), decl("--tw-pinch-zoom", "pinch-zoom"), decl("touch-action", touch)],
  );

  for value in ["none", "text", "all", "auto"] {
    static_decls(
      utilities,
      &format!("select-{value}"),
      &[("-webkit-user-select", value), ("user-select", value)],
    );
  }

  static_decls(utilities, "resize-none", &[("resize", "none")]);
  static_decls(utilities, "resize-x", &[("resize", "horizontal")]);
  static_decls(utilities, "resize-y", &[("resize", "vertical")]);
  static_decls(utilities, "resize", &[("resize", "both")]);

  static_decls(utilities, "snap-none", &[("scroll-snap-type", "none")]);

  let snap_properties =
    || at_root(vec![property("--tw-scroll-snap-strictness", Some("proximity"), Some("*"))]);
  for value in ["x", "y", "both"] {
    static_utility(
      utilities,
      &format!("snap-{value}"),
      vec![
        snap_properties(),
        decl("scroll-snap-type", format!("{value} var(--tw-scroll-snap-strictness)")),
      ],
    );
  }
  static_utility(
    utilities,
    "snap-mandatory",
    vec![snap_properties(), decl("--tw-scroll-snap-strictness", "mandatory")],
  );
  static_utility(
    utilities,
    "snap-proximity",
    vec![snap_properties(), decl("--tw-scroll-snap-strictness", "proximity")],
  );

  static_decls(utilities, "snap-align-none", &[("scroll-snap-align", "none")]);
  static_decls(utilities, "snap-start", &[("scroll-snap-align", "start")]);
  static_decls(utilities, "snap-end", &[("scroll-snap-align", "end")]);
  static_decls(utilities, "snap-center", &[("scroll-snap-align", "center")]);

  static_decls(utilities, "snap-normal", &[("scroll-snap-stop", "normal")]);
  static_decls(utilities, "snap-always", &[("scroll-snap-stop", "always")]);

  for (namespace, prop) in [
    ("scroll-m", "scroll-margin"),
    ("scroll-mx", "scroll-margin-inline"),
    ("scroll-my", "scroll-margin-block"),
    ("scroll-ms", "scroll-margin-inline-start"),
    ("scroll-me", "scroll-margin-inline-end"),
    ("scroll-mbs", "scroll-margin-block-start"),
    ("scroll-mbe", "scroll-margin-block-end"),
    ("scroll-mt", "scroll-margin-top"),
    ("scroll-mr", "scroll-margin-right"),
    ("scroll-mb", "scroll-margin-bottom"),
    ("scroll-ml", "scroll-margin-left"),
  ] {
    spacing_utility(
      utilities,
      namespace,
      &["--scroll-margin", "--spacing"],
      move |value, _| Some(vec![decl(prop, value)]),
      true,
      false,
      Vec::new(),
    );
  }

  for (namespace, prop) in [
    ("scroll-p", "scroll-padding"),
    ("scroll-px", "scroll-padding-inline"),
    ("scroll-py", "scroll-padding-block"),
    ("scroll-ps", "scroll-padding-inline-start"),
    ("scroll-pe", "scroll-padding-inline-end"),
    ("scroll-pbs", "scroll-padding-block-start"),
    ("scroll-pbe", "scroll-padding-block-end"),
    ("scroll-pt", "scroll-padding-top"),
    ("scroll-pr", "scroll-padding-right"),
    ("scroll-pb", "scroll-padding-bottom"),
    ("scroll-pl", "scroll-padding-left"),
  ] {
    spacing_utility(
      utilities,
      namespace,
      &["--scroll-padding", "--spacing"],
      move |value, _| Some(vec![decl(prop, value)]),
      false,
      false,
      Vec::new(),
    );
  }

  static_decls(utilities, "list-inside", &[("list-style-position", "inside")]);
  static_decls(utilities, "list-outside", &[("list-style-position", "outside")]);

  functional_utility(
    utilities,
    "list",
    Functional::new(&["--list-style-type"], one("list-style-type")).static_values(named(vec![
      ("none", vec![decl("list-style-type", "none")]),
      ("disc", vec![decl("list-style-type", "disc")]),
      ("decimal", vec![decl("list-style-type", "decimal")]),
    ])),
  );

  functional_utility(
    utilities,
    "list-image",
    Functional::new(&["--list-style-image"], one("list-style-image"))
      .static_values(named(vec![("none", vec![decl("list-style-image", "none")])])),
  );

  static_decls(utilities, "appearance-none", &[("appearance", "none")]);
  static_decls(utilities, "appearance-auto", &[("appearance", "auto")]);

  for (name, value) in [
    ("scheme-normal", "normal"),
    ("scheme-dark", "dark"),
    ("scheme-light", "light"),
    ("scheme-light-dark", "light dark"),
    ("scheme-only-dark", "only dark"),
    ("scheme-only-light", "only light"),
  ] {
    static_decls(utilities, name, &[("color-scheme", value)]);
  }

  functional_utility(
    utilities,
    "columns",
    Functional::new(&["--columns", "--container"], one("columns"))
      .bare(positive_integer)
      .static_values(named(vec![("auto", vec![decl("columns", "auto")])])),
  );

  for value in ["auto", "avoid", "all", "avoid-page", "page", "left", "right", "column"] {
    static_decls(utilities, &format!("break-before-{value}"), &[("break-before", value)]);
  }
  for value in ["auto", "avoid", "avoid-page", "avoid-column"] {
    static_decls(utilities, &format!("break-inside-{value}"), &[("break-inside", value)]);
  }
  for value in ["auto", "avoid", "all", "avoid-page", "page", "left", "right", "column"] {
    static_decls(utilities, &format!("break-after-{value}"), &[("break-after", value)]);
  }

  for (name, value) in [
    ("grid-flow-row", "row"),
    ("grid-flow-col", "column"),
    ("grid-flow-dense", "dense"),
    ("grid-flow-row-dense", "row dense"),
    ("grid-flow-col-dense", "column dense"),
  ] {
    static_decls(utilities, name, &[("grid-auto-flow", value)]);
  }

  for (name, keys, prop) in [
    ("auto-cols", "--grid-auto-columns", "grid-auto-columns"),
    ("auto-rows", "--grid-auto-rows", "grid-auto-rows"),
  ] {
    functional_utility(
      utilities,
      name,
      Functional::new(&[keys], one(prop))
        .bare(|bare, design| {
          design.theme.resolve(None, &["--spacing"]).filter(|it| !it.is_empty())?;
          is_multiple_of_quarter(bare.value).then(|| format!("--spacing({})", bare.value))
        })
        .static_values(named(vec![
          ("auto", vec![decl(prop, "auto")]),
          ("min", vec![decl(prop, "min-content")]),
          ("max", vec![decl(prop, "max-content")]),
          ("fr", vec![decl(prop, "minmax(0, 1fr)")]),
        ])),
    );
  }

  for (name, keys, prop) in [
    ("grid-cols", "--grid-template-columns", "grid-template-columns"),
    ("grid-rows", "--grid-template-rows", "grid-template-rows"),
  ] {
    functional_utility(
      utilities,
      name,
      Functional::new(&[keys], one(prop))
        .bare(|bare, _| {
          is_strict_positive_integer(bare.value)
            .then(|| format!("repeat({}, minmax(0, 1fr))", bare.value))
        })
        .static_values(named(vec![
          ("none", vec![decl(prop, "none")]),
          ("subgrid", vec![decl(prop, "subgrid")]),
        ])),
    );
  }

  for (name, value) in [
    ("flex-row", "row"),
    ("flex-row-reverse", "row-reverse"),
    ("flex-col", "column"),
    ("flex-col-reverse", "column-reverse"),
  ] {
    static_decls(utilities, name, &[("flex-direction", value)]);
  }

  static_decls(utilities, "flex-wrap", &[("flex-wrap", "wrap")]);
  static_decls(utilities, "flex-nowrap", &[("flex-wrap", "nowrap")]);
  static_decls(utilities, "flex-wrap-reverse", &[("flex-wrap", "wrap-reverse")]);

  register_alignment(utilities);

  spacing_utility(
    utilities,
    "gap",
    &["--gap", "--spacing"],
    |value, _| Some(vec![decl("gap", value)]),
    false,
    false,
    Vec::new(),
  );
  spacing_utility(
    utilities,
    "gap-x",
    &["--gap", "--spacing"],
    |value, _| Some(vec![decl("column-gap", value)]),
    false,
    false,
    Vec::new(),
  );
  spacing_utility(
    utilities,
    "gap-y",
    &["--gap", "--spacing"],
    |value, _| Some(vec![decl("row-gap", value)]),
    false,
    false,
    Vec::new(),
  );

  for (axis, sort, start, end) in [
    ("x", "row-gap", "margin-inline-start", "margin-inline-end"),
    ("y", "column-gap", "margin-block-start", "margin-block-end"),
  ] {
    let reverse = format!("--tw-space-{axis}-reverse");
    let variable = reverse.clone();
    spacing_utility(
      utilities,
      &format!("space-{axis}"),
      &["--space", "--spacing"],
      move |value, _| {
        let zero = is_zero_space(value);
        let start_value = match zero {
          true => "0".to_owned(),
          false => format!("calc({value} * var({variable}))"),
        };
        let end_value = match zero {
          true => "0".to_owned(),
          false => format!("calc({value} * calc(1 - var({variable})))"),
        };
        Some(vec![
          at_root(vec![property(&variable, Some("0"), None)]),
          style_rule(
            ":where(& > :not(:last-child))",
            vec![
              decl("--tw-sort", sort),
              decl(variable.clone(), "0"),
              decl(start, start_value),
              decl(end, end_value),
            ],
          )
          .into(),
        ])
      },
      true,
      false,
      Vec::new(),
    );
    static_utility(
      utilities,
      &format!("space-{axis}-reverse"),
      vec![
        at_root(vec![property(&reverse, Some("0"), None)]),
        style_rule(
          ":where(& > :not(:last-child))",
          vec![decl("--tw-sort", sort), decl(reverse.clone(), "1")],
        )
        .into(),
      ],
    );
  }

  static_decls(utilities, "accent-auto", &[("accent-color", "auto")]);
  color_utility(utilities, "accent", &["--accent-color", "--color"], |value, _| {
    Some(vec![decl("accent-color", value)])
  });
  color_utility(utilities, "caret", &["--caret-color", "--color"], |value, _| {
    Some(vec![decl("caret-color", value)])
  });
  color_utility(
    utilities,
    "divide",
    &["--divide-color", "--border-color", "--color"],
    |value, _| {
      Some(vec![
        style_rule(
          ":where(& > :not(:last-child))",
          vec![decl("--tw-sort", "divide-color"), decl("border-color", value)],
        )
        .into(),
      ])
    },
  );

  register_self_alignment(utilities);

  for value in ["auto", "hidden", "clip", "visible", "scroll"] {
    static_decls(utilities, &format!("overflow-{value}"), &[("overflow", value)]);
    static_decls(utilities, &format!("overflow-x-{value}"), &[("overflow-x", value)]);
    static_decls(utilities, &format!("overflow-y-{value}"), &[("overflow-y", value)]);
  }

  for value in ["auto", "contain", "none"] {
    static_decls(utilities, &format!("overscroll-{value}"), &[("overscroll-behavior", value)]);
    static_decls(utilities, &format!("overscroll-x-{value}"), &[("overscroll-behavior-x", value)]);
    static_decls(utilities, &format!("overscroll-y-{value}"), &[("overscroll-behavior-y", value)]);
  }

  static_decls(utilities, "scroll-auto", &[("scroll-behavior", "auto")]);
  static_decls(utilities, "scroll-smooth", &[("scroll-behavior", "smooth")]);

  static_decls(utilities, "scrollbar-auto", &[("scrollbar-width", "auto")]);
  static_decls(utilities, "scrollbar-thin", &[("scrollbar-width", "thin")]);
  static_decls(utilities, "scrollbar-none", &[("scrollbar-width", "none")]);

  let scrollbar_color_properties = || {
    at_root(vec![
      property("--tw-scrollbar-thumb", Some("#0000"), Some("<color>")),
      property("--tw-scrollbar-track", Some("#0000"), Some("<color>")),
    ])
  };
  for (name, variable) in
    [("scrollbar-thumb", "--tw-scrollbar-thumb"), ("scrollbar-track", "--tw-scrollbar-track")]
  {
    color_utility(utilities, name, &["--color"], move |value, _| {
      Some(vec![
        scrollbar_color_properties(),
        decl(variable, value),
        decl("scrollbar-color", "var(--tw-scrollbar-thumb) var(--tw-scrollbar-track)"),
      ])
    });
  }

  static_decls(utilities, "scrollbar-gutter-auto", &[("scrollbar-gutter", "auto")]);
  static_decls(utilities, "scrollbar-gutter-stable", &[("scrollbar-gutter", "stable")]);
  static_decls(utilities, "scrollbar-gutter-both", &[("scrollbar-gutter", "stable both-edges")]);

  static_decls(
    utilities,
    "truncate",
    &[("overflow", "hidden"), ("text-overflow", "ellipsis"), ("white-space", "nowrap")],
  );

  static_decls(utilities, "text-ellipsis", &[("text-overflow", "ellipsis")]);
  static_decls(utilities, "text-clip", &[("text-overflow", "clip")]);

  for value in ["none", "manual", "auto"] {
    static_decls(
      utilities,
      &format!("hyphens-{value}"),
      &[("-webkit-hyphens", value), ("hyphens", value)],
    );
  }

  for (name, value) in [
    ("whitespace-normal", "normal"),
    ("whitespace-nowrap", "nowrap"),
    ("whitespace-pre", "pre"),
    ("whitespace-pre-line", "pre-line"),
    ("whitespace-pre-wrap", "pre-wrap"),
    ("whitespace-break-spaces", "break-spaces"),
  ] {
    static_decls(utilities, name, &[("white-space", value)]);
  }

  functional_utility(
    utilities,
    "tab",
    Functional::new(&[], one("tab-size")).bare(positive_integer),
  );

  static_decls(utilities, "text-wrap", &[("text-wrap", "wrap")]);
  static_decls(utilities, "text-nowrap", &[("text-wrap", "nowrap")]);
  static_decls(utilities, "text-balance", &[("text-wrap", "balance")]);
  static_decls(utilities, "text-pretty", &[("text-wrap", "pretty")]);
  static_decls(utilities, "break-normal", &[("overflow-wrap", "normal"), ("word-break", "normal")]);
  static_decls(utilities, "break-all", &[("word-break", "break-all")]);
  static_decls(utilities, "break-keep", &[("word-break", "keep-all")]);

  static_decls(utilities, "wrap-anywhere", &[("overflow-wrap", "anywhere")]);
  static_decls(utilities, "wrap-break-word", &[("overflow-wrap", "break-word")]);
  static_decls(utilities, "wrap-normal", &[("overflow-wrap", "normal")]);

  for (root, properties) in [
    ("rounded", &["border-radius"][..]),
    ("rounded-s", &["border-start-start-radius", "border-end-start-radius"]),
    ("rounded-e", &["border-start-end-radius", "border-end-end-radius"]),
    ("rounded-t", &["border-top-left-radius", "border-top-right-radius"]),
    ("rounded-r", &["border-top-right-radius", "border-bottom-right-radius"]),
    ("rounded-b", &["border-bottom-right-radius", "border-bottom-left-radius"]),
    ("rounded-l", &["border-top-left-radius", "border-bottom-left-radius"]),
    ("rounded-ss", &["border-start-start-radius"]),
    ("rounded-se", &["border-start-end-radius"]),
    ("rounded-ee", &["border-end-end-radius"]),
    ("rounded-es", &["border-end-start-radius"]),
    ("rounded-tl", &["border-top-left-radius"]),
    ("rounded-tr", &["border-top-right-radius"]),
    ("rounded-br", &["border-bottom-right-radius"]),
    ("rounded-bl", &["border-bottom-left-radius"]),
  ] {
    let all = |value: &str| -> Vec<Node> { properties.iter().map(|it| decl(*it, value)).collect() };
    functional_utility(
      utilities,
      root,
      Functional::new(&["--radius"], move |value, _, _| {
        Some(properties.iter().map(|it| decl(*it, value)).collect())
      })
      .static_values(named(vec![("none", all("0")), ("full", all("calc(infinity * 1px)"))])),
    );
  }

  register_borders(utilities, theme);
  register_backgrounds(utilities);
}

/// A stable insertion sort, which unlike `sort_by` doesn't need a total order.
fn sort_by<T>(items: &mut [T], compare: impl Fn(&T, &T) -> Ordering) {
  for at in 1..items.len() {
    let mut index = at;
    while index > 0 && compare(&items[index - 1], &items[index]) == Ordering::Greater {
      items.swap(index - 1, index);
      index -= 1;
    }
  }
}

fn register_transforms(utilities: &mut Utilities) {
  let translate_properties = || {
    at_root(vec![
      property("--tw-translate-x", Some("0"), None),
      property("--tw-translate-y", Some("0"), None),
      property("--tw-translate-z", Some("0"), None),
    ])
  };
  let translate = "var(--tw-translate-x) var(--tw-translate-y)";
  let translate_3d = "var(--tw-translate-x) var(--tw-translate-y) var(--tw-translate-z)";

  static_decls(utilities, "translate-none", &[("translate", "none")]);
  for (name, value) in [("-translate-full", "-100%"), ("translate-full", "100%")] {
    static_utility(
      utilities,
      name,
      vec![
        translate_properties(),
        decl("--tw-translate-x", value),
        decl("--tw-translate-y", value),
        decl("translate", translate),
      ],
    );
  }

  spacing_utility(
    utilities,
    "translate",
    &["--translate", "--spacing"],
    move |value, _| {
      Some(vec![
        translate_properties(),
        decl("--tw-translate-x", value),
        decl("--tw-translate-y", value),
        decl("translate", translate),
      ])
    },
    true,
    true,
    Vec::new(),
  );

  for axis in ["x", "y"] {
    let variable = format!("--tw-translate-{axis}");
    static_utility(
      utilities,
      &format!("-translate-{axis}-full"),
      vec![translate_properties(), decl(variable.clone(), "-100%"), decl("translate", translate)],
    );
    static_utility(
      utilities,
      &format!("translate-{axis}-full"),
      vec![translate_properties(), decl(variable.clone(), "100%"), decl("translate", translate)],
    );
    spacing_utility(
      utilities,
      &format!("translate-{axis}"),
      &["--translate", "--spacing"],
      move |value, _| {
        Some(vec![
          translate_properties(),
          decl(variable.clone(), value),
          decl("translate", translate),
        ])
      },
      true,
      true,
      Vec::new(),
    );
  }

  spacing_utility(
    utilities,
    "translate-z",
    &["--translate", "--spacing"],
    move |value, _| {
      Some(vec![
        translate_properties(),
        decl("--tw-translate-z", value),
        decl("translate", translate_3d),
      ])
    },
    true,
    false,
    Vec::new(),
  );

  static_utility(
    utilities,
    "translate-3d",
    vec![translate_properties(), decl("translate", translate_3d)],
  );

  let scale_properties = || {
    at_root(vec![
      property("--tw-scale-x", Some("1"), None),
      property("--tw-scale-y", Some("1"), None),
      property("--tw-scale-z", Some("1"), None),
    ])
  };

  static_decls(utilities, "scale-none", &[("scale", "none")]);
  for (name, negative) in [("-scale", true), ("scale", false)] {
    utilities.add_functional(
      name,
      move |candidate, design| {
        if candidate.modifier().is_some() {
          return Out::Skip;
        }
        let value = match candidate.value() {
          None => return Out::Skip,
          Some(UtilityValue::Arbitrary { value, .. }) => {
            let value = match negative {
              true => format!("calc({value} * -1)"),
              false => value.clone(),
            };
            return Out::Nodes(vec![decl("scale", value)]);
          }
          Some(UtilityValue::Named { value, .. }) => {
            let resolved = truthy(design.theme.resolve(Some(value), &["--scale"]));
            match resolved {
              Some(resolved) => resolved,
              None if is_positive_integer(value) => format!("{value}%"),
              None => return Out::Skip,
            }
          }
        };
        let value = match negative {
          true => format!("calc({value} * -1)"),
          false => value,
        };
        Out::Nodes(vec![
          scale_properties(),
          decl("--tw-scale-x", value.clone()),
          decl("--tw-scale-y", value.clone()),
          decl("--tw-scale-z", value),
          decl("scale", "var(--tw-scale-x) var(--tw-scale-y)"),
        ])
      },
      &[],
    );
  }

  for axis in ["x", "y", "z"] {
    let variable = format!("--tw-scale-{axis}");
    let scale = match axis {
      "z" => "var(--tw-scale-x) var(--tw-scale-y) var(--tw-scale-z)",
      _ => "var(--tw-scale-x) var(--tw-scale-y)",
    };
    functional_utility(
      utilities,
      &format!("scale-{axis}"),
      Functional::new(&["--scale"], move |value, _, _| {
        Some(vec![scale_properties(), decl(variable.clone(), value), decl("scale", scale)])
      })
      .negative()
      .bare(|bare, _| is_positive_integer(bare.value).then(|| format!("{}%", bare.value))),
    );
  }

  static_utility(
    utilities,
    "scale-3d",
    vec![
      scale_properties(),
      decl("scale", "var(--tw-scale-x) var(--tw-scale-y) var(--tw-scale-z)"),
    ],
  );

  static_decls(utilities, "rotate-none", &[("rotate", "none")]);
  for (name, negative) in [("-rotate", true), ("rotate", false)] {
    utilities.add_functional(
      name,
      move |candidate, design| {
        if candidate.modifier().is_some() {
          return Out::Skip;
        }
        let value = match candidate.value() {
          None => return Out::Skip,
          Some(UtilityValue::Arbitrary { data_type, value }) => {
            let kind = type_of(data_type.as_deref(), value, &[DataType::Angle, DataType::Vector]);
            match kind.as_deref() {
              Some("vector") => {
                return Out::Nodes(vec![decl("rotate", format!("{value} var(--tw-rotate)"))]);
              }
              Some("angle") => value.clone(),
              _ => {
                let value = match negative {
                  true => format!("calc({value} * -1)"),
                  false => value.clone(),
                };
                return Out::Nodes(vec![decl("rotate", value)]);
              }
            }
          }
          Some(UtilityValue::Named { value, .. }) => {
            match truthy(design.theme.resolve(Some(value), &["--rotate"])) {
              Some(resolved) => resolved,
              None if is_positive_integer(value) => format!("{value}deg"),
              None => return Out::Skip,
            }
          }
        };
        let value = match negative {
          true => format!("calc({value} * -1)"),
          false => value,
        };
        Out::Nodes(vec![decl("rotate", value)])
      },
      &[],
    );
  }

  let transform_value = "var(--tw-rotate-x, ) var(--tw-rotate-y, ) var(--tw-rotate-z, ) var(--tw-skew-x, ) var(--tw-skew-y, )";
  let transform_properties = || {
    at_root(vec![
      property("--tw-rotate-x", None, None),
      property("--tw-rotate-y", None, None),
      property("--tw-rotate-z", None, None),
      property("--tw-skew-x", None, None),
      property("--tw-skew-y", None, None),
    ])
  };
  let degrees = |bare: &BareValue, _: &Design| {
    is_positive_integer(bare.value).then(|| format!("{}deg", bare.value))
  };

  for axis in ["x", "y", "z"] {
    let variable = format!("--tw-rotate-{axis}");
    let function = format!("rotate{}", axis.to_uppercase());
    functional_utility(
      utilities,
      &format!("rotate-{axis}"),
      Functional::new(&["--rotate"], move |value, _, _| {
        Some(vec![
          transform_properties(),
          decl(variable.clone(), format!("{function}({value})")),
          decl("transform", transform_value),
        ])
      })
      .negative()
      .bare(degrees),
    );
  }

  functional_utility(
    utilities,
    "skew",
    Functional::new(&["--skew"], move |value, _, _| {
      Some(vec![
        transform_properties(),
        decl("--tw-skew-x", format!("skewX({value})")),
        decl("--tw-skew-y", format!("skewY({value})")),
        decl("transform", transform_value),
      ])
    })
    .negative()
    .bare(degrees),
  );

  for (axis, function) in [("x", "skewX"), ("y", "skewY")] {
    let variable = format!("--tw-skew-{axis}");
    functional_utility(
      utilities,
      &format!("skew-{axis}"),
      Functional::new(&["--skew"], move |value, _, _| {
        Some(vec![
          transform_properties(),
          decl(variable.clone(), format!("{function}({value})")),
          decl("transform", transform_value),
        ])
      })
      .negative()
      .bare(degrees),
    );
  }

  utilities.add_functional(
    "transform",
    move |candidate, _| {
      if candidate.modifier().is_some() {
        return Out::Skip;
      }
      let value = match candidate.value() {
        None => transform_value.to_owned(),
        Some(UtilityValue::Arbitrary { value, .. }) => value.clone(),
        Some(UtilityValue::Named { .. }) => return Out::Skip,
      };
      Out::Nodes(vec![transform_properties(), decl("transform", value)])
    },
    &[],
  );

  static_decls(utilities, "transform-cpu", &[("transform", transform_value)]);
  static_utility(
    utilities,
    "transform-gpu",
    vec![decl("transform", format!("translateZ(0) {transform_value}"))],
  );
  static_decls(utilities, "transform-none", &[("transform", "none")]);

  functional_utility(
    utilities,
    "zoom",
    Functional::new(&[], one("zoom"))
      .bare(|bare, _| is_positive_integer(bare.value).then(|| format!("{}%", bare.value))),
  );

  static_decls(utilities, "transform-flat", &[("transform-style", "flat")]);
  static_decls(utilities, "transform-3d", &[("transform-style", "preserve-3d")]);

  for (name, value) in [
    ("transform-content", "content-box"),
    ("transform-border", "border-box"),
    ("transform-fill", "fill-box"),
    ("transform-stroke", "stroke-box"),
    ("transform-view", "view-box"),
  ] {
    static_decls(utilities, name, &[("transform-box", value)]);
  }

  static_decls(utilities, "backface-visible", &[("backface-visibility", "visible")]);
  static_decls(utilities, "backface-hidden", &[("backface-visibility", "hidden")]);
}

fn register_alignment(utilities: &mut Utilities) {
  for (name, value) in [
    ("place-content-center", "center"),
    ("place-content-start", "start"),
    ("place-content-end", "end"),
    ("place-content-center-safe", "safe center"),
    ("place-content-end-safe", "safe end"),
    ("place-content-between", "space-between"),
    ("place-content-around", "space-around"),
    ("place-content-evenly", "space-evenly"),
    ("place-content-baseline", "baseline"),
    ("place-content-stretch", "stretch"),
  ] {
    static_decls(utilities, name, &[("place-content", value)]);
  }

  for (name, value) in [
    ("place-items-center", "center"),
    ("place-items-start", "start"),
    ("place-items-end", "end"),
    ("place-items-center-safe", "safe center"),
    ("place-items-end-safe", "safe end"),
    ("place-items-baseline", "baseline"),
    ("place-items-stretch", "stretch"),
  ] {
    static_decls(utilities, name, &[("place-items", value)]);
  }

  for (name, value) in [
    ("content-normal", "normal"),
    ("content-center", "center"),
    ("content-start", "flex-start"),
    ("content-end", "flex-end"),
    ("content-center-safe", "safe center"),
    ("content-end-safe", "safe flex-end"),
    ("content-between", "space-between"),
    ("content-around", "space-around"),
    ("content-evenly", "space-evenly"),
    ("content-baseline", "baseline"),
    ("content-stretch", "stretch"),
  ] {
    static_decls(utilities, name, &[("align-content", value)]);
  }

  for (name, value) in [
    ("items-center", "center"),
    ("items-start", "flex-start"),
    ("items-end", "flex-end"),
    ("items-center-safe", "safe center"),
    ("items-end-safe", "safe flex-end"),
    ("items-baseline", "baseline"),
    ("items-baseline-last", "last baseline"),
    ("items-stretch", "stretch"),
  ] {
    static_decls(utilities, name, &[("align-items", value)]);
  }

  for (name, value) in [
    ("justify-normal", "normal"),
    ("justify-center", "center"),
    ("justify-start", "flex-start"),
    ("justify-end", "flex-end"),
    ("justify-center-safe", "safe center"),
    ("justify-end-safe", "safe flex-end"),
    ("justify-between", "space-between"),
    ("justify-around", "space-around"),
    ("justify-evenly", "space-evenly"),
    ("justify-baseline", "baseline"),
    ("justify-stretch", "stretch"),
  ] {
    static_decls(utilities, name, &[("justify-content", value)]);
  }

  for (name, value) in [
    ("justify-items-normal", "normal"),
    ("justify-items-center", "center"),
    ("justify-items-start", "start"),
    ("justify-items-end", "end"),
    ("justify-items-center-safe", "safe center"),
    ("justify-items-end-safe", "safe end"),
    ("justify-items-stretch", "stretch"),
  ] {
    static_decls(utilities, name, &[("justify-items", value)]);
  }
}

fn register_self_alignment(utilities: &mut Utilities) {
  for (name, value) in [
    ("place-self-auto", "auto"),
    ("place-self-start", "start"),
    ("place-self-end", "end"),
    ("place-self-center", "center"),
    ("place-self-end-safe", "safe end"),
    ("place-self-center-safe", "safe center"),
    ("place-self-stretch", "stretch"),
  ] {
    static_decls(utilities, name, &[("place-self", value)]);
  }

  for (name, value) in [
    ("self-auto", "auto"),
    ("self-start", "flex-start"),
    ("self-end", "flex-end"),
    ("self-center", "center"),
    ("self-end-safe", "safe flex-end"),
    ("self-center-safe", "safe center"),
    ("self-stretch", "stretch"),
    ("self-baseline", "baseline"),
    ("self-baseline-last", "last baseline"),
  ] {
    static_decls(utilities, name, &[("align-self", value)]);
  }

  for (name, value) in [
    ("justify-self-auto", "auto"),
    ("justify-self-start", "flex-start"),
    ("justify-self-end", "flex-end"),
    ("justify-self-center", "center"),
    ("justify-self-end-safe", "safe flex-end"),
    ("justify-self-center-safe", "safe center"),
    ("justify-self-stretch", "stretch"),
  ] {
    static_decls(utilities, name, &[("justify-self", value)]);
  }
}

fn border_properties() -> Node {
  at_root(vec![property("--tw-border-style", Some("solid"), None)])
}

/// `borderSideUtility`: a border width, or a border color.
fn border_side_utility(
  utilities: &mut Utilities,
  root: &str,
  style: &'static str,
  width: &'static str,
  color: &'static str,
) {
  let widths = move |value: &str| {
    Out::Nodes(vec![border_properties(), decl(style, "var(--tw-border-style)"), decl(width, value)])
  };
  utilities.add_functional(
    root,
    move |candidate, design| {
      let theme = &design.theme;
      let Some(value) = candidate.value() else {
        if candidate.modifier().is_some() {
          return Out::Skip;
        }
        return widths(theme.get(&["--default-border-width"]).unwrap_or("1px"));
      };
      if let UtilityValue::Arbitrary { data_type, value } = value {
        let kind = type_of(
          data_type.as_deref(),
          value,
          &[DataType::Color, DataType::LineWidth, DataType::Length],
        );
        return match kind.as_deref() {
          Some("line-width" | "length") => match candidate.modifier() {
            Some(_) => Out::Skip,
            None => widths(value),
          },
          _ => match as_color(value, candidate.modifier(), theme) {
            Some(value) => Out::Nodes(vec![decl(color, value)]),
            None => Out::Skip,
          },
        };
      }
      if let Some(value) =
        truthy(resolve_theme_color(candidate, theme, &["--border-color", "--color"]))
      {
        return Out::Nodes(vec![decl(color, value)]);
      }
      if candidate.modifier().is_some() {
        return Out::Skip;
      }
      let named = candidate.named_value().unwrap_or_default();
      if let Some(value) = truthy(theme.resolve(Some(named), &["--border-width"])) {
        return widths(&value);
      }
      if is_positive_integer(named) {
        return widths(&format!("{named}px"));
      }
      Out::Skip
    },
    &[],
  );
}

fn register_borders(utilities: &mut Utilities, theme: &Theme) {
  for value in ["solid", "dashed", "dotted", "double", "hidden", "none"] {
    static_decls(
      utilities,
      &format!("border-{value}"),
      &[("--tw-border-style", value), ("border-style", value)],
    );
  }

  for (root, style, width, color) in [
    ("border", "border-style", "border-width", "border-color"),
    ("border-x", "border-inline-style", "border-inline-width", "border-inline-color"),
    ("border-y", "border-block-style", "border-block-width", "border-block-color"),
    (
      "border-s",
      "border-inline-start-style",
      "border-inline-start-width",
      "border-inline-start-color",
    ),
    ("border-e", "border-inline-end-style", "border-inline-end-width", "border-inline-end-color"),
    (
      "border-bs",
      "border-block-start-style",
      "border-block-start-width",
      "border-block-start-color",
    ),
    ("border-be", "border-block-end-style", "border-block-end-width", "border-block-end-color"),
    ("border-t", "border-top-style", "border-top-width", "border-top-color"),
    ("border-r", "border-right-style", "border-right-width", "border-right-color"),
    ("border-b", "border-bottom-style", "border-bottom-width", "border-bottom-color"),
    ("border-l", "border-left-style", "border-left-width", "border-left-color"),
  ] {
    border_side_utility(utilities, root, style, width, color);
  }

  let default_width = theme.get(&["--default-border-width"]).unwrap_or("1px").to_owned();
  let positive_px = |bare: &BareValue, _: &Design| {
    is_positive_integer(bare.value).then(|| format!("{}px", bare.value))
  };

  functional_utility(
    utilities,
    "divide-x",
    Functional::new(&["--divide-width", "--border-width"], |value, _, _| {
      Some(vec![
        at_root(vec![property("--tw-divide-x-reverse", Some("0"), None)]),
        style_rule(
          ":where(& > :not(:last-child))",
          vec![
            decl("--tw-sort", "divide-x-width"),
            border_properties(),
            decl("--tw-divide-x-reverse", "0"),
            decl("border-inline-style", "var(--tw-border-style)"),
            decl(
              "border-inline-start-width",
              format!("calc({value} * var(--tw-divide-x-reverse))"),
            ),
            decl(
              "border-inline-end-width",
              format!("calc({value} * calc(1 - var(--tw-divide-x-reverse)))"),
            ),
          ],
        )
        .into(),
      ])
    })
    .default_value(DefaultValue::Value(default_width.clone()))
    .bare(positive_px),
  );

  functional_utility(
    utilities,
    "divide-y",
    Functional::new(&["--divide-width", "--border-width"], |value, _, _| {
      Some(vec![
        at_root(vec![property("--tw-divide-y-reverse", Some("0"), None)]),
        style_rule(
          ":where(& > :not(:last-child))",
          vec![
            decl("--tw-sort", "divide-y-width"),
            border_properties(),
            decl("--tw-divide-y-reverse", "0"),
            decl("border-bottom-style", "var(--tw-border-style)"),
            decl("border-top-style", "var(--tw-border-style)"),
            decl("border-top-width", format!("calc({value} * var(--tw-divide-y-reverse))")),
            decl(
              "border-bottom-width",
              format!("calc({value} * calc(1 - var(--tw-divide-y-reverse)))"),
            ),
          ],
        )
        .into(),
      ])
    })
    .default_value(DefaultValue::Value(default_width))
    .bare(positive_px),
  );

  for axis in ["x", "y"] {
    let reverse = format!("--tw-divide-{axis}-reverse");
    static_utility(
      utilities,
      &format!("divide-{axis}-reverse"),
      vec![
        at_root(vec![property(&reverse, Some("0"), None)]),
        style_rule(":where(& > :not(:last-child))", vec![decl(reverse.clone(), "1")]).into(),
      ],
    );
  }

  for value in ["solid", "dashed", "dotted", "double", "none"] {
    static_utility(
      utilities,
      &format!("divide-{value}"),
      vec![
        style_rule(
          ":where(& > :not(:last-child))",
          vec![
            decl("--tw-sort", "divide-style"),
            decl("--tw-border-style", value),
            decl("border-style", value),
          ],
        )
        .into(),
      ],
    );
  }
}

/// `resolveInterpolationModifier`
fn interpolation_method(modifier: Option<&Modifier>) -> String {
  match modifier {
    Some(Modifier::Named(value)) => match value.as_str() {
      "longer" | "shorter" | "increasing" | "decreasing" => format!("in oklch {value} hue"),
      _ => format!("in {value}"),
    },
    Some(Modifier::Arbitrary(value)) => value.clone(),
    None => "in oklab".to_owned(),
  }
}

fn linear_gradient_direction(value: &str) -> Option<&'static str> {
  Some(match value {
    "to-t" => "to top",
    "to-tr" => "to top right",
    "to-r" => "to right",
    "to-br" => "to bottom right",
    "to-b" => "to bottom",
    "to-bl" => "to bottom left",
    "to-l" => "to left",
    "to-tl" => "to top left",
    _ => return None,
  })
}

/// `handleBgLinear`
fn bg_linear(candidate: &Candidate, negative: bool) -> Out {
  let Some(value) = candidate.value() else { return Out::Skip };
  let value = match value {
    UtilityValue::Arbitrary { data_type, value } => {
      if candidate.modifier().is_some() {
        return Out::Skip;
      }
      let value = match type_of(data_type.as_deref(), value, &[DataType::Angle]).as_deref() {
        Some("angle") if negative => format!("calc({value} * -1)"),
        Some("angle") => value.clone(),
        _ if negative => return Out::Skip,
        _ => value.clone(),
      };
      return Out::Nodes(vec![
        decl("--tw-gradient-position", value.clone()),
        decl("background-image", format!("linear-gradient(var(--tw-gradient-stops,{value}))")),
      ]);
    }
    UtilityValue::Named { value, .. } => value,
  };
  let value = match linear_gradient_direction(value).filter(|_| !negative) {
    Some(direction) => direction.to_owned(),
    None if is_positive_integer(value) && negative => format!("calc({value}deg * -1)"),
    None if is_positive_integer(value) => format!("{value}deg"),
    None => return Out::Skip,
  };
  let interpolation = interpolation_method(candidate.modifier());
  Out::Nodes(vec![
    decl("--tw-gradient-position", value.clone()),
    rule(
      "@supports (background-image: linear-gradient(in lab, red, red))",
      vec![decl("--tw-gradient-position", format!("{value} {interpolation}"))],
    )
    .into(),
    decl("background-image", "linear-gradient(var(--tw-gradient-stops))"),
  ])
}

/// `handleBgConic`
fn bg_conic(candidate: &Candidate, negative: bool) -> Out {
  if let Some(UtilityValue::Arbitrary { value, .. }) = candidate.value() {
    if candidate.modifier().is_some() {
      return Out::Skip;
    }
    return Out::Nodes(vec![
      decl("--tw-gradient-position", value.clone()),
      decl("background-image", format!("conic-gradient(var(--tw-gradient-stops,{value}))")),
    ]);
  }
  let interpolation = interpolation_method(candidate.modifier());
  let Some(value) = candidate.named_value() else {
    return Out::Nodes(vec![
      decl("--tw-gradient-position", interpolation),
      decl("background-image", "conic-gradient(var(--tw-gradient-stops))"),
    ]);
  };
  if !is_positive_integer(value) {
    return Out::Skip;
  }
  let value = match negative {
    true => format!("calc({value}deg * -1)"),
    false => format!("{value}deg"),
  };
  Out::Nodes(vec![
    decl("--tw-gradient-position", format!("from {value} {interpolation}")),
    decl("background-image", "conic-gradient(var(--tw-gradient-stops))"),
  ])
}

fn gradient_stop_properties() -> Node {
  at_root(vec![
    property("--tw-gradient-position", None, None),
    property("--tw-gradient-from", Some("#0000"), Some("<color>")),
    property("--tw-gradient-via", Some("#0000"), Some("<color>")),
    property("--tw-gradient-to", Some("#0000"), Some("<color>")),
    property("--tw-gradient-stops", None, None),
    property("--tw-gradient-via-stops", None, None),
    property("--tw-gradient-from-position", Some("0%"), Some("<length-percentage>")),
    property("--tw-gradient-via-position", Some("50%"), Some("<length-percentage>")),
    property("--tw-gradient-to-position", Some("100%"), Some("<length-percentage>")),
  ])
}

/// `gradientStopUtility`
fn gradient_stop_utility(
  utilities: &mut Utilities,
  root: &str,
  color: impl Fn(&str) -> Vec<Node> + Send + Sync + 'static,
  position: &'static str,
) {
  let position =
    move |value: &str| Out::Nodes(vec![gradient_stop_properties(), decl(position, value)]);
  utilities.add_functional(
    root,
    move |candidate, design| {
      let theme = &design.theme;
      let Some(value) = candidate.value() else { return Out::Skip };
      if let UtilityValue::Arbitrary { data_type, value } = value {
        let kind = type_of(
          data_type.as_deref(),
          value,
          &[DataType::Color, DataType::Length, DataType::Percentage],
        );
        return match kind.as_deref() {
          Some("length" | "percentage") => match candidate.modifier() {
            Some(_) => Out::Skip,
            None => position(value),
          },
          _ => match as_color(value, candidate.modifier(), theme) {
            Some(value) => Out::Nodes(color(&value)),
            None => Out::Skip,
          },
        };
      }
      if let Some(value) =
        truthy(resolve_theme_color(candidate, theme, &["--background-color", "--color"]))
      {
        return Out::Nodes(color(&value));
      }
      if candidate.modifier().is_some() {
        return Out::Skip;
      }
      let named = candidate.named_value().unwrap_or_default();
      if let Some(value) = truthy(theme.resolve(Some(named), &["--gradient-color-stop-positions"]))
      {
        return position(&value);
      }
      if named.strip_suffix('%').is_some_and(is_positive_integer) {
        return position(named);
      }
      Out::Skip
    },
    &[],
  );
}

fn register_backgrounds(utilities: &mut Utilities) {
  static_decls(utilities, "bg-auto", &[("background-size", "auto")]);
  static_decls(utilities, "bg-cover", &[("background-size", "cover")]);
  static_decls(utilities, "bg-contain", &[("background-size", "contain")]);
  functional_utility(
    utilities,
    "bg-size",
    Functional::new(&[], |value, _, _| {
      (!value.is_empty()).then(|| vec![decl("background-size", value)])
    }),
  );

  static_decls(utilities, "bg-fixed", &[("background-attachment", "fixed")]);
  static_decls(utilities, "bg-local", &[("background-attachment", "local")]);
  static_decls(utilities, "bg-scroll", &[("background-attachment", "scroll")]);

  for (name, value) in [
    ("bg-top", "top"),
    ("bg-top-left", "left top"),
    ("bg-top-right", "right top"),
    ("bg-bottom", "bottom"),
    ("bg-bottom-left", "left bottom"),
    ("bg-bottom-right", "right bottom"),
    ("bg-left", "left"),
    ("bg-right", "right"),
    ("bg-center", "center"),
  ] {
    static_decls(utilities, name, &[("background-position", value)]);
  }
  functional_utility(
    utilities,
    "bg-position",
    Functional::new(&[], |value, _, _| {
      (!value.is_empty()).then(|| vec![decl("background-position", value)])
    }),
  );

  for (name, value) in [
    ("bg-repeat", "repeat"),
    ("bg-no-repeat", "no-repeat"),
    ("bg-repeat-x", "repeat-x"),
    ("bg-repeat-y", "repeat-y"),
    ("bg-repeat-round", "round"),
    ("bg-repeat-space", "space"),
  ] {
    static_decls(utilities, name, &[("background-repeat", value)]);
  }

  static_decls(utilities, "bg-none", &[("background-image", "none")]);

  utilities.add_functional("-bg-linear", |candidate, _| bg_linear(candidate, true), &[]);
  utilities.add_functional("bg-linear", |candidate, _| bg_linear(candidate, false), &[]);
  utilities.add_functional("-bg-conic", |candidate, _| bg_conic(candidate, true), &[]);
  utilities.add_functional("bg-conic", |candidate, _| bg_conic(candidate, false), &[]);

  utilities.add_functional(
    "bg-radial",
    |candidate, _| match candidate.value() {
      None => Out::Nodes(vec![
        decl("--tw-gradient-position", interpolation_method(candidate.modifier())),
        decl("background-image", "radial-gradient(var(--tw-gradient-stops))"),
      ]),
      Some(UtilityValue::Arbitrary { value, .. }) => match candidate.modifier() {
        Some(_) => Out::Skip,
        None => Out::Nodes(vec![
          decl("--tw-gradient-position", value.clone()),
          decl("background-image", format!("radial-gradient(var(--tw-gradient-stops,{value}))")),
        ]),
      },
      Some(UtilityValue::Named { .. }) => Out::Skip,
    },
    &[],
  );

  utilities.add_functional(
    "bg",
    |candidate, design| {
      let theme = &design.theme;
      let Some(value) = candidate.value() else { return Out::Skip };
      if let UtilityValue::Arbitrary { data_type, value } = value {
        let kind = type_of(
          data_type.as_deref(),
          value,
          &[
            DataType::Image,
            DataType::Color,
            DataType::Percentage,
            DataType::Position,
            DataType::BgSize,
            DataType::Length,
            DataType::Url,
          ],
        );
        let property = match kind.as_deref() {
          Some("percentage" | "position") => "background-position",
          Some("bg-size" | "length" | "size") => "background-size",
          Some("image" | "url") => "background-image",
          _ => {
            return match as_color(value, candidate.modifier(), theme) {
              Some(value) => Out::Nodes(vec![decl("background-color", value)]),
              None => Out::Skip,
            };
          }
        };
        return match candidate.modifier() {
          Some(_) => Out::Skip,
          None => Out::Nodes(vec![decl(property, value.clone())]),
        };
      }
      if let Some(value) =
        truthy(resolve_theme_color(candidate, theme, &["--background-color", "--color"]))
      {
        return Out::Nodes(vec![decl("background-color", value)]);
      }
      if candidate.modifier().is_some() {
        return Out::Skip;
      }
      let named = candidate.named_value().unwrap_or_default();
      match truthy(theme.resolve(Some(named), &["--background-image"])) {
        Some(value) => Out::Nodes(vec![decl("background-image", value)]),
        None => Out::Skip,
      }
    },
    &[],
  );

  let stops = "var(--tw-gradient-via-stops, var(--tw-gradient-position), var(--tw-gradient-from) var(--tw-gradient-from-position), var(--tw-gradient-to) var(--tw-gradient-to-position))";
  gradient_stop_utility(
    utilities,
    "from",
    move |value| {
      vec![
        gradient_stop_properties(),
        decl("--tw-sort", "--tw-gradient-from"),
        decl("--tw-gradient-from", value),
        decl("--tw-gradient-stops", stops),
      ]
    },
    "--tw-gradient-from-position",
  );
  static_decls(utilities, "via-none", &[("--tw-gradient-via-stops", "initial")]);
  gradient_stop_utility(
    utilities,
    "via",
    |value| {
      vec![
        gradient_stop_properties(),
        decl("--tw-sort", "--tw-gradient-via"),
        decl("--tw-gradient-via", value),
        decl(
          "--tw-gradient-via-stops",
          "var(--tw-gradient-position), var(--tw-gradient-from) var(--tw-gradient-from-position), var(--tw-gradient-via) var(--tw-gradient-via-position), var(--tw-gradient-to) var(--tw-gradient-to-position)",
        ),
        decl("--tw-gradient-stops", "var(--tw-gradient-via-stops)"),
      ]
    },
    "--tw-gradient-via-position",
  );
  gradient_stop_utility(
    utilities,
    "to",
    move |value| {
      vec![
        gradient_stop_properties(),
        decl("--tw-sort", "--tw-gradient-to"),
        decl("--tw-gradient-to", value),
        decl("--tw-gradient-stops", stops),
      ]
    },
    "--tw-gradient-to-position",
  );
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn sorts_breakpoints() {
    let mut breakpoints = vec!["64rem".to_owned(), "40rem".to_owned(), "600px".to_owned()];
    sort_by(&mut breakpoints, |a, z| compare_breakpoints(a, z));
    assert_eq!(breakpoints, ["600px", "40rem", "64rem"]);
  }

  #[test]
  fn finds_zero_spaces() {
    assert!(is_zero_space("0"));
    assert!(is_zero_space("0px"));
    assert!(is_zero_space("--spacing(-0)"));
    assert!(!is_zero_space("1px"));
    assert!(!is_zero_space("0foo"));
  }

  fn design() -> Design {
    let mut theme = Theme::default();
    for (key, value) in [
      ("--spacing", "0.25rem"),
      ("--color-red-500", "red"),
      ("--breakpoint-sm", "40rem"),
      ("--breakpoint-md", "48rem"),
      ("--radius-lg", "0.5rem"),
    ] {
      theme.add(key, value, crate::tailwind::theme::options::NONE).unwrap();
    }
    Design::new(theme)
  }

  fn properties(design: &Design, class: &str) -> Option<(Vec<&'static str>, u32)> {
    let key = design.key(class)?;
    let order = &crate::tailwind::order::PROPERTY_ORDER;
    Some((key.properties.iter().map(|it| order[*it as usize]).collect(), key.count))
  }

  #[test]
  fn compiles_utilities() {
    let design = design();
    assert_eq!(properties(&design, "m-4"), Some((vec!["margin"], 1)));
    assert_eq!(properties(&design, "-mt-4"), Some((vec!["margin-top"], 1)));
    assert_eq!(properties(&design, "z-10"), Some((vec!["z-index"], 1)));
    assert_eq!(properties(&design, "w-1/2"), Some((vec!["width"], 1)));
    assert_eq!(properties(&design, "size-4").map(|it| it.1), Some(3));
    assert_eq!(properties(&design, "bg-red-500"), Some((vec!["background-color"], 1)));
    assert!(properties(&design, "bg-red-500/50").is_some());
    assert!(properties(&design, "bg-red-500/abc").is_none());
    assert!(properties(&design, "bg-blue-500").is_none());
    assert_eq!(properties(&design, "bg-[12px]"), Some((vec!["background-position"], 1)));
    assert_eq!(properties(&design, "bg-[length:12px]"), Some((vec!["background-size"], 1)));
    assert_eq!(properties(&design, "border-2").map(|it| it.1), Some(2));
    assert_eq!(properties(&design, "rounded-lg"), Some((vec!["border-radius"], 1)));
    assert_eq!(properties(&design, "container").map(|it| it.1), Some(4));
    assert!(properties(&design, "col-span").is_none());
    assert_eq!(properties(&design, "space-x-4").map(|it| it.1), Some(4));
    assert!(properties(&design, "-rotate-45").is_some());
    assert!(properties(&design, "start-4").is_some());
    assert!(properties(&design, "flex-grow").is_some());
  }

  #[test]
  fn parses_floats() {
    assert_eq!(parse_float("40rem"), 40.0);
    assert_eq!(parse_float(".5x"), 0.5);
    assert!(parse_float("calc(1px)").is_nan());
  }
}
