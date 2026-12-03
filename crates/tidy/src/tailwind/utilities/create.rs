//! `createUtilities`, and `registerLegacyUtilities`, which Tailwind always adds after them.

use super::Utilities;
use crate::tailwind::theme::Theme;

pub(crate) fn create(theme: &Theme) -> Utilities {
  let mut utilities = Utilities::default();
  super::part1::register(&mut utilities, theme);
  super::part2::register(&mut utilities, theme);
  super::legacy::register(&mut utilities, theme);
  utilities
}
