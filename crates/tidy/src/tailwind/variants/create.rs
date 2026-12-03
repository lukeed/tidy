//! `createVariants`: Tailwind's own variants, in their order.

use super::{CompareFn, Variants, compounds, compounds_for_selectors, js_cmp, wrap};
use crate::tailwind::ast::{Node, Rule, RuleKind, at_root, at_rule, decl, style_rule};
use crate::tailwind::candidate::{Modifier, Variant, VariantValue};
use crate::tailwind::design::{Design, apply_variant};
use crate::tailwind::infer::is_positive_integer;
use crate::tailwind::theme::Theme;
use crate::tailwind::value::{self, is_js_space, segment};
use std::cmp::Ordering;
use std::sync::Arc;

/// `staticVariant`: wraps the rule in one rule per selector.
fn static_variant(
  variants: &mut Variants,
  name: &str,
  selectors: &'static [&'static str],
  compounds: Option<u8>,
) {
  let compounds = compounds.unwrap_or_else(|| compounds_for_selectors(selectors));
  variants.add_static(
    name,
    move |rule, _, _| {
      wrap(rule, selectors);
      Some(())
    },
    Some(compounds),
  );
}

pub(crate) fn create(theme: &Theme) -> Variants {
  let mut variants = Variants::default();
  let prefix = theme.prefix.clone();

  static_variant(&mut variants, "*", &[":is(& > *)"], Some(compounds::NEVER));
  static_variant(&mut variants, "**", &[":is(& *)"], Some(compounds::NEVER));

  variants.add_compound(
    "not",
    compounds::STYLE_RULES | compounds::AT_RULES,
    |rule, variant, _| apply_not(rule, variant),
    None,
  );

  let group_prefix = prefix.clone();
  variants.add_compound(
    "group",
    compounds::STYLE_RULES,
    move |rule, variant, _| {
      let Variant::Compound { variant: inner, modifier, .. } = variant else { return None };
      if matches!(**inner, Variant::Arbitrary { relative: true, .. }) {
        return None;
      }
      let target = named_class(group_prefix.as_deref(), "group", modifier.as_ref());
      transform_selectors(rule, &|selector| {
        format!(":is({} &)", wrap_list(selector.replace('&', &target)))
      })
    },
    None,
  );

  let peer_prefix = prefix.clone();
  variants.add_compound(
    "peer",
    compounds::STYLE_RULES,
    move |rule, variant, _| {
      let Variant::Compound { variant: inner, modifier, .. } = variant else { return None };
      if matches!(**inner, Variant::Arbitrary { relative: true, .. }) {
        return None;
      }
      let target = named_class(peer_prefix.as_deref(), "peer", modifier.as_ref());
      transform_selectors(rule, &|selector| {
        format!(":is({} ~ &)", wrap_list(selector.replace('&', &target)))
      })
    },
    None,
  );

  static_variant(&mut variants, "first-letter", &["&::first-letter"], None);
  static_variant(&mut variants, "first-line", &["&::first-line"], None);
  static_variant(
    &mut variants,
    "marker",
    &["& *::marker", "&::marker", "& *::-webkit-details-marker", "&::-webkit-details-marker"],
    None,
  );
  static_variant(&mut variants, "selection", &["& *::selection", "&::selection"], None);
  static_variant(&mut variants, "file", &["&::file-selector-button"], None);
  static_variant(&mut variants, "placeholder", &["&::placeholder"], None);
  static_variant(&mut variants, "backdrop", &["&::backdrop"], None);
  static_variant(&mut variants, "details-content", &["&::details-content"], None);

  for name in ["before", "after"] {
    let selector = format!("&::{name}");
    variants.add_static(
      name,
      move |rule, _, _| {
        let content = at_rule(
          "@property",
          "--tw-content",
          vec![decl("syntax", "\"*\""), decl("initial-value", "\"\""), decl("inherits", "false")],
        );
        let mut nodes =
          vec![at_root(vec![Node::Rule(content)]), decl("content", "var(--tw-content)")];
        nodes.append(&mut rule.nodes);
        rule.nodes = vec![Node::Rule(style_rule(selector.clone(), nodes))];
        Some(())
      },
      Some(compounds::NEVER),
    );
  }

  static_variant(&mut variants, "first", &["&:first-child"], None);
  static_variant(&mut variants, "last", &["&:last-child"], None);
  static_variant(&mut variants, "only", &["&:only-child"], None);
  static_variant(&mut variants, "odd", &["&:nth-child(odd)"], None);
  static_variant(&mut variants, "even", &["&:nth-child(even)"], None);
  static_variant(&mut variants, "first-of-type", &["&:first-of-type"], None);
  static_variant(&mut variants, "last-of-type", &["&:last-of-type"], None);
  static_variant(&mut variants, "only-of-type", &["&:only-of-type"], None);

  static_variant(&mut variants, "visited", &["&:visited"], None);
  static_variant(&mut variants, "target", &["&:target"], None);
  static_variant(&mut variants, "open", &["&:is([open], :popover-open, :open)"], None);

  static_variant(&mut variants, "default", &["&:default"], None);
  static_variant(&mut variants, "checked", &["&:checked"], None);
  static_variant(&mut variants, "indeterminate", &["&:indeterminate"], None);
  static_variant(&mut variants, "placeholder-shown", &["&:placeholder-shown"], None);
  static_variant(&mut variants, "autofill", &["&:autofill"], None);
  static_variant(&mut variants, "optional", &["&:optional"], None);
  static_variant(&mut variants, "required", &["&:required"], None);
  static_variant(&mut variants, "valid", &["&:valid"], None);
  static_variant(&mut variants, "invalid", &["&:invalid"], None);
  static_variant(&mut variants, "user-valid", &["&:user-valid"], None);
  static_variant(&mut variants, "user-invalid", &["&:user-invalid"], None);
  static_variant(&mut variants, "in-range", &["&:in-range"], None);
  static_variant(&mut variants, "out-of-range", &["&:out-of-range"], None);
  static_variant(&mut variants, "read-only", &["&:read-only"], None);

  static_variant(&mut variants, "empty", &["&:empty"], None);

  static_variant(&mut variants, "focus-within", &["&:focus-within"], None);
  variants.add_static(
    "hover",
    |rule, _, _| {
      let media = at_rule("@media", "(hover: hover)", std::mem::take(&mut rule.nodes));
      rule.nodes = vec![Node::Rule(style_rule("&:hover", vec![Node::Rule(media)]))];
      Some(())
    },
    None,
  );
  static_variant(&mut variants, "focus", &["&:focus"], None);
  static_variant(&mut variants, "focus-visible", &["&:focus-visible"], None);
  static_variant(&mut variants, "active", &["&:active"], None);
  static_variant(&mut variants, "enabled", &["&:enabled"], None);
  static_variant(&mut variants, "disabled", &["&:disabled"], None);

  static_variant(&mut variants, "inert", &["&:is([inert], [inert] *)"], None);

  variants.add_compound(
    "in",
    compounds::STYLE_RULES,
    |rule, variant, _| {
      if has_modifier(variant) {
        return None;
      }
      transform_selectors(rule, &|selector| format!(":where({}) &", selector.replace('&', "*")))
    },
    None,
  );

  variants.add_compound(
    "has",
    compounds::STYLE_RULES,
    |rule, variant, _| {
      if has_modifier(variant) {
        return None;
      }
      transform_selectors(rule, &|selector| format!("&:has({})", selector.replace('&', "*")))
    },
    None,
  );

  variants.add_functional(
    "aria",
    |rule, variant, _| {
      let (value, None) = functional_parts(variant) else { return None };
      let selector = match value? {
        VariantValue::Arbitrary(value) => format!("[aria-{}]", quote_attribute_value(value)),
        VariantValue::Named(value) => format!("[aria-{value}=\"true\"]"),
      };
      is_attribute_selector(&selector).then_some(())?;
      wrap_in_style_rule(rule, format!("&{selector}"));
      Some(())
    },
    None,
  );

  variants.add_functional(
    "data",
    |rule, variant, _| {
      let (value, None) = functional_parts(variant) else { return None };
      let selector = format!("[data-{}]", quote_attribute_value(value?.value()));
      is_attribute_selector(&selector).then_some(())?;
      wrap_in_style_rule(rule, format!("&{selector}"));
      Some(())
    },
    None,
  );

  for (name, pseudo) in [
    ("nth", "nth-child"),
    ("nth-last", "nth-last-child"),
    ("nth-of-type", "nth-of-type"),
    ("nth-last-of-type", "nth-last-of-type"),
  ] {
    variants.add_functional(
      name,
      move |rule, variant, _| {
        let (value, None) = functional_parts(variant) else { return None };
        let value = value?;
        if let VariantValue::Named(named) = value
          && !is_positive_integer(named)
        {
          return None;
        }
        wrap_in_style_rule(rule, format!("&:{pseudo}({})", value.value()));
        Some(())
      },
      None,
    );
  }

  variants.add_functional(
    "supports",
    |rule, variant, _| {
      let (value, None) = functional_parts(variant) else { return None };
      let query = supports_query(value?.value());
      let body = std::mem::take(&mut rule.nodes);
      rule.nodes = vec![Node::Rule(at_rule("@supports", query, body))];
      Some(())
    },
    Some(compounds::AT_RULES),
  );

  static_variant(
    &mut variants,
    "motion-safe",
    &["@media (prefers-reduced-motion: no-preference)"],
    None,
  );
  static_variant(
    &mut variants,
    "motion-reduce",
    &["@media (prefers-reduced-motion: reduce)"],
    None,
  );

  static_variant(&mut variants, "contrast-more", &["@media (prefers-contrast: more)"], None);
  static_variant(&mut variants, "contrast-less", &["@media (prefers-contrast: less)"], None);

  register_breakpoints(&mut variants, theme);
  register_containers(&mut variants, theme);

  static_variant(&mut variants, "portrait", &["@media (orientation: portrait)"], None);
  static_variant(&mut variants, "landscape", &["@media (orientation: landscape)"], None);

  static_variant(
    &mut variants,
    "ltr",
    &["&:where(:dir(ltr), [dir=\"ltr\"], [dir=\"ltr\"] *)"],
    None,
  );
  static_variant(
    &mut variants,
    "rtl",
    &["&:where(:dir(rtl), [dir=\"rtl\"], [dir=\"rtl\"] *)"],
    None,
  );

  static_variant(&mut variants, "dark", &["@media (prefers-color-scheme: dark)"], None);

  static_variant(&mut variants, "starting", &["@starting-style"], None);

  static_variant(&mut variants, "print", &["@media print"], None);

  static_variant(&mut variants, "forced-colors", &["@media (forced-colors: active)"], None);

  static_variant(&mut variants, "inverted-colors", &["@media (inverted-colors: inverted)"], None);

  static_variant(&mut variants, "pointer-none", &["@media (pointer: none)"], None);
  static_variant(&mut variants, "pointer-coarse", &["@media (pointer: coarse)"], None);
  static_variant(&mut variants, "pointer-fine", &["@media (pointer: fine)"], None);
  static_variant(&mut variants, "any-pointer-none", &["@media (any-pointer: none)"], None);
  static_variant(&mut variants, "any-pointer-coarse", &["@media (any-pointer: coarse)"], None);
  static_variant(&mut variants, "any-pointer-fine", &["@media (any-pointer: fine)"], None);

  static_variant(&mut variants, "noscript", &["@media (scripting: none)"], None);

  variants
}

