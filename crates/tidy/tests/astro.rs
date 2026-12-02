//! Astro components, against Prettier 3.9.9 with prettier-plugin-astro 1.1.2 on the same input and options.
#![cfg(feature = "astro")]

use tidy::astro::{Compress, Options, format};
use tidy::embed::{Kind, Request, Verbatim};
use tidy::{Language, Options as All};

fn astro(text: &str, options: Options) -> String {
  format(text, &options, &mut Verbatim).unwrap()
}

#[test]
fn formats_front_matter_and_template() {
  assert_eq!(
    astro(
      "---\nconst   a = {b:1}\n---\n<div   class=\"x\"><p>{a.b}</p></div>\n",
      Options::default()
    ),
    "---\nconst a = { b: 1 };\n---\n\n<div class=\"x\">\n  <p>{a.b}</p>\n</div>\n"
  );
}

#[test]
fn keeps_comments_and_lowercases_the_doctype() {
  assert_eq!(
    astro(
      "<!DOCTYPE html>\n<!--  note  -->\n<html><body><p>hi</p></body></html>\n",
      Options::default()
    ),
    "<!doctype html>\n<!--  note  -->\n<html>\n  <body>\n    <p>hi</p>\n  </body>\n</html>\n"
  );
}

#[test]
fn embeds_scripts_and_styles() {
  assert_eq!(
    astro(
      "<div>\n<script>\nconst x={a:1}\n</script>\n<style>\n.a{color:red}\n</style>\n</div>\n",
      Options::default()
    ),
    "<div>\n  <script>\n    const x = { a: 1 };\n  </script>\n  <style>\n    .a {\n      color: red;\n    }\n  </style>\n</div>\n"
  );
}

#[test]
fn keeps_raw_text() {
  assert_eq!(
    astro("<pre>\n  a   b\n</pre>\n<textarea>  x  </textarea>\n", Options::default()),
    "<pre>\n  a   b\n</pre>\n<textarea>  x  </textarea>\n"
  );
}

#[test]
fn follows_prettier_ignore() {
  assert_eq!(
    astro(
      "<!-- prettier-ignore -->\n<div   a = \"1\" >  x </div>\n<div   a=\"1\">  x </div>\n",
      Options::default()
    ),
    "<!-- prettier-ignore -->\n<div   a = \"1\" >  x </div>\n<div a=\"1\">x</div>\n"
  );
}

#[test]
fn writes_shorthand() {
  assert_eq!(
    astro("<A name={name} {other} />\n", Options { shorthand: Some(true), ..Options::default() }),
    "<A {name} {other} />\n"
  );
}

#[test]
fn writes_shorthand_out() {
  assert_eq!(
    astro("<A name={name} {other} />\n", Options { shorthand: Some(false), ..Options::default() }),
    "<A name={name} other={other} />\n"
  );
}

#[test]
fn quotes_unquoted_values() {
  assert_eq!(
    astro("<a href=/x class=a>y</a>\n", Options::default()),
    "<a href=\"/x\" class=\"a\">\n  y\n</a>\n"
  );
}

#[test]
fn splits_sibling_runs_in_expressions() {
  assert_eq!(
    astro("{cond && <a/><b/>}\n{items.map((i) => <li>{i}</li>)}\n", Options::default()),
    "{cond && (\n  <>\n    <a />\n    <b />\n  </>\n)}\n{items.map((i) => (\n  <li>{i}</li>\n))}\n"
  );
}

#[test]
fn lends_brackets_without_whitespace() {
  assert_eq!(
    astro(
      "<button><i class=\"icon\"></i>Save</button>\n<p><span>a</span><span>b</span></p>\n",
      Options { compress: Compress::None, ..Options::default() }
    ),
    "<button><i class=\"icon\"></i>Save</button>\n<p><span>a</span><span>b</span></p>\n"
  );
}

