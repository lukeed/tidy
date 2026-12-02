//! Which whitespace of a template is content and which is free to change, as prettier-plugin-astro's `whitespace.ts`
//! decides it for each `compressHTML`.

use super::Compress;
use super::tree::{Container, Kid, Tree, is_component};
use crate::Whitespace;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Settings {
  pub(crate) mode: Compress,
  pub(crate) sensitivity: Whitespace,
}

#[derive(Clone, Copy)]
struct Context {
  settings: Settings,
  is_root: bool,
  in_raw: bool,
}

/// What happens to a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
  Drop,
  Text(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Decision {
  Keep,
  Drop,
  Space,
}

/// A run of whitespace between two children, or at an edge of `container`.
struct Boundary<'c, 'a> {
  container: Container<'c, 'a>,
  context: Context,
  prev: Option<Kid<'c, 'a>>,
  next: Option<Kid<'c, 'a>>,
  /// The neighbours whose display decides; `None` stands for the container.
  sides: SmallVec<[Option<Kid<'c, 'a>>; 2]>,
  at_start: bool,
  at_end: bool,
  lone_child: bool,
}

const BREAKS_OWN_CHILDREN: &[&str] = &["html", "head", "ul", "ol", "select"];

pub(crate) fn is_space(byte: u8) -> bool {
  matches!(byte, b'\t' | b'\n' | b'\x0C' | b'\r' | b' ')
}

pub(crate) fn has_newline(run: &str) -> bool {
  run.bytes().any(|it| it == b'\n' || it == b'\r')
}

fn leading(text: &str) -> &str {
  &text[..text.bytes().take_while(|it| is_space(*it)).count()]
}

fn trailing(text: &str) -> &str {
  &text[text.len() - text.bytes().rev().take_while(|it| is_space(*it)).count()..]
}

/// JavaScript's `text.trim() === ""`.
pub(crate) fn is_blank(text: &str) -> bool {
  crate::strings::trim_js_whitespace(text.as_bytes()).is_empty()
}

/// The CSS `display` of an element in Prettier's HTML printer.
pub(crate) fn display_of_tag(tag: &str) -> &'static str {
  match tag {
    "area" | "base" | "basefont" | "datalist" | "head" | "link" | "meta" | "noembed"
    | "noframes" | "rp" | "style" | "title" => "none",
    "template" => "inline",
    "param" | "script" | "html" | "body" | "address" | "blockquote" | "center" | "dialog"
    | "div" | "figure" | "figcaption" | "footer" | "form" | "header" | "hr" | "legend"
    | "listing" | "main" | "p" | "plaintext" | "pre" | "search" | "xmp" | "article" | "aside"
    | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "hgroup" | "nav" | "section" | "dir" | "dd"
    | "dl" | "dt" | "menu" | "ol" | "ul" | "fieldset" | "details" | "summary" | "source"
    | "track" | "option" | "optgroup" => "block",
    "slot" => "contents",
    "ruby" => "ruby",
    "rt" => "ruby-text",
    "li" => "list-item",
    "table" => "table",
    "caption" => "table-caption",
    "colgroup" => "table-column-group",
    "col" => "table-column",
    "thead" => "table-header-group",
    "tbody" => "table-row-group",
    "tfoot" => "table-footer-group",
    "tr" => "table-row",
    "td" | "th" => "table-cell",
    "input" | "button" | "marquee" | "meter" | "progress" | "object" | "video" | "audio"
    | "select" => "inline-block",
    _ => "inline",
  }
}

pub(crate) fn is_inline_display(display: &str) -> bool {
  matches!(display, "inline" | "inline-block" | "ruby" | "ruby-text" | "contents")
}

