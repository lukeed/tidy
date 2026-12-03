//! Tailwind's CSS tree, as far as the order of classes needs it: the rules that a utility and its variants build.

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
  Rule(Rule),
  Declaration(Declaration),
  Comment(String),
  /// A context node: it only groups its children, which keep what is known about where they came from.
  Context(Context, Vec<Node>),
  /// Nodes that the printer hoists to the root, like `@property` rules.
  AtRoot(Vec<Node>),
}

/// What a context node records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Context {
  pub(crate) reference: bool,
  pub(crate) theme: bool,
  /// `source: "user"` or `source: "variant"`, around the body of an `@scope`.
  pub(crate) source: Option<&'static str>,
  pub(crate) base: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declaration {
  pub(crate) property: String,
  /// `None` for a declaration that the printer leaves out.
  pub(crate) value: Option<String>,
  pub(crate) important: bool,
}

/// A style rule, with a selector, or an at-rule, with a name that starts with `@`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Rule {
  pub(crate) kind: RuleKind,
  pub(crate) nodes: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RuleKind {
  Style(String),
  At(String, String),
}

impl Rule {
  pub(crate) fn is_style(&self) -> bool {
    matches!(self.kind, RuleKind::Style(_))
  }

  pub(crate) fn selector(&self) -> Option<&str> {
    match &self.kind {
      RuleKind::Style(selector) => Some(selector),
      RuleKind::At(..) => None,
    }
  }

  pub(crate) fn name(&self) -> Option<&str> {
    match &self.kind {
      RuleKind::At(name, _) => Some(name),
      RuleKind::Style(_) => None,
    }
  }

  pub(crate) fn params(&self) -> Option<&str> {
    match &self.kind {
      RuleKind::At(_, params) => Some(params),
      RuleKind::Style(_) => None,
    }
  }
}

pub(crate) fn style_rule(selector: impl Into<String>, nodes: Vec<Node>) -> Rule {
  Rule { kind: RuleKind::Style(selector.into()), nodes }
}

pub(crate) fn at_rule(
  name: impl Into<String>,
  params: impl Into<String>,
  nodes: Vec<Node>,
) -> Rule {
  Rule { kind: RuleKind::At(name.into(), params.into()), nodes }
}

/// `rule`: an at-rule if `selector` starts with `@`.
pub(crate) fn rule(selector: &str, nodes: Vec<Node>) -> Rule {
  match selector.starts_with('@') {
    true => parse_at_rule(selector, nodes),
    false => style_rule(selector, nodes),
  }
}

/// `parseAtRule`: the name ends at the first space, tab or `(` after `@page`'s length.
pub(crate) fn parse_at_rule(buffer: &str, nodes: Vec<Node>) -> Rule {
  let end = (buffer.char_indices())
    .skip_while(|&(at, _)| at < 5)
    .find(|&(_, char)| matches!(char, ' ' | '\t' | '('))
    .map_or(buffer.len(), |(at, _)| at);
  at_rule(buffer[..end].trim(), buffer[end..].trim(), nodes)
}

pub(crate) fn decl(property: impl Into<String>, value: impl Into<String>) -> Node {
  Node::Declaration(Declaration {
    property: property.into(),
    value: Some(value.into()),
    important: false,
  })
}

/// A declaration without a value, which the printer leaves out.
pub(crate) fn empty_decl(property: impl Into<String>) -> Node {
  Node::Declaration(Declaration { property: property.into(), value: None, important: false })
}

pub(crate) fn at_root(nodes: Vec<Node>) -> Node {
  Node::AtRoot(nodes)
}

/// `property`: a `@property` rule for a custom property.
pub(crate) fn property(ident: &str, initial: Option<&str>, syntax: Option<&str>) -> Node {
  let mut nodes =
    vec![decl("syntax", format!("\"{}\"", syntax.unwrap_or("*"))), decl("inherits", "false")];
  if let Some(initial) = initial.filter(|it| !it.is_empty()) {
    nodes.push(decl("initial-value", initial));
  }
  Node::Rule(at_rule("@property", ident, nodes))
}

impl From<Rule> for Node {
  fn from(rule: Rule) -> Node {
    Node::Rule(rule)
  }
}

/// What `walk`'s visitor tells it to do next.
pub(crate) enum Walk {
  Continue,
  /// Don't visit the node's children.
  Skip,
  Stop,
  /// Put these nodes in the node's place, and don't visit them.
  Replace(Vec<Node>),
}

/// Visits every node depth first. Returns false if the walk was stopped.
pub(crate) fn walk(nodes: &mut Vec<Node>, visit: &mut impl FnMut(&mut Node) -> Walk) -> bool {
  let mut at = 0;
  while at < nodes.len() {
    match visit(&mut nodes[at]) {
      Walk::Stop => return false,
      Walk::Skip => {}
      Walk::Replace(replacement) => {
        let count = replacement.len();
        nodes.splice(at..at + 1, replacement);
        at += count;
        continue;
      }
      Walk::Continue => {
        let children = match &mut nodes[at] {
          Node::Rule(rule) => Some(&mut rule.nodes),
          Node::Context(_, children) | Node::AtRoot(children) => Some(children),
          Node::Declaration(_) | Node::Comment(_) => None,
        };
        if let Some(children) = children
          && !walk(children, visit)
        {
          return false;
        }
      }
    }
    at += 1;
  }
  true
}