fn has_modifier(variant: &Variant) -> bool {
  matches!(
    variant,
    Variant::Compound { modifier: Some(_), .. } | Variant::Functional { modifier: Some(_), .. }
  )
}

/// The value and the modifier of a functional variant.
fn functional_parts(variant: &Variant) -> (Option<&VariantValue>, Option<&Modifier>) {
  match variant {
    Variant::Functional { value, modifier, .. } => (value.as_ref(), modifier.as_ref()),
    _ => (None, None),
  }
}

fn wrap_in_style_rule(rule: &mut Rule, selector: String) {
  let body = std::mem::take(&mut rule.nodes);
  rule.nodes = vec![Node::Rule(style_rule(selector, body))];
}

/// `:where(.group)`, or `:where(.group\/name)` with a modifier, after the theme's prefix.
fn named_class(prefix: Option<&str>, name: &str, modifier: Option<&Modifier>) -> String {
  let prefix = prefix.map(|it| format!("{it}\\:")).unwrap_or_default();
  match modifier {
    Some(modifier) => format!(":where(.{prefix}{name}\\/{})", modifier.value()),
    None => format!(":where(.{prefix}{name})"),
  }
}

/// A selector list in `:is()`, so it matches as one selector.
fn wrap_list(selector: String) -> String {
  match segment(&selector, b',').len() > 1 {
    true => format!(":is({selector})"),
    false => selector,
  }
}

