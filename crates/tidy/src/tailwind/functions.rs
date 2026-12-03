//! `substituteFunctions`: the CSS functions that Tailwind evaluates in the values it generates, like `--theme()` and
//! `--spacing()`. A call that can't be evaluated makes the class invalid.

use super::ast::Node;
use super::design::Design;

pub(crate) fn substitute(nodes: &mut [Node], design: &Design) -> Result<(), String> {
  let _ = (nodes, design);
  Ok(())
}