impl<'t, 'a> Tree<'t, 'a> {
  pub(crate) fn text_of(&self, kid: Kid<'_, 'a>) -> &'a str {
    match kid {
      Kid::Text { start, end } => self.text(start, end),
      _ => "",
    }
  }

  pub(crate) fn is_whitespace_only(&self, kid: Kid<'_, 'a>) -> bool {
    kid.is_text() && is_blank(self.text_of(kid))
  }

  /// `isExtractedStyle`: a `<style>` the compiler lifts out of the template, taking the whitespace beside it.
  fn is_extracted_style(&self, kid: Option<Kid<'_, 'a>>) -> bool {
    match kid {
      Some(Kid::Element(element)) => {
        self.tag(element) == Some("style") && !self.has_attribute(element, "is:inline")
      }
      _ => false,
    }
  }

  fn display_of_element(&self, element: &oxc_ast::ast::JSXElement<'a>) -> &'static str {
    let tag = self.tag(element);
    if is_component(tag) || tag.is_some_and(|it| it.contains('-')) {
      return "inline";
    }
    let tag = tag.unwrap_or_default();
    match self.svg.get(&element.span.start) {
      Some(_) if tag == "svg" => "inline-block",
      Some(svg) if svg.text => "inline",
      Some(_) => "block",
      None => display_of_tag(tag),
    }
  }

  pub(crate) fn display_of(&self, kid: Kid<'_, 'a>) -> &'static str {
    match kid {
      Kid::Element(element) => self.display_of_element(element),
      _ => "inline",
    }
  }

  pub(crate) fn is_block_box(&self, kid: Option<Kid<'_, 'a>>) -> bool {
    kid.is_some_and(|kid| !kid.is_text() && !is_inline_display(self.display_of(kid)))
  }

  /// `swallowsEdgeWhitespace`: an inline-block lays its content out apart, so its edges never render whitespace.
  pub(crate) fn swallows_edge_whitespace(&self, container: Container<'_, 'a>) -> bool {
    let display = match container {
      Container::Element(element) => self.display_of_element(element),
      Container::Fragment(_) => "inline",
    };
    display == "inline-block" || !is_inline_display(display)
  }

  /// `breaksChildren`: Prettier's HTML printer lays these elements' children out one per line.
  pub(crate) fn breaks_children(&self, container: Container<'_, 'a>) -> bool {
    let Some(tag) = container.element().and_then(|it| self.tag(it)) else { return false };
    if is_component(Some(tag)) {
      return false;
    }
    let display = display_of_tag(tag);
    BREAKS_OWN_CHILDREN.contains(&tag) || (display.starts_with("table") && display != "table-cell")
  }

  fn is_empty_slot(&self, kid: Kid<'_, 'a>) -> bool {
    matches!(kid, Kid::Element(element) if self.tag(element) == Some("slot") && element.children.is_empty())
  }

  /// `canRenderEmpty`: a slot with no fallback renders nothing, so its container renders empty without content.
  fn can_render_empty(&self, container: Container<'_, 'a>) -> bool {
    let tag = container.element().and_then(|it| self.tag(it));
    if tag.is_none() || is_component(tag) {
      return false;
    }
    if let Some(&empty) = self.empty.borrow().get(&container.start()) {
      return empty;
    }
    let empty = self.renders_empty(container);
    self.empty.borrow_mut().insert(container.start(), empty);
    empty
  }

  fn renders_empty(&self, container: Container<'_, 'a>) -> bool {
    let kids = self.kids(container);
    let content =
      kids.iter().filter(|kid| !self.is_whitespace_only(**kid) && !matches!(kid, Kid::Comment(_)));
    kids.iter().any(|kid| matches!(kid, Kid::Comment(_)) || self.is_empty_slot(*kid))
      && content.clone().all(|kid| self.is_empty_slot(*kid))
  }

  fn is_slot_fallback(&self, boundary: &Boundary<'_, 'a>) -> bool {
    boundary.lone_child
      && boundary.container.element().is_some_and(|it| self.tag(it) == Some("slot"))
  }

  fn is_free(&self, boundary: &Boundary<'_, 'a>) -> bool {
    let context = boundary.context;
    if context.is_root && (boundary.at_start || boundary.at_end) {
      return true;
    }
    if boundary.container.element().is_some_and(|it| self.has_set_directive(it)) {
      return true;
    }
    if self.is_extracted_style(boundary.prev) || self.is_extracted_style(boundary.next) {
      return true;
    }
    let tag = boundary.container.element().and_then(|it| self.tag(it));
    if boundary.lone_child && tag.is_some_and(|tag| is_component(Some(tag))) {
      return true;
    }
    if context.settings.sensitivity != Whitespace::Strict
      && self.breaks_children(boundary.container)
    {
      return true;
    }
    context.settings.mode == Compress::Html && boundary.lone_child
  }

  /// `mayAlterRenderedWhitespace`: whether the user lets formatting change rendered whitespace here.
  fn may_alter(&self, boundary: &Boundary<'_, 'a>) -> bool {
    match boundary.context.settings.sensitivity {
      Whitespace::Ignore => true,
      Whitespace::Strict => false,
      Whitespace::Auto => boundary.sides.iter().any(|side| match side {
        None => self.swallows_edge_whitespace(boundary.container),
        Some(kid) => self.is_block_box(Some(*kid)),
      }),
    }
  }

  fn decide(&self, run: &str, boundary: &Boundary<'_, 'a>) -> Decision {
    if run.is_empty() {
      return Decision::Keep;
    }
    let settings = boundary.context.settings;
    if self.is_slot_fallback(boundary) {
      return Decision::Space;
    }
    if settings.sensitivity != Whitespace::Ignore && self.can_render_empty(boundary.container) {
      return Decision::Keep;
    }
    if self.is_free(boundary) || self.may_alter(boundary) {
      return Decision::Drop;
    }
    match settings.mode {
      Compress::Jsx if has_newline(run) => Decision::Keep,
      Compress::Jsx => Decision::Space,
      _ if boundary.at_start || boundary.at_end => Decision::Space,
      _ => Decision::Keep,
    }
  }

  /// `isFree` for a run between `prev` and `next`, as the printer asks.
  pub(crate) fn is_free_at(
    &self,
    container: Container<'_, 'a>,
    settings: Settings,
    is_root: bool,
    (prev, next): (Option<Kid<'_, 'a>>, Option<Kid<'_, 'a>>),
    lone_child: bool,
  ) -> bool {
    let context = Context { settings, is_root, in_raw: false };
    let at = (prev.is_none(), next.is_none());
    self.is_free(&boundary(container, context, (prev, next), &[], at, lone_child))
  }

  /// `mayAlterRenderedWhitespace` for `sides`, as the printer asks.
  pub(crate) fn may_alter_at(
    &self,
    container: Container<'_, 'a>,
    settings: Settings,
    sides: &[Option<Kid<'_, 'a>>],
  ) -> bool {
    let context = Context { settings, is_root: false, in_raw: false };
    self.may_alter(&boundary(container, context, (None, None), sides, (false, false), false))
  }

  pub(crate) fn can_render_empty_at(&self, container: Container<'_, 'a>) -> bool {
    self.can_render_empty(container)
  }

  /// `blankContentIsFree`: `<slot>` and custom elements get a slot iff they have content, so their blank content is
  /// content.
  pub(crate) fn blank_content_is_free(
    &self,
    container: Container<'_, 'a>,
    is_root: bool,
    settings: Settings,
  ) -> bool {
    let tag = container.element().and_then(|it| self.tag(it));
    if tag == Some("slot") || tag.is_some_and(|tag| !is_component(Some(tag)) && tag.contains('-')) {
      return false;
    }
    let boundary = Boundary {
      container,
      context: Context { settings, is_root, in_raw: false },
      prev: None,
      next: None,
      sides: SmallVec::from_slice(&[None]),
      at_start: true,
      at_end: true,
      lone_child: true,
    };
    self.is_free(&boundary) || self.may_alter(&boundary)
  }
}

