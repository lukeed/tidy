//! Builds a design system from a style sheet, as Tailwind's `parseCss` does: it follows `@import`, and reads `@theme`,
//! `@utility`, `@custom-variant` and the options of `@import "tailwindcss"`.

use super::ast::{Context, Node, Rule, RuleKind, rule, style_rule};
use super::css_parser;
use super::design::Design;
use super::theme::{Theme, options, unescape};
use super::value::{self, segment};
use super::variants::compounds_for_selectors;
use rustc_hash::FxHashSet;

/// `theme.css` of Tailwind CSS 4.3.5, the theme that the plugin reads without a style sheet.
pub(crate) const THEME: &str = include_str!("css/theme.css");

/// The files of the `tailwindcss` package that a style sheet imports, for when it isn't installed.
pub(crate) fn bundled(id: &str) -> Option<&'static str> {
  Some(match id {
    "tailwindcss" | "tailwindcss/index" | "tailwindcss/index.css" => include_str!("css/index.css"),
    "tailwindcss/preflight" | "tailwindcss/preflight.css" => include_str!("css/preflight.css"),
    "tailwindcss/theme" | "tailwindcss/theme.css" => THEME,
    "tailwindcss/utilities" | "tailwindcss/utilities.css" => include_str!("css/utilities.css"),
    _ => return None,
  })
}

/// A style sheet that `@import` loads.
pub struct Loaded {
  pub content: String,
  /// The directory that its own imports resolve from.
  pub base: String,
}

/// Loads the style sheet that `@import "<id>"` means, from the directory `base`.
pub type Load<'l> = &'l mut dyn FnMut(&str, &str) -> Result<Loaded, String>;

/// A design system, and what it couldn't read.
pub(crate) struct Built {
  pub(crate) design: Design,
  /// The `@plugin` and `@config` paths, whose JavaScript tidy doesn't run.
  pub(crate) scripts: Vec<String>,
}

/// `parseCss`
pub(crate) fn build(css: &str, base: &str, load: Load) -> Result<Built, String> {
  let context = Context { base: Some(base.to_owned()), ..Context::default() };
  let mut ast = vec![Node::Context(context, css_parser::parse(css)?)];
  substitute_imports(&mut ast, base, load, 0)?;
  let mut state = State::default();
  walk(&mut ast, &Context::default(), false, &mut |node, context, is_nested| {
    visit(node, context, is_nested, &mut state)
  })?;
  let mut design = Design::new(std::mem::take(&mut state.theme));
  design.important = state.important;
  design.invalid = state.invalid;
  let mut scripts = Vec::new();
  walk(&mut ast, &Context::default(), false, &mut |node, _, is_nested| {
    let Node::Rule(rule) = node else { return Ok(Act::Continue) };
    match rule.name() {
      Some("@plugin" | "@config") if is_nested => {
        Err(format!("`{}` cannot be nested.", rule.name().unwrap_or_default()))
      }
      Some("@plugin" | "@config") => {
        scripts.push(rule.params().unwrap_or_default().trim_matches(['"', '\'']).to_owned());
        Ok(Act::Replace(Vec::new()))
      }
      _ => Ok(Act::Continue),
    }
  })?;
  for (name, _) in &state.variants {
    design.variants.add_static(name, |_, _, _| Some(()), None);
  }
  for name in topological_order(&state.variants)? {
    if let Some((_, variant)) = state.variants.iter().find(|(it, _)| *it == name) {
      variant.register(&name, &mut design);
    }
  }
  for utility in state.utilities {
    utility.register(&mut design.utilities);
  }
  Ok(Built { design, scripts })
}

#[derive(Default)]
struct State {
  theme: Theme,
  important: bool,
  invalid: FxHashSet<String>,
  has_utilities: bool,
  /// The custom variants, in the order they were declared.
  variants: Vec<(String, CustomVariant)>,
  utilities: Vec<super::utilities::css::CssUtility>,
}

/// A `@custom-variant`.
enum CustomVariant {
  /// `@custom-variant hocus (&:hover, &:focus);`
  Selectors { style: Vec<String>, at: Vec<String> },
  /// `@custom-variant hocus { &:hover { @slot; } }`, with the variants it uses.
  Body { nodes: Vec<Node>, dependencies: Vec<String> },
}

