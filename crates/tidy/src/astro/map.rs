//! The edits that make TSX of an Astro template, and the map from the TSX's offsets back to the template's.

/// Which bytes of a range become `_`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mask {
  /// `<`, `>`, `{` and `}` of text.
  Text,
  /// What can't be in a JSX attribute name.
  Name,
  /// `"` of an unquoted attribute value.
  Quote,
  /// Every character.
  All,
}

impl Mask {
  fn keeps(self, first: bool, byte: u8) -> bool {
    match self {
      Mask::Text => !matches!(byte, b'<' | b'>' | b'{' | b'}'),
      Mask::Name if first => byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$'),
      Mask::Name => byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b'-'),
      Mask::Quote => byte != b'"',
      Mask::All => false,
    }
  }

  /// Whether the mask changes any byte of `bytes`.
  pub(crate) fn changes(self, bytes: &[u8]) -> bool {
    bytes.iter().enumerate().any(|(i, &byte)| !self.keeps(i == 0, byte))
  }
}

#[derive(Clone, Copy, Debug)]
enum Edit {
  Insert(&'static str),
  Skip(u32),
  Mask(u32, Mask),
}

#[derive(Clone, Copy, Debug)]
struct Op {
  at: u32,
  edit: Edit,
}

/// A place in the template, and in the edits so far, to insert at later.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
  index: usize,
  at: u32,
}

#[derive(Default)]
pub(crate) struct Edits {
  ops: Vec<Op>,
}

impl Edits {
  pub(crate) fn insert(&mut self, at: usize, text: &'static str) {
    self.ops.push(Op { at: at as u32, edit: Edit::Insert(text) });
  }

  pub(crate) fn skip(&mut self, from: usize, to: usize) {
    self.ops.push(Op { at: from as u32, edit: Edit::Skip(to as u32) });
  }

  pub(crate) fn mask(&mut self, from: usize, to: usize, mask: Mask) {
    self.ops.push(Op { at: from as u32, edit: Edit::Mask(to as u32, mask) });
  }

  pub(crate) fn mark(&self, at: usize) -> Mark {
    Mark { index: self.ops.len(), at: at as u32 }
  }

  /// Inserts `text` where `mark` was taken, before the edits made since.
  pub(crate) fn insert_at(&mut self, mark: Mark, text: &'static str) {
    self.ops.insert(mark.index, Op { at: mark.at, edit: Edit::Insert(text) });
  }

  /// The TSX: `text` from `start`, with the edits.
  pub(crate) fn apply(&self, text: &str, start: usize) -> (String, Map) {
    let mut out = Builder {
      text,
      out: String::with_capacity(text.len() - start + 4 * self.ops.len()),
      segments: Vec::with_capacity(2 * self.ops.len() + 1),
    };
    let mut cursor = start;
    for op in &self.ops {
      let at = op.at as usize;
      out.copy(cursor, at);
      cursor = cursor.max(at);
      match op.edit {
        Edit::Insert(insert) => out.insert(cursor, insert),
        Edit::Skip(to) => cursor = to as usize,
        Edit::Mask(to, mask) => {
          out.mask(cursor, to as usize, mask);
          cursor = to as usize;
        }
      }
    }
    out.copy(cursor, text.len());
    (out.out, Map { segments: out.segments })
  }
}

struct Builder<'t> {
  text: &'t str,
  out: String,
  segments: Vec<Segment>,
}

impl Builder<'_> {
  fn segment(&mut self, src: usize, inserted: bool) {
    self.segments.push(Segment { out: self.out.len() as u32, src: src as u32, inserted });
  }

  fn copy(&mut self, from: usize, to: usize) {
    if to > from {
      self.segment(from, false);
      self.out.push_str(&self.text[from..to]);
    }
  }

  fn insert(&mut self, at: usize, text: &str) {
    self.segment(at, true);
    self.out.push_str(text);
  }

  fn mask(&mut self, from: usize, to: usize, mask: Mask) {
    self.segment(from, false);
    for (i, char) in self.text[from..to].char_indices() {
      match mask.keeps(i == 0, self.text.as_bytes()[from + i]) {
        true => self.out.push(char),
        false => self.out.extend(std::iter::repeat_n('_', char.len_utf8())),
      }
    }
  }
}

#[derive(Clone, Copy, Debug)]
struct Segment {
  out: u32,
  src: u32,
  inserted: bool,
}

pub(crate) struct Map {
  segments: Vec<Segment>,
}

impl Map {
  /// Where the node that starts at `out` starts in the Astro file.
  pub(crate) fn start(&self, out: u32) -> u32 {
    self.at(self.segments.partition_point(|it| it.out <= out), out)
  }

  /// Where the node that ends at `out` ends in the Astro file.
  pub(crate) fn end(&self, out: u32) -> u32 {
    self.at(self.segments.partition_point(|it| it.out < out), out)
  }

  fn at(&self, i: usize, out: u32) -> u32 {
    match i.checked_sub(1).map(|i| self.segments[i]) {
      Some(segment) if segment.inserted => segment.src,
      Some(segment) => segment.src + (out - segment.out),
      None => out,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::{Edits, Mask};

  #[test]
  fn maps_copies_inserts_and_skips() {
    let text = "<br>abc<style>x</style>";
    let mut edits = Edits::default();
    edits.insert(3, "/");
    edits.skip(14, 15);
    let (out, map) = edits.apply(text, 0);
    assert_eq!(out, "<br/>abc<style></style>");
    assert_eq!((map.start(0), map.end(5)), (0, 4));
    assert_eq!((map.start(3), map.end(4)), (3, 3));
    assert_eq!(map.end(15), 14);
    assert_eq!(map.start(15), 15);
  }

  #[test]
  fn inserts_at_an_earlier_mark() {
    let text = "a<b/><c/>d";
    let mut edits = Edits::default();
    let mark = edits.mark(1);
    edits.insert(9, "</>");
    edits.insert_at(mark, "<>");
    let (out, map) = edits.apply(text, 0);
    assert_eq!(out, "a<><b/><c/></>d");
    assert_eq!((map.start(1), map.end(3)), (1, 1));
    assert_eq!((map.start(3), map.end(7)), (1, 5));
    assert_eq!((map.start(11), map.end(14)), (9, 9));
    assert_eq!(map.start(14), 9);
  }

  #[test]
  fn masks_bytes_in_place() {
    let text = "a@b:c é>x";
    let mut edits = Edits::default();
    edits.mask(0, 5, Mask::Name);
    edits.mask(6, 9, Mask::Text);
    assert_eq!(edits.apply(text, 0).0, "a_b_c é_x");
    let mut edits = Edits::default();
    edits.mask(0, text.len(), Mask::Name);
    assert_eq!(edits.apply(text, 0).0, "a_b_c____x");
  }
}
