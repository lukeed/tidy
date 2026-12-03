//! Tailwind's `inferDataType` and `isColor`: what kind of CSS value an arbitrary value is.

use super::value::{has_math_fn, is_js_space, segment};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DataType {
  Color,
  Length,
  Percentage,
  Ratio,
  Number,
  Integer,
  Url,
  Position,
  BgSize,
  LineWidth,
  Image,
  FamilyName,
  GenericName,
  AbsoluteSize,
  RelativeSize,
  Angle,
  Vector,
}

impl DataType {
  /// The name that a type hint uses: `bg-[length:..]`.
  pub(crate) fn of(name: &str) -> Option<DataType> {
    Some(match name {
      "color" => DataType::Color,
      "length" => DataType::Length,
      "percentage" => DataType::Percentage,
      "ratio" => DataType::Ratio,
      "number" => DataType::Number,
      "integer" => DataType::Integer,
      "url" => DataType::Url,
      "position" => DataType::Position,
      "bg-size" => DataType::BgSize,
      "line-width" => DataType::LineWidth,
      "image" => DataType::Image,
      "family-name" => DataType::FamilyName,
      "generic-name" => DataType::GenericName,
      "absolute-size" => DataType::AbsoluteSize,
      "relative-size" => DataType::RelativeSize,
      "angle" => DataType::Angle,
      "vector" => DataType::Vector,
      _ => return None,
    })
  }

  fn matches(self, value: &str) -> bool {
    match self {
      DataType::Color => is_color(value),
      DataType::Length => is_length(value),
      DataType::Percentage => is_percentage(value),
      DataType::Ratio => is_fraction(value),
      DataType::Number => is_number(value),
      DataType::Integer => is_positive_integer(value),
      DataType::Url => is_url(value),
      DataType::Position => is_background_position(value),
      DataType::BgSize => is_background_size(value),
      DataType::LineWidth => is_line_width(value),
      DataType::Image => is_image(value),
      DataType::FamilyName => is_family_name(value),
      DataType::GenericName => is_generic_name(value),
      DataType::AbsoluteSize => is_absolute_size(value),
      DataType::RelativeSize => matches!(value, "larger" | "smaller"),
      DataType::Angle => matches_number_then(value, |rest| ANGLE_UNITS.contains(&rest)),
      DataType::Vector => is_vector(value),
    }
  }
}

/// The first of `types` that `value` is.
pub(crate) fn infer_data_type(value: &str, types: &[DataType]) -> Option<DataType> {
  if value.starts_with("var(") {
    return None;
  }
  types.iter().copied().find(|it| it.matches(value))
}

fn is_url(value: &str) -> bool {
  value.starts_with("url(")
    && value.ends_with(')')
    && !value[4..].contains(['\n', '\r', '\u{2028}', '\u{2029}'])
}

fn is_line_width(value: &str) -> bool {
  segment(value, b' ')
    .into_iter()
    .all(|it| is_length(it) || is_number(it) || matches!(it, "thin" | "medium" | "thick"))
}

fn is_image(value: &str) -> bool {
  let mut count = 0;
  for part in segment(value, b',') {
    if part.starts_with("var(") {
      continue;
    }
    let gradient = part.strip_prefix("repeating-").unwrap_or(part);
    let is_gradient = ["conic", "linear", "radial"]
      .iter()
      .any(|it| gradient.strip_prefix(it).is_some_and(|rest| rest.starts_with("-gradient(")));
    let is_image_function =
      ["element(", "image(", "cross-fade(", "image-set("].iter().any(|it| part.starts_with(it));
    if !(is_url(part) || is_gradient || is_image_function) {
      return false;
    }
    count += 1;
  }
  count > 0
}

fn is_generic_name(value: &str) -> bool {
  matches!(
    value,
    "serif"
      | "sans-serif"
      | "monospace"
      | "cursive"
      | "fantasy"
      | "system-ui"
      | "ui-serif"
      | "ui-sans-serif"
      | "ui-monospace"
      | "ui-rounded"
      | "math"
      | "emoji"
      | "fangsong"
  )
}

fn is_family_name(value: &str) -> bool {
  let mut count = 0;
  for part in segment(value, b',') {
    if part.as_bytes().first().is_some_and(u8::is_ascii_digit) {
      return false;
    }
    if !part.starts_with("var(") {
      count += 1;
    }
  }
  count > 0
}