/// The walk of `group`, `peer`, `in` and `has`: rewrites each style rule's selector, and fails if a style rule is
/// nested in another, or if there's none.
fn transform_selectors(rule: &mut Rule, transform: &dyn Fn(&str) -> String) -> Option<()> {
  fn visit(
    rule: &mut Rule,
    is_in_style_rule: bool,
    transform: &dyn Fn(&str) -> String,
    did_apply: &mut bool,
  ) -> bool {
    let mut is_in_style_rule = is_in_style_rule;
    if let RuleKind::Style(selector) = &mut rule.kind {
      if is_in_style_rule {
        *did_apply = false;
        return false;
      }
      *selector = transform(selector);
      *did_apply = true;
      is_in_style_rule = true;
    }
    visit_nodes(&mut rule.nodes, is_in_style_rule, transform, did_apply)
  }
  fn visit_nodes(
    nodes: &mut [Node],
    is_in: bool,
    transform: &dyn Fn(&str) -> String,
    did_apply: &mut bool,
  ) -> bool {
    for node in nodes {
      let goes_on = match node {
        Node::Rule(rule) => visit(rule, is_in, transform, did_apply),
        Node::Context(_, children) | Node::AtRoot(children) => {
          visit_nodes(children, is_in, transform, did_apply)
        }
        Node::Declaration(_) | Node::Comment(_) => true,
      };
      if !goes_on {
        return false;
      }
    }
    true
  }
  let mut did_apply = false;
  visit(rule, false, transform, &mut did_apply);
  did_apply.then_some(())
}

/// The `not` variant: negates each condition and selector around the rule's leaves.
fn apply_not(rule: &mut Rule, variant: &Variant) -> Option<()> {
  let Variant::Compound { variant: inner, modifier, .. } = variant else { return None };
  if matches!(**inner, Variant::Arbitrary { relative: true, .. }) || modifier.is_some() {
    return None;
  }
  let mut did_apply = false;
  let mut replacement = None;
  let mut path = Vec::new();
  negate_leaves(rule, &mut path, &mut did_apply, &mut replacement);
  if let Some(replacement) = replacement {
    *rule = replacement;
  }
  if rule.selector() == Some("&")
    && let [Node::Rule(only)] = rule.nodes.as_mut_slice()
  {
    *rule = std::mem::replace(only, style_rule("", Vec::new()));
  }
  did_apply.then_some(())
}

