//! Tailwind's `Variants`: the registry of variants, their order, and how each one changes a rule.

mod create;

use super::ast::{Node, Rule};
use super::candidate::{Variant, VariantKind, VariantValue};
use super::design::Design;
use rustc_hash::FxHashMap;
use std::cmp::Ordering;

pub(crate) use create::create;

/// `Compounds`: which rules a variant produces, so which compound variants can wrap it.
pub(crate) mod compounds {
  pub(crate) const NEVER: u8 = 0;
  pub(crate) const AT_RULES: u8 = 1 << 0;
  pub(crate) const STYLE_RULES: u8 = 1 << 1;
}

/// Changes `rule` for the variant, or returns `None` if the variant doesn't apply.
pub(crate) type ApplyFn = Box<dyn Fn(&mut Rule, &Variant, &Design) -> Option<()> + Send + Sync>;

/// Orders two variants of the same group.
pub(crate) type CompareFn = Box<dyn Fn(&Variant, &Variant) -> Ordering + Send + Sync>;

pub(crate) struct Info {
  pub(crate) kind: VariantKind,
  pub(crate) order: u32,
  pub(crate) apply: ApplyFn,
  pub(crate) compounds_with: u8,
  pub(crate) compounds: u8,
}

#[derive(Default)]
pub(crate) struct Variants {
  variants: FxHashMap<String, Info>,
  compare_fns: FxHashMap<u32, CompareFn>,
  group_order: Option<u32>,
  last_order: u32,
}

impl Variants {
  pub(crate) fn add_static(
    &mut self,
    name: &str,
    apply: impl Fn(&mut Rule, &Variant, &Design) -> Option<()> + Send + Sync + 'static,
    compounds: Option<u8>,
  ) {
    self.set(name, VariantKind::Static, Box::new(apply), compounds::NEVER, compounds);
  }

  pub(crate) fn add_functional(
    &mut self,
    name: &str,
    apply: impl Fn(&mut Rule, &Variant, &Design) -> Option<()> + Send + Sync + 'static,
    compounds: Option<u8>,
  ) {
    self.set(name, VariantKind::Functional, Box::new(apply), compounds::NEVER, compounds);
  }

  pub(crate) fn add_compound(
    &mut self,
    name: &str,
    compounds_with: u8,
    apply: impl Fn(&mut Rule, &Variant, &Design) -> Option<()> + Send + Sync + 'static,
    compounds: Option<u8>,
  ) {
    self.set(name, VariantKind::Compound, Box::new(apply), compounds_with, compounds);
  }

  /// `group`: the variants that `add` registers share one order, and `compare` orders them.
  pub(crate) fn group(&mut self, add: impl FnOnce(&mut Variants), compare: Option<CompareFn>) {
    let order = self.next_order();
    self.group_order = Some(order);
    if let Some(compare) = compare {
      self.compare_fns.insert(order, compare);
    }
    add(self);
    self.group_order = None;
  }

  pub(crate) fn has(&self, name: &str) -> bool {
    self.variants.contains_key(name)
  }

  pub(crate) fn get(&self, name: &str) -> Option<&Info> {
    self.variants.get(name)
  }

  pub(crate) fn kind(&self, name: &str) -> Option<VariantKind> {
    self.variants.get(name).map(|it| it.kind)
  }

  /// `compoundsWith`: true if the compound variant `parent` can wrap `child`.
  pub(crate) fn compounds_with(&self, parent: &str, child: &Variant) -> bool {
    let Some(parent) = self.variants.get(parent) else { return false };
    let child = match child {
      Variant::Arbitrary { selector, .. } => compounds_for_selectors(&[selector.as_str()]),
      _ => match child.root().and_then(|it| self.variants.get(it)) {
        Some(child) => child.compounds,
        None => return false,
      },
    };
    parent.kind == VariantKind::Compound
      && child != compounds::NEVER
      && parent.compounds_with != compounds::NEVER
      && parent.compounds_with & child != 0
  }