fn resolve(run: &str, decision: Decision) -> &str {
  match decision {
    Decision::Drop if has_newline(run) => run,
    Decision::Drop => "",
    Decision::Space => " ",
    Decision::Keep => run,
  }
}

/// `normalizeWhitespace`, for `compressHTML: "jsx"`: the changes to the template's texts, by where each starts.
pub(crate) fn normalize<'a>(
  tree: &Tree<'_, 'a>,
  root: Container<'_, 'a>,
  settings: Settings,
) -> FxHashMap<u32, Change> {
  let mut changes = FxHashMap::default();
  visit(tree, root, Context { settings, is_root: true, in_raw: false }, &mut changes);
  changes
}

fn visit<'a>(
  tree: &Tree<'_, 'a>,
  container: Container<'_, 'a>,
  context: Context,
  changes: &mut FxHashMap<u32, Change>,
) {
  let kids = tree.kids(container);
  if !context.in_raw {
    collapse(tree, container, &kids, context, changes);
  }
  for kid in kids {
    let Some(child) = kid.container() else { continue };
    let in_raw = context.in_raw || child.element().is_some_and(|it| tree.opens_raw_subtree(it));
    visit(tree, child, Context { is_root: false, in_raw, ..context }, changes);
  }
}

fn boundary<'c, 'a>(
  container: Container<'c, 'a>,
  context: Context,
  (prev, next): (Option<Kid<'c, 'a>>, Option<Kid<'c, 'a>>),
  sides: &[Option<Kid<'c, 'a>>],
  (at_start, at_end): (bool, bool),
  lone_child: bool,
) -> Boundary<'c, 'a> {
  let sides = SmallVec::from_slice(sides);
  Boundary { container, context, prev, next, sides, at_start, at_end, lone_child }
}

