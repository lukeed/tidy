//! The `mask-*` utilities of `createUtilities`.

use super::helpers::{DefaultValue, Functional, functional_utility, static_decls};
use super::{Out, Utilities, as_color, resolve_theme_color};
use crate::tailwind::ast::{Node, at_root, decl, property};
use crate::tailwind::candidate::UtilityValue;
use crate::tailwind::design::Design;
use crate::tailwind::infer::{
  DataType, infer_data_type, is_multiple_of_quarter, is_positive_integer,
};

/// The name of a type hint, or of the type that Tailwind infers for `value`.
pub(super) fn type_of(hint: Option<&str>, value: &str, types: &[DataType]) -> Option<String> {
  if let Some(hint) = hint {
    return Some(hint.to_owned());
  }
  let name = match infer_data_type(value, types)? {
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
  };
  Some(name.to_owned())
}

/// JavaScript's `value.slice(0, -1)`.
pub(super) fn without_last(value: &str) -> &str {
  value.char_indices().last().map_or("", |(at, _)| &value[..at])
}

const MASK_IMAGE: &str = "var(--tw-mask-linear), var(--tw-mask-radial), var(--tw-mask-conic)";

fn properties(list: &[(&str, &str)]) -> Node {
  at_root(list.iter().map(|(name, initial)| property(name, Some(initial), None)).collect())
}

/// `maskPropertiesGradient`
fn gradient() -> Node {
  properties(&[
    ("--tw-mask-linear", "linear-gradient(#fff, #fff)"),
    ("--tw-mask-radial", "linear-gradient(#fff, #fff)"),
    ("--tw-mask-conic", "linear-gradient(#fff, #fff)"),
  ])
}

/// `maskPropertiesEdge`
fn edge() -> Node {
  properties(&[
    ("--tw-mask-left", "linear-gradient(#fff, #fff)"),
    ("--tw-mask-right", "linear-gradient(#fff, #fff)"),
    ("--tw-mask-bottom", "linear-gradient(#fff, #fff)"),
    ("--tw-mask-top", "linear-gradient(#fff, #fff)"),
  ])
}

/// `maskPropertiesLinear`
fn linear() -> Node {
  properties(&[
    ("--tw-mask-linear-position", "0deg"),
    ("--tw-mask-linear-from-position", "0%"),
    ("--tw-mask-linear-to-position", "100%"),
    ("--tw-mask-linear-from-color", "black"),
    ("--tw-mask-linear-to-color", "transparent"),
  ])
}

/// `maskPropertiesRadial`
fn radial() -> Node {
  properties(&[
    ("--tw-mask-radial-from-position", "0%"),
    ("--tw-mask-radial-to-position", "100%"),
    ("--tw-mask-radial-from-color", "black"),
    ("--tw-mask-radial-to-color", "transparent"),
    ("--tw-mask-radial-shape", "ellipse"),
    ("--tw-mask-radial-size", "farthest-corner"),
    ("--tw-mask-radial-position", "center"),
  ])
}

/// `maskPropertiesConic`
fn conic() -> Node {
  properties(&[
    ("--tw-mask-conic-position", "0deg"),
    ("--tw-mask-conic-from-position", "0%"),
    ("--tw-mask-conic-to-position", "100%"),
    ("--tw-mask-conic-from-color", "black"),
    ("--tw-mask-conic-to-color", "transparent"),
  ])
}