impl CustomVariant {
  fn dependencies(&self) -> &[String] {
    match self {
      CustomVariant::Selectors { .. } => &[],
      CustomVariant::Body { dependencies, .. } => dependencies,
    }
  }

  fn register(&self, name: &str, design: &mut Design) {
    match self {
      CustomVariant::Selectors { style, at } => {
        let uses_scope = at.iter().any(|it| it.starts_with("@scope"));
        let selectors: Vec<&str> = style.iter().chain(at).map(String::as_str).collect();
        let (style, at) = (style.clone(), at.clone());
        let apply = move |rule: &mut Rule, _: &super::candidate::Variant, _: &Design| {
          let body = std::mem::take(&mut rule.nodes);
          let slot = match uses_scope {
            true => {
              vec![Node::Context(Context { source: Some("user"), ..Context::default() }, body)]
            }
            false => body,
          };
          let mut nodes = Vec::new();
          if !style.is_empty() {
            nodes.push(Node::Rule(style_rule(style.join(", "), slot.clone())));
          }
          for selector in &at {
            nodes.push(Node::Rule(super::ast::rule(selector, slot.clone())));
          }
          rule.nodes = match uses_scope {
            true => {
              vec![Node::Context(Context { source: Some("variant"), ..Context::default() }, nodes)]
            }
            false => nodes,
          };
          Some(())
        };
        design.variants.add_static(name, apply, Some(compounds_for_selectors(&selectors)));
      }
      CustomVariant::Body { nodes, .. } => {
        super::variants::create::from_ast(&mut design.variants, name, nodes.clone())
      }
    }
  }
}

/// `topologicalSort` of the custom variants by the variants their bodies use.
fn topological_order(variants: &[(String, CustomVariant)]) -> Result<Vec<String>, String> {
  fn visit<'v>(
    name: &'v str,
    variants: &'v [(String, CustomVariant)],
    path: &mut Vec<&'v str>,
    seen: &mut FxHashSet<&'v str>,
    sorted: &mut Vec<String>,
  ) -> Result<(), String> {
    let Some((_, variant)) = variants.iter().find(|(it, _)| it == name) else { return Ok(()) };
    if seen.contains(name) {
      return Ok(());
    }
    if path.contains(&name) {
      return Err(format!(
        "Circular dependency detected in custom variants: {}",
        path.join(" -> ")
      ));
    }
    path.push(name);
    for dependency in variant.dependencies() {
      visit(dependency, variants, path, seen, sorted)?;
    }
    path.pop();
    seen.insert(name);
    sorted.push(name.to_owned());
    Ok(())
  }
  let (mut seen, mut sorted) = (FxHashSet::default(), Vec::new());
  for (name, _) in variants {
    visit(name, variants, &mut Vec::new(), &mut seen, &mut sorted)?;
  }
  Ok(sorted)
}

/// What a visitor tells [`walk`] to do next.
enum Act {
  Continue,
  Skip,
  /// Put these nodes in the node's place, and visit them.
  Replace(Vec<Node>),
  /// Put these nodes in the node's place, and go on after them.
  ReplaceSkip(Vec<Node>),
}

type Visit<'v> = dyn FnMut(&mut Node, &Context, bool) -> Result<Act, String> + 'v;

/// Tailwind's `walk`, with the merged context of the context nodes around each node, and whether it has a parent that
/// isn't a context node.
fn walk(
  nodes: &mut Vec<Node>,
  context: &Context,
  is_nested: bool,
  visit: &mut Visit,
) -> Result<(), String> {
  let mut at = 0;
  while at < nodes.len() {
    match visit(&mut nodes[at], context, is_nested)? {
      Act::Replace(replacement) => {
        nodes.splice(at..at + 1, replacement);
        continue;
      }
      Act::ReplaceSkip(replacement) => {
        let count = replacement.len();
        nodes.splice(at..at + 1, replacement);
        at += count;
        continue;
      }
      Act::Skip => {}
      Act::Continue => match &mut nodes[at] {
        Node::Context(inner, children) => {
          walk(children, &merged(context, inner), is_nested, visit)?
        }
        Node::Rule(rule) => walk(&mut rule.nodes, context, true, visit)?,
        Node::AtRoot(children) => walk(children, context, true, visit)?,
        Node::Declaration(_) | Node::Comment(_) => {}
      },
    }
    at += 1;
  }
  Ok(())
}

