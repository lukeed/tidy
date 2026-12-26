//! `DocSerializer`, to compare tidy's docs with CSharpier's.

use super::*;

/// `DocSerializer.Serialize`, after `PropagateBreaks` has turned the lines in `ForceFlat` into texts: the doc of a
/// stream written with markers, as CSharpier writes it, to compare with the oracle's `doc` command.
pub fn serialize(mut stream: Stream, group_names: &[&str]) -> String {
  stream.propagate(&mut Vec::new());
  let mut out = String::new();
  let mut at = stream.skip(0);
  while at < stream.ops.len() as u32 {
    at = stream.serialize_item(at, group_names, &mut out, 0, Parent::None);
    at = stream.skip(at);
  }
  out
}

/// A stream for the serializer: each text an op of its own, with concats and nulls.
pub(crate) fn marked_stream() -> Stream {
  let mut stream = Stream::default();
  stream.clear(false, true);
  stream
}
/// The doc around an item, for the serializer, which writes a concat in a group, an indent or a `ForceFlat` as its
/// items.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Parent {
  None,
  Contents,
  Other,
}

impl Stream {
  /// Past the pieces and the concats of one doc at `at`: where the doc is.
  fn skip(&self, mut at: u32) -> u32 {
    while let Some(op) = self.ops.get(at as usize) {
      match op {
        Op::Detached { len } => at += len,
        Op::Hidden => at += 1,
        _ => break,
      }
    }
    at
  }