/// `maskStopUtility`: a color stop, or a position, of a mask gradient.
fn mask_stop(
  utilities: &mut Utilities,
  root: &str,
  color: impl Fn(&str) -> Vec<Node> + Send + Sync + 'static,
  position: impl Fn(&str) -> Vec<Node> + Send + Sync + 'static,
) {
  utilities.add_functional(
    root,
    move |candidate, design: &Design| {
      let theme = &design.theme;
      let modifier = candidate.modifier();
      match candidate.value() {
        None => Out::Skip,
        Some(UtilityValue::Arbitrary { data_type, value }) => {
          let kind = type_of(
            data_type.as_deref(),
            value,
            &[DataType::Length, DataType::Percentage, DataType::Color],
          );
          match kind.as_deref() {
            Some("color") => match as_color(value, modifier, theme) {
              Some(value) => Out::Nodes(color(&value)),
              None => Out::Skip,
            },
            Some("percentage") => {
              if modifier.is_some() || !is_positive_integer(without_last(value)) {
                return Out::Skip;
              }
              Out::Nodes(position(value))
            }
            _ if modifier.is_some() => Out::Skip,
            _ => Out::Nodes(position(value)),
          }
        }
        Some(UtilityValue::Named { value, .. }) => {
          if let Some(found) =
            resolve_theme_color(candidate, theme, &["--background-color", "--color"])
              .filter(|it| !it.is_empty())
          {
            return Out::Nodes(color(&found));
          }
          if modifier.is_some() {
            return Out::Skip;
          }
          match infer_data_type(value, &[DataType::Number, DataType::Percentage]) {
            Some(DataType::Number) => {
              if theme.resolve(None, &["--spacing"]).is_none_or(|it| it.is_empty())
                || !is_multiple_of_quarter(value)
              {
                return Out::Skip;
              }
              Out::Nodes(position(&format!("--spacing({value})")))
            }
            Some(DataType::Percentage) => match is_positive_integer(without_last(value)) {
              true => Out::Nodes(position(value)),
              false => Out::Skip,
            },
            _ => Out::Skip,
          }
        }
      }
    },
    &[],
  );
}

/// `maskEdgeUtility`
fn mask_edge(utilities: &mut Utilities, name: &str, stop: &'static str, edges: [bool; 4]) {
  let nodes = move |value: &str, kind: &str| {
    let mut nodes = vec![
      gradient(),
      edge(),
      decl("mask-image", MASK_IMAGE),
      decl("mask-composite", "intersect"),
      decl(
        "--tw-mask-linear",
        "var(--tw-mask-left), var(--tw-mask-right), var(--tw-mask-bottom), var(--tw-mask-top)",
      ),
    ];
    for (side, &on) in ["top", "right", "bottom", "left"].iter().zip(&edges) {
      if !on {
        continue;
      }
      nodes.push(decl(
        format!("--tw-mask-{side}"),
        format!(
          "linear-gradient(to {side}, var(--tw-mask-{side}-from-color) var(--tw-mask-{side}-from-position), var(--tw-mask-{side}-to-color) var(--tw-mask-{side}-to-position))"
        ),
      ));
      nodes.push(at_root(vec![
        property(&format!("--tw-mask-{side}-from-position"), Some("0%"), None),
        property(&format!("--tw-mask-{side}-to-position"), Some("100%"), None),
        property(&format!("--tw-mask-{side}-from-color"), Some("black"), None),
        property(&format!("--tw-mask-{side}-to-color"), Some("transparent"), None),
      ]));
      nodes.push(decl(format!("--tw-mask-{side}-{stop}-{kind}"), value));
    }
    nodes
  };
  mask_stop(
    utilities,
    name,
    move |value| nodes(value, "color"),
    move |value| nodes(value, "position"),
  );
}

/// The stop utilities of one gradient: `mask-linear-from`, `mask-linear-to`, and so on.
fn gradient_stops(
  utilities: &mut Utilities,
  kind: &'static str,
  stops: &'static str,
  properties: fn() -> Node,
) {
  for stop in ["from", "to"] {
    let nodes = move |value: &str, what: &str| {
      vec![
        gradient(),
        properties(),
        decl("mask-image", MASK_IMAGE),
        decl("mask-composite", "intersect"),
        decl(format!("--tw-mask-{kind}-stops"), stops),
        decl(format!("--tw-mask-{kind}"), format!("{kind}-gradient(var(--tw-mask-{kind}-stops))")),
        decl(format!("--tw-mask-{kind}-{stop}-{what}"), value),
      ]
    };
    mask_stop(
      utilities,
      &format!("mask-{kind}-{stop}"),
      move |value| nodes(value, "color"),
      move |value| nodes(value, "position"),
    );
  }
}