#[test]
fn formats_srcset_and_style_in_html_mode() {
  assert_eq!(
    astro(
      "<img srcset=\"a.png 1x,b.png 2x\" />\n<div style=\"color:red;background:blue\">x</div>\n",
      Options { compress: Compress::Html, ..Options::default() }
    ),
    "<img srcset=\"a.png 1x, b.png 2x\" />\n<div style=\"color: red; background: blue\">x</div>\n"
  );
}

#[test]
fn keeps_skipped_front_matter() {
  assert_eq!(
    astro(
      "---\nconst   a=1\n---\n<p>{a}</p>\n",
      Options { front_matter: false, ..Options::default() }
    ),
    "---\nconst   a=1\n---\n\n<p>{a}</p>\n"
  );
}

#[test]
fn prints_an_empty_template_after_front_matter() {
  assert_eq!(
    astro("---\nconst a = 1;\n---\n\n", Options::default()),
    "---\nconst a = 1;\n---\n\n\n"
  );
}

#[test]
fn closes_empty_components() {
  assert_eq!(
    astro("<Comp>\n</Comp>\n<slot></slot>\n<br>\n", Options::default()),
    "<Comp />\n<slot />\n<br />\n"
  );
}

#[test]
fn leaves_top_level_blocks_at_the_margin_without_indent_blocks() {
  let text = "<script>\nlet a={b:1}\n</script>\n<style>\n.a{color:red}\n</style>\n<div><script>let c=2</script></div>\n";
  let options = Options { indent_blocks: false, ..Options::default() };
  let expected = "<script>\nlet a = { b: 1 };\n</script>\n<style>\n.a {\n  color: red;\n}\n</style>\n<div>\n  <script>\n    let c = 2;\n  </script>\n</div>\n";
  assert_eq!(astro(text, options), expected);
}

#[test]
fn rejects_a_template_that_doesnt_parse() {
  let error = format("<div><p></div>\n", &Options::default(), &mut Verbatim).unwrap_err();
  assert!(error.to_string().contains("closing tag"), "{error}");
}

#[test]
fn prints_nothing_for_whitespace() {
  assert_eq!(astro(" \n\n", Options::default()), "");
}

#[test]
fn knows_the_files_and_the_fence() {
  assert_eq!(Language::file("src/pages/index.astro"), Some(Language::Astro));
  assert_eq!(Language::hint("astro"), Some(Language::Astro));
}

#[test]
fn formats_code_blocks_in_markdown() {
  let text = "```astro\n---\nconst   a=1\n---\n<p   class=\"x\">{a}</p>\n```\n";
  let formatted = tidy::format(text, Language::Markdown, &All::default(), None, &mut Verbatim);
  assert_eq!(
    formatted.unwrap(),
    "```astro\n---\nconst a = 1;\n---\n\n<p class=\"x\">{a}</p>\n```\n"
  );
}

#[test]
fn asks_the_hook_for_typescript_as_babel_parses_it() {
  let mut seen = Vec::new();
  let mut hook = |request: Request<'_>| {
    seen.push((request.lang.to_owned(), request.kind, request.host, request.indent));
    None
  };
  let text = "---\nconst a = 1\n---\n<div>\n<script>\nlet b = 2\n</script>\n</div>\n";
  format(text, &Options::default(), &mut hook).unwrap();
  assert_eq!(
    seen,
    [
      ("ts".into(), Kind::FrontMatter, Some("astro"), 0),
      ("ts".into(), Kind::Block, Some("astro"), 2)
    ]
  );
}

#[cfg(feature = "config")]
#[test]
fn takes_its_options_from_a_config() {
  let config =
    r#"{ "width": 20, "astro": { "compress": "none", "shorthand": true, "indentBlocks": false } }"#;
  let mut options = All::default();
  tidy::config::Config::json(config).unwrap().apply(&mut options);
  let astro = &options.astro;
  let read = (astro.width, astro.compress, astro.shorthand, astro.indent_blocks);
  assert_eq!(read, (20, Compress::None, Some(true), false));
  let error = tidy::config::Config::json(r#"{ "astro": { "compress": "yes" } }"#).unwrap_err();
  assert_eq!(error, "`astro.compress` must be \"jsx\", \"html\" or \"none\"");
}
