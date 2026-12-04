//! Tailwind's design system, as far as `getClassOrder` needs it: the theme, the utilities and the variants, and how a
//! class compiles to rules.

use super::ast::{Node, Rule, at_rule, style_rule};
use super::candidate::{Base, Candidate, Variant, parse_candidate, parse_variant};
use super::functions;
use super::order::{compare, property_index};
use super::theme::Theme;
use super::utilities::{Out, Utilities, as_color};
use super::variants::Variants;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Ordering;
use std::hash::BuildHasher;
use std::sync::{Arc, Mutex};

pub(crate) struct Design {
  pub(crate) theme: Arc<Theme>,
  pub(crate) utilities: Utilities,
  pub(crate) variants: Variants,
  /// `@import "tailwindcss" important`
  pub(crate) important: bool,
  /// The candidates of `@source not inline(..)`.
  pub(crate) invalid: FxHashSet<String>,
  keys: [Shard; SHARDS],
}

const SHARDS: usize = 32;

/// Part of the cache of keys, which threads lock one at a time. Each is on its own cache line.
#[derive(Default)]
#[repr(align(128))]
struct Shard(Mutex<FxHashMap<String, Option<Arc<Key>>>>);

/// Where a class sorts: by its variants, then by the properties it sets.
#[derive(Debug)]
pub(crate) struct Key {
  /// From the highest rank to the lowest, one per rank.
  pub(crate) variants: Vec<Variant>,
  pub(crate) properties: Vec<u32>,
  pub(crate) count: u32,
  pub(crate) raw: String,
}

impl Design {
  pub(crate) fn new(theme: Theme) -> Design {
    let theme = Arc::new(theme);
    let utilities = super::utilities::create(&theme);
    let variants = super::variants::create(&theme);
    Design {
      theme,
      utilities,
      variants,
      important: false,
      invalid: FxHashSet::default(),
      keys: Default::default(),
    }
  }

  pub(crate) fn parse_variant(&self, variant: &str) -> Option<Variant> {
    parse_variant(variant, self)
  }

  /// The key of `class`, or `None` if Tailwind doesn't know it.
  pub(crate) fn key(&self, class: &str) -> Option<Arc<Key>> {
    let shard = &self.keys[(rustc_hash::FxBuildHasher.hash_one(class) as usize) % SHARDS].0;
    if let Some(found) = shard.lock().ok().and_then(|it| it.get(class).cloned()) {
      return found;
    }
    let key = self.compute_key(class).map(Arc::new);
    if let Ok(mut keys) = shard.lock() {
      keys.insert(class.to_owned(), key.clone());
    }
    key
  }

  fn compute_key(&self, class: &str) -> Option<Key> {
    if self.invalid.contains(class) {
      return None;
    }
    let mut best: Option<(Vec<Variant>, PropertySort)> = None;
    for candidate in parse_candidate(class, self) {
      for sort in self.compile(&candidate) {
        let is_better = best.as_ref().is_none_or(|(_, it)| sort.cmp(it) == Ordering::Less);
        if is_better {
          best = Some((candidate.variants.clone(), sort));
        }
      }
    }
    let (variants, sort) = best?;
    let variants = self.ranked(variants);
    Some(Key { variants, properties: sort.order, count: sort.count, raw: class.to_owned() })
  }

  /// `compileAstNodes`: the property sort of each rule that `candidate` compiles to, or nothing if it doesn't.
  fn compile(&self, candidate: &Candidate) -> Vec<PropertySort> {
    let asts = self.compile_base(candidate);
    let mut sorts = Vec::with_capacity(asts.len());
    for mut nodes in asts {
      let sort = property_sort(&nodes);
      if candidate.important || self.important {
        apply_important(&mut nodes);
      }
      let mut node = style_rule(format!(".{}", super::theme::escape(&candidate.raw)), nodes);
      for variant in &candidate.variants {
        if apply_variant(&mut node, variant, self, 0).is_none() {
          return Vec::new();
        }
      }
      if functions::substitute(std::slice::from_mut(&mut Node::Rule(node)), self).is_err() {
        return Vec::new();
      }
      sorts.push(sort);
    }
    sorts
  }

  /// `compileBaseUtility`
  fn compile_base(&self, candidate: &Candidate) -> Vec<Vec<Node>> {
    let root = match &candidate.base {
      Base::Arbitrary { property, value, modifier } => {
        let value = match modifier {
          Some(modifier) => as_color(value, Some(modifier), &self.theme),
          None => Some(value.clone()),
        };
        return value
          .map(|value| vec![vec![super::ast::decl(property.clone(), value)]])
          .unwrap_or_default();
      }
      Base::Static { root } | Base::Functional { root, .. } => root,
    };
    let kind = match candidate.base {
      Base::Static { .. } => super::candidate::Kind::Static,
      _ => super::candidate::Kind::Functional,
    };
    let utilities = self.utilities.get(root);
    let mut asts = Vec::new();
    for is_fallback in [false, true] {
      for utility in
        utilities.iter().filter(|it| it.is_fallback() == is_fallback && it.kind == kind)
      {
        match (utility.compile)(candidate, self) {
          Out::Skip => continue,
          Out::Null if !utility.types.is_empty() => return asts,
          Out::Null => continue,
          Out::Nodes(nodes) => asts.push(nodes),
        }
      }
      if !asts.is_empty() {
        break;
      }
    }
    asts
  }