/// Visits the rules without children, with the rules around them. Returns false to stop.
fn negate_leaves<'r>(
  rule: &'r Rule,
  path: &mut Vec<&'r Rule>,
  did_apply: &mut bool,
  replacement: &mut Option<Rule>,
) -> bool {
  if !rule.nodes.is_empty() {
    path.push(rule);
    let goes_on = negate_leaves_in(&rule.nodes, path, did_apply, replacement);
    path.pop();
    return goes_on;
  }
  let rules: Vec<&Rule> = path.iter().copied().chain([rule]).collect();
  let (at_rules, style_rules): (Vec<&Rule>, Vec<&Rule>) =
    rules.iter().partition(|it| !it.is_style());
  if at_rules.len() > 1 || style_rules.len() > 1 {
    return false;
  }
  let mut negated = Vec::new();
  for rule in style_rules {
    let Some(selector) = negate_selector(rule.selector().unwrap_or_default()) else {
      *did_apply = false;
      return false;
    };
    negated.push(Node::Rule(style_rule(selector, Vec::new())));
  }
  for rule in at_rules {
    let Some(at_rule) = negate_at_rule(rule) else {
      *did_apply = false;
      return false;
    };
    negated.push(Node::Rule(at_rule));
  }
  *replacement = Some(style_rule("&", negated));
  *did_apply = true;
  true
}

fn negate_leaves_in<'r>(
  nodes: &'r [Node],
  path: &mut Vec<&'r Rule>,
  did_apply: &mut bool,
  replacement: &mut Option<Rule>,
) -> bool {
  for node in nodes {
    let goes_on = match node {
      Node::Rule(rule) => negate_leaves(rule, path, did_apply, replacement),
      Node::Context(_, children) | Node::AtRoot(children) => {
        negate_leaves_in(children, path, did_apply, replacement)
      }
      Node::Declaration(_) | Node::Comment(_) => true,
    };
    if !goes_on {
      return false;
    }
  }
  true
}

/// `negateSelector`
fn negate_selector(selector: &str) -> Option<String> {
  if selector.contains("::") {
    return None;
  }
  let selectors: Vec<String> =
    segment(selector, b',').into_iter().map(|it| it.replace('&', "*")).collect();
  Some(format!("&:not({})", selectors.join(", ")))
}

/// `negateAtRule`
fn negate_at_rule(rule: &Rule) -> Option<Rule> {
  let (name, params) = (rule.name()?, rule.params()?);
  if !matches!(name, "@media" | "@supports" | "@container") {
    return None;
  }
  let conditions = segment(params, b',');
  if conditions.len() > 1 {
    return None;
  }
  let conditions: Vec<String> =
    conditions.into_iter().map(|it| negate_condition(name, it)).collect();
  Some(at_rule(name, conditions.join(", "), Vec::new()))
}

fn js_trim(text: &str) -> &str {
  text.trim_matches(is_js_space)
}

/// `negateConditions`, for one condition.
fn negate_condition(rule_name: &str, condition: &str) -> String {
  use value::Node as V;
  if rule_name != "@container" {
    let condition = js_trim(condition);
    let parts = segment(condition, b' ');
    return match parts[0] {
      "not" => parts[1..].join(" "),
      _ => format!("not {condition}"),
    };
  }
  let mut ast = value::parse(js_trim(condition));
  let is_function = |node: Option<&V>| matches!(node, Some(V::Function(..)));
  let is_word = |node: Option<&V>, word: Option<&str>| match node {
    Some(V::Word(value)) => word.is_none_or(|it| it == value),
    _ => false,
  };
  if is_function(ast.first()) {
    return format!("not {condition}");
  }
  if ast.len() >= 3 && is_word(ast.first(), Some("not")) && is_function(ast.get(2)) {
    ast.drain(0..2);
    return value::to_css(&ast);
  }
  if ast.len() >= 5
    && is_word(ast.first(), None)
    && is_word(ast.get(2), Some("not"))
    && is_function(ast.get(4))
  {
    ast.drain(2..4);
    return value::to_css(&ast);
  }
  if ast.len() >= 3
    && is_word(ast.first(), None)
    && !is_word(ast.first(), Some("not"))
    && is_function(ast.get(2))
  {
    ast.splice(1..1, [V::Separator(" ".into()), V::Word("not".into())]);
    return value::to_css(&ast);
  }
  format!("not {condition}")
}

/// `quoteAttributeValue`: quotes the value of `[name=value]`, keeping a case sensitivity flag after it.
fn quote_attribute_value(input: &str) -> String {
  if !input.contains('=') {
    return input.to_owned();
  }
  let parts = segment(input, b'=');
  let attribute = parts[0];
  let joined = parts[1..].join("=");
  let value = js_trim(&joined);
  if value.starts_with(['\'', '"']) {
    return input.to_owned();
  }
  let units: Vec<u16> = value.encode_utf16().collect();
  if units.len() > 1 {
    let last = units[units.len() - 1];
    let is_flag = b"iIsS".iter().any(|it| u16::from(*it) == last);
    if units[units.len() - 2] == u16::from(b' ') && is_flag {
      return format!("{attribute}=\"{}\" {}", &value[..value.len() - 2], char::from(last as u8));
    }
  }
  format!("{attribute}=\"{value}\"")
}

