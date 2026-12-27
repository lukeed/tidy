//! JavaScript and TypeScript in a component: Prettier's `textToDoc` for the parsers of `language-js`. bun's
//! `html/js.rs`, as far as the Svelte printer uses it, on oxc's parser.
//!
//! The code is parsed separately, and the JavaScript formatter writes it into the same document as the component, so
//! its line breaks depend on where it is.

use super::js::ParsedCode;
use crate::js::base::*;
use crate::js::comments;
use crate::js::context::JsFormatContext;
use crate::js::ir::element::TextWidth;
use crate::js::template::{SourceType, file_at, parse};
use crate::js::{format_args, write};
use crate::strings;
use oxc_allocator::Allocator;

/// Returns the options for code embedded in HTML that's formatted with `options`.
pub(crate) fn options_in_html(options: &FormatOptions, in_html: InHtml) -> FormatOptions {
  FormatOptions {
    // In an attribute, double quotes would have to be written as entities.
    quote_style: if in_html.is_in_attribute || in_html.has_single_quotes {
      QuoteStyle::Single
    } else {
      options.quote_style
    },
    in_html: InHtml { quote_style: options.quote_style, ..in_html },
    filepath: None,
    is_in_markdown: false,
    is_mdx_jsx: false,
    sort_imports: None,
    jsdoc: None,
    ..options.clone()
  }
}

pub(crate) type Write<'w> = &'w mut dyn for<'b> FnMut(&'b File<'b>, &mut Formatter<'b>) -> bool;

/// Parses `code` as the file at each of `paths`, as a module and then as a script, until one has no errors, then calls
/// `write` with that file and a formatter that continues `f`'s document. Returns what `write` returns, or `false`, with
/// nothing written, if `code` doesn't parse.
pub(crate) fn with_file(
  f: &mut Formatter<'_>,
  allocator: &mut Allocator,
  code: &[u8],
  paths: &[&[u8]],
  in_html: InHtml,
  write: Write<'_>,
) -> bool {
  let Ok(code) = std::str::from_utf8(code) else {
    return false;
  };
  let options = embedded_options(f, in_html);
  for path in paths {
    for is_script in [false, true] {
      allocator.reset();
      let Some((file, _)) = parse(allocator, code, path, is_script, SourceType::Unknown, false)
      else {
        continue;
      };
      return write_file(f, &file, options, write);
    }
  }
  false
}

/// Same, for code that the parser of the component parsed as the file at `path`.
pub(crate) fn with_parsed(
  f: &mut Formatter<'_>,
  (code, allocator): (&ParsedCode<'_>, &Allocator),
  path: &[u8],
  in_html: InHtml,
  write: Write<'_>,
) -> bool {
  let options = embedded_options(f, in_html);
  write_file(f, &file_at(code.text, path, false, code.program, allocator), options, write)
}

fn embedded_options(f: &Formatter<'_>, in_html: InHtml) -> FormatOptions {
  let mut options = options_in_html(f.options(), in_html);
  // In Prettier the file name is still the component's, so `<T,>() => {}` keeps its comma because the name isn't
  // `.ts`.
  options.filepath.clone_from(&f.options().filepath);
  options
}

fn write_file<'b>(
  f: &mut Formatter<'_>,
  file: &'b File<'b>,
  options: FormatOptions,
  write: Write<'_>,
) -> bool {
  let comments = comments::for_file(file, &options);
  let context = JsFormatContext::new(file, options, comments);
  match file.comment_count() {
    0 => f.write_embedded(context, file.text(), |f| write(file, f)),
    // Prettier's `ensureAllCommentsPrinted`. It throws, so the code is left as written.
    _ => f.try_write_embedded(context, file.text(), |f| {
      write(file, f) && f.comments().unprinted().next().is_none()
    }),
  }
}

/// Words that can't be identifiers, or only in some places.
pub(super) fn is_reserved_word(name: &[u8]) -> bool {
  matches!(
    name,
    b"arguments"
      | b"async"
      | b"await"
      | b"break"
      | b"case"
      | b"catch"
      | b"class"
      | b"const"
      | b"continue"
      | b"debugger"
      | b"default"
      | b"delete"
      | b"do"
      | b"else"
      | b"enum"
      | b"eval"
      | b"export"
      | b"extends"
      | b"false"
      | b"finally"
      | b"for"
      | b"function"
      | b"if"
      | b"implements"
      | b"import"
      | b"in"
      | b"instanceof"
      | b"interface"
      | b"let"
      | b"new"
      | b"null"
      | b"package"
      | b"private"
      | b"protected"
      | b"public"
      | b"return"
      | b"static"
      | b"super"
      | b"switch"
      | b"this"
      | b"throw"
      | b"true"
      | b"try"
      | b"typeof"
      | b"var"
      | b"void"
      | b"while"
      | b"with"
      | b"yield"
  )
}

/// Most expressions in templates are `a`, `a.b.c` or `!a`. Those are written here without parsing, the way
/// `printMemberExpression` prints them. Returns true if `code` is one.
pub(crate) fn write_path(f: &mut Formatter<'_>, code: &[u8]) -> bool {
  let code = code.trim_ascii();
  let path = &code[code.iter().take_while(|byte| **byte == b'!').count()..];
  let is_name = |name: &[u8]| {
    matches!(name, [b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$', ..])
      && name.iter().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
  };
  let mut names = path.split(|byte| *byte == b'.');
  let Some(first) =
    names.next().filter(|first| is_name(first) && (!is_reserved_word(first) || *first == b"this"))
  else {
    return false;
  };
  if !names.clone().all(is_name) {
    return false;
  }
  let count = names.clone().count();
  // Through the end of the first name.
  let mut end = code.len() - path.len() + first.len();
  write!(f, text(&code[..end]));
  for name in names {
    let lookup = text(&code[end..end + 1 + name.len()]);
    end += 1 + name.len();
    write!(f, line_suffix_boundary());
    match count == 1 && first != b"this" {
      true => write!(f, lookup),
      false => write!(f, group(&indent(&format_args!(soft_line_break(), lookup)))),
    }
  }
  true
}

/// Writes what's a single string in Prettier, whatever it contains.
pub(crate) fn write_string(text: &[u8], f: &mut Formatter<'_>) {
  let width = strings::contains_char(text, b'\n').then(|| {
    TextWidth::multiline_string(strings::split(text, b"\n").map(|line| f.string_width(line)).sum())
  });
  f.write_text(text, width);
}