  /// The order of two classes that Tailwind knows.
  pub(crate) fn compare_keys(&self, a: &Key, z: &Key) -> Ordering {
    self
      .compare_variants(&a.variants, &z.variants)
      .then_with(|| compare_properties(&a.properties, &z.properties))
      .then_with(|| z.count.cmp(&a.count))
      .then_with(|| compare(&a.raw, &z.raw))
  }

  /// The variants from the highest rank to the lowest, one per rank.
  fn ranked(&self, mut variants: Vec<Variant>) -> Vec<Variant> {
    variants.sort_by(|a, z| self.variants.compare(Some(z), Some(a)));
    variants.dedup_by(|a, z| self.variants.compare(Some(a), Some(z)) == Ordering::Equal);
    variants
  }

  /// Compares the bit masks of the ranks of `a` and `z`, which are [`Self::ranked`]: by the highest rank that only one
  /// of them has.
  fn compare_variants(&self, a: &[Variant], z: &[Variant]) -> Ordering {
    for (a, z) in a.iter().zip(z) {
      match self.variants.compare(Some(a), Some(z)) {
        Ordering::Equal => continue,
        order => return order,
      }
    }
    a.len().cmp(&z.len())
  }
}

/// The first property that differs sorts first, and a rule with more properties sorts before one whose properties
/// it starts with.
fn compare_properties(a: &[u32], z: &[u32]) -> Ordering {
  for at in 0..a.len().max(z.len()) {
    match (a.get(at), z.get(at)) {
      (Some(a), Some(z)) if a == z => continue,
      (Some(a), Some(z)) => return a.cmp(z),
      (Some(_), None) => return Ordering::Less,
      (None, Some(_)) => return Ordering::Greater,
      (None, None) => break,
    }
  }
  Ordering::Equal
}

/// `getPropertySort`
#[derive(Clone, Debug, PartialEq, Eq)]
struct PropertySort {
  order: Vec<u32>,
  count: u32,
}

impl PropertySort {
  fn cmp(&self, other: &PropertySort) -> Ordering {
    compare_properties(&self.order, &other.order).then_with(|| other.count.cmp(&self.count))
  }
}

fn property_sort(nodes: &[Node]) -> PropertySort {
  let mut order = Vec::new();
  let mut count = 0;
  let mut queue: std::collections::VecDeque<&Node> = nodes.iter().collect();
  let mut has_sort = false;
  while let Some(node) = queue.pop_front() {
    match node {
      Node::Declaration(declaration) => {
        let Some(value) = &declaration.value else { continue };
        count += 1;
        if has_sort {
          continue;
        }
        if declaration.property == "--tw-sort"
          && let Some(index) = property_index(value)
        {
          order.push(index);
          has_sort = true;
          continue;
        }
        if let Some(index) = property_index(&declaration.property) {
          order.push(index);
        }
      }
      Node::Rule(rule) => queue.extend(&rule.nodes),
      _ => {}
    }
  }
  order.sort_unstable();
  order.dedup();
  PropertySort { order, count }
}

/// `applyImportant`
fn apply_important(nodes: &mut [Node]) {
  for node in nodes {
    match node {
      Node::Declaration(declaration) => declaration.important = true,
      Node::Rule(rule) => apply_important(&mut rule.nodes),
      _ => {}
    }
  }
}

/// `applyVariant`. `None` if the variant doesn't apply.
pub(crate) fn apply_variant(
  node: &mut Rule,
  variant: &Variant,
  design: &Design,
  depth: u32,
) -> Option<()> {
  if let Variant::Arbitrary { selector, relative } = variant {
    if *relative && depth == 0 {
      return None;
    }
    let mut child = super::ast::rule(selector, std::mem::take(&mut node.nodes));
    let child = match child.name() == Some("@scope") {
      true => {
        let user = super::ast::Context { source: Some("user"), ..Default::default() };
        child.nodes = vec![Node::Context(user, std::mem::take(&mut child.nodes))];
        let context = super::ast::Context { source: Some("variant"), ..Default::default() };
        Node::Context(context, vec![Node::Rule(child)])
      }
      false => Node::Rule(child),
    };
    node.nodes = vec![child];
    return Some(());
  }
  let root = variant.root()?;
  let apply = &design.variants.get(root)?.apply;
  if let Variant::Compound { root, variant: inner, .. } = variant {
    let mut isolated = at_rule("@slot", "", Vec::new());
    apply_variant(&mut isolated, inner, design, depth + 1)?;
    if root == "not" && isolated.nodes.len() > 1 {
      return None;
    }
    for child in &mut isolated.nodes {
      let Node::Rule(child) = child else { return None };
      apply(child, variant, design)?;
    }
    let body = std::mem::take(&mut node.nodes);
    super::ast::walk(&mut isolated.nodes, &mut |child| match child {
      Node::Rule(rule) if rule.nodes.is_empty() => {
        rule.nodes = body.clone();
        super::ast::Walk::Skip
      }
      _ => super::ast::Walk::Continue,
    });
    node.nodes = isolated.nodes;
    return Some(());
  }
  apply(node, variant, design)
}