/// `AttributeSelectorParser.parse(input) !== null`
fn is_attribute_selector(input: &str) -> bool {
  let bytes = input.as_bytes();
  if bytes.first() != Some(&b'[') || bytes.last() != Some(&b']') {
    return false;
  }
  let is_space = |at: usize| matches!(bytes.get(at), Some(b' ' | b'\t' | b'\n' | b'\r'));
  let end = bytes.len() - 1;
  let mut at = 1;
  while is_space(at) {
    at += 1;
  }
  let start = at;
  while at < end {
    let byte = bytes[at];
    if byte == b'\\' {
      at += 2;
      continue;
    }
    if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte >= 0x80 {
      at += 1;
      continue;
    }
    break;
  }
  if start == at {
    return false;
  }
  while is_space(at) {
    at += 1;
  }
  if at == end {
    return true;
  }
  match bytes.get(at) {
    Some(b'=') => at += 1,
    Some(b'~' | b'|' | b'^' | b'$' | b'*') if bytes.get(at + 1) == Some(&b'=') => at += 2,
    _ => return false,
  }
  while is_space(at) {
    at += 1;
  }
  if at == end {
    return false;
  }
  match bytes.get(at) {
    Some(&quote @ (b'\'' | b'"')) => {
      at += 1;
      let mut next = at;
      while next < end {
        if bytes[next] == quote {
          at = next + 1;
        } else if bytes[next] == b'\\' {
          next += 1;
        }
        next += 1;
      }
    }
    _ => {
      while at < end && !is_space(at) {
        at += 1;
      }
    }
  }
  while is_space(at) {
    at += 1;
  }
  if at == end {
    return true;
  }
  if !matches!(bytes.get(at), Some(b'i' | b'I' | b's' | b'S')) {
    return false;
  }
  at += 1;
  while is_space(at) {
    at += 1;
  }
  at == end
}

/// The condition of `supports-[..]`.
fn supports_query(value: &str) -> String {
  let name_end =
    value.bytes().take_while(|it| it.is_ascii_alphanumeric() || matches!(it, b'_' | b'-')).count();
  if value[name_end..].trim_start_matches(is_js_space).starts_with('(') {
    let mut ast = value::parse(value);
    match spaced_operators(&mut ast) {
      true => return value::to_css(&ast),
      false => return value.to_owned(),
    }
  }
  let mut value = value.to_owned();
  if !value.contains(':') {
    value = format!("{value}: var(--tw)");
  }
  if !value.starts_with('(') || !value.ends_with(')') {
    value = format!("({value})");
  }
  value
}

/// Puts spaces around the `and`, `or` and `not` functions, outside of `selector()`. True if any changed.
fn spaced_operators(nodes: &mut [value::Node]) -> bool {
  let mut changed = false;
  for node in nodes {
    let value::Node::Function(name, arguments) = node else { continue };
    if name == "selector" {
      continue;
    }
    if matches!(name.as_str(), "and" | "or" | "not") {
      changed = true;
      *name = format!(" {name} ");
    }
    changed |= spaced_operators(arguments);
  }
  changed
}

/// JavaScript's `parseFloat`.
fn js_parse_float(text: &str) -> f64 {
  let text = text.trim_start_matches(is_js_space);
  let bytes = text.as_bytes();
  let mut at = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
  if text[at..].starts_with("Infinity") {
    return if text.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY };
  }
  let digits = |from: usize| bytes[from..].iter().take_while(|it| it.is_ascii_digit()).count();
  let whole = digits(at);
  at += whole;
  let mut fraction = 0;
  if bytes.get(at) == Some(&b'.') {
    fraction = digits(at + 1);
    if whole > 0 || fraction > 0 {
      at += 1 + fraction;
    }
  }
  if whole == 0 && fraction == 0 {
    return f64::NAN;
  }
  if matches!(bytes.get(at), Some(b'e' | b'E')) {
    let sign = usize::from(matches!(bytes.get(at + 1), Some(b'+' | b'-')));
    let exponent = digits(at + 1 + sign);
    if exponent > 0 {
      at += 1 + sign + exponent;
    }
  }
  text[..at].parse().unwrap_or(f64::NAN)
}

/// `compareBreakpoints`
fn compare_breakpoints(a: &str, z: &str, is_ascending: bool) -> Ordering {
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
  let difference = match is_ascending {
    true => js_parse_float(a) - js_parse_float(z),
    false => js_parse_float(z) - js_parse_float(a),
  };
  match difference.partial_cmp(&0.0) {
    Some(order) => order,
    None => match js_cmp(a, z) {
      Ordering::Less => Ordering::Less,
      _ => Ordering::Greater,
    },
  }
}

/// `compareBreakpointVariants`
fn compare_breakpoint_variants(
  a: &Variant,
  z: &Variant,
  is_ascending: bool,
  lookup: &dyn Fn(&Variant) -> Option<String>,
) -> Ordering {
  if a == z {
    return Ordering::Equal;
  }
  let first = if is_ascending { Ordering::Less } else { Ordering::Greater };
  let Some(a_value) = lookup(a) else { return first };
  let Some(z_value) = lookup(z) else { return first.reverse() };
  compare_breakpoints(&a_value, &z_value, is_ascending)
}

