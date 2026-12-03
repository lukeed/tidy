//! `createVariants`: Tailwind's own variants, in their order.

use super::Variants;
use crate::tailwind::theme::Theme;

pub(crate) fn create(theme: &Theme) -> Variants {
  let _ = theme;
  Variants::default()
}
