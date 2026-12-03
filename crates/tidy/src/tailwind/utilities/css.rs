//! `createCssUtility`: the utilities of `@utility` rules in a style sheet.

use super::{Out, Utilities};
use crate::tailwind::ast::{Node, Rule};
use crate::tailwind::candidate::{Candidate, Modifier, UtilityValue};
use crate::tailwind::design::Design;
use crate::tailwind::infer::{
  DataType, infer_data_type, is_multiple_of_quarter, is_positive_integer, js_to_number,
};
use crate::tailwind::theme::unescape;
use crate::tailwind::value::{self, is_js_space, segment};

/// `BARE_VALUE_DATA_TYPES`
const BARE_VALUE_DATA_TYPES: [&str; 4] = ["number", "integer", "ratio", "percentage"];

/// The utility of one `@utility` rule, to register once the design system exists.
pub(crate) struct CssUtility {
  name: String,
  nodes: Vec<Node>,
  is_functional: bool,
}

/// `createCssUtility`: `None` if the rule's name isn't a valid utility name.
pub(crate) fn create_css_utility(node: &Rule) -> Option<CssUtility> {
  let name = unescape(node.params().unwrap_or_default());
  if is_valid_functional_utility_name(&name) {
    let mut nodes = node.nodes.clone();
    normalize_nodes(&mut nodes);
    return Some(CssUtility {
      name: name[..name.len() - 2].to_owned(),
      nodes,
      is_functional: true,
    });
  }
  if is_valid_static_utility_name(&name) {
    return Some(CssUtility { name, nodes: node.nodes.clone(), is_functional: false });
  }
  None
}

impl CssUtility {
  pub(crate) fn register(self, utilities: &mut Utilities) {
    let CssUtility { name, nodes, is_functional } = self;
    match is_functional {
      true => utilities.add_functional(
        &name,
        move |candidate, design| compile(&nodes, candidate, design),
        &[],
      ),
      false => utilities.add_static(&name, move |_, _| Out::Nodes(nodes.clone())),
    }
  }
}

/// Normalizes the theme keys in each `--value()` and `--modifier()`, as `createCssUtility` does before registering.
fn normalize_nodes(nodes: &mut [Node]) {
  for node in nodes {
    match node {
      Node::Declaration(declaration) => {
        let Some(value) = &declaration.value else { continue };
        if value.is_empty() || !(value.contains("--value(") || value.contains("--modifier(")) {
          continue;
        }
        let mut ast = value::parse(value);
        normalize_functions(&mut ast);
        declaration.value = Some(value::to_css(&ast));
      }
      Node::Rule(rule) => normalize_nodes(&mut rule.nodes),
      Node::Context(_, children) | Node::AtRoot(children) => normalize_nodes(children),
      Node::Comment(_) => {}
    }
  }
}

fn normalize_functions(nodes: &mut [value::Node]) {
  for node in nodes {
    let value::Node::Function(name, arguments) = node else { continue };
    if name == "--value" || name == "--modifier" {
      *arguments = value::parse(&normalize_arguments(arguments));
    }
    normalize_functions(arguments);
  }
}

fn normalize_arguments(arguments: &[value::Node]) -> String {
  let css = value::to_css(arguments);
  let normalized: Vec<String> = (segment(&css, b','))
    .into_iter()
    .map(|argument| {
      let argument = argument.trim_matches(is_js_space);
      if argument.starts_with("--default(") {
        return argument.to_owned();
      }
      let argument = join_nested_keys(&argument.replace("\\*", "*"));
      let mut argument = collapse_stars(&argument.replace(is_js_space, ""));
      if argument.starts_with("--") && !argument.contains('(') && !argument.contains("-*") {
        argument.push_str("-*");
      }
      argument
    })
    .collect();
  normalized.join(",")
}

