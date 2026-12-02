//! For `compressHTML` but `"jsx"`, the plugin prints the children of each element and fragment itself: these are its
//! decisions about them, from `claimChildren`, `collect`, `separatorFor` and the printer, which the JSX printer follows.

use super::tree::{Container, Kid, Tree, is_component};
use super::whitespace::{Change, Settings, has_newline, is_blank, is_space};
use crate::Whitespace;
use oxc_ast::ast::JSXElement;
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;

/// What goes between two children, or at an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Separator {
  None,
  Soft,
  Space,
  Break,
  Blank,
}

/// A child that prints: a node, by where it starts, or the words of a text, between `start` and `end`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Item {
  Node(u32),
  Words(u32, u32),
}

/// How an element or fragment's children print.
#[derive(Debug)]
pub(crate) struct Claimed {
  pub(crate) items: Vec<Item>,
  /// What goes before each item, and after the last: the first and the last are at the edges.
  pub(crate) separators: Vec<Separator>,
  /// For each item: the item before it holds back its `>`, which this one's line starts with.
  pub(crate) lenders: Vec<bool>,
  pub(crate) forces_break: bool,
  pub(crate) is_root: bool,
  /// For children of whitespace only: a space prints.
  pub(crate) space: bool,
  /// The element's `>` can move to the line of its first child: `Some(true)` if its last child, which closes itself,
  /// lends its `/>` too.
  pub(crate) dangling: Option<bool>,
}

/// What `normalizeTagPairs` does to an element.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pair {
  Keep,
  /// It closes itself, without children.
  SelfClose,
  /// It loses its children.
  Clear,
}

pub(crate) struct Children<'r, 't, 'a> {
  pub(crate) tree: &'r Tree<'t, 'a>,
  pub(crate) changes: &'r FxHashMap<u32, Change>,
  pub(crate) ignored: &'r FxHashSet<u32>,
  pub(crate) settings: Settings,
}

const BREAKS_OWN_CONTENT: &[&str] = &["body", "script", "style"];

/// Prettier's HTML void elements, which `normalizeTagPairs` closes.
fn is_void(tag: &str) -> bool {
  matches!(
    tag,
    "area"
      | "base"
      | "basefont"
      | "bgsound"
      | "br"
      | "col"
      | "command"
      | "embed"
      | "frame"
      | "hr"
      | "image"
      | "img"
      | "input"
      | "isindex"
      | "keygen"
      | "link"
      | "menuitem"
      | "meta"
      | "nextid"
      | "param"
      | "source"
      | "track"
      | "wbr"
  )
}

const RAW_TEXT: &[&str] = &[
  "pre",
  "listing",
  "iframe",
  "noembed",
  "noframes",
  "math",
  "plaintext",
  "script",
  "style",
  "textarea",
  "title",
  "xmp",
];

