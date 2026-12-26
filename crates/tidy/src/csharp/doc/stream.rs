//! The stream that the printers write a doc into, and what it keeps track of as they do.

use super::*;

/// What a frame is: the items of a concat, the contents of a container, or the doc of a
/// `RemoveInitialDoubleHardLine`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
  /// `Doc.Concat`: none is `Doc.Null`, and one is itself.
  Concat,
  /// A concat that is one even with one doc or none: one whose items CSharpier removed.
  Kept,
  /// The contents of a container: more than one doc is a concat of them.
  Contents,
  /// One doc, as it is.
  Root,
}

/// What the stream knows of the docs of a concat or a container, while it keeps track: how many there are, and of the
/// last two.
#[derive(Clone, Copy, Debug)]
struct Frame {
  kind: Kind,
  count: u32,
  /// The op of the last doc, if it is a leaf.
  last: u32,
  last_line: bool,
  last_hard: bool,
  previous_hard: bool,
  /// Whether the last doc is a concat that ends with two hard lines.
  last_ends_with_two: bool,
  /// For the serializer, the op that becomes a `Concat`, `Hidden` or `Null` when the frame ends.
  marker: u32,
}

/// A `RemoveInitialDoubleHardLine` as the doc is written: it follows the first doc of each list down, and removes a
/// hard line that follows one.
#[derive(Clone, Copy, Debug)]
struct Scan {
  /// The depth of the frame it is in.
  depth: u32,
  remove_next: bool,
  /// Whether it is at the doc itself, not in a list.
  root: bool,
}

/// A doc written as a flat stream of ops.
#[derive(Default)]
pub(crate) struct Stream {
  pub(super) ops: Vec<Op>,
  /// The texts of the ops, so a run prints with one `push_str`.
  pub(super) buf: String,
  /// One past the largest `GroupId` seen, to size `Printer::group_modes`.
  pub(super) id_count: u32,
  /// How many ops have been made that a group's mode changes: what makes a group not `Plain`.
  effects: u32,
  /// First op after the last barrier to printing a group as a single run.
  flat_start: u32,
  /// Whether every text is ASCII, so its width is its length.
  ascii: bool,
  /// Whether the last op is a run that the next text joins.
  run: bool,
  /// For the serializer: each text is an op of its own, and concats and nulls are ops.
  markers: bool,
  /// Whether it keeps track of frames: for the serializer, a `ForceFlat`, a scan, or `forced`.
  tracked: bool,
  /// Keeps track of frames, for `CompilationUnit`.
  pub(crate) forced: bool,
  frames: Vec<Frame>,
  scans: Vec<Scan>,
  /// How many `ForceFlat`s it is in.
  force_flat: u32,
}

impl Stream {
  pub(crate) fn reserve(&mut self, ops: usize, bytes: usize) {
    self.ops.reserve(ops);
    self.buf.reserve(bytes);
  }

  pub(crate) fn clear(&mut self, ascii: bool, markers: bool) {
    self.ops.clear();
    self.buf.clear();
    self.id_count = 0;
    self.effects = 0;
    self.flat_start = 0;
    self.ascii = ascii;
    self.run = false;
    self.markers = markers;
    self.forced = false;
    self.frames.clear();
    self.scans.clear();
    self.force_flat = 0;
    self.update();
  }

  #[inline]
  fn update(&mut self) {
    self.tracked = self.markers || self.forced || self.force_flat > 0 || !self.scans.is_empty();
  }

  /// Whether the shape of concats, including their nulls, matters here.
  #[inline]
  pub(crate) fn tracked(&self) -> bool {
    self.tracked
  }

  /// Keeps track of frames from here on, if `forced`.
  pub(crate) fn force(&mut self, forced: bool) {
    self.forced = forced;
    self.update();
  }

  #[inline(always)]
  fn push(&mut self, op: Op) -> u32 {
    self.run = false;
    match op {
      Op::Text(_)
      | Op::Padded(_)
      | Op::Empty
      | Op::Line(Line::Soft, _)
      | Op::Indent { .. }
      | Op::Group { id: NONE, .. } => {}
      Op::Line(Line::Line, _) => self.buf.push(' '),
      _ => self.flat_start = self.ops.len() as u32 + 1,
    }
    self.ops.push(op);
    self.ops.len() as u32 - 1
  }

  fn span(&mut self, text: &str) -> Span {
    let start = self.buf.len() as u32;
    self.buf.push_str(text);
    Span { start, len: text.len() as u32 }
  }