/// `Object.assign` of a context node's context onto the ones around it.
fn merged(outer: &Context, inner: &Context) -> Context {
  Context {
    reference: outer.reference || inner.reference,
    theme: outer.theme || inner.theme,
    source: inner.source.or(outer.source),
    base: inner.base.clone().or_else(|| outer.base.clone()),
  }
}

/// `IS_VALID_VARIANT_NAME`: `^@?[a-z0-9][a-zA-Z0-9_-]*(?<![_-])$`
fn is_valid_variant_name(name: &str) -> bool {
  let name = name.strip_prefix('@').unwrap_or(name);
  let bytes = name.as_bytes();
  bytes.first().is_some_and(|it| it.is_ascii_lowercase() || it.is_ascii_digit())
    && bytes.iter().all(|it| it.is_ascii_alphanumeric() || matches!(it, b'_' | b'-'))
    && !matches!(bytes.last(), Some(b'_' | b'-'))
}

/// The paths that `@source` and `source(…)` take: in quotes, of which Tailwind checks the first and the last.
fn is_quoted(path: &str) -> bool {
  match path.chars().next() {
    Some(quote @ ('"' | '\'')) => path.ends_with(quote),
    _ => false,
  }
}

fn visit(
  node: &mut Node,
  context: &Context,
  is_nested: bool,
  state: &mut State,
) -> Result<Act, String> {
  let Node::Rule(rule) = node else { return Ok(Act::Continue) };
  let RuleKind::At(name, params) = &mut rule.kind else { return Ok(Act::Continue) };
  if name == "@tailwind" && params.starts_with("utilities") {
    if state.has_utilities || context.reference {
      return Ok(Act::Replace(Vec::new()));
    }
    for param in segment(params, b' ') {
      if let Some(path) = param.strip_prefix("source(").and_then(|it| it.strip_suffix(')'))
        && path != "none"
        && !is_quoted(path)
      {
        return Err("`source(…)` paths must be quoted.".into());
      }
    }
    state.has_utilities = true;
  }
  if name == "@utility" {
    let params = params.clone();
    if is_nested {
      return Err("`@utility` cannot be nested.".into());
    }
    if rule.nodes.is_empty() {
      return Err(format!(
        "`@utility {params}` is empty. Utilities should include at least one property."
      ));
    }
    let utility = super::utilities::css::create_css_utility(rule)
      .ok_or_else(|| invalid_utility_name(&params))?;
    state.utilities.push(utility);
    return Ok(Act::Continue);
  }
  if name == "@source" {
    if !rule.nodes.is_empty() {
      return Err("`@source` cannot have a body.".into());
    }
    if is_nested {
      return Err("`@source` cannot be nested.".into());
    }
    let mut path = params.as_str();
    let is_not = path.starts_with("not ");
    if is_not {
      path = &path[4..];
    }
    let inline = path
      .strip_prefix("inline(")
      .map(|it| it.get(..it.len().saturating_sub(1)).unwrap_or_default().trim());
    let path = inline.unwrap_or(path);
    if !is_quoted(path) {
      return Err("`@source` paths must be quoted.".into());
    }
    if inline.is_some() && is_not {
      for source in segment(&path[1..path.len() - 1], b' ') {
        state.invalid.extend(expand(source)?);
      }
    }
    return Ok(Act::ReplaceSkip(Vec::new()));
  }
  if name == "@variant" && !is_nested {
    let has_slot = !super::ast::walk(&mut rule.nodes, &mut |child| match child {
      Node::Rule(rule) if rule.name() == Some("@slot") => super::ast::Walk::Stop,
      _ => super::ast::Walk::Continue,
    });
    if rule.nodes.is_empty() || has_slot {
      *name = "@custom-variant".into();
    }
  }
  if name == "@custom-variant" {
    if is_nested {
      return Err("`@custom-variant` cannot be nested.".into());
    }
    let parts = segment(params, b' ');
    let (variant, selector) = (parts[0].to_owned(), parts.get(1).map(|it| (*it).to_owned()));
    if !is_valid_variant_name(&variant) {
      return Err(format!(
        "`@custom-variant {variant}` defines an invalid variant name. Variants should only contain alphanumeric, dashes, or underscore characters and start with a lowercase letter or number."
      ));
    }
    if !rule.nodes.is_empty() && selector.is_some() {
      return Err(format!("`@custom-variant {variant}` cannot have both a selector and a body."));
    }
    let custom = match selector {
      None if rule.nodes.is_empty() => {
        return Err(format!("`@custom-variant {variant}` has no selector or body."));
      }
      Some(selector) => {
        let inner = selector.get(1..selector.len().saturating_sub(1)).unwrap_or_default();
        let selectors = segment(inner, b',');
        if selectors.iter().any(|it| it.trim().is_empty()) {
          return Err(format!(
            "`@custom-variant {variant} ({})` selector is invalid.",
            selectors.join(",")
          ));
        }
        let (at, style): (Vec<String>, Vec<String>) =
          selectors.iter().map(|it| it.trim().to_owned()).partition(|it| it.starts_with('@'));
        CustomVariant::Selectors { style, at }
      }
      None => {
        let mut dependencies = Vec::new();
        super::ast::walk(&mut rule.nodes, &mut |child| {
          if let Node::Rule(rule) = child
            && rule.name() == Some("@variant")
          {
            dependencies.push(rule.params().unwrap_or_default().to_owned());
          }
          super::ast::Walk::Continue
        });
        CustomVariant::Body { nodes: rule.nodes.clone(), dependencies }
      }
    };
    match state.variants.iter_mut().find(|(it, _)| *it == variant) {
      Some(existing) => existing.1 = custom,
      None => state.variants.push((variant, custom)),
    }
    return Ok(Act::ReplaceSkip(Vec::new()));
  }
  if name == "@media" {
    let params_list: Vec<String> = segment(params, b' ').into_iter().map(str::to_owned).collect();
    let mut unknown = Vec::new();
    for param in &params_list {
      if param.starts_with("source(") {
        continue;
      } else if let Some(theme) =
        param.strip_prefix("theme(").map(|it| &it[..it.len().saturating_sub(1)])
      {
        let has_reference = theme.contains("reference");
        let mut has_other = false;
        walk(&mut rule.nodes, &Context::default(), true, &mut |child, _, _| match child {
          Node::Context(..) => Ok(Act::Continue),
          Node::Rule(Rule { kind: RuleKind::At(name, params), .. }) if name == "@theme" => {
            params.push(' ');
            params.push_str(theme);
            Ok(Act::Skip)
          }
          Node::Rule(Rule { kind: RuleKind::At(..), .. }) => Ok(Act::Continue),
          _ => {
            has_other = true;
            Ok(Act::Continue)
          }
        })?;
        if has_reference && has_other {
          return Err(
            "Files imported with `@import \"…\" theme(reference)` must only contain `@theme` blocks.\nUse `@reference \"…\";` instead."
              .into(),
          );
        }
      } else if let Some(prefix) =
        param.strip_prefix("prefix(").map(|it| &it[..it.len().saturating_sub(1)])
      {
        walk(&mut rule.nodes, &Context::default(), true, &mut |child, _, _| match child {
          Node::Rule(Rule { kind: RuleKind::At(name, params), .. }) if name == "@theme" => {
            params.push_str(&format!(" prefix({prefix})"));
            Ok(Act::Skip)
          }
          _ => Ok(Act::Continue),
        })?;
      } else if param == "important" {
        state.important = true;
      } else if param == "reference" {
        let nodes = std::mem::take(&mut rule.nodes);
        rule.nodes = vec![Node::Context(Context { reference: true, ..Context::default() }, nodes)];
      } else {
        unknown.push(param.clone());
      }
    }
    if !unknown.is_empty() {
      *params = unknown.join(" ");
    } else if !params_list.is_empty() {
      return Ok(Act::Replace(std::mem::take(&mut rule.nodes)));
    }
    return Ok(Act::Continue);
  }
  if name == "@theme" {
    let (mut theme_options, prefix) = theme_options(params);
    if context.reference {
      theme_options |= options::REFERENCE;
    }
    if let Some(prefix) = prefix {
      if prefix.is_empty() || !prefix.bytes().all(|it| it.is_ascii_lowercase()) {
        return Err(format!(
          "The prefix \"{prefix}\" is invalid. Prefixes must be lowercase ASCII letters (a-z) only."
        ));
      }
      state.theme.prefix = Some(prefix);
    }
    let mut result = Ok(());
    walk(&mut rule.nodes, context, true, &mut |child, _, _| match child {
      Node::Rule(rule) if rule.name() == Some("@keyframes") => Ok(Act::Skip),
      Node::Comment(_) => Ok(Act::Continue),
      Node::Declaration(declaration) if declaration.property.starts_with("--") => {
        let value = declaration.value.clone().unwrap_or_default();
        if let Err(error) = state.theme.add(&unescape(&declaration.property), &value, theme_options)
        {
          result = Err(error);
        }
        Ok(Act::Continue)
      }
      Node::Context(..) => Ok(Act::Continue),
      _ => Err("`@theme` blocks must only contain custom properties or `@keyframes`.".into()),
    })?;
    result?;
    return Ok(Act::ReplaceSkip(Vec::new()));
  }
  Ok(Act::Continue)
}

