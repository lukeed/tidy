//! `substituteFunctions`: the CSS functions that Tailwind evaluates in the values it generates, like `--theme()` and
//! `--spacing()`. A call that can't be evaluated makes the class invalid.

use super::ast::{Node, RuleKind};
use super::design::Design;
use super::theme::options;
use super::utilities::with_alpha;
use super::value::{self, segment};

/// `THEME_FUNCTION_INVOCATION`
fn invokes_function(text: &str) -> bool {
  ["--alpha(", "--spacing(", "--theme(", "theme("].iter().any(|it| text.contains(it))
}

/// `substituteFunctions`
pub(crate) fn substitute(nodes: &mut [Node], design: &Design) -> Result<(), String> {
  for node in nodes {
    match node {
      Node::Declaration(declaration) => {
        if let Some(value) = declaration.value.as_deref().filter(|it| invokes_function(it)) {
          declaration.value = Some(substitute_in_value(value, false, design)?);
        }
      }
      Node::Rule(rule) => {
        if let RuleKind::At(name, params) = &mut rule.kind
          && matches!(name.as_str(), "@media" | "@custom-media" | "@container" | "@supports")
          && invokes_function(params)
        {
          *params = substitute_in_value(params, true, design)?;
        }
        substitute(&mut rule.nodes, design)?;
      }
      Node::Context(_, children) | Node::AtRoot(children) => substitute(children, design)?,
      Node::Comment(_) => {}
    }
  }
  Ok(())
}

/// `substituteFunctionsInValue`. `in_at_rule` is true for the params of an at-rule, where `--theme()` is inline.
pub(crate) fn substitute_in_value(
  text: &str,
  in_at_rule: bool,
  design: &Design,
) -> Result<String, String> {
  let mut ast = value::parse(text);
  substitute_nodes(&mut ast, in_at_rule, design)?;
  Ok(value::to_css(&ast))
}

fn substitute_nodes(
  nodes: &mut Vec<value::Node>,
  in_at_rule: bool,
  design: &Design,
) -> Result<(), String> {
  let mut at = 0;
  while at < nodes.len() {
    if let value::Node::Function(name, arguments) = &mut nodes[at] {
      let function = match name.as_str() {
        "--alpha" => Some(alpha as Function),
        "--spacing" => Some(spacing as Function),
        "--theme" => Some(theme as Function),
        "theme" => Some(legacy_theme as Function),
        _ => None,
      };
      match function {
        Some(function) => {
          let arguments = value::to_css(arguments);
          let arguments: Vec<&str> =
            segment(arguments.trim(), b',').into_iter().map(str::trim).collect();
          let result = function(design, in_at_rule, &arguments)?;
          nodes.splice(at..at + 1, value::parse(&result));
          continue;
        }
        None => substitute_nodes(arguments, in_at_rule, design)?,
      }
    }
    at += 1;
  }
  Ok(())
}

type Function = fn(&Design, bool, &[&str]) -> Result<String, String>;

fn alpha(_: &Design, _: bool, arguments: &[&str]) -> Result<String, String> {
  let parts: Vec<&str> = segment(arguments.first().copied().unwrap_or_default(), b'/')
    .into_iter()
    .map(str::trim)
    .collect();
  let (color, alpha) =
    (parts.first().copied().unwrap_or_default(), parts.get(1).copied().unwrap_or_default());
  if color.is_empty() || alpha.is_empty() {
    return Err("The --alpha(…) function requires a color and an alpha value".into());
  }
  if arguments.len() > 1 {
    return Err("The --alpha(…) function only accepts one argument".into());
  }
  Ok(with_alpha(color, alpha))
}

fn spacing(design: &Design, _: bool, arguments: &[&str]) -> Result<String, String> {
  let value = arguments.first().copied().unwrap_or_default();
  if value.is_empty() {
    return Err("The --spacing(…) function requires an argument, but received none.".into());
  }
  if arguments.len() > 1 {
    return Err(format!(
      "The --spacing(…) function only accepts a single argument, but received {}.",
      arguments.len()
    ));
  }
  let multiplier = design
    .theme
    .resolve(None, &["--spacing"])
    .ok_or("The --spacing(…) function requires that the `--spacing` theme variable exists, but it was not found.")?;
  match dimension(value) {
    Some(0.0) => Ok("0px".into()),
    Some(1.0) => Ok(multiplier),
    _ => Ok(format!("calc({multiplier} * {value})")),
  }
}