  pub(super) fn text_of(&self, span: Span) -> &str {
    &self.buf[span.start as usize..(span.start + span.len) as usize]
  }

  #[inline(always)]
  fn id(&mut self, id: GroupId) -> u32 {
    let GroupId(id) = id;
    if id != NONE && id >= self.id_count {
      self.id_count = id + 1;
    }
    id
  }

  // ───── keeping track ─────

  /// Notes a leaf that is written: what a scan does with it, and that it is the last doc of its frame. Returns
  /// whether a scan removes it, a hard line, which is then `Doc.Null`.
  #[inline]
  fn scan_leaf(&mut self, hard: bool) -> bool {
    let depth = self.frames.len() as u32;
    let mut hard = hard;
    let mut removed = false;
    let mut x = self.scans.len();
    while x > 0 {
      x -= 1;
      let scan = &mut self.scans[x];
      if scan.depth != depth {
        continue;
      }
      if scan.root || !hard {
        self.scans.remove(x);
      } else if scan.remove_next {
        removed = true;
        hard = false;
        self.scans.remove(x);
      } else {
        scan.remove_next = true;
      }
    }
    self.update();
    removed
  }

  /// Notes the last doc of the frame: a leaf at `at`, if it is one.
  #[inline]
  fn note(&mut self, at: u32, line: bool, hard: bool) {
    if let Some(top) = self.frames.last_mut() {
      top.count += 1;
      top.previous_hard = top.last_hard;
      top.last = at;
      top.last_line = line;
      top.last_hard = hard;
      top.last_ends_with_two = false;
    }
  }

  /// A container opens: a scan goes into a group, an indent or a concat, and stops at anything else.
  fn scan_open(&mut self, into: bool) {
    let depth = self.frames.len() as u32;
    let mut x = self.scans.len();
    while x > 0 {
      x -= 1;
      if self.scans[x].depth != depth {
        continue;
      }
      if into {
        self.scans[x].depth = depth + 1;
        self.scans[x].root = false;
      } else {
        self.scans.remove(x);
      }
    }
    self.update();
  }

  /// Starts a frame, if the stream keeps track: what `end` takes.
  #[inline]
  fn begin(&mut self, kind: Kind) -> bool {
    if !self.tracked {
      return false;
    }
    let marker =
      if self.markers && kind != Kind::Root { self.push(Op::Concat { len: 0 }) } else { NONE };
    self.frames.push(Frame {
      kind,
      count: 0,
      last: NONE,
      last_line: false,
      last_hard: false,
      previous_hard: false,
      last_ends_with_two: false,
      marker,
    });
    true
  }

  /// Ends the frame that `begin` started.
  #[inline(always)]
  fn end(&mut self, begun: bool) -> Option<Frame> {
    if !begun {
      return None;
    }
    self.end_frame()
  }

  fn end_frame(&mut self) -> Option<Frame> {
    let depth = self.frames.len() as u32;
    let frame = self.frames.pop().unwrap();
    if !self.scans.is_empty() {
      // A concat of one hard line is that hard line, in the list around it.
      let collapses = frame.kind == Kind::Concat && frame.count == 1 && frame.last_hard;
      let mut x = self.scans.len();
      while x > 0 {
        x -= 1;
        if self.scans[x].depth < depth {
          continue;
        }
        if collapses && self.scans[x].depth == depth {
          self.scans[x].depth = depth - 1;
        } else {
          self.scans.remove(x);
        }
      }
      self.update();
    }
    if frame.marker != NONE {
      self.run = false;
      self.ops[frame.marker as usize] = match (frame.count, frame.kind) {
        (0, Kind::Concat | Kind::Contents) => Op::Null,
        (1, Kind::Concat | Kind::Contents) => Op::Hidden,
        _ => Op::Concat { len: self.ops.len() as u32 - frame.marker },
      };
    }
    // A line alone in a container isn't an item of a concat.
    if frame.count == 1
      && frame.last_line
      && frame.kind == Kind::Contents
      && let Op::Line(_, item) = &mut self.ops[frame.last as usize]
    {
      *item = false;
    }
    Some(frame)
  }