fn invalid_utility_name(params: &str) -> String {
  if !params.ends_with("-*") {
    if params.ends_with('*') {
      return format!(
        "`@utility {params}` defines an invalid utility name. A functional utility must end in `-*`."
      );
    }
    if params.contains('*') {
      return format!(
        "`@utility {params}` defines an invalid utility name. The dynamic portion marked by `-*` must appear once at the end."
      );
    }
  }
  format!(
    "`@utility {params}` defines an invalid utility name. Utilities should be alphanumeric and start with a lowercase letter."
  )
}

/// `parseThemeOptions`
fn theme_options(params: &str) -> (u8, Option<String>) {
  let mut found = options::NONE;
  let mut prefix = None;
  for option in segment(params, b' ') {
    match option {
      "reference" => found |= options::REFERENCE,
      "inline" => found |= options::INLINE,
      "default" => found |= options::DEFAULT,
      "static" => found |= options::STATIC,
      _ => {
        if let Some(inner) = option.strip_prefix("prefix(").and_then(|it| it.strip_suffix(')')) {
          prefix = Some(inner.to_owned());
        }
      }
    }
  }
  (found, prefix)
}

/// `substituteAtImports`: replaces each `@import` and `@reference` with the style sheet it loads.
fn substitute_imports(
  ast: &mut Vec<Node>,
  base: &str,
  load: Load,
  depth: u32,
) -> Result<(), String> {
  let mut error = None;
  walk(ast, &Context::default(), false, &mut |node, _, _| {
    let Node::Rule(import) = node else { return Ok(Act::Continue) };
    let is_reference = import.name() == Some("@reference");
    if !matches!(import.name(), Some("@import" | "@reference")) {
      return Ok(Act::Continue);
    }
    let Some(mut parsed) = parse_import_params(&value::parse(import.params().unwrap_or_default()))?
    else {
      return Ok(Act::Continue);
    };
    if is_reference {
      parsed.media = Some("reference".into());
    }
    if ["data:", "http://", "https://"].iter().any(|it| parsed.uri.starts_with(it)) {
      return Ok(Act::Continue);
    }
    if depth > 100 {
      return Err(format!(
        "Exceeded maximum recursion depth while resolving `{}` in `{base}`)",
        parsed.uri
      ));
    }
    let loaded = match load(&parsed.uri, base) {
      Ok(loaded) => loaded,
      Err(it) => {
        error = Some(it);
        return Ok(Act::Skip);
      }
    };
    let mut imported = css_parser::parse(&loaded.content)?;
    substitute_imports(&mut imported, &loaded.base, &mut *load, depth + 1)?;
    let mut root =
      vec![Node::Context(Context { base: Some(loaded.base), ..Context::default() }, imported)];
    if let Some(layer) = parsed.layer {
      root = vec![Node::Rule(super::ast::at_rule("@layer", layer, root))];
    }
    if let Some(media) = parsed.media {
      root = vec![Node::Rule(super::ast::at_rule("@media", media, root))];
    }
    if let Some(supports) = parsed.supports {
      let supports = match supports.starts_with('(') {
        true => supports,
        false => format!("({supports})"),
      };
      root = vec![Node::Rule(super::ast::at_rule("@supports", supports, root))];
    }
    Ok(Act::ReplaceSkip(vec![Node::Context(Context::default(), root)]))
  })?;
  error.map_or(Ok(()), Err)
}