/// The number of `DIMENSION_REGEX`: `^[-+]?(?:\d*\.)?\d+([a-z]+|%)?$`, without regard to case.
fn dimension(value: &str) -> Option<f64> {
  let number_end = value
    .char_indices()
    .find(|&(at, char)| {
      !(char.is_ascii_digit() || char == '.' || (at == 0 && matches!(char, '+' | '-')))
    })
    .map_or(value.len(), |(at, _)| at);
  let (number, unit) = value.split_at(number_end);
  let digits = number.trim_start_matches(['+', '-']);
  let is_number = match digits.split_once('.') {
    Some((whole, fraction)) => {
      !fraction.is_empty() && !fraction.contains('.') && whole.bytes().all(|it| it.is_ascii_digit())
    }
    None => !digits.is_empty(),
  };
  let is_unit = unit.is_empty() || unit == "%" || unit.bytes().all(|it| it.is_ascii_alphabetic());
  (is_number && is_unit).then(|| number.parse::<f64>().ok()).flatten()
}

/// `resolveThemeValue`: a theme variable, with the opacity after a `/`.
fn resolve_theme_value(design: &Design, path: &str, inline: bool) -> Option<String> {
  let (path, modifier) = match path.rfind('/') {
    Some(at) => (path[..at].trim(), Some(path[at + 1..].trim())),
    None => (path, None),
  };
  let with = if inline { options::INLINE } else { options::NONE };
  let value = design.theme.resolve_with_options(None, &[path], with)?;
  Some(match modifier.filter(|it| !it.is_empty()) {
    Some(alpha) => with_alpha(&value, alpha),
    None => value,
  })
}

fn theme(design: &Design, in_at_rule: bool, arguments: &[&str]) -> Result<String, String> {
  let (mut path, fallback) =
    arguments.split_first().map_or(("", &[][..]), |(path, rest)| (*path, rest));
  if !path.starts_with("--") {
    return Err(
      "The --theme(…) function can only be used with CSS variables from your theme.".into(),
    );
  }
  let mut inline = in_at_rule;
  if let Some(rest) = path.strip_suffix(" inline") {
    inline = true;
    path = rest;
  }
  let Some(resolved) = resolve_theme_value(design, path, inline) else {
    return match fallback.is_empty() {
      true => Err(format!("Could not resolve value for theme function: `theme({path})`.")),
      false => Ok(fallback.join(", ")),
    };
  };
  if fallback.is_empty() {
    return Ok(resolved);
  }
  let fallback = fallback.join(", ");
  if fallback == "initial" {
    return Ok(resolved);
  }
  if resolved == "initial" {
    return Ok(fallback);
  }
  if ["var(", "theme(", "--theme("].iter().any(|it| resolved.starts_with(it)) {
    let mut ast = value::parse(&resolved);
    inject_fallback(&mut ast, &fallback);
    return Ok(value::to_css(&ast));
  }
  Ok(resolved)
}

/// `injectFallbackForInitialFallback`
fn inject_fallback(nodes: &mut [value::Node], fallback: &str) {
  for node in nodes {
    let value::Node::Function(name, arguments) = node else { continue };
    if matches!(name.as_str(), "var" | "theme" | "--theme") {
      if arguments.len() == 1 {
        arguments.push(value::Node::Word(format!(", {fallback}")));
      } else if let Some(value::Node::Word(last)) = arguments.last_mut()
        && last == "initial"
      {
        *last = fallback.to_owned();
      }
    }
    inject_fallback(arguments, fallback);
  }
}

/// `theme()` of Tailwind 3. A dotted path like `colors.red.500` is read as the theme variable it became in Tailwind
/// 4, `--color-red-500`.
fn legacy_theme(design: &Design, _: bool, arguments: &[&str]) -> Result<String, String> {
  let (path, fallback) =
    arguments.split_first().map_or(("", &[][..]), |(path, rest)| (*path, rest));
  let path = unquoted(path);
  let variable = match path.starts_with("--") {
    true => path.clone(),
    false => legacy_variable(&path),
  };
  match resolve_theme_value(design, &variable, true).or_else(|| legacy_spacing(&path)) {
    Some(value) => Ok(value),
    None if !fallback.is_empty() => Ok(fallback.join(", ")),
    None => Err(format!("Could not resolve value for theme function: `theme({path})`.")),
  }
}