fn is_line_terminator(char: char) -> bool {
  matches!(char, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `arg.replace(/--(.*?)\s--(.*?)/g, '--$1-*--$2')`
fn join_nested_keys(argument: &str) -> String {
  let chars: Vec<char> = argument.chars().collect();
  let mut joined = String::with_capacity(argument.len());
  let mut at = 0;
  'outer: while at < chars.len() {
    if chars[at] == '-' && chars.get(at + 1) == Some(&'-') {
      let mut end = at + 2;
      while end < chars.len() {
        if is_js_space(chars[end])
          && chars.get(end + 1) == Some(&'-')
          && chars.get(end + 2) == Some(&'-')
        {
          joined.push_str("--");
          joined.extend(&chars[at + 2..end]);
          joined.push_str("-*--");
          at = end + 3;
          continue 'outer;
        }
        if is_line_terminator(chars[end]) {
          break;
        }
        end += 1;
      }
    }
    joined.push(chars[at]);
    at += 1;
  }
  joined
}

/// `arg.replace(/(-\*){2,}/g, '-*')`
fn collapse_stars(argument: &str) -> String {
  let mut collapsed = String::with_capacity(argument.len());
  let mut rest = argument;
  while !rest.is_empty() {
    let stars = rest.as_bytes().chunks(2).take_while(|it| *it == b"-*").count();
    if stars >= 2 {
      collapsed.push_str("-*");
      rest = &rest[stars * 2..];
      continue;
    }
    let len = rest.chars().next().map_or(1, char::len_utf8);
    collapsed.push_str(&rest[..len]);
    rest = &rest[len..];
  }
  collapsed
}

/// What `--value()` or `--modifier()` resolves: the candidate's value, or its modifier.
#[derive(Clone, Copy)]
enum Input<'c> {
  Value(&'c UtilityValue),
  Modifier(&'c Modifier),
}

/// What resolving a declaration's functions found.
#[derive(Default)]
struct State {
  used_value: bool,
  resolved_value: bool,
  used_modifier: bool,
  resolved_modifier: bool,
  resolved_ratio: bool,
}

/// The functional utility of a `@utility name-*` rule.
fn compile(nodes: &[Node], candidate: &Candidate, design: &Design) -> Out {
  let value = candidate.value().map(Input::Value);
  let modifier = candidate.modifier().map(Input::Modifier);
  let mut nodes = nodes.to_vec();
  let mut state = State::default();
  let mut resolved = Vec::new();
  resolve_nodes(
    &mut nodes,
    true,
    &mut Vec::new(),
    (value, modifier),
    design,
    &mut state,
    &mut resolved,
  );
  if !state.used_value || !state.resolved_value {
    return Out::Null;
  }
  if state.used_modifier && !state.resolved_modifier && modifier.is_some() {
    return Out::Null;
  }
  if state.resolved_ratio && state.resolved_modifier {
    return Out::Null;
  }
  if modifier.is_some() && !state.resolved_ratio && !state.resolved_modifier {
    return Out::Null;
  }
  if state.resolved_ratio {
    resolved.sort_unstable_by(|a, z| z.cmp(a));
    for path in resolved {
      remove_at(&mut nodes, &path);
    }
  }
  Out::Nodes(nodes)
}

fn remove_at(nodes: &mut Vec<Node>, path: &[usize]) {
  match path {
    [] => {}
    [index] => {
      nodes.remove(*index);
    }
    [index, rest @ ..] => match &mut nodes[*index] {
      Node::Rule(rule) => remove_at(&mut rule.nodes, rest),
      Node::Context(_, children) | Node::AtRoot(children) => remove_at(children, rest),
      Node::Declaration(_) | Node::Comment(_) => {}
    },
  }
}

/// Resolves the functions in the declarations whose parent is a rule. `resolved` gets the path of each declaration
/// with a `--value()` that resolved to something other than a ratio.
fn resolve_nodes(
  nodes: &mut Vec<Node>,
  is_in_rule: bool,
  path: &mut Vec<usize>,
  inputs: (Option<Input>, Option<Input>),
  design: &Design,
  state: &mut State,
  resolved: &mut Vec<Vec<usize>>,
) {
  let mut at = 0;
  while at < nodes.len() {
    path.push(at);
    let mut is_removed = false;
    match &mut nodes[at] {
      Node::Declaration(declaration) if is_in_rule => {
        if let Some(text) = declaration.value.as_ref().filter(|it| !it.is_empty()) {
          let mut ast = value::parse(text);
          let mut found = Found::default();
          resolve_functions(&mut ast, inputs, design, state, &mut found);
          match found.is_removed {
            true => is_removed = true,
            false => {
              declaration.value = Some(value::to_css(&ast));
              if found.has_value {
                resolved.push(path.clone());
              }
            }
          }
        }
      }
      Node::Rule(rule) => {
        resolve_nodes(&mut rule.nodes, true, path, inputs, design, state, resolved)
      }
      Node::Context(_, children) | Node::AtRoot(children) => {
        resolve_nodes(children, false, path, inputs, design, state, resolved)
      }
      Node::Declaration(_) | Node::Comment(_) => {}
    }
    path.pop();
    match is_removed {
      true => {
        nodes.remove(at);
      }
      false => at += 1,
    }
  }
}

/// What resolving one declaration's functions found.
#[derive(Default)]
struct Found {
  is_removed: bool,
  /// A `--value()` resolved to something other than a ratio.
  has_value: bool,
}

/// Replaces each `--value()` and `--modifier()` with what it resolves to. Returns false to stop.
fn resolve_functions(
  nodes: &mut Vec<value::Node>,
  (value, modifier): (Option<Input>, Option<Input>),
  design: &Design,
  state: &mut State,
  found: &mut Found,
) -> bool {
  let mut at = 0;
  while at < nodes.len() {
    let value::Node::Function(name, arguments) = &mut nodes[at] else {
      at += 1;
      continue;
    };
    let input = match name.as_str() {
      "--value" => {
        state.used_value = true;
        value
      }
      "--modifier" => {
        state.used_modifier = true;
        modifier
      }
      _ => {
        if !resolve_functions(arguments, (value, modifier), design, state, found) {
          return false;
        }
        at += 1;
        continue;
      }
    };
    let is_value = name == "--value";
    let Some(resolution) = resolve_value_function(input, arguments, design) else {
      found.is_removed = true;
      return false;
    };
    match is_value {
      true => {
        state.resolved_value = true;
        match resolution.is_ratio {
          true => state.resolved_ratio = true,
          false => found.has_value = true,
        }
      }
      false => state.resolved_modifier = true,
    }
    let count = resolution.nodes.len();
    nodes.splice(at..at + 1, resolution.nodes);
    at += count;
  }
  true
}

fn without_last_char(text: &str) -> &str {
  text.char_indices().last().map_or(text, |(at, _)| &text[..at])
}

struct Resolution {
  nodes: Vec<value::Node>,
  is_ratio: bool,
}

fn is_quoted(text: &str) -> bool {
  text.starts_with(['\'', '"']) && text.as_bytes()[0] == text.as_bytes()[text.len() - 1]
}

/// `resolveValueFunction`
fn resolve_value_function(
  input: Option<Input>,
  arguments: &[value::Node],
  design: &Design,
) -> Option<Resolution> {
  let resolution = |nodes: Vec<value::Node>, is_ratio: bool| Some(Resolution { nodes, is_ratio });
  let Some(input) = input else {
    return arguments.iter().find_map(|it| match it {
      value::Node::Function(name, nodes) if name == "--default" => resolution(nodes.clone(), false),
      _ => None,
    });
  };
  let named = match input {
    Input::Value(UtilityValue::Named { value, .. }) | Input::Modifier(Modifier::Named(value)) => {
      Some(value.as_str())
    }
    _ => None,
  };
  for argument in arguments {
    let value::Node::Word(word) = argument else { continue };
    if let Some(named) = named {
      if is_quoted(word) && word.get(1..word.len() - 1) == Some(named) {
        return resolution(value::parse(named), false);
      }
      if word.starts_with("--") {
        if let Some(key) = word.strip_suffix("-*") {
          if let Some(resolved) =
            design.theme.resolve(Some(named), &[key]).filter(|it| !it.is_empty())
          {
            return resolution(value::parse(&resolved), false);
          }
          continue;
        }
        let mut keys: Vec<&str> = word.split("-*").collect();
        if keys.len() <= 1 {
          continue;
        }
        let namespace = keys.remove(0);
        let Some((_, extra)) = design.theme.resolve_with(named, &[namespace], &keys) else {
          continue;
        };
        let last = keys.last().copied().unwrap_or_default();
        if let Some((_, resolved)) = extra.iter().find(|(name, _)| name == last)
          && !resolved.is_empty()
        {
          return resolution(value::parse(resolved), false);
        }
        continue;
      }
      if !BARE_VALUE_DATA_TYPES.contains(&word.as_str()) {
        continue;
      }
      let resolved = match (word.as_str(), input) {
        ("ratio", Input::Value(UtilityValue::Named { fraction, .. })) => fraction.as_deref(),
        _ => Some(named),
      };
      let Some(resolved) = resolved.filter(|it| !it.is_empty()) else { continue };
      let Some(data_type) = DataType::of(word).and_then(|it| infer_data_type(resolved, &[it]))
      else {
        continue;
      };
      match data_type {
        DataType::Ratio => {
          let parts = segment(resolved, b'/');
          let is_integer = |part: Option<&&str>| {
            let number = part.map_or(f64::NAN, |it| js_to_number(it));
            number.is_finite() && number.fract() == 0.0 && number >= 0.0
          };
          if !is_integer(parts.first()) || !is_integer(parts.get(1)) {
            continue;
          }
          let trim = |part: &str| part.trim_matches(is_js_space).to_owned();
          let ratio = format!("{} / {}", trim(parts[0]), trim(parts[1]));
          return resolution(value::parse(&ratio), true);
        }
        DataType::Number if !is_multiple_of_quarter(resolved) => continue,
        DataType::Percentage if !is_positive_integer(without_last_char(resolved)) => continue,
        _ => return resolution(value::parse(resolved), false),
      }
    }
    let (arbitrary, hint) = match input {
      Input::Value(UtilityValue::Arbitrary { value, data_type }) => {
        (value.as_str(), data_type.as_deref())
      }
      Input::Modifier(Modifier::Arbitrary(value)) => (value.as_str(), None),
      _ => continue,
    };
    let Some(data_type) = word.strip_prefix('[').and_then(|it| it.strip_suffix(']')) else {
      continue;
    };
    if data_type == "*" {
      return resolution(value::parse(arbitrary), false);
    }
    if let Some(hint) = hint.filter(|it| !it.is_empty()) {
      if hint != data_type {
        continue;
      }
      return resolution(value::parse(arbitrary), false);
    }
    if DataType::of(data_type).and_then(|it| infer_data_type(arbitrary, &[it])).is_some() {
      return resolution(value::parse(arbitrary), false);
    }
  }
  None
}

/// The length of `UTILITY_ROOT`'s match, `^-?[a-z][a-zA-Z0-9_-]*`, at the start of `name`.
fn utility_root(name: &str) -> Option<usize> {
  let bytes = name.as_bytes();
  let start = usize::from(bytes.first() == Some(&b'-'));
  if !bytes.get(start).is_some_and(u8::is_ascii_lowercase) {
    return None;
  }
  let rest = bytes[start + 1..]
    .iter()
    .take_while(|it| it.is_ascii_alphanumeric() || matches!(it, b'_' | b'-'));
  Some(start + 1 + rest.count())
}

/// `isValidStaticUtilityName`
pub(crate) fn is_valid_static_utility_name(name: &str) -> bool {
  let Some(root_len) = utility_root(name) else { return false };
  let (root, value) = name.split_at(root_len);
  if value.is_empty() {
    return !root.ends_with('-');
  }
  let units: Vec<u16> = value.encode_utf16().collect();
  let root_last = root.encode_utf16().last();
  let is_digit = |unit: Option<u16>| unit.is_some_and(|it| (0x30..=0x39).contains(&it));
  let mut has_slash = false;
  for (at, &unit) in units.iter().enumerate() {
    let previous = match at {
      0 => root_last,
      _ => Some(units[at - 1]),
    };
    match unit {
      0x25 => {
        if at != units.len() - 1 || !is_digit(previous) {
          return false;
        }
      }
      0x2f => {
        if at == units.len() - 1 || has_slash {
          return false;
        }
        has_slash = true;
      }
      0x2e => {
        if !is_digit(previous) || !is_digit(units.get(at + 1).copied()) {
          return false;
        }
      }
      0x5f | 0x2d => {}
      _ if (0x61..=0x7a).contains(&unit)
        || (0x41..=0x5a).contains(&unit)
        || (0x30..=0x39).contains(&unit) => {}
      _ => return false,
    }
  }
  true
}

/// `isValidFunctionalUtilityName`
pub(crate) fn is_valid_functional_utility_name(name: &str) -> bool {
  let Some(name) = name.strip_suffix("-*") else { return false };
  utility_root(name).is_some_and(|it| it == name.len())
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::tailwind::ast::{at_rule, decl, style_rule};
  use crate::tailwind::candidate::parse_candidate;
  use crate::tailwind::theme::{Theme, options};

  fn design(rules: Vec<Rule>) -> Design {
    let mut theme = Theme::default();
    for (key, value) in [
      ("--tab-size-github", "8"),
      ("--text-sm", "14px"),
      ("--text-sm--line-height", "20px"),
      ("--spacing", "0.25rem"),
    ] {
      theme.add(key, value, options::NONE).unwrap();
    }
    let mut design = Design::new(theme);
    for rule in rules {
      create_css_utility(&rule).unwrap().register(&mut design.utilities);
    }
    design
  }

  fn compiled(design: &Design, class: &str) -> Vec<Vec<Node>> {
    let mut found = Vec::new();
    for candidate in parse_candidate(class, design) {
      let root = match &candidate.base {
        crate::tailwind::candidate::Base::Functional { root, .. }
        | crate::tailwind::candidate::Base::Static { root } => root.as_str(),
        crate::tailwind::candidate::Base::Arbitrary { .. } => "",
      };
      for utility in design.utilities.get(root) {
        if utility.kind != candidate_kind(&candidate) {
          continue;
        }
        if let Out::Nodes(nodes) = (utility.compile)(&candidate, design) {
          found.push(nodes);
        }
      }
    }
    found
  }

  fn candidate_kind(candidate: &Candidate) -> crate::tailwind::candidate::Kind {
    match candidate.base {
      crate::tailwind::candidate::Base::Static { .. } => crate::tailwind::candidate::Kind::Static,
      _ => crate::tailwind::candidate::Kind::Functional,
    }
  }

  fn values(nodes: &[Node]) -> Vec<String> {
    nodes
      .iter()
      .filter_map(|it| match it {
        Node::Declaration(declaration) => Some(format!(
          "{}: {}",
          declaration.property,
          declaration.value.clone().unwrap_or_default()
        )),
        _ => None,
      })
      .collect()
  }

  #[test]
  fn validates_names() {
    assert!(is_valid_static_utility_name("foo"));
    assert!(is_valid_static_utility_name("foo-1/2"));
    assert!(is_valid_static_utility_name("foo-1.5"));
    assert!(is_valid_static_utility_name("w-50%"));
    assert!(!is_valid_static_utility_name("foo-"));
    assert!(!is_valid_static_utility_name("foo-a%"));
    assert!(!is_valid_static_utility_name("foo-a.5"));
    assert!(!is_valid_static_utility_name("Foo"));
    assert!(!is_valid_static_utility_name("foo/"));
    assert!(is_valid_functional_utility_name("tab-*"));
    assert!(!is_valid_functional_utility_name("tab*"));
    assert!(!is_valid_functional_utility_name("tab-1/2-*"));
  }

  #[test]
  fn normalizes_theme_keys() {
    let argument = |text: &str| normalize_arguments(&value::parse(text));
    assert_eq!(argument("--spacing"), "--spacing-*");
    assert_eq!(argument("--text --line-height"), "--text-*--line-height");
    assert_eq!(argument("--text-\\* --line-height"), "--text-*--line-height");
    assert_eq!(argument("[ *]"), "[*]");
    assert_eq!(argument("integer, --tab-size"), "integer,--tab-size-*");
    assert_eq!(argument("--default(1 2)"), "--default(1 2)");
  }

  #[test]
  fn resolves_values() {
    let tab = at_rule(
      "@utility",
      "tabby-*",
      vec![
        decl("tab-size", "--value(integer)"),
        decl("tab-size", "--value(--tab-size)"),
        decl("tab-size", "--value([integer])"),
      ],
    );
    let design = design(vec![tab]);
    assert_eq!(values(&compiled(&design, "tabby-4")[0]), ["tab-size: 4"]);
    assert_eq!(values(&compiled(&design, "tabby-github")[0]), ["tab-size: var(--tab-size-github)"]);
    assert_eq!(values(&compiled(&design, "tabby-[3]")[0]), ["tab-size: 3"]);
    assert!(compiled(&design, "tabby-[3px]").is_empty());
    assert!(compiled(&design, "tabby-1/2").is_empty());
    assert!(compiled(&design, "tabby").is_empty());
  }

  #[test]
  fn resolves_ratios_and_modifiers() {
    let ratio = at_rule(
      "@utility",
      "ratio-*",
      vec![decl("aspect-ratio", "--value(ratio)"), decl("aspect-ratio", "--value(number)")],
    );
    let text = at_rule(
      "@utility",
      "type-*",
      vec![
        decl("font-size", "--value(--text)"),
        decl("line-height", "--modifier(--text-*--line-height, number)"),
      ],
    );
    let design = design(vec![ratio, text]);
    assert_eq!(values(&compiled(&design, "ratio-16/9")[0]), ["aspect-ratio: 16 / 9"]);
    assert_eq!(values(&compiled(&design, "ratio-2")[0]), ["aspect-ratio: 2"]);
    assert_eq!(values(&compiled(&design, "type-sm")[0]), ["font-size: var(--text-sm)"]);
    assert_eq!(
      values(&compiled(&design, "type-sm/2")[0]),
      ["font-size: var(--text-sm)", "line-height: 2"]
    );
    assert!(compiled(&design, "type-sm/x").is_empty());
  }

  #[test]
  fn uses_defaults_and_static_names() {
    let default =
      at_rule("@utility", "grow-*", vec![decl("flex-grow", "--value(--default(1), integer)")]);
    let hover = at_rule(
      "@utility",
      "foo",
      vec![Node::Rule(style_rule("&:hover", vec![decl("color", "red")]))],
    );
    let design = design(vec![default, hover]);
    assert_eq!(values(&compiled(&design, "grow")[0]), ["flex-grow: 1"]);
    assert_eq!(values(&compiled(&design, "grow-2")[0]), ["flex-grow: 2"]);
    assert_eq!(compiled(&design, "foo").len(), 1);
  }
}