struct Import {
  uri: String,
  layer: Option<String>,
  media: Option<String>,
  supports: Option<String>,
}

/// `parseImportParams`
fn parse_import_params(params: &[value::Node]) -> Result<Option<Import>, String> {
  let mut uri: Option<String> = None;
  let (mut layer, mut media, mut supports) = (None, None, None);
  for (at, node) in params.iter().enumerate() {
    if matches!(node, value::Node::Separator(_)) {
      continue;
    }
    if let value::Node::Word(word) = node
      && uri.is_none()
    {
      if !word.starts_with(['"', '\'']) {
        return Ok(None);
      }
      uri = Some(word.get(1..word.len().saturating_sub(1)).unwrap_or_default().to_owned());
      continue;
    }
    if let value::Node::Function(name, _) = node
      && name.eq_ignore_ascii_case("url")
    {
      return Ok(None);
    }
    if uri.is_none() {
      return Ok(None);
    }
    if matches!(node, value::Node::Word(_) | value::Node::Function(..))
      && node.value().eq_ignore_ascii_case("layer")
    {
      if layer.is_some() {
        return Ok(None);
      }
      if supports.is_some() {
        return Err(
          "`layer(…)` in an `@import` should come before any other functions or conditions".into(),
        );
      }
      layer = Some(match node {
        value::Node::Function(_, nodes) => value::to_css(nodes),
        _ => String::new(),
      });
      continue;
    }
    if let value::Node::Function(name, nodes) = node
      && name.eq_ignore_ascii_case("supports")
    {
      if supports.is_some() {
        return Ok(None);
      }
      supports = Some(value::to_css(nodes));
      continue;
    }
    media = Some(value::to_css(&params[at..]));
    break;
  }
  Ok(uri.map(|uri| Import { uri, layer, media, supports }))
}