/// `resolvedBreakpoints`
fn breakpoint_of(theme: &Theme, variant: &Variant) -> Option<String> {
  match variant {
    Variant::Static { root } => theme.resolve_value(Some(root), &["--breakpoint"]),
    Variant::Functional { value: Some(value), modifier: None, .. } => {
      let value = match value {
        VariantValue::Arbitrary(value) => Some(value.clone()),
        VariantValue::Named(value) => theme.resolve_value(Some(value), &["--breakpoint"]),
      }?;
      (!value.is_empty() && !value.contains("var(")).then_some(value)
    }
    _ => None,
  }
}

/// `resolvedWidths`
fn container_of(theme: &Theme, variant: &Variant) -> Option<String> {
  let Variant::Functional { value: Some(value), .. } = variant else { return None };
  let value = match value {
    VariantValue::Arbitrary(value) => Some(value.clone()),
    VariantValue::Named(value) => theme.resolve_value(Some(value), &["--container"]),
  }?;
  (!value.is_empty() && !value.contains("var(")).then_some(value)
}

fn comparer(
  theme: &Arc<Theme>,
  is_ascending: bool,
  lookup: fn(&Theme, &Variant) -> Option<String>,
) -> CompareFn {
  let theme = theme.clone();
  Box::new(move |a, z| compare_breakpoint_variants(a, z, is_ascending, &|it| lookup(&theme, it)))
}

fn wrap_in_at_rule(rule: &mut Rule, name: &str, params: String) {
  let body = std::mem::take(&mut rule.nodes);
  rule.nodes = vec![Node::Rule(at_rule(name, params, body))];
}

/// `max-*`, the breakpoints like `sm`, and `min-*`.
fn register_breakpoints(variants: &mut Variants, theme: &Theme) {
  let shared = Arc::new(theme.clone());
  let lookup = shared.clone();
  variants.group(
    |variants| {
      variants.add_functional(
        "max",
        move |rule, variant, _| {
          if has_modifier(variant) {
            return None;
          }
          let value = breakpoint_of(&lookup, variant)?;
          wrap_in_at_rule(rule, "@media", format!("(width < {value})"));
          Some(())
        },
        Some(compounds::AT_RULES),
      );
    },
    Some(comparer(&shared, false, breakpoint_of)),
  );
  let lookup = shared.clone();
  variants.group(
    |variants| {
      for (key, value) in theme.namespace("--breakpoint") {
        let Some(key) = key else { continue };
        variants.add_static(
          &key,
          move |rule, _, _| {
            wrap_in_at_rule(rule, "@media", format!("(width >= {value})"));
            Some(())
          },
          Some(compounds::AT_RULES),
        );
      }
      variants.add_functional(
        "min",
        move |rule, variant, _| {
          if has_modifier(variant) {
            return None;
          }
          let value = breakpoint_of(&lookup, variant)?;
          wrap_in_at_rule(rule, "@media", format!("(width >= {value})"));
          Some(())
        },
        Some(compounds::AT_RULES),
      );
    },
    Some(comparer(&shared, true, breakpoint_of)),
  );
}

/// The container queries: `@max-*`, `@*` and `@min-*`.
fn register_containers(variants: &mut Variants, theme: &Theme) {
  let shared = Arc::new(theme.clone());
  let query = |shared: &Arc<Theme>, operator: &'static str| {
    let theme = shared.clone();
    move |rule: &mut Rule, variant: &Variant, _: &Design| {
      let value = container_of(&theme, variant)?;
      let params = match functional_parts(variant).1 {
        Some(modifier) => format!("{} (width {operator} {value})", modifier.value()),
        None => format!("(width {operator} {value})"),
      };
      wrap_in_at_rule(rule, "@container", params);
      Some(())
    }
  };
  let max = query(&shared, "<");
  variants.group(
    |variants| variants.add_functional("@max", max, Some(compounds::AT_RULES)),
    Some(comparer(&shared, false, container_of)),
  );
  let (at, min) = (query(&shared, ">="), query(&shared, ">="));
  variants.group(
    |variants| {
      variants.add_functional("@", at, Some(compounds::AT_RULES));
      variants.add_functional("@min", min, Some(compounds::AT_RULES));
    },
    Some(comparer(&shared, true, container_of)),
  );
}

/// `substituteAtSlot`: puts `nodes` in the place of each `@slot`, and hoists `@keyframes` and `@property`.
pub(crate) fn substitute_at_slot(ast: &mut Vec<Node>, nodes: &[Node]) {
  let mut at = 0;
  while at < ast.len() {
    let Node::Rule(rule) = &mut ast[at] else {
      if let Node::Context(_, children) | Node::AtRoot(children) = &mut ast[at] {
        substitute_at_slot(children, nodes);
      }
      at += 1;
      continue;
    };
    match rule.name() {
      Some("@slot") => {
        ast.splice(at..at + 1, nodes.iter().cloned());
        at += nodes.len();
        continue;
      }
      Some("@keyframes" | "@property") => {
        let rule = std::mem::replace(rule, style_rule("", Vec::new()));
        ast[at] = at_root(vec![Node::Rule(rule)]);
      }
      _ => substitute_at_slot(&mut rule.nodes, nodes),
    }
    at += 1;
  }
}

