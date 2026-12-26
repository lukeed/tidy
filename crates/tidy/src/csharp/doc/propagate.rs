//! `PropagateBreaks`, over a written stream.

use super::*;

impl Stream {
  /// `PropagateBreaks.RunOn`: breaks the groups around hard lines, and turns the lines of concats in a `ForceFlat`
  /// into texts. It walks the doc as CSharpier does: calls where they are, the options of a conditional group last
  /// first, and each group once. Contents follow their container, so the walk goes on into them, and a frame says
  /// what to do where one ends.
  pub(super) fn propagate(&mut self, frames: &mut Vec<Task>, groups: &mut Vec<u32>) {
    let mut force_flat = 0u32;
    let mut can_skip_break = false;
    let mut string_count = 0u32;
    let mut string_count_at_last_hard_line = 0u32;
    groups.clear();
    frames.clear();
    let total = self.ops.len() as u32;
    let mut at = 0u32;
    let mut end = NONE;
    loop {
      while at == end {
        let frame = frames.pop().unwrap();
        match frame.exit {
          Exit::Group(group) => {
            can_skip_break = false;
            groups.pop();
            if broken(&self.ops, group) {
              break_parent(&mut self.ops, groups);
            }
          }
          Exit::ForceFlat => force_flat -= 1,
          Exit::Jump => {}
        }
        at = frame.next;
        end = frames.last().map_or(NONE, |it| it.end);
      }
      if at >= total {
        break;
      }
      let op = self.ops[at as usize];
      match op {
        Op::Text(_) | Op::Padded(_) => {
          can_skip_break = false;
          string_count += 1;
          at += 1;
        }
        Op::Empty => {
          can_skip_break = false;
          at += 1;
        }
        Op::Line(line, item) if force_flat > 0 && item && line != Line::Literal => {
          can_skip_break = false;
          self.ops[at as usize] = if line == Line::Soft {
            Op::Empty
          } else {
            string_count += 1;
            let start = self.buf.len() as u32;
            self.buf.push(' ');
            Op::Text(Run { start, len: 1, width: 1 })
          };
          at += 1;
        }
        Op::Line(line, _) => {
          if line.is_hard() && (force_flat == 0 || line == Line::Literal) {
            let at_start = string_count == string_count_at_last_hard_line;
            if line.is_for_trivia() && (at_start || can_skip_break) {
              if !at_start && groups.len() > 1 {
                set_broken(&mut self.ops, groups[groups.len() - 2]);
              }
            } else {
              break_parent(&mut self.ops, groups);
            }
            if line.is_hard_line() {
              string_count_at_last_hard_line = string_count;
            }
          }
          at += 1;
        }
        Op::BreakParent => {
          if force_flat == 0 {
            break_parent(&mut self.ops, groups);
          }
          at += 1;
        }
        // A group containing just a run can't break. Account for the text
        // and mark the visit without pushing and popping both stacks.
        Op::Plain { len: 2, visited: false, broken: false }
          if matches!(self.ops[at as usize + 1], Op::Text(_) | Op::Padded(_)) =>
        {
          self.ops[at as usize] = Op::Plain { len: 2, visited: true, broken: false };
          can_skip_break = false;
          string_count += 1;
          at += 2;
        }
        Op::Group { len, visited, broken, .. }
        | Op::Plain { len, visited, broken }
        | Op::Conditional { len, visited, broken } => {
          if visited {
            can_skip_break = false;
            if broken {
              break_parent(&mut self.ops, groups);
            }
            at += len;
            continue;
          }
          match &mut self.ops[at as usize] {
            Op::Group { visited, .. }
            | Op::Plain { visited, .. }
            | Op::Conditional { visited, .. } => *visited = true,
            _ => unreachable!(),
          }
          can_skip_break = true;
          groups.push(at);
          if let Op::Conditional { .. } = op {
            // The last option first, as in CSharpier: each part jumps to the one before it, and the first exits.
            let mut next = at + len;
            let mut exit = Exit::Group(at);
            let mut first = NONE;
            for part in self.parts(at) {
              let (start, part_end) = self.contents(part);
              frames.push(Task { end: part_end, next, exit });
              next = start;
              exit = Exit::Jump;
              first = start;
            }
            at = if first == NONE { at + len } else { first };
            if first == NONE {
              // No options: exits right away.
              frames.push(Task { end: at, next: at, exit: Exit::Group(at - len) });
            }
          } else {
            frames.push(Task { end: at + len, next: at + len, exit: Exit::Group(at) });
            at += 1;
          }
          end = frames.last().unwrap().end;
        }
        Op::IndentIfBreak { len, .. } => {
          // Its break contents are its contents, indented: they are walked twice.
          frames.push(Task { end: at + len, next: at + 1, exit: Exit::Jump });
          end = at + len;
          at += 1;
        }
        Op::ForceFlat { len } => {
          force_flat += 1;
          frames.push(Task { end: at + len, next: at + len, exit: Exit::ForceFlat });
          end = at + len;
          at += 1;
        }
        // `PropagateBreaks` doesn't look inside.
        Op::AlwaysFits { len } | Op::Detached { len } => at += len,
        Op::Call { at: target, len } => {
          frames.push(Task { end: target + len, next: at + 1, exit: Exit::Jump });
          end = target + len;
          at = target;
        }
        Op::Part { .. }
        | Op::Indent { .. }
        | Op::IfBreak { .. }
        | Op::Concat { .. }
        | Op::Directive(_)
        | Op::Trim
        | Op::LeadingComment(..)
        | Op::TrailingComment(..)
        | Op::Region(..)
        | Op::Null
        | Op::Hidden => at += 1,
      }
    }
  }
}

/// Where `Stream::propagate` is in a container or a call: at `end`, it does `exit` and goes on at `next`.
#[derive(Clone, Copy)]
pub(super) struct Task {
  end: u32,
  next: u32,
  exit: Exit,
}

#[derive(Clone, Copy)]
enum Exit {
  Group(u32),
  ForceFlat,
  Jump,
}
fn broken(ops: &[Op], at: u32) -> bool {
  match ops[at as usize] {
    Op::Group { broken, .. } | Op::Plain { broken, .. } | Op::Conditional { broken, .. } => broken,
    _ => unreachable!(),
  }
}

fn set_broken(ops: &mut [Op], at: u32) {
  match &mut ops[at as usize] {
    Op::Group { broken, .. } | Op::Plain { broken, .. } | Op::Conditional { broken, .. } => {
      *broken = true
    }
    _ => unreachable!(),
  }
}

/// `BreakParentGroup`: breaks the innermost group, unless that's a conditional group.
#[inline]
fn break_parent(ops: &mut [Op], groups: &[u32]) {
  if let Some(&at) = groups.last() {
    match &mut ops[at as usize] {
      Op::Group { broken, .. } | Op::Plain { broken, .. } => *broken = true,
      _ => {}
    }
  }
}