  /// Notes the doc that a frame was, or the container at `at`, as the last doc of the frame around it.
  fn after(&mut self, frame: Option<Frame>, at: u32) {
    let Some(top) = self.frames.last_mut() else { return };
    top.count += 1;
    top.previous_hard = top.last_hard;
    match frame {
      Some(frame) if frame.count == 1 && matches!(frame.kind, Kind::Concat | Kind::Root) => {
        top.last = frame.last;
        top.last_line = frame.last_line;
        top.last_hard = frame.last_hard;
        top.last_ends_with_two = frame.last_ends_with_two;
      }
      Some(frame) if matches!(frame.kind, Kind::Concat | Kind::Kept) => {
        top.last = NONE;
        top.last_line = false;
        top.last_hard = false;
        top.last_ends_with_two = frame.count > 1 && frame.last_hard && frame.previous_hard;
      }
      _ => {
        top.last = at;
        top.last_line = false;
        top.last_hard = false;
        top.last_ends_with_two = false;
      }
    }
  }

  /// Whether the last doc of the frame is a concat that ends with two hard lines.
  pub(crate) fn last_ends_with_two_hard_lines(&self) -> bool {
    self.frames.last().is_some_and(|it| it.last_ends_with_two)
  }

  // ───── leaves ─────

  /// `Doc.Text`: joins the run before it. A standalone `" "` at the start of a run stays alone, because
  /// `Printer::process_run` skips a leading `" "` when `new_line_next_string_value && skip_next_new_line`.
  #[inline(always)]
  pub(crate) fn text(&mut self, text: &str) {
    if self.tracked {
      return self.tracked_text(text);
    }
    if text.is_empty() {
      // Next to a text, it changes nothing.
      if !self.run {
        self.push(Op::Empty);
      }
      return;
    }
    self.run_text(text);
  }

  #[inline(always)]
  fn run_text(&mut self, text: &str) {
    let bytes = text.as_bytes();
    let len = bytes.len() as u32;
    let width = if self.ascii { len } else { width(text) as u32 };
    if width != len {
      self.flat_start = self.ops.len() as u32;
    }
    let start = self.buf.len() as u32;
    append_text(&mut self.buf, text);
    let make = |run| {
      if matches!(bytes.last(), Some(b' ' | b'\t')) { Op::Padded(run) } else { Op::Text(run) }
    };
    if self.run {
      let op = self.ops.last_mut().unwrap();
      let (Op::Text(run) | Op::Padded(run)) = *op else { unreachable!() };
      *op = make(Run { start: run.start, len: run.len + len, width: run.width + width });
    } else {
      self.push(make(Run { start, len, width }));
      self.run = bytes != b" " && !self.markers;
    }
  }

  fn tracked_text(&mut self, text: &str) {
    if !self.scans.is_empty() {
      self.scan_leaf(false);
    }
    if text.is_empty() {
      if !self.run || self.markers {
        self.push(Op::Empty);
      }
    } else {
      self.run_text(text);
    }
    let at = self.ops.len() as u32 - 1;
    self.note(at, false, false);
  }

  /// `Doc.Null`: only the serializer and a scan see it.
  #[inline]
  pub(crate) fn null(&mut self) {
    if self.tracked {
      if !self.scans.is_empty() {
        self.scan_leaf(false);
      }
      let at = if self.markers { self.push(Op::Null) } else { NONE };
      self.note(at, false, false);
    }
  }

  #[inline]
  pub(crate) fn line(&mut self, line: Line) {
    if self.tracked {
      return self.tracked_line(line);
    }
    self.effects += 1;
    self.push(Op::Line(line, false));
  }

  fn tracked_line(&mut self, line: Line) {
    let hard = line.is_hard_line();
    if !self.scans.is_empty() && self.scan_leaf(hard) {
      // Removed: `Doc.Null` in its place.
      let at = if self.markers { self.push(Op::Null) } else { NONE };
      self.note(at, false, false);
      return;
    }
    self.effects += 1;
    let at = self.push(Op::Line(line, self.force_flat > 0));
    self.note(at, true, hard);
  }

  /// A leaf op that isn't a text or a line.
  #[inline]
  fn leaf(&mut self, op: Op) {
    if self.tracked {
      if !self.scans.is_empty() {
        self.scan_leaf(false);
      }
      let at = self.push(op);
      self.note(at, false, false);
    } else {
      self.push(op);
    }
  }

  pub(crate) fn break_parent(&mut self) {
    self.leaf(Op::BreakParent);
  }

  pub(crate) fn trim(&mut self) {
    self.leaf(Op::Trim);
  }

  pub(crate) fn directive(&mut self, text: &str) {
    let span = self.span(text);
    self.leaf(Op::Directive(span));
  }