/// `expand`: brace expansion, for `@source not inline("{a,b}-c")`.
fn expand(pattern: &str) -> Result<Vec<String>, String> {
  let Some(index) = pattern.find('{') else { return Ok(vec![pattern.to_owned()]) };
  let (pre, rest) = pattern.split_at(index);
  let mut end = rest.rfind('}');
  let mut depth = 0;
  for (at, char) in rest.char_indices() {
    match char {
      '{' => depth += 1,
      '}' => {
        depth -= 1;
        if depth == 0 {
          end = Some(at);
          break;
        }
      }
      _ => {}
    }
  }
  let end = end.ok_or_else(|| format!("The pattern `{pattern}` is not balanced."))?;
  let inside = &rest[1..end];
  let post = &rest[end + 1..];
  let mut parts = Vec::new();
  for part in sequence(inside)?
    .unwrap_or_else(|| segment(inside, b',').into_iter().map(str::to_owned).collect())
  {
    parts.extend(expand(&part)?);
  }
  let mut result = Vec::new();
  for tail in expand(post)? {
    for part in &parts {
      result.push(format!("{pre}{part}{tail}"));
    }
  }
  Ok(result)
}

/// `expandSequence`, for `NUMERICAL_RANGE`: `1..5` or `0..10..2`.
fn sequence(text: &str) -> Result<Option<Vec<String>>, String> {
  let parts: Vec<&str> = text.split("..").collect();
  let is_number = |it: &str| {
    let digits = it.strip_prefix('-').unwrap_or(it);
    !digits.is_empty() && digits.bytes().all(|it| it.is_ascii_digit())
  };
  if !(2..=3).contains(&parts.len()) || !parts.iter().all(|it| is_number(it)) {
    return Ok(None);
  }
  let parse = |it: &str| it.parse::<i64>().unwrap_or_default();
  let (start, end) = (parse(parts[0]), parse(parts[1]));
  let mut step = parts.get(2).map_or(if start <= end { 1 } else { -1 }, |it| parse(it));
  if step == 0 {
    return Err("Step cannot be zero in sequence expansion.".into());
  }
  let increasing = start < end;
  if increasing == (step < 0) {
    step = -step;
  }
  let mut result = Vec::new();
  let mut at = start;
  while if increasing { at <= end } else { at >= end } {
    result.push(at.to_string());
    at += step;
  }
  Ok(Some(result))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn expands_braces() {
    assert_eq!(expand("a-{b,c}").unwrap(), ["a-b", "a-c"]);
    assert_eq!(expand("p-{1..3}").unwrap(), ["p-1", "p-2", "p-3"]);
    assert_eq!(expand("{a,b}-{c,d}").unwrap(), ["a-c", "b-c", "a-d", "b-d"]);
  }

  #[test]
  fn checks_variant_names() {
    assert!(is_valid_variant_name("hocus"));
    assert!(is_valid_variant_name("@lg"));
    assert!(!is_valid_variant_name("Hocus"));
    assert!(!is_valid_variant_name("a-"));
  }
}