fn is_absolute_size(value: &str) -> bool {
  matches!(
    value,
    "xx-small" | "x-small" | "small" | "medium" | "large" | "x-large" | "xx-large" | "xxx-large"
  )
}

/// The ends of the matches of `[+-]?\d*\.?\d+(?:[eE][+-]?\d+)?` at the start of `text`, longest last.
fn number_ends(text: &[u8]) -> Vec<usize> {
  let mut at = usize::from(matches!(text.first(), Some(b'+' | b'-')));
  let digits = |from: usize| text[from..].iter().take_while(|it| it.is_ascii_digit()).count();
  let whole = digits(at);
  at += whole;
  let mut ends = Vec::new();
  if text.get(at) == Some(&b'.') && digits(at + 1) > 0 {
    at += 1 + digits(at + 1);
  } else if whole == 0 {
    return ends;
  }
  ends.push(at);
  if matches!(text.get(at), Some(b'e' | b'E')) {
    let sign = usize::from(matches!(text.get(at + 1), Some(b'+' | b'-')));
    let exponent = digits(at + 1 + sign);
    if exponent > 0 {
      ends.push(at + 1 + sign + exponent);
    }
  }
  ends
}

/// True if `value` is a number followed by text that `rest` accepts.
fn matches_number_then(value: &str, rest: impl Fn(&str) -> bool) -> bool {
  number_ends(value.as_bytes()).into_iter().any(|end| rest(&value[end..]))
}

fn is_number(value: &str) -> bool {
  matches_number_then(value, str::is_empty) || has_math_fn(value)
}

fn is_percentage(value: &str) -> bool {
  matches_number_then(value, |rest| rest == "%") || has_math_fn(value)
}

fn is_fraction(value: &str) -> bool {
  let is_ratio = matches_number_then(value, |rest| {
    let rest = rest.trim_start_matches(is_js_space);
    rest
      .strip_prefix('/')
      .is_some_and(|rest| matches_number_then(rest.trim_start_matches(is_js_space), str::is_empty))
  });
  is_ratio || has_math_fn(value)
}

const LENGTH_UNITS: [&str; 49] = [
  "cm", "mm", "Q", "in", "pc", "pt", "px", "em", "ex", "ch", "cap", "ic", "rem", "rex", "rch",
  "rcap", "ric", "lh", "rlh", "vw", "vh", "vmin", "vmax", "vb", "vi", "svw", "svh", "svi", "svb",
  "svmin", "svmax", "lvw", "lvh", "lvi", "lvb", "lvmin", "lvmax", "dvw", "dvh", "dvi", "dvb",
  "dvmin", "dvmax", "cqw", "cqh", "cqi", "cqb", "cqmin", "cqmax",
];

const ANGLE_UNITS: [&str; 4] = ["deg", "rad", "grad", "turn"];

/// `isLength`
pub(crate) fn is_length(value: &str) -> bool {
  let is_spacing = value.len() >= 10 && value[..10].eq_ignore_ascii_case("--spacing(");
  matches_number_then(value, |rest| LENGTH_UNITS.contains(&rest))
    || is_spacing
    || has_math_fn(value)
}

fn is_background_position(value: &str) -> bool {
  let mut count = 0;
  for part in segment(value, b' ') {
    if matches!(part, "center" | "top" | "right" | "bottom" | "left") {
      count += 1;
    } else if part.starts_with("var(") {
      continue;
    } else if is_length(part) || is_percentage(part) {
      count += 1;
    } else {
      return false;
    }
  }
  count > 0
}

fn is_background_size(value: &str) -> bool {
  let mut count = 0;
  for size in segment(value, b',') {
    if matches!(size, "cover" | "contain") {
      count += 1;
      continue;
    }
    let values = segment(size, b' ');
    if values.len() != 1 && values.len() != 2 {
      return false;
    }
    if values.iter().all(|it| *it == "auto" || is_length(it) || is_percentage(it)) {
      count += 1;
    }
  }
  count > 0
}

fn is_vector(value: &str) -> bool {
  let spaces = |rest: &str, next: &dyn Fn(&str) -> bool| {
    let trimmed = rest.trim_start_matches(' ');
    trimmed.len() < rest.len() && next(trimmed)
  };
  matches_number_then(value, |rest| {
    spaces(rest, &|rest| {
      matches_number_then(rest, |rest| {
        spaces(rest, &|rest| matches_number_then(rest, str::is_empty))
      })
    })
  })
}