  pub(crate) fn leading_comment(&mut self, text: &str, kind: CommentType) {
    self.effects += 1;
    let span = self.span(text);
    self.leaf(Op::LeadingComment(span, kind));
  }

  pub(crate) fn trailing_comment(&mut self, text: &str, kind: CommentType) {
    self.effects += 1;
    let span = self.span(text);
    self.leaf(Op::TrailingComment(span, kind));
  }

  pub(crate) fn region(&mut self, text: &str, is_end: bool) {
    let span = self.span(text);
    self.leaf(Op::Region(span, is_end));
  }

  /// Writes a leaf doc, or calls a piece.
  #[inline]
  pub(crate) fn emit(&mut self, doc: Doc<'_>) {
    match doc {
      Doc::Null => self.null(),
      Doc::Text(text) => self.text(text),
      Doc::Directive(text) => self.directive(text),
      Doc::Line(line) => self.line(line),
      Doc::BreakParent => self.break_parent(),
      Doc::Trim => self.trim(),
      Doc::LeadingComment(text, kind) => self.leading_comment(text, kind),
      Doc::TrailingComment(text, kind) => self.trailing_comment(text, kind),
      Doc::Region(text, is_end) => self.region(text, is_end),
      Doc::Piece(piece) => self.call(piece),
    }
  }

  /// The piece again, here.
  pub(crate) fn call(&mut self, piece: Piece) {
    if piece.effects {
      self.effects += 1;
    }
    if self.tracked {
      if !self.scans.is_empty() {
        self.scan_leaf(false);
      }
      let at = self.push(Op::Call { at: piece.at, len: piece.len });
      self.note(at, false, false);
    } else {
      self.push(Op::Call { at: piece.at, len: piece.len });
    }
  }

  // ───── containers ─────

  /// Opens a frame for a concat: `close_concat` closes it.
  #[inline]
  pub(crate) fn open_concat(&mut self, kind: Kind) -> bool {
    if !self.tracked {
      return false;
    }
    if !self.scans.is_empty() {
      self.scan_open(true);
    }
    self.begin(kind)
  }

  #[inline]
  pub(crate) fn close_concat(&mut self, begun: bool) {
    if begun {
      let frame = self.end(true);
      self.after(frame, NONE);
    }
  }

  /// Starts a `RemoveInitialDoubleHardLine` of the doc written until `end_scan`, or of the list of docs if `list`.
  pub(crate) fn begin_scan(&mut self, list: bool) -> bool {
    self.scans.push(Scan { depth: self.frames.len() as u32 + 1, remove_next: false, root: !list });
    self.tracked = true;
    self.begin(if list { Kind::Concat } else { Kind::Root })
  }

  pub(crate) fn end_scan(&mut self, begun: bool) {
    let frame = self.end(begun);
    self.after(frame, NONE);
  }

  /// Opens a container: what `close_container` takes.
  #[inline(always)]
  fn open_container(&mut self, op: Op, into: bool) -> (u32, bool) {
    if self.tracked {
      return self.open_tracked_container(op, into);
    }
    (self.push(op), false)
  }

  fn open_tracked_container(&mut self, op: Op, into: bool) -> (u32, bool) {
    if !self.scans.is_empty() {
      self.scan_open(into);
    }
    let at = self.push(op);
    (at, self.begin(Kind::Contents))
  }

  #[inline(always)]
  fn close_container(&mut self, (at, begun): (u32, bool)) {
    if self.tracked || begun {
      return self.close_tracked_container(at, begun);
    }
    self.close(at);
  }

  fn close_tracked_container(&mut self, at: u32, begun: bool) {
    self.end(begun);
    self.close(at);
    self.after(None, at);
  }

  /// Ends the container at `at`.
  #[inline(always)]
  fn close(&mut self, at: u32) {
    let len = self.ops.len() as u32 - at;
    self.ops[at as usize].set_len(len);
    self.run = false;
  }

  /// Opens a group: `close_group` closes it.
  #[inline]
  pub(crate) fn open_group(&mut self, id: GroupId) -> (u32, bool, u32, u32) {
    let id = self.id(id);
    if id != NONE {
      self.effects += 1;
    }
    let effects = self.effects;
    let (at, begun) =
      self.open_container(Op::Group { len: 0, id, broken: false, visited: false }, true);
    (at, begun, effects, self.buf.len() as u32)
  }

