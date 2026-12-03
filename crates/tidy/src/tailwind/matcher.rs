//! The plugin's `createMatcher`: which attributes of a markup language hold classes, as written or in an expression.

use super::Sort;

/// A markup language, with the attributes that the plugin sorts there by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Host {
  Html,
  Vue,
  Handlebars,
  #[cfg(feature = "svelte")]
  Svelte,
  #[cfg(feature = "astro")]
  Astro,
}

/// Which attributes hold classes.
pub(crate) struct Matcher<'s> {
  sort: &'s Sort,
  host: Host,
  statics: Vec<String>,
  dynamics: Vec<String>,
}

/// The plugin's `nameFromDynamicAttr`
fn name_from_dynamic(name: &str, host: Host) -> Option<&str> {
  match host {
    Host::Vue => name
      .strip_prefix(':')
      .or_else(|| name.strip_prefix("v-bind:"))
      .or_else(|| name.starts_with("v-").then_some(name)),
    _ => None,
  }
}

impl<'s> Matcher<'s> {
  pub(crate) fn new(sort: &'s Sort, host: Host) -> Matcher<'s> {
    let (statics, dynamics): (&[&str], &[&str]) = match host {
      Host::Html | Host::Handlebars => (&["class"], &[]),
      #[cfg(feature = "svelte")]
      Host::Svelte => (&["class"], &[]),
      Host::Vue => (&["class"], &[":class", "v-bind:class"]),
      #[cfg(feature = "astro")]
      Host::Astro => (&["class", "className"], &["class:list", "className"]),
    };
    let mut statics: Vec<String> = statics.iter().map(|it| (*it).to_owned()).collect();
    let mut dynamics: Vec<String> = dynamics.iter().map(|it| (*it).to_owned()).collect();
    for name in sort.attributes.plain() {
      let bound = match host {
        Host::Vue => name.strip_prefix(':').or_else(|| name.strip_prefix("v-bind:")),
        _ => None,
      };
      match bound {
        Some(bound) => statics.push(bound.to_owned()),
        None if host == Host::Vue && name.starts_with("v-") => dynamics.push(name.clone()),
        None => statics.push(name.clone()),
      }
    }
    if host == Host::Vue {
      for name in &statics {
        dynamics.extend([format!(":{name}"), format!("v-bind:{name}")]);
      }
    }
    Matcher { sort, host, statics, dynamics }
  }

  fn is_static(&self, name: &str) -> bool {
    self.statics.iter().any(|it| it == name) || self.sort.attributes.matches_pattern(name)
  }

  /// `hasStaticAttr`: the attribute's value is classes.
  pub(crate) fn has_static(&self, name: &str) -> bool {
    name_from_dynamic(name, self.host).is_none() && self.is_static(name)
  }

  /// `hasDynamicAttr`: the attribute's value is an expression whose strings are classes.
  pub(crate) fn has_dynamic(&self, name: &str) -> bool {
    self.dynamics.iter().any(|it| it == name)
      || name_from_dynamic(name, self.host).is_some_and(|it| self.is_static(it))
  }
}
