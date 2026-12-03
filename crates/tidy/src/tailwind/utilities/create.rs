//! `createUtilities`: Tailwind's own utilities.

use super::Utilities;
use crate::tailwind::theme::Theme;

pub(crate) fn create(theme: &Theme) -> Utilities {
  let _ = theme;
  Utilities::default()
}