  /// Closes the group that `open_group` opened: a group with nothing a mode changes is `Plain`.
  #[inline]
  pub(crate) fn close_group(&mut self, (at, begun, effects, start): (u32, bool, u32, u32)) {
    self.close_container((at, begun));
    if self.effects == effects
      && let Op::Group { id: NONE, len, .. } = self.ops[at as usize]
    {
      self.ops[at as usize] = Op::Plain { len, broken: false, visited: false };
    } else if self.flat_start <= at
      && !self.markers
      && self.force_flat == 0
      && self.buf.len() > start as usize
      && !matches!(self.buf.as_bytes().last(), Some(b' ' | b'\t'))
    {
      let text = Span { start, len: self.buf.len() as u32 - start };
      let len = self.ops.len() as u32 - at;
      self.ops[at as usize] = Op::FlatGroup { len, text, visited: false };
    }
  }

  pub(crate) fn open_indent(&mut self) -> (u32, bool) {
    self.open_container(Op::Indent { len: 0 }, true)
  }

  pub(crate) fn close_indent(&mut self, open: (u32, bool)) {
    self.close_container(open);
  }

  pub(crate) fn open_always_fits(&mut self) -> (u32, bool) {
    self.open_container(Op::AlwaysFits { len: 0 }, false)
  }

  pub(crate) fn close_always_fits(&mut self, open: (u32, bool)) {
    self.close_container(open);
  }

  pub(crate) fn open_indent_if_break(&mut self, id: GroupId) -> (u32, bool) {
    let id = self.id(id);
    self.effects += 1;
    self.open_container(Op::IndentIfBreak { len: 0, id }, false)
  }

  pub(crate) fn close_indent_if_break(&mut self, open: (u32, bool)) {
    self.close_container(open);
  }

  pub(crate) fn open_force_flat(&mut self) -> (u32, bool) {
    if self.tracked && !self.scans.is_empty() {
      self.scan_open(false);
    }
    self.force_flat += 1;
    self.tracked = true;
    let at = self.push(Op::ForceFlat { len: 0 });
    (at, self.begin(Kind::Contents))
  }

  pub(crate) fn close_force_flat(&mut self, (at, begun): (u32, bool)) {
    let frame = self.end(begun);
    self.close(at);
    self.force_flat -= 1;
    self.update();
    self.after(frame, at);
  }

  /// Opens an `IfBreak`, and its break contents: `flat` starts its flat contents, and `close_if_break` closes it.
  pub(crate) fn open_if_break(&mut self, id: GroupId) -> (u32, bool) {
    let id = self.id(id);
    self.effects += 1;
    self.open_container(Op::IfBreak { len: 0, flat: 0, id }, false)
  }

  /// Ends the break contents of the `IfBreak` that `open` opened, and starts its flat contents.
  pub(crate) fn flat(&mut self, (at, begun): (u32, bool)) -> (u32, bool) {
    self.end(begun);
    let offset = self.ops.len() as u32 - at;
    if let Op::IfBreak { flat, .. } = &mut self.ops[at as usize] {
      *flat = offset;
    }
    self.run = false;
    (at, self.begin(Kind::Contents))
  }

  pub(crate) fn close_if_break(&mut self, open: (u32, bool)) {
    self.close_container(open);
  }

  /// Opens a conditional group, whose options are parts.
  pub(crate) fn open_conditional(&mut self) -> u32 {
    if self.tracked && !self.scans.is_empty() {
      self.scan_open(false);
    }
    self.effects += 1;
    self.push(Op::Conditional { len: 0, broken: false, visited: false })
  }

  pub(crate) fn close_conditional(&mut self, at: u32) {
    self.close(at);
    if self.tracked {
      self.after(None, at);
    }
  }

  pub(crate) fn open_part(&mut self) -> (u32, bool) {
    let at = self.push(Op::Part { len: 0 });
    (at, self.begin(Kind::Contents))
  }

  pub(crate) fn close_part(&mut self, (at, begun): (u32, bool)) {
    self.end(begun);
    self.close(at);
  }

  /// Opens a piece, written to the side: `close_piece` closes it.
  pub(crate) fn open_piece(&mut self) -> (u32, bool, u32) {
    let at = self.push(Op::Detached { len: 0 });
    (at, self.begin(Kind::Concat), self.effects)
  }

  pub(crate) fn close_piece(&mut self, (at, begun, effects): (u32, bool, u32)) -> Piece {
    self.end(begun);
    self.close(at);
    let len = self.ops[at as usize].len();
    Piece { at: at + 1, len: len - 1, effects: self.effects != effects }
  }