  /// Writes the item at `at`, and returns where the next is.
  fn serialize_item(
    &self,
    at: u32,
    group_names: &[&str],
    out: &mut String,
    indent: usize,
    parent: Parent,
  ) -> u32 {
    let pad = |out: &mut String, by: usize| out.extend(std::iter::repeat_n(' ', by * 4));
    let group_name = |id: u32| group_names.get(id as usize).copied().unwrap_or("");
    let op = self.ops[at as usize];
    let next = at + op.len();
    // The single item of a container's contents.
    let child = |out: &mut String, at: u32, parent: Parent| {
      self.serialize_item(self.skip(at), group_names, out, indent + 1, parent);
    };
    match op {
      Op::Detached { .. } | Op::Hidden => return next,
      Op::Null => {
        pad(out, indent);
        out.push_str("Doc.Null");
      }
      Op::AlwaysFits { .. } => {
        pad(out, indent);
        out.push_str("Doc.AlwaysFits(\n");
        child(out, at + 1, Parent::Other);
        out.push('\n');
        pad(out, indent);
        out.push(')');
      }
      Op::Trim => {
        pad(out, indent);
        out.push_str("Doc.Trim");
      }
      Op::Empty => {
        pad(out, indent);
        out.push_str("\"\"");
      }
      Op::Text(run) | Op::Padded(run) => {
        pad(out, indent);
        out.push('"');
        out.push_str(&self.text_of(Span { start: run.start, len: run.len }).replace('"', "\\\""));
        out.push('"');
      }
      Op::Directive(text) => {
        pad(out, indent);
        out.push_str("Doc.Directive(\"");
        out.push_str(&self.text_of(text).replace('"', "\\\""));
        out.push_str("\")");
      }
      Op::Line(line, _) => {
        pad(out, indent);
        out.push_str(match line {
          Line::Hard | Line::HardNoTrim => "Doc.HardLine",
          Line::HardForTrivia => "Doc.HardLineForTrivia",
          Line::HardIfNoPreviousLine => "Doc.HardLineIfNoPreviousLine",
          Line::HardIfNoPreviousLineForTrivia => "Doc.HardLineIfNoPreviousLineForTrivia",
          Line::Literal => "Doc.LiteralLine",
          Line::Line => "Doc.Line",
          Line::Soft => "Doc.SoftLine",
        });
      }
      Op::BreakParent => {
        pad(out, indent);
        out.push_str("Doc.BreakParent");
      }
      Op::Conditional { .. } => {
        pad(out, indent);
        out.push_str("Doc.ConditionalGroup(\n");
        let parts: Vec<u32> = self.parts(at).collect();
        for (index, part) in parts.iter().enumerate() {
          child(out, part + 1, Parent::None);
          if index < parts.len() - 1 {
            out.push_str(",\n");
          }
        }
        out.push('\n');
        pad(out, indent);
        out.push(')');
      }
      Op::Group { .. } | Op::Plain { .. } | Op::FlatGroup { .. } => {
        let id = if let Op::Group { id, .. } = op { id } else { NONE };
        pad(out, indent);
        out.push_str(if id != NONE { "Doc.GroupWithId(\n" } else { "Doc.Group(\n" });
        if id != NONE {
          pad(out, indent + 1);
          out.push_str(&format!("\"{}\",\n", group_name(id)));
        }
        child(out, at + 1, Parent::Contents);
        out.push('\n');
        pad(out, indent);
        out.push(')');
      }
      Op::Concat { len } => {
        let skip = parent == Parent::Contents;
        if !skip {
          pad(out, indent);
          out.push_str("Doc.Concat(");
          if len > 1 {
            out.push('\n');
          }
        }
        let mut item = at + 1;
        let mut first = true;
        while item < at + len {
          if matches!(self.ops[item as usize], Op::Detached { .. } | Op::Hidden) {
            item = self.skip(item);
            continue;
          }
          if !first {
            out.push_str(",\n");
          }
          first = false;
          item = self.serialize_item(
            item,
            group_names,
            out,
            if skip { indent } else { indent + 1 },
            Parent::None,
          );
        }
        if !skip {
          out.push('\n');
          pad(out, indent);
          out.push(')');
        }
      }
      Op::Indent { .. } | Op::ForceFlat { .. } => {
        pad(out, indent);
        out.push_str(if matches!(op, Op::Indent { .. }) {
          "Doc.Indent(\n"
        } else {
          "Doc.ForceFlat(\n"
        });
        child(out, at + 1, Parent::Contents);
        out.push('\n');
        pad(out, indent);
        out.push(')');
      }
      Op::IndentIfBreak { id, .. } => {
        pad(out, indent);
        out.push_str("Doc.IndentIfBreak(\n");
        child(out, at + 1, Parent::Other);
        out.push_str(",\n");
        pad(out, indent + 1);
        out.push_str(&format!("\"{}\"", if id == NONE { "" } else { group_name(id) }));
        out.push('\n');
        pad(out, indent);
        out.push(')');
      }
      Op::IfBreak { flat, id, .. } => {
        pad(out, indent);
        out.push_str("Doc.IfBreak(\n");
        child(out, at + 1, Parent::Other);
        out.push_str(",\n");
        child(out, at + flat, Parent::Other);
        if id != NONE {
          out.push_str(",\n");
          pad(out, indent + 1);
          out.push_str(&format!("\"{}\"", group_name(id)));
        }
        out.push('\n');
        pad(out, indent);
        out.push(')');
      }
      Op::LeadingComment(comment, kind) => {
        pad(out, indent);
        let comment = self.text_of(comment);
        out.push_str(&format!("Doc.LeadingComment(\"{comment}\", CommentType.{kind:?})"));
      }
      Op::TrailingComment(comment, kind) => {
        pad(out, indent);
        let comment = self.text_of(comment);
        out.push_str(&format!("Doc.TrailingComment(\"{comment}\", CommentType.{kind:?})"));
      }
      Op::Region(text, is_end) => {
        pad(out, indent);
        let text = self.text_of(text);
        out.push_str(&format!(
          "Doc.{}(\"{text}\")",
          if is_end { "EndRegion" } else { "BeginRegion" }
        ));
      }
      Op::Call { at: target, .. } => {
        self.serialize_item(self.skip(target), group_names, out, indent, parent);
      }
      Op::Part { .. } => unreachable!("a part is in a conditional group"),
    }
    next
  }
}
