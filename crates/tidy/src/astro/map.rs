//! The edits that make TSX of an Astro template, and the maps between the TSX's offsets and the template's.

/// How the TSX that oxc parses changes the bytes of a range. The text that prints keeps them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mask {
  /// `<`, `>`, `{` and `}` of text become `_`.
  Text,
  /// What can't be in a JSX attribute name becomes `_`.
  Name,
  /// `"` of an unquoted attribute value becomes `_`.
  Quote,
  /// Every character becomes `_`.
  All,
  /// Every byte but a line break becomes a space.
  Blank,
  /// `{`, blanks, then `}`: an empty expression container.
  Braces,
}

impl Mask {
  fn keeps(self, first: bool, byte: u8) -> bool {
    match self {
      Mask::Text => !matches!(byte, b'<' | b'>' | b'{' | b'}'),
      Mask::Name if first => byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$'),
      Mask::Name => byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b'-'),
      Mask::Quote => byte != b'"',
      Mask::All => false,
      Mask::Blank | Mask::Braces => matches!(byte, b'\n' | b'\r'),
    }
  }

  fn filler(self) -> char {
    match self {
      Mask::Blank | Mask::Braces => ' ',
      _ => '_',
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

/// The texts that the edits make, which have the same length and lines.
pub(crate) struct Texts {
  /// What oxc parses.
  pub(crate) tsx: String,
  /// What prints: the TSX with the template's own bytes where the masks are.
  pub(crate) print: String,
  pub(crate) map: Map,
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

  /// `text` from `start`, with the edits.
  pub(crate) fn apply(&self, text: &str, start: usize) -> Texts {
    let capacity = text.len() - start + 4 * self.ops.len();
    let mut out = Builder {
      text,
      tsx: String::with_capacity(capacity),
      print: String::with_capacity(capacity),
      segments: Vec::with_capacity(2 * self.ops.len() + 1),
    };
    let mut cursor = start;
    for op in &self.ops {
      let at = op.at as usize;
      out.copy(cursor, at);
      cursor = cursor.max(at);
      match op.edit {
        Edit::Insert(insert) => out.insert(cursor, insert),
        Edit::Skip(to) => cursor = cursor.max(to as usize),
        Edit::Mask(to, mask) => {
          out.mask(cursor, to as usize, mask);
          cursor = cursor.max(to as usize);
        }
      }
    }
    out.copy(cursor, text.len());
    let end = out.tsx.len() as u32;
    Texts { tsx: out.tsx, print: out.print, map: Map { segments: out.segments, end } }
  }
}

struct Builder<'t> {
  text: &'t str,
  tsx: String,
  print: String,
  segments: Vec<Segment>,
}

impl Builder<'_> {
  fn segment(&mut self, src: usize, inserted: bool) {
    self.segments.push(Segment { out: self.tsx.len() as u32, src: src as u32, inserted });
  }

  fn copy(&mut self, from: usize, to: usize) {
    if to > from {
      self.segment(from, false);
      self.tsx.push_str(&self.text[from..to]);
      self.print.push_str(&self.text[from..to]);
    }
  }

  fn insert(&mut self, at: usize, text: &str) {
    self.segment(at, true);
    self.tsx.push_str(text);
    self.print.push_str(text);
  }

  fn mask(&mut self, from: usize, to: usize, mask: Mask) {
    if to <= from {
      return;
    }
    self.segment(from, false);
    let original = &self.text[from..to];
    self.print.push_str(original);
    let start = self.tsx.len();
    for (i, char) in original.char_indices() {
      match mask.keeps(i == 0, original.as_bytes()[i]) {
        true => self.tsx.push(char),
        false => self.tsx.extend(std::iter::repeat_n(mask.filler(), char.len_utf8())),
      }
    }
    if mask == Mask::Braces {
      self.tsx.replace_range(start..start + 1, "{");
      self.tsx.replace_range(self.tsx.len() - 1.., "}");
    }
  }
}