  /// Where the next doc starts, and the effects so far, for `part_of`: a text doesn't join a run before it.
  pub(crate) fn mark(&mut self) -> (u32, u32) {
    self.run = false;
    self.flat_start = self.ops.len() as u32;
    (self.ops.len() as u32, self.effects)
  }

  /// The doc written between two marks, as a piece to call.
  pub(crate) fn part_of(
    &self,
    (start, effects): (u32, u32),
    (end, end_effects): (u32, u32),
  ) -> Piece {
    Piece { at: start, len: end - start, effects: effects != end_effects }
  }

  /// Opens a piece written in a `ForceFlat`: `close_flat_piece` closes it.
  pub(crate) fn open_flat_piece(&mut self) -> (u32, bool, u32) {
    self.force_flat += 1;
    self.tracked = true;
    self.open_piece()
  }

  pub(crate) fn close_flat_piece(&mut self, open: (u32, bool, u32)) -> Piece {
    let piece = self.close_piece(open);
    self.force_flat -= 1;
    self.update();
    piece
  }

  /// `DocUtilities.ContainsBreak` of a piece, before `PropagateBreaks`.
  pub(crate) fn contains_break(&self, piece: Piece) -> bool {
    let mut stack: smallvec::SmallVec<[(u32, u32); 16]> = smallvec::smallvec![];
    let (mut at, mut end) = (piece.at, piece.at + piece.len);
    loop {
      if at >= end {
        match stack.pop() {
          Some(range) => (at, end) = range,
          None => return false,
        }
        continue;
      }
      let op = self.ops[at as usize];
      match op {
        Op::Line(line, _) if line.is_hard() => return true,
        Op::BreakParent => return true,
        // Only the flat contents of an `IfBreak`, and only the contents of a conditional group.
        Op::IfBreak { flat, len, .. } => {
          stack.push((at + len, end));
          (at, end) = (at + flat, at + len);
        }
        Op::Conditional { len, .. } => {
          stack.push((at + len, end));
          (at, end) = self.contents(at + 1);
        }
        Op::FlatGroup { len, .. } | Op::AlwaysFits { len } | Op::Detached { len } => at += len,
        Op::Call { at: target, len } => {
          stack.push((at + 1, end));
          (at, end) = (target, target + len);
        }
        _ => at += 1,
      }
    }
  }

  /// Past the markers of the serializer at `at`: where a doc's op is.
  fn unmarked(&self, mut at: u32) -> u32 {
    while let Some(Op::Hidden) = self.ops.get(at as usize) {
      at += 1;
    }
    at
  }

  /// The group that a piece is, if it is one, but not a conditional group.
  fn piece_group(&self, doc: Doc<'_>) -> Option<u32> {
    let Doc::Piece(piece) = doc else { return None };
    if piece.len == 0 {
      return None;
    }
    let at = self.unmarked(piece.at);
    matches!(self.ops[at as usize], Op::Group { .. } | Op::Plain { .. } | Op::FlatGroup { .. })
      .then_some(at)
  }

  /// Whether a piece is a group whose contents are an indent.
  pub(crate) fn is_group_of_indent(&self, doc: Doc<'_>) -> bool {
    let Some(group) = self.piece_group(doc) else { return false };
    let (start, end) = self.contents(group);
    let at = self.unmarked(start);
    matches!(self.ops[at as usize], Op::Indent { len } if at + len == end)
  }

  /// Whether a piece is a group of a concat with an indent that `contains_break`.
  pub(crate) fn indent_in_group_contains_break(&self, doc: Doc<'_>) -> bool {
    let Some(group) = self.piece_group(doc) else { return false };
    let (mut at, end) = self.contents(group);
    if let Op::Concat { .. } = self.ops[at as usize] {
      at += 1;
    }
    while at < end {
      let op = self.ops[at as usize];
      if let Op::Indent { len } = op
        && self.contains_break(Piece { at, len, effects: true })
      {
        return true;
      }
      at += op.len();
    }
    false
  }

  /// The contents of the container at `at`.
  pub(super) fn contents(&self, at: u32) -> (u32, u32) {
    (at + 1, at + self.ops[at as usize].len())
  }

  /// The parts of the conditional group at `at`, in order.
  pub(super) fn parts(&self, at: u32) -> impl Iterator<Item = u32> + '_ {
    let end = at + self.ops[at as usize].len();
    let mut part = at + 1;
    std::iter::from_fn(move || {
      (part < end).then(|| {
        let this = part;
        part += self.ops[part as usize].len();
        this
      })
    })
  }
}