/// What JavaScript's `String(Number(value))` is, for a finite number.
fn js_number(value: &str) -> Option<f64> {
  let number = value.parse::<f64>().ok()?;
  let is_canonical = number.is_finite()
    && number.abs() < 1e21
    && !value.starts_with(['+', '-'])
    && format!("{number}") == value;
  is_canonical.then_some(number)
}

/// `isPositiveInteger`
pub(crate) fn is_positive_integer(value: &str) -> bool {
  js_number(value).is_some_and(|it| it.fract() == 0.0 && it >= 0.0)
}

/// `isStrictPositiveInteger`
pub(crate) fn is_strict_positive_integer(value: &str) -> bool {
  js_number(value).is_some_and(|it| it.fract() == 0.0 && it > 0.0)
}

/// `isValidSpacingMultiplier` and `isValidOpacityValue`
pub(crate) fn is_multiple_of_quarter(value: &str) -> bool {
  js_number(value).is_some_and(|it| it >= 0.0 && it % 0.25 == 0.0)
}

const NAMED_COLORS: [&str; 169] = [
  "accentcolor",
  "accentcolortext",
  "activetext",
  "aliceblue",
  "antiquewhite",
  "aqua",
  "aquamarine",
  "azure",
  "beige",
  "bisque",
  "black",
  "blanchedalmond",
  "blue",
  "blueviolet",
  "brown",
  "burlywood",
  "buttonborder",
  "buttonface",
  "buttontext",
  "cadetblue",
  "canvas",
  "canvastext",
  "chartreuse",
  "chocolate",
  "coral",
  "cornflowerblue",
  "cornsilk",
  "crimson",
  "currentcolor",
  "cyan",
  "darkblue",
  "darkcyan",
  "darkgoldenrod",
  "darkgray",
  "darkgreen",
  "darkgrey",
  "darkkhaki",
  "darkmagenta",
  "darkolivegreen",
  "darkorange",
  "darkorchid",
  "darkred",
  "darksalmon",
  "darkseagreen",
  "darkslateblue",
  "darkslategray",
  "darkslategrey",
  "darkturquoise",
  "darkviolet",
  "deeppink",
  "deepskyblue",
  "dimgray",
  "dimgrey",
  "dodgerblue",
  "field",
  "fieldtext",
  "firebrick",
  "floralwhite",
  "forestgreen",
  "fuchsia",
  "gainsboro",
  "ghostwhite",
  "gold",
  "goldenrod",
  "gray",
  "graytext",
  "green",
  "greenyellow",
  "grey",
  "highlight",
  "highlighttext",
  "honeydew",
  "hotpink",
  "indianred",
  "indigo",
  "ivory",
  "khaki",
  "lavender",
  "lavenderblush",
  "lawngreen",
  "lemonchiffon",
  "lightblue",
  "lightcoral",
  "lightcyan",
  "lightgoldenrodyellow",
  "lightgray",
  "lightgreen",
  "lightgrey",
  "lightpink",
  "lightsalmon",
  "lightseagreen",
  "lightskyblue",
  "lightslategray",
  "lightslategrey",
  "lightsteelblue",
  "lightyellow",
  "lime",
  "limegreen",
  "linen",
  "linktext",
  "magenta",
  "mark",
  "marktext",
  "maroon",
  "mediumaquamarine",
  "mediumblue",
  "mediumorchid",
  "mediumpurple",
  "mediumseagreen",
  "mediumslateblue",
  "mediumspringgreen",
  "mediumturquoise",
  "mediumvioletred",
  "midnightblue",
  "mintcream",
  "mistyrose",
  "moccasin",
  "navajowhite",
  "navy",
  "oldlace",
  "olive",
  "olivedrab",
  "orange",
  "orangered",
  "orchid",
  "palegoldenrod",
  "palegreen",
  "paleturquoise",
  "palevioletred",
  "papayawhip",
  "peachpuff",
  "peru",
  "pink",
  "plum",
  "powderblue",
  "purple",
  "rebeccapurple",
  "red",
  "rosybrown",
  "royalblue",
  "saddlebrown",
  "salmon",
  "sandybrown",
  "seagreen",
  "seashell",
  "selecteditem",
  "selecteditemtext",
  "sienna",
  "silver",
  "skyblue",
  "slateblue",
  "slategray",
  "slategrey",
  "snow",
  "springgreen",
  "steelblue",
  "tan",
  "teal",
  "thistle",
  "tomato",
  "transparent",
  "turquoise",
  "violet",
  "visitedtext",
  "wheat",
  "white",
  "whitesmoke",
  "yellow",
  "yellowgreen",
];