/// `substituteAtVariant`: replaces each `@variant` rule with its body under the variants it names.
pub(crate) fn substitute_at_variant(ast: &mut Vec<Node>, design: &Design) -> Result<(), String> {
  let mut at = 0;
  while at < ast.len() {
    match &mut ast[at] {
      Node::Rule(rule) if rule.name() == Some("@variant") => {
        let params = rule.params().unwrap_or_default().to_owned();
        let body = std::mem::take(&mut rule.nodes);
        let mut nodes = Vec::new();
        for compound in segment(&params, b',') {
          let mut node = style_rule("&", body.clone());
          for variant in segment(compound, b':').into_iter().rev() {
            let variant = js_trim(variant);
            if variant.is_empty() {
              return Err("Cannot use `@variant` with empty variant".into());
            }
            let Some(parsed) = design.parse_variant(variant) else {
              return Err(format!("Cannot use `@variant` with unknown variant: {variant}"));
            };
            if apply_variant(&mut node, &parsed, design, 0).is_none() {
              return Err(format!("Cannot use `@variant` with variant: {variant}"));
            }
          }
          match node.selector() == Some("&") {
            true => nodes.append(&mut node.nodes),
            false => nodes.push(Node::Rule(node)),
          }
        }
        ast.splice(at..at + 1, nodes);
        continue;
      }
      Node::Rule(rule) => substitute_at_variant(&mut rule.nodes, design)?,
      Node::Context(_, children) | Node::AtRoot(children) => {
        substitute_at_variant(children, design)?
      }
      Node::Declaration(_) | Node::Comment(_) => {}
    }
    at += 1;
  }
  Ok(())
}