/// The angle of `mask-linear-*` and `mask-conic-*`.
fn angle(
  utilities: &mut Utilities,
  kind: &'static str,
  properties: fn() -> Node,
  image: &'static str,
) {
  let desc = Functional::new(&[], move |value, _, _| {
    Some(vec![
      gradient(),
      properties(),
      decl("mask-image", MASK_IMAGE),
      decl("mask-composite", "intersect"),
      decl(format!("--tw-mask-{kind}"), image),
      decl(format!("--tw-mask-{kind}-position"), value),
    ])
  })
  .default_value(DefaultValue::Null)
  .negative()
  .bare(|bare, _| {
    if !is_positive_integer(bare.value) {
      return None;
    }
    Some(match bare.value {
      "0" => "0deg".to_owned(),
      "1" => "1deg".to_owned(),
      value => format!("calc(1deg * {value})"),
    })
  })
  .negative_bare(|bare, _| {
    if !is_positive_integer(bare.value) {
      return None;
    }
    Some(match bare.value {
      "0" => "0deg".to_owned(),
      "1" => "-1deg".to_owned(),
      value => format!("calc(1deg * -{value})"),
    })
  });
  functional_utility(utilities, &format!("mask-{kind}"), desc);
}

pub(super) fn register(utilities: &mut Utilities) {
  static_decls(utilities, "mask-none", &[("mask-image", "none")]);
  utilities.add_functional(
    "mask",
    |candidate, _| {
      let Some(UtilityValue::Arbitrary { data_type, value }) = candidate.value() else {
        return Out::Skip;
      };
      if candidate.modifier().is_some() {
        return Out::Skip;
      }
      let types = [
        DataType::Image,
        DataType::Percentage,
        DataType::Position,
        DataType::BgSize,
        DataType::Length,
        DataType::Url,
      ];
      match type_of(data_type.as_deref(), value, &types).as_deref() {
        Some("percentage" | "position") => Out::Nodes(vec![decl("mask-position", value.as_str())]),
        Some("bg-size" | "length" | "size") => Out::Nodes(vec![decl("mask-size", value.as_str())]),
        _ => Out::Nodes(vec![decl("mask-image", value.as_str())]),
      }
    },
    &[],
  );
  for (name, value) in
    [("add", "add"), ("subtract", "subtract"), ("intersect", "intersect"), ("exclude", "exclude")]
  {
    static_decls(utilities, &format!("mask-{name}"), &[("mask-composite", value)]);
  }
  for (name, value) in [("alpha", "alpha"), ("luminance", "luminance"), ("match", "match-source")] {
    static_decls(utilities, &format!("mask-{name}"), &[("mask-mode", value)]);
  }
  static_decls(utilities, "mask-type-alpha", &[("mask-type", "alpha")]);
  static_decls(utilities, "mask-type-luminance", &[("mask-type", "luminance")]);
  for value in ["auto", "cover", "contain"] {
    static_decls(utilities, &format!("mask-{value}"), &[("mask-size", value)]);
  }
  let size =
    Functional::new(&[], |value, _, _| (!value.is_empty()).then(|| vec![decl("mask-size", value)]));
  functional_utility(utilities, "mask-size", size);
  for (name, value) in [
    ("top", "top"),
    ("top-left", "left top"),
    ("top-right", "right top"),
    ("bottom", "bottom"),
    ("bottom-left", "left bottom"),
    ("bottom-right", "right bottom"),
    ("left", "left"),
    ("right", "right"),
    ("center", "center"),
  ] {
    static_decls(utilities, &format!("mask-{name}"), &[("mask-position", value)]);
  }
  let position = Functional::new(&[], |value, _, _| {
    (!value.is_empty()).then(|| vec![decl("mask-position", value)])
  });
  functional_utility(utilities, "mask-position", position);
  for (name, value) in [
    ("repeat", "repeat"),
    ("no-repeat", "no-repeat"),
    ("repeat-x", "repeat-x"),
    ("repeat-y", "repeat-y"),
    ("repeat-round", "round"),
    ("repeat-space", "space"),
  ] {
    static_decls(utilities, &format!("mask-{name}"), &[("mask-repeat", value)]);
  }
  for (name, value) in [
    ("clip-border", "border-box"),
    ("clip-padding", "padding-box"),
    ("clip-content", "content-box"),
    ("clip-fill", "fill-box"),
    ("clip-stroke", "stroke-box"),
    ("clip-view", "view-box"),
    ("no-clip", "no-clip"),
  ] {
    static_decls(utilities, &format!("mask-{name}"), &[("mask-clip", value)]);
  }
  for (name, value) in [
    ("border", "border-box"),
    ("padding", "padding-box"),
    ("content", "content-box"),
    ("fill", "fill-box"),
    ("stroke", "stroke-box"),
    ("view", "view-box"),
  ] {
    static_decls(utilities, &format!("mask-origin-{name}"), &[("mask-origin", value)]);
  }
  for (name, stop, edges) in [
    ("mask-x-from", "from", [false, true, false, true]),
    ("mask-x-to", "to", [false, true, false, true]),
    ("mask-y-from", "from", [true, false, true, false]),
    ("mask-y-to", "to", [true, false, true, false]),
    ("mask-t-from", "from", [true, false, false, false]),
    ("mask-t-to", "to", [true, false, false, false]),
    ("mask-r-from", "from", [false, true, false, false]),
    ("mask-r-to", "to", [false, true, false, false]),
    ("mask-b-from", "from", [false, false, true, false]),
    ("mask-b-to", "to", [false, false, true, false]),
    ("mask-l-from", "from", [false, false, false, true]),
    ("mask-l-to", "to", [false, false, false, true]),
  ] {
    mask_edge(utilities, name, stop, edges);
  }
  angle(
    utilities,
    "linear",
    linear,
    "linear-gradient(var(--tw-mask-linear-stops, var(--tw-mask-linear-position)))",
  );
  gradient_stops(
    utilities,
    "linear",
    "var(--tw-mask-linear-position), var(--tw-mask-linear-from-color) var(--tw-mask-linear-from-position), var(--tw-mask-linear-to-color) var(--tw-mask-linear-to-position)",
    linear,
  );
  for (name, property, value) in [
    ("circle", "--tw-mask-radial-shape", "circle"),
    ("ellipse", "--tw-mask-radial-shape", "ellipse"),
    ("radial-closest-side", "--tw-mask-radial-size", "closest-side"),
    ("radial-farthest-side", "--tw-mask-radial-size", "farthest-side"),
    ("radial-closest-corner", "--tw-mask-radial-size", "closest-corner"),
    ("radial-farthest-corner", "--tw-mask-radial-size", "farthest-corner"),
    ("radial-at-top", "--tw-mask-radial-position", "top"),
    ("radial-at-top-left", "--tw-mask-radial-position", "top left"),
    ("radial-at-top-right", "--tw-mask-radial-position", "top right"),
    ("radial-at-bottom", "--tw-mask-radial-position", "bottom"),
    ("radial-at-bottom-left", "--tw-mask-radial-position", "bottom left"),
    ("radial-at-bottom-right", "--tw-mask-radial-position", "bottom right"),
    ("radial-at-left", "--tw-mask-radial-position", "left"),
    ("radial-at-right", "--tw-mask-radial-position", "right"),
    ("radial-at-center", "--tw-mask-radial-position", "center"),
  ] {
    static_decls(utilities, &format!("mask-{name}"), &[(property, value)]);
  }
  let at = Functional::new(&[], |value, _, _| Some(vec![decl("--tw-mask-radial-position", value)]))
    .default_value(DefaultValue::Null);
  functional_utility(utilities, "mask-radial-at", at);
  let radial_size = Functional::new(&[], |value, _, _| {
    Some(vec![
      gradient(),
      radial(),
      decl("mask-image", MASK_IMAGE),
      decl("mask-composite", "intersect"),
      decl(
        "--tw-mask-radial",
        "radial-gradient(var(--tw-mask-radial-stops, var(--tw-mask-radial-size)))",
      ),
      decl("--tw-mask-radial-size", value),
    ])
  })
  .default_value(DefaultValue::Null);
  functional_utility(utilities, "mask-radial", radial_size);
  gradient_stops(
    utilities,
    "radial",
    "var(--tw-mask-radial-shape) var(--tw-mask-radial-size) at var(--tw-mask-radial-position), var(--tw-mask-radial-from-color) var(--tw-mask-radial-from-position), var(--tw-mask-radial-to-color) var(--tw-mask-radial-to-position)",
    radial,
  );
  angle(
    utilities,
    "conic",
    conic,
    "conic-gradient(var(--tw-mask-conic-stops, var(--tw-mask-conic-position)))",
  );
  gradient_stops(
    utilities,
    "conic",
    "from var(--tw-mask-conic-position), var(--tw-mask-conic-from-color) var(--tw-mask-conic-from-position), var(--tw-mask-conic-to-color) var(--tw-mask-conic-to-position)",
    conic,
  );
}
