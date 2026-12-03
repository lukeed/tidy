//! The classes in the strings of a JavaScript expression in markup: Vue's `:class`, Astro's `class:list` and
//! Svelte's `class={…}`. The JavaScript formatter knows which strings those are.

use super::Sort;

/// The plugin's rules for the expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rules {
  /// `transformDynamicJsAttribute`, for Vue and Astro: white space collapses, except next to a `+`.
  Dynamic,
  /// `transformSvelte`: white space and duplicates stay, so offsets in the expression don't move.
  #[cfg(feature = "svelte")]
  Svelte,
}

/// `code`, an expression, with the classes in its strings sorted, or `None` if nothing changes or it doesn't parse.
/// Without the JavaScript formatter, nothing changes.
pub(crate) fn sorted_in_expression(code: &str, sort: &Sort, rules: Rules) -> Option<String> {
  #[cfg(feature = "js")]
  {
    use crate::js::utils::tailwindcss::{Host, sorted_in_expression};
    let host = match rules {
      Rules::Dynamic => Host::Vue,
      #[cfg(feature = "svelte")]
      Rules::Svelte => Host::Svelte,
    };
    sorted_in_expression(code, sort, host)
  }
  #[cfg(not(feature = "js"))]
  {
    let _ = (code, sort, rules);
    None
  }
}