const COLOR_FUNCTIONS: [&str; 13] = [
  "rgb(",
  "rgba(",
  "hsl(",
  "hsla(",
  "hwb(",
  "color(",
  "lab(",
  "lch(",
  "oklab(",
  "oklch(",
  "light-dark(",
  "color-mix(",
  "--alpha(",
];

/// `isColor`
pub(crate) fn is_color(value: &str) -> bool {
  let is_color_function = COLOR_FUNCTIONS.iter().any(|it| {
    value.len() >= it.len() && value.as_bytes()[..it.len()].eq_ignore_ascii_case(it.as_bytes())
  });
  value.starts_with('#') || is_color_function || is_named_color(value)
}

/// `isNamedColor`
pub(crate) fn is_named_color(value: &str) -> bool {
  NAMED_COLORS.binary_search(&value.to_lowercase().as_str()).is_ok()
}

/// JavaScript's `Number(value)`: NaN for text that isn't a number.
pub(crate) fn js_to_number(value: &str) -> f64 {
  let value = value.trim_matches(super::value::is_js_space);
  if value.is_empty() {
    return 0.0;
  }
  let radix = |prefix: &[&str], radix: u32| {
    let digits = prefix.iter().find_map(|it| value.strip_prefix(it))?;
    (!digits.is_empty())
      .then(|| u64::from_str_radix(digits, radix).map_or(f64::NAN, |it| it as f64))
  };
  if let Some(number) =
    radix(&["0x", "0X"], 16).or_else(|| radix(&["0o", "0O"], 8)).or_else(|| radix(&["0b", "0B"], 2))
  {
    return number;
  }
  let unsigned = value.strip_prefix(['+', '-']).unwrap_or(value);
  if unsigned == "Infinity" {
    return if value.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY };
  }
  let is_decimal = !unsigned.is_empty()
    && unsigned
      .bytes()
      .all(|it| it.is_ascii_digit() || matches!(it, b'.' | b'e' | b'E' | b'+' | b'-'))
    && unsigned.bytes().any(|it| it.is_ascii_digit());
  match is_decimal {
    true => value.parse::<f64>().unwrap_or(f64::NAN),
    false => f64::NAN,
  }
}

/// JavaScript's `String(number)`, for the numbers that CSS values hold.
pub(crate) fn js_number_text(number: f64) -> String {
  if number.is_nan() {
    return "NaN".into();
  }
  if number.is_infinite() {
    return if number > 0.0 { "Infinity" } else { "-Infinity" }.into();
  }
  if number == 0.0 {
    return "0".into();
  }
  format!("{number}")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn infers_types() {
    use DataType::*;
    assert_eq!(infer_data_type("12px", &[Color, Length]), Some(Length));
    assert_eq!(infer_data_type("#fff", &[Length, Color]), Some(Color));
    assert_eq!(infer_data_type("1e3px", &[Length]), Some(Length));
    assert_eq!(infer_data_type("1.5", &[Length, Number]), Some(Number));
    assert_eq!(infer_data_type("16 / 9", &[Ratio]), Some(Ratio));
    assert_eq!(infer_data_type("1 2 3", &[Vector]), Some(Vector));
    assert_eq!(infer_data_type("var(--a)", &[Color]), None);
    assert_eq!(infer_data_type("RED", &[Color]), Some(Color));
    assert_eq!(infer_data_type("5.", &[Number]), None);
  }

  #[test]
  fn reads_numbers_as_javascript_does() {
    assert!(is_positive_integer("0"));
    assert!(is_positive_integer("12"));
    assert!(!is_positive_integer("012"));
    assert!(!is_positive_integer("-0"));
    assert!(!is_positive_integer("1.5"));
    assert!(is_multiple_of_quarter("2.75"));
    assert!(!is_multiple_of_quarter(".5"));
    assert!(!is_strict_positive_integer("0"));
  }

  #[test]
  fn sorts_named_colors() {
    assert!(NAMED_COLORS.is_sorted());
  }
}