/// `Variants.fromAst`: a static variant from the body of a `@custom-variant`, with `@slot` where the rule goes.
pub(crate) fn from_ast(variants: &mut Variants, name: &str, ast: Vec<Node>) {
  let mut selectors = Vec::new();
  let (mut uses_at_variant, mut uses_at_scope) = (false, false);
  fn collect(
    nodes: &[Node],
    selectors: &mut Vec<String>,
    uses_at_variant: &mut bool,
    uses_at_scope: &mut bool,
  ) {
    for node in nodes {
      let children = match node {
        Node::Rule(rule) => {
          match &rule.kind {
            RuleKind::Style(selector) => selectors.push(selector.clone()),
            RuleKind::At(name, _) if name == "@variant" => *uses_at_variant = true,
            RuleKind::At(name, _) if name == "@slot" => {}
            RuleKind::At(name, params) => {
              *uses_at_scope |= name == "@scope";
              selectors.push(format!("{name} {params}"));
            }
          }
          &rule.nodes
        }
        Node::Context(_, children) | Node::AtRoot(children) => children,
        Node::Declaration(_) | Node::Comment(_) => continue,
      };
      collect(children, selectors, uses_at_variant, uses_at_scope);
    }
  }
  collect(&ast, &mut selectors, &mut uses_at_variant, &mut uses_at_scope);
  let selectors: Vec<&str> = selectors.iter().map(String::as_str).collect();
  let compounds = compounds_for_selectors(&selectors);
  variants.add_static(
    name,
    move |rule, _, design| {
      let mut body = ast.clone();
      if uses_at_variant {
        substitute_at_variant(&mut body, design).ok()?;
      }
      let nodes = std::mem::take(&mut rule.nodes);
      match uses_at_scope {
        true => {
          let user = crate::tailwind::ast::Context { source: Some("user"), ..Default::default() };
          substitute_at_slot(&mut body, &[Node::Context(user, nodes)]);
          let variant =
            crate::tailwind::ast::Context { source: Some("variant"), ..Default::default() };
          rule.nodes = vec![Node::Context(variant, body)];
        }
        false => {
          substitute_at_slot(&mut body, &nodes);
          rule.nodes = body;
        }
      }
      Some(())
    },
    Some(compounds),
  );
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::tailwind::theme::options;

  fn theme() -> Theme {
    let mut theme = Theme::default();
    for (key, value) in [
      ("--breakpoint-sm", "40rem"),
      ("--breakpoint-md", "48rem"),
      ("--breakpoint-lg", "64rem"),
      ("--container-sm", "24rem"),
      ("--container-md", "28rem"),
    ] {
      theme.add(key, value, options::NONE).unwrap();
    }
    theme
  }

  fn applied(design: &Design, variant: &str) -> Option<Rule> {
    let mut rule = style_rule(".a", Vec::new());
    apply_variant(&mut rule, &design.parse_variant(variant)?, design, 0)?;
    Some(rule)
  }

  fn first_child(rule: &Rule) -> &Rule {
    match &rule.nodes[0] {
      Node::Rule(rule) => rule,
      node => panic!("not a rule: {node:?}"),
    }
  }

  #[test]
  fn negates_selectors_and_queries() {
    let design = Design::new(theme());
    let hover = applied(&design, "not-hover").unwrap();
    let rule = first_child(&hover);
    assert_eq!(rule.selector(), Some("&"));
    assert!(matches!(&rule.nodes[0], Node::Rule(it) if it.selector() == Some("&:not(*:hover)")));
    assert!(matches!(&rule.nodes[1], Node::Rule(it) if it.params() == Some("not (hover: hover)")));
    let focus = applied(&design, "not-focus").unwrap();
    assert_eq!(first_child(&focus).selector(), Some("&:not(*:focus)"));
    let md = applied(&design, "not-md").unwrap();
    assert_eq!(first_child(&md).params(), Some("not (width >= 48rem)"));
    let container = applied(&design, "not-@md").unwrap();
    assert_eq!(first_child(&container).params(), Some("not (width >= 28rem)"));
    let named = applied(&design, "not-@md/main").unwrap();
    assert_eq!(first_child(&named).params(), Some("main not (width >= 28rem)"));
    assert!(applied(&design, "not-before").is_none());
    assert!(applied(&design, "not-[>p]").is_none());
    assert!(applied(&design, "not-supports-[display:grid]").is_some());
  }

  #[test]
  fn negates_conditions() {
    assert_eq!(negate_condition("@media", "not print"), "print");
    assert_eq!(negate_condition("@media", " print"), "not print");
    assert_eq!(negate_condition("@container", "not (width > 1px)"), "(width > 1px)");
    assert_eq!(negate_condition("@container", "a not (width > 1px)"), "a (width > 1px)");
    assert_eq!(negate_condition("@container", "a (width > 1px)"), "a not (width > 1px)");
    assert_eq!(negate_condition("@container", "a"), "not a");
  }

  #[test]
  fn builds_compound_selectors() {
    let design = Design::new(theme());
    let group = applied(&design, "group-hover").unwrap();
    assert_eq!(first_child(&group).selector(), Some(":is(:where(.group):hover &)"));
    let peer = applied(&design, "peer-focus/name").unwrap();
    assert_eq!(first_child(&peer).selector(), Some(":is(:where(.peer\\/name):focus ~ &)"));
    let has = applied(&design, "has-checked").unwrap();
    assert_eq!(first_child(&has).selector(), Some("&:has(*:checked)"));
    assert!(applied(&design, "group-md").is_none());
    assert!(applied(&design, "has-before").is_none());
    assert!(applied(&design, "group-[>p]").is_none());
  }

  #[test]
  fn orders_breakpoints() {
    let design = Design::new(theme());
    let variant = |name: &str| design.parse_variant(name).unwrap();
    let compare = |a: &str, z: &str| design.variants.compare(Some(&variant(a)), Some(&variant(z)));
    assert_eq!(compare("sm", "md"), Ordering::Less);
    assert_eq!(compare("lg", "md"), Ordering::Greater);
    assert_eq!(compare("min-[50rem]", "lg"), Ordering::Less);
    assert_eq!(compare("max-md", "max-sm"), Ordering::Less);
    assert_eq!(compare("max-sm", "sm"), Ordering::Less);
    assert_eq!(compare("@sm", "@md"), Ordering::Less);
    assert_eq!(compare("@max-md", "@max-sm"), Ordering::Less);
    assert_eq!(compare("min-[10px]", "min-[2rem]"), Ordering::Less);
    assert!(design.parse_variant("max-[var(--a)]").is_some());
    assert!(applied(&design, "max-[var(--a)]").is_none());
  }

  #[test]
  fn reads_attribute_selectors() {
    assert!(is_attribute_selector("[aria-sort=\"ascending\"]"));
    assert!(is_attribute_selector("[data-a]"));
    assert!(is_attribute_selector("[data-a=\"b\" i]"));
    assert!(!is_attribute_selector("[data-a=\"b\" x]"));
    assert!(!is_attribute_selector("[data-a b]"));
    assert_eq!(quote_attribute_value("a=b"), "a=\"b\"");
    assert_eq!(quote_attribute_value("a=b i"), "a=\"b\" i");
    assert_eq!(quote_attribute_value("a='b'"), "a='b'");
    let design = Design::new(theme());
    assert!(applied(&design, "data-[a=b_i]").is_some());
    assert!(applied(&design, "aria-[a_b]").is_none());
    assert!(applied(&design, "nth-3").is_some());
    assert!(applied(&design, "nth-a").is_none());
  }

  #[test]
  fn builds_supports_queries() {
    assert_eq!(supports_query("display"), "(display: var(--tw))");
    assert_eq!(supports_query("display:grid"), "(display:grid)");
    assert_eq!(supports_query("not(display:grid)"), " not (display:grid)");
    assert_eq!(supports_query("selector(a:not(b))"), "selector(a:not(b))");
  }

  #[test]
  fn reads_custom_variants() {
    let mut design = Design::new(theme());
    let body = vec![Node::Rule(crate::tailwind::ast::rule(
      "@media (x)",
      vec![Node::Rule(style_rule("&:hover", vec![Node::Rule(at_rule("@slot", "", Vec::new()))]))],
    ))];
    from_ast(&mut design.variants, "foo", body);
    let rule = applied(&design, "foo").unwrap();
    assert_eq!(first_child(&rule).params(), Some("(x)"));
    assert!(applied(&design, "not-foo").is_some());
  }
}