#[derive(Clone, Copy, Debug)]
struct Segment {
  out: u32,
  src: u32,
  inserted: bool,
}

/// Maps offsets between the texts that the edits make and the template.
pub(crate) struct Map {
  segments: Vec<Segment>,
  end: u32,
}

impl Map {
  /// Where the node that starts at `out` starts in the Astro file.
  pub(crate) fn start(&self, out: u32) -> u32 {
    self.at(self.segments.partition_point(|it| it.out <= out), out)
  }

  /// Where the node that ends at `out` ends in the Astro file.
  #[cfg(any(test, tidy_bench))]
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

  /// The length of the segment at `i` in the texts that the edits make.
  fn length(&self, i: usize) -> u32 {
    self.segments.get(i + 1).map_or(self.end, |it| it.out) - self.segments[i].out
  }

  /// Where the template's byte at `src` is in the texts that the edits make, or what follows it if it was skipped.
  pub(crate) fn forward(&self, src: u32) -> u32 {
    let i = self.segments.partition_point(|it| it.src < src || (it.src == src && it.inserted));
    let copy = |i: usize| (!self.segments[i].inserted).then_some(i);
    match i.checked_sub(1).and_then(copy) {
      Some(i) if src - self.segments[i].src < self.length(i) => {
        self.segments[i].out + (src - self.segments[i].src)
      }
      _ => self.segments.get(i).map_or(self.end, |it| it.out),
    }
  }

  /// Where a range of the template that ends at `src` ends in the texts that the edits make.
  pub(crate) fn forward_end(&self, src: u32) -> u32 {
    let Some(last) = src.checked_sub(1) else { return self.forward(0) };
    let i = self.segments.partition_point(|it| it.src <= last);
    match i.checked_sub(1).map(|i| (i, self.segments[i])) {
      Some((i, segment)) if !segment.inserted && last - segment.src < self.length(i) => {
        segment.out + (last - segment.src) + 1
      }
      _ => self.forward(src),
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
    let texts = edits.apply(text, 0);
    let map = texts.map;
    assert_eq!(texts.tsx, "<br/>abc<style></style>");
    assert_eq!((map.start(0), map.end(5)), (0, 4));
    assert_eq!((map.start(3), map.end(4)), (3, 3));
    assert_eq!(map.end(15), 14);
    assert_eq!(map.start(15), 15);
    assert_eq!((map.forward(4), map.forward_end(4)), (5, 5));
    assert_eq!((map.forward(14), map.forward(15)), (15, 15));
    assert_eq!(map.forward_end(15), 15);
  }

  #[test]
  fn inserts_at_an_earlier_mark() {
    let text = "a<b/><c/>d";
    let mut edits = Edits::default();
    let mark = edits.mark(1);
    edits.insert(9, "</>");
    edits.insert_at(mark, "<>");
    let texts = edits.apply(text, 0);
    let map = texts.map;
    assert_eq!(texts.tsx, "a<><b/><c/></>d");
    assert_eq!((map.start(1), map.end(3)), (1, 1));
    assert_eq!((map.start(3), map.end(7)), (1, 5));
    assert_eq!((map.start(11), map.end(14)), (9, 9));
    assert_eq!(map.start(14), 9);
    assert_eq!((map.forward(1), map.forward_end(9)), (3, 11));
  }

  #[test]
  fn masks_the_tsx_only() {
    let text = "a@b:c é>x <!--\n-->";
    let mut edits = Edits::default();
    edits.mask(0, 5, Mask::Name);
    edits.mask(6, 9, Mask::Text);
    edits.mask(11, text.len(), Mask::Braces);
    let texts = edits.apply(text, 0);
    assert_eq!(texts.tsx, "a_b_c é_x {   \n  }");
    assert_eq!(texts.print, text);
    let mut edits = Edits::default();
    edits.mask(0, 10, Mask::Name);
    assert_eq!(edits.apply(text, 0).tsx, "a_b_c____x <!--\n-->");
  }
}