  /// `compare`. Unlike Tailwind's, it's a total order: equal variants compare equal.
  pub(crate) fn compare(&self, a: Option<&Variant>, z: Option<&Variant>) -> Ordering {
    let (a, z) = match (a, z) {
      _ if a == z => return Ordering::Equal,
      (None, _) => return Ordering::Less,
      (_, None) => return Ordering::Greater,
      (Some(a), Some(z)) => (a, z),
    };
    match (a, z) {
      (Variant::Arbitrary { selector: a, .. }, Variant::Arbitrary { selector: z, .. }) => {
        return js_cmp(a, z);
      }
      (Variant::Arbitrary { .. }, _) => return Ordering::Greater,
      (_, Variant::Arbitrary { .. }) => return Ordering::Less,
      _ => {}
    }
    let order_of = |variant: &Variant| {
      variant.root().and_then(|it| self.variants.get(it)).map_or(0, |it| it.order)
    };
    let (a_order, z_order) = (order_of(a), order_of(z));
    if a_order != z_order {
      return a_order.cmp(&z_order);
    }
    if let (
      Variant::Compound { variant: a_inner, modifier: a_modifier, .. },
      Variant::Compound { variant: z_inner, modifier: z_modifier, .. },
    ) = (a, z)
    {
      return self.compare(Some(a_inner), Some(z_inner)).then_with(|| {
        match (a_modifier, z_modifier) {
          (Some(a), Some(z)) => js_cmp(a.value(), z.value()),
          (Some(_), None) => Ordering::Greater,
          (None, Some(_)) => Ordering::Less,
          (None, None) => Ordering::Equal,
        }
      });
    }
    if let Some(compare) = self.compare_fns.get(&a_order) {
      return compare(a, z);
    }
    let (a_root, z_root) = (a.root().unwrap_or_default(), z.root().unwrap_or_default());
    if a_root != z_root {
      return js_cmp(a_root, z_root);
    }
    let value = |variant: &Variant| match variant {
      Variant::Functional { value, .. } => value.clone(),
      _ => None,
    };
    match (value(a), value(z)) {
      (None, None) => Ordering::Equal,
      (None, _) => Ordering::Less,
      (_, None) => Ordering::Greater,
      (Some(VariantValue::Arbitrary(_)), Some(VariantValue::Named(_))) => Ordering::Greater,
      (Some(VariantValue::Named(_)), Some(VariantValue::Arbitrary(_))) => Ordering::Less,
      (Some(a), Some(z)) => js_cmp(a.value(), z.value()),
    }
  }

  fn set(
    &mut self,
    name: &str,
    kind: VariantKind,
    apply: ApplyFn,
    compounds_with: u8,
    compounds: Option<u8>,
  ) {
    let compounds = compounds.unwrap_or(compounds::STYLE_RULES);
    if let Some(existing) = self.variants.get_mut(name) {
      existing.kind = kind;
      existing.apply = apply;
      existing.compounds = compounds;
      return;
    }
    let order = match self.group_order {
      Some(order) => order,
      None => {
        self.last_order = self.next_order();
        self.last_order
      }
    };
    self.variants.insert(name.to_owned(), Info { kind, order, apply, compounds_with, compounds });
  }

  fn next_order(&self) -> u32 {
    self.group_order.unwrap_or(self.last_order + 1)
  }
}

/// JavaScript's `<` on strings: by UTF-16 code unit.
pub(crate) fn js_cmp(a: &str, z: &str) -> Ordering {
  a.encode_utf16().cmp(z.encode_utf16())
}

/// `compoundsForSelectors`
pub(crate) fn compounds_for_selectors(selectors: &[&str]) -> u8 {
  let mut found = compounds::NEVER;
  for selector in selectors {
    if selector.starts_with('@') {
      if !["@media", "@supports", "@container"].iter().any(|it| selector.starts_with(it)) {
        return compounds::NEVER;
      }
      found |= compounds::AT_RULES;
      continue;
    }
    if selector.contains("::") {
      return compounds::NEVER;
    }
    found |= compounds::STYLE_RULES;
  }
  found
}

/// Wraps the rule's body in one rule per selector: `staticVariant`'s apply function.
pub(crate) fn wrap(rule: &mut Rule, selectors: &[&str]) {
  let body = std::mem::take(&mut rule.nodes);
  rule.nodes = selectors.iter().map(|it| Node::Rule(super::ast::rule(it, body.clone()))).collect();
}