/// `spacing` of Tailwind 3's default theme, which `theme()` reads through Tailwind's compatibility with it.
const LEGACY_SPACING: [(&str, &str); 35] = [
  ("px", "1px"),
  ("0", "0px"),
  ("0.5", "0.125rem"),
  ("1", "0.25rem"),
  ("1.5", "0.375rem"),
  ("2", "0.5rem"),
  ("2.5", "0.625rem"),
  ("3", "0.75rem"),
  ("3.5", "0.875rem"),
  ("4", "1rem"),
  ("5", "1.25rem"),
  ("6", "1.5rem"),
  ("7", "1.75rem"),
  ("8", "2rem"),
  ("9", "2.25rem"),
  ("10", "2.5rem"),
  ("11", "2.75rem"),
  ("12", "3rem"),
  ("14", "3.5rem"),
  ("16", "4rem"),
  ("20", "5rem"),
  ("24", "6rem"),
  ("28", "7rem"),
  ("32", "8rem"),
  ("36", "9rem"),
  ("40", "10rem"),
  ("44", "11rem"),
  ("48", "12rem"),
  ("52", "13rem"),
  ("56", "14rem"),
  ("60", "15rem"),
  ("64", "16rem"),
  ("72", "18rem"),
  ("80", "20rem"),
  ("96", "24rem"),
];

/// A value of Tailwind 3's `spacing` scale: `spacing.4` or `spacing[2.5]`.
fn legacy_spacing(path: &str) -> Option<String> {
  let key = path.strip_prefix("spacing")?;
  let key = key.strip_prefix('.').or_else(|| key.strip_prefix('[')?.strip_suffix(']'))?;
  LEGACY_SPACING.iter().find(|(name, _)| *name == key).map(|(_, value)| (*value).to_owned())
}

/// The theme variable of a Tailwind 3 theme path.
fn legacy_variable(path: &str) -> String {
  let path = path.replace(['[', ']'], ".").replace("..", ".");
  let mut keys = path.trim_matches('.').split('.');
  let namespace = match keys.next().unwrap_or_default() {
    "colors" => "color",
    "fontFamily" => "font",
    "fontSize" => "text",
    "fontWeight" => "font-weight",
    "letterSpacing" => "tracking",
    "lineHeight" => "leading",
    "borderRadius" => "radius",
    "boxShadow" => "shadow",
    "dropShadow" => "drop-shadow",
    "screens" => "breakpoint",
    "maxWidth" => "container",
    "transitionTimingFunction" => "ease",
    "animation" => "animate",
    "aspectRatio" => "aspect",
    other => other,
  };
  let rest: Vec<&str> = keys.filter(|it| *it != "DEFAULT").collect();
  match rest.is_empty() {
    true => format!("--{namespace}"),
    false => format!("--{namespace}-{}", rest.join("-")),
  }
}

/// `eventuallyUnquote`
fn unquoted(value: &str) -> String {
  let Some(quote) = value.chars().next().filter(|it| matches!(it, '\'' | '"')) else {
    return value.to_owned();
  };
  let inner: Vec<char> = value.chars().collect();
  let mut result = String::new();
  let mut at = 1;
  while at + 1 < inner.len() {
    let (current, next) = (inner[at], inner.get(at + 1).copied());
    if current == '\\' && (next == Some(quote) || next == Some('\\')) {
      result.extend(next);
      at += 2;
    } else {
      result.push(current);
      at += 1;
    }
  }
  result
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn reads_dimensions() {
    assert_eq!(dimension("0"), Some(0.0));
    assert_eq!(dimension("1px"), Some(1.0));
    assert_eq!(dimension("-.5rem"), Some(-0.5));
    assert_eq!(dimension("1.5%"), Some(1.5));
    assert_eq!(dimension("1."), None);
    assert_eq!(dimension("a"), None);
  }

  #[test]
  fn reads_legacy_spacing() {
    assert_eq!(legacy_spacing("spacing.4").as_deref(), Some("1rem"));
    assert_eq!(legacy_spacing("spacing[2.5]").as_deref(), Some("0.625rem"));
    assert_eq!(legacy_spacing("spacing.13"), None);
  }

  #[test]
  fn maps_legacy_paths() {
    assert_eq!(legacy_variable("colors.red.500"), "--color-red-500");
    assert_eq!(legacy_variable("spacing[4]"), "--spacing-4");
    assert_eq!(legacy_variable("borderRadius.DEFAULT"), "--radius");
  }
}