impl<'a> Children<'_, '_, 'a> {
  /// The text that a child text prints, or `None` if it's dropped.
  pub(crate) fn text(&self, kid: Kid<'_, 'a>) -> Option<Cow<'a, str>> {
    let Kid::Text { start, .. } = kid else { return None };
    match self.changes.get(&start) {
      Some(Change::Drop) => None,
      Some(Change::Text(text)) => Some(Cow::Owned(text.clone())),
      None => Some(Cow::Borrowed(self.tree.text_of(kid))),
    }
  }

  /// `normalizeTagPairs`, on the children that whitespace leaves.
  pub(crate) fn pair(&self, element: &JSXElement<'a>) -> Pair {
    let Some(tag) = self.tree.tag(element) else { return Pair::Keep };
    let component = is_component(Some(tag));
    let Some(closing) = &element.closing_element else { return Pair::Keep };
    if RAW_TEXT.contains(&tag) && !component {
      let content = self.tree.text(element.opening_element.span.end, closing.span.start);
      return if is_blank(content) { Pair::Clear } else { Pair::Keep };
    }
    let closable =
      component || is_void(tag) || tag == "slot" || self.tree.has_set_directive(element);
    let kids = self.tree.kids(Container::Element(element));
    let prints_nothing = kids.iter().all(|kid| match kid {
      Kid::Text { .. } => self.text(*kid).is_none_or(|text| is_blank(&text) && has_newline(&text)),
      _ => false,
    });
    if closable && prints_nothing { Pair::SelfClose } else { Pair::Keep }
  }

  /// The element closes itself once its tags are paired.
  fn closes_itself(&self, element: &JSXElement<'a>) -> bool {
    element.closing_element.is_none() || self.pair(element) == Pair::SelfClose
  }

  /// The children of `container` once whitespace and tag pairs are done: `astroChildren`.
  pub(crate) fn kids<'c>(&self, container: Container<'c, 'a>) -> Vec<(Kid<'c, 'a>, Cow<'a, str>)> {
    if let Some(element) = container.element()
      && self.pair(element) != Pair::Keep
    {
      return Vec::new();
    }
    let kids = self.tree.kids(container);
    let text = |kid: Kid<'c, 'a>| match kid {
      Kid::Text { .. } => self.text(kid),
      _ => Some(Cow::Borrowed("")),
    };
    kids.into_iter().filter_map(|kid| Some((kid, text(kid)?))).collect()
  }

  /// `claimChildren`: the plugin prints these children itself.
  pub(crate) fn is_claimed(&self, container: Container<'_, 'a>) -> bool {
    let raw = container.element().is_some_and(|it| self.tree.opens_raw_subtree(it));
    !raw && !self.kids(container).is_empty()
  }

  /// `withholdsClosingBracket`
  fn withholds(&self, kid: Kid<'_, 'a>) -> bool {
    let Kid::Element(element) = kid else { return false };
    !self.ignored.contains(&element.span.start)
      && !self.closes_itself(element)
      && self.is_claimed(Container::Element(element))
  }

  /// `hasElementChild`
  fn has_element_child(&self, kid: Kid<'_, 'a>) -> bool {
    kid
      .container()
      .is_some_and(|it| self.kids(it).iter().any(|(kid, _)| matches!(kid, Kid::Element(_))))
  }

  /// `sitsOnItsOwnLine`: an element the author gave a line of its own keeps it.
  fn sits_on_its_own_line(
    &self,
    kids: &[(Kid<'_, 'a>, Cow<'a, str>)],
    index: Option<usize>,
  ) -> bool {
    let Some(index) = index else { return false };
    if kids[index].0.is_text() {
      return false;
    }
    let before = index.checked_sub(1).map_or("", |at| match kids[at].0 {
      Kid::Text { .. } => trailing(&kids[at].1),
      _ => "",
    });
    let after = kids.get(index + 1).map_or("", |(kid, text)| match kid {
      Kid::Text { .. } => leading(text),
      _ => "",
    });
    has_newline(before) && has_newline(after)
  }

  /// `forcesBreak`
  pub(crate) fn forces_break(&self, container: Container<'_, 'a>) -> bool {
    if self.tree.breaks_children(container) {
      return true;
    }
    let tag = container.element().and_then(|it| self.tree.tag(it));
    if tag.is_some_and(|tag| !is_component(Some(tag)) && BREAKS_OWN_CONTENT.contains(&tag)) {
      return true;
    }
    let kids = self.kids(container);
    kids.iter().any(|(kid, _)| self.has_element_child(*kid))
      || (0..kids.len()).any(|index| self.sits_on_its_own_line(&kids, Some(index)))
  }

  /// How `container`'s children print, if the plugin prints them.
  pub(crate) fn claim(&self, container: Container<'_, 'a>, is_root: bool) -> Option<Claimed> {
    if !self.is_claimed(container) {
      return None;
    }
    let kids = self.kids(container);
    let mut items = Vec::new();
    let mut indexes = Vec::new();
    let mut runs: Vec<String> = Vec::new();
    let mut pending = String::new();
    for (index, (kid, text)) in kids.iter().enumerate() {
      let Kid::Text { start, end } = *kid else {
        runs.push(std::mem::take(&mut pending));
        items.push(Item::Node(kid.start()));
        indexes.push(index);
        continue;
      };
      if is_blank(text) {
        pending.push_str(text);
        continue;
      }
      let (lead, trail) = (leading(text), trailing(text));
      runs.push(std::mem::take(&mut pending) + lead);
      items.push(Item::Words(start + lead.len() as u32, end - trail.len() as u32));
      indexes.push(index);
      pending = trail.to_owned();
    }
    runs.push(pending);
    let forces_break = self.forces_break(container);
    if items.is_empty() {
      let space = !runs[0].is_empty();
      let claimed = Claimed {
        items,
        separators: Vec::new(),
        lenders: Vec::new(),
        forces_break,
        is_root,
        space,
        dangling: None,
      };
      return Some(claimed);
    }
    let node = |position: usize| indexes.get(position).map(|&index| kids[index].0);
    let separators: Vec<Separator> = (0..=items.len())
      .map(|position| {
        let prev = position.checked_sub(1).and_then(node);
        let next = node(position);
        let edge = position == 0 || position == items.len();
        let own = |kid: Option<Kid<'_, 'a>>| {
          let index = kid.and_then(|kid| kids.iter().position(|(it, _)| it.start() == kid.start()));
          self.sits_on_its_own_line(&kids, index)
        };
        self.separator(&runs[position], container, (prev, next), is_root, edge, own)
      })
      .collect();
    let lenders = (0..items.len())
      .map(|position| {
        position > 0
          && separators[position] == Separator::None
          && node(position - 1).is_some_and(|kid| self.withholds(kid))
      })
      .collect();
    let dangling = container.element().and_then(|element| self.dangling(element, &kids));
    Some(Claimed { items, separators, lenders, forces_break, is_root, space: false, dangling })
  }

  /// `printWithDanglingBrackets`: whether the element's `>` can go on its first child's line, and whether its last
  /// child lends its `/>`.
  fn dangling(
    &self,
    element: &JSXElement<'a>,
    kids: &[(Kid<'_, 'a>, Cow<'a, str>)],
  ) -> Option<bool> {
    if self.closes_itself(element)
      || self.tree.swallows_edge_whitespace(Container::Element(element))
    {
      return None;
    }
    let starts_with_space = |(kid, text): &(Kid<'_, 'a>, Cow<'a, str>)| {
      kid.is_text() && text.as_bytes().first().is_some_and(|it| is_space(*it))
    };
    let ends_with_space = |(kid, text): &(Kid<'_, 'a>, Cow<'a, str>)| {
      kid.is_text() && text.as_bytes().last().is_some_and(|it| is_space(*it))
    };
    let (first, last) = (kids.first()?, kids.last()?);
    if starts_with_space(first) || ends_with_space(last) {
      return None;
    }
    let lends = match last.0 {
      Kid::Element(it) => self.closes_itself(it) && !self.ignored.contains(&it.span.start),
      _ => false,
    };
    Some(lends)
  }

  /// `separatorFor`
  fn separator(
    &self,
    run: &str,
    container: Container<'_, 'a>,
    (prev, next): (Option<Kid<'_, 'a>>, Option<Kid<'_, 'a>>),
    is_root: bool,
    edge: bool,
    own_line: impl Fn(Option<Kid<'_, 'a>>) -> bool,
  ) -> Separator {
    let mut sides = Vec::new();
    if edge {
      sides.push(None);
    } else {
      for side in [prev, next] {
        match side {
          None => sides.push(None),
          Some(kid) if !kid.is_text() => sides.push(Some(kid)),
          Some(_) => {}
        }
      }
    }
    let has_sides = !sides.is_empty();
    let free = self.tree.is_free_at(container, self.settings, is_root, (prev, next), false)
      || (has_sides && self.tree.may_alter_at(container, self.settings, &sides));
    let spaced = if run.is_empty() { Separator::None } else { Separator::Space };
    if edge {
      if self.settings.sensitivity != Whitespace::Ignore && self.tree.can_render_empty_at(container)
      {
        return spaced;
      }
      return if free { Separator::Soft } else { spaced };
    }
    if is_blank_run(run) {
      return Separator::Blank;
    }
    if self.settings.sensitivity == Whitespace::Ignore {
      return Separator::Break;
    }
    if has_newline(run) && (own_line(prev) || own_line(next)) {
      return Separator::Break;
    }
    if !run.is_empty()
      && (matches!(prev, Some(Kid::Comment(_))) || matches!(next, Some(Kid::Comment(_))))
    {
      return Separator::Break;
    }
    if free {
      return match self.tree.is_block_box(prev) || self.tree.is_block_box(next) {
        true => Separator::Break,
        false => Separator::Soft,
      };
    }
    spaced
  }
}

/// `isBlankRun`: a line break, white space, then another line break.
fn is_blank_run(run: &str) -> bool {
  let mut breaks = run.match_indices(['\n', '\r']).map(|(at, _)| at).peekable();
  while let Some(at) = breaks.next() {
    let Some(&next) = breaks.peek() else { break };
    if run[at + 1..next].chars().all(|it| it.is_whitespace() && it != '\n' && it != '\r') {
      return true;
    }
  }
  false
}

fn leading(text: &str) -> &str {
  &text[..text.bytes().take_while(|it| is_space(*it)).count()]
}

fn trailing(text: &str) -> &str {
  &text[text.len() - text.bytes().rev().take_while(|it| is_space(*it)).count()..]
}
