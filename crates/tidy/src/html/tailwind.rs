//! `prettier-plugin-tailwindcss`'s `transformHtml`, for HTML and Vue. The plugin rewrites the values of the class
//! attributes in the tree that Prettier parsed. A value is a slice of the text, so here the text is rewritten before
//! it's parsed.

use super::ast::{Attribute, Id, Kind, Tree};
use super::{Parser, parse, without_front_matter};
use crate::strings;
use crate::tailwind::Sort;
use crate::tailwind::expression::{Rules, sorted_in_expression};
use crate::tailwind::matcher::{Host, Matcher};

/// The plugin's replacement for the value of `attribute`, and the value's range in `text`, or `None` if nothing
/// changes.
fn sorted_value(
  attribute: &Attribute<'_>,
  text: &str,
  parser: Parser,
  matcher: &Matcher,
  sort: &Sort,
) -> Option<(usize, usize, String)> {
  let span = attribute.value_span?;
  let (mut start, mut end) = (span.start as usize, span.end as usize);
  if let [b'"' | b'\'', _, ..] = text.as_bytes().get(start..end)? {
    (start, end) = (start + 1, end - 1);
  }
  let value = text.get(start..end)?;
  let name = std::str::from_utf8(attribute.name_span.of(text.as_bytes())).ok()?;
  let name = match name {
    name if parser == Parser::Html && name.eq_ignore_ascii_case("class") => "class",
    name => name,
  };
  let sorted = match () {
    _ if matcher.has_static(name) => sort.sorted(value).into_owned(),
    _ if matcher.has_dynamic(name)
      && strings::index_of_any(value.as_bytes(), b"`'\"").is_some() =>
    {
      sorted_in_expression(value, sort, Rules::Dynamic)?
    }
    _ => return None,
  };
  (sorted != value).then_some((start, end, sorted))
}

/// The attributes that `<!-- prettier-ignore-attribute -->` keeps as written, all of them if empty.
fn kept_attributes<'c>(comment: &'c [u8], ignore: &[u8]) -> Option<Vec<&'c [u8]>> {
  let rest = comment.strip_prefix(ignore)?.strip_prefix(b"-attribute")?;
  if !rest.is_empty() && strings::js_whitespace_len(rest) == 0 {
    return None;
  }
  Some(rest.split(u8::is_ascii_whitespace).filter(|it| !it.is_empty()).collect())
}

/// `text`, where every line break is `\n`, with its classes sorted, or `None` if nothing changes or it doesn't parse.
/// The nodes and attributes that `ignore` keeps as written keep their classes too.
pub(super) fn with_sorted_classes(
  text: &str,
  parser: Parser,
  sort: &Sort,
  ignore: &str,
) -> Option<String> {
  let host = match parser {
    Parser::Vue => Host::Vue,
    _ => Host::Html,
  };
  let matcher = Matcher::new(sort, host);
  let (content, matter) = without_front_matter(text);
  let mut tree = Tree::default();
  parse::parse(&content, matter, parser, &mut tree).ok()?;
  let mut changes = Vec::new();
  let mut nodes: Vec<(Id, Option<Vec<&[u8]>>)> = vec![(tree.root, None)];
  while let Some((id, kept)) = nodes.pop() {
    if tree[id].kind == Kind::Element {
      for attribute in tree.attrs(id) {
        let name = attribute.name_span.of(text.as_bytes());
        if kept.as_ref().is_some_and(|it| it.is_empty() || it.contains(&name)) {
          continue;
        }
        changes.extend(sorted_value(attribute, text, parser, &matcher, sort));
      }
    }
    let (mut is_ignored, mut keeps) = (false, None);
    for child in tree.children(id) {
      let node = &tree[child];
      match node.kind {
        Kind::Comment => {
          let comment = strings::trim_js_whitespace(&node.value);
          keeps = kept_attributes(comment, ignore.as_bytes());
          is_ignored = crate::directive::is(comment, ignore.as_bytes());
        }
        Kind::Text if strings::trim_js_whitespace(&node.value).is_empty() => {}
        _ if std::mem::take(&mut is_ignored) => keeps = None,
        _ => nodes.push((child, keeps.take())),
      }
    }
  }
  if changes.is_empty() {
    return None;
  }
  changes.sort_by_key(|it| it.0);
  let (mut sorted, mut from) = (String::with_capacity(text.len()), 0);
  for (start, end, classes) in changes {
    sorted.push_str(text.get(from..start)?);
    sorted.push_str(&classes);
    from = end;
  }
  sorted.push_str(text.get(from..)?);
  Some(sorted)
}