/// `collapseRuns`
fn collapse<'c, 'a>(
  tree: &Tree<'_, 'a>,
  container: Container<'c, 'a>,
  kids: &[Kid<'c, 'a>],
  context: Context,
  changes: &mut FxHashMap<u32, Change>,
) {
  for (index, &kid) in kids.iter().enumerate() {
    let Kid::Text { start, .. } = kid else { continue };
    let prev = index.checked_sub(1).map(|at| kids[at]);
    let next = kids.get(index + 1).copied();
    let raw = tree.text_of(kid);
    let boundary =
      |prev, next, sides: &[Option<Kid<'c, 'a>>], at_start, at_end, lone_child| Boundary {
        container,
        context,
        prev,
        next,
        sides: SmallVec::from_slice(sides),
        at_start,
        at_end,
        lone_child,
      };
    let text = if tree.is_whitespace_only(kid) {
      let around =
        boundary(prev, next, &[prev, next], prev.is_none(), next.is_none(), kids.len() == 1);
      resolve(raw, tree.decide(raw, &around)).to_owned()
    } else {
      let (lead, trail) = (leading(raw), trailing(raw));
      let body = &raw[lead.len()..raw.len() - trail.len()];
      let before = boundary(prev, Some(kid), &[prev], prev.is_none(), false, false);
      let after = boundary(Some(kid), next, &[next], false, next.is_none(), false);
      let lead = resolve(lead, tree.decide(lead, &before));
      let trail = resolve(trail, tree.decide(trail, &after));
      format!("{lead}{body}{trail}")
    };
    match text.as_str() {
      "" => {
        changes.insert(start, Change::Drop);
      }
      _ if text != raw => {
        changes.insert(start, Change::Text(text));
      }
      _ => {}
    }
  }
}

/// `resolveBlankContainers`, for `compressHTML` but `"jsx"`: an element or fragment whose children are only
/// whitespace keeps a space as its content if that whitespace isn't free, and nothing if it is. The changes are by
/// where each text starts.
pub(crate) fn blank_containers<'a>(
  tree: &Tree<'_, 'a>,
  root: &oxc_ast::ast::JSXFragment<'a>,
  settings: Settings,
) -> FxHashMap<u32, Change> {
  struct Blanks<'r, 't, 'a> {
    tree: &'r Tree<'t, 'a>,
    settings: Settings,
    root: u32,
    changes: FxHashMap<u32, Change>,
  }
  impl<'a> Blanks<'_, '_, 'a> {
    fn check(&mut self, container: Container<'_, 'a>) {
      let children = container.children();
      let texts: Option<Vec<(u32, u32)>> = children
        .iter()
        .map(|child| match child {
          oxc_ast::ast::JSXChild::Text(text) => Some((text.span.start, text.span.end)),
          _ => None,
        })
        .collect();
      let Some(texts) = texts.filter(|it| !it.is_empty()) else { return };
      if !texts.iter().all(|&(start, end)| is_blank(self.tree.text(start, end))) {
        return;
      }
      let is_root = container.start() == self.root;
      let free = self.tree.blank_content_is_free(container, is_root, self.settings);
      for (index, &(start, end)) in texts.iter().enumerate() {
        let change = match index == 0 && !free {
          true if self.tree.text(start, end) == " " => continue,
          true => Change::Text(" ".into()),
          false => Change::Drop,
        };
        self.changes.insert(start, change);
      }
    }
  }
  impl<'a> oxc_ast_visit::Visit<'a> for Blanks<'_, '_, 'a> {
    fn visit_jsx_element(&mut self, it: &oxc_ast::ast::JSXElement<'a>) {
      if !self.tree.opens_raw_subtree(it) {
        self.check(Container::Element(it));
      }
      oxc_ast_visit::walk::walk_jsx_element(self, it);
    }
    fn visit_jsx_fragment(&mut self, it: &oxc_ast::ast::JSXFragment<'a>) {
      self.check(Container::Fragment(it));
      oxc_ast_visit::walk::walk_jsx_fragment(self, it);
    }
  }
  let changes = FxHashMap::default();
  let mut blanks = Blanks { tree, settings, root: root.span.start, changes };
  oxc_ast_visit::Visit::visit_jsx_fragment(&mut blanks, root);
  blanks.changes
}
