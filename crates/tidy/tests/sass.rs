//! Sass's indented syntax. Prettier has no Sass, so each output is checked for what Dart Sass makes of it by
//! `tests/oracle/sass.ts`, and here for its form.

use tidy::css::{Dialect, Options, SassDialect, format};
use tidy::embed::Verbatim;
use tidy::{Error, Language, Options as All};

fn sass(text: &str) -> String {
  with(text, Options { dialect: Dialect::Sass, ..Options::default() })
}

fn with(text: &str, options: Options) -> String {
  format(text, &options, &mut Verbatim).unwrap()
}

#[cfg(feature = "config")]
fn configured(text: &str, config: &str) -> String {
  let mut options = All::default();
  tidy::config::Config::json(config).unwrap().apply(&mut options);
  tidy::format(text, Language::Css(Dialect::Sass), &options, None, &mut Verbatim).unwrap()
}

#[test]
fn formats_rules_and_declarations() {
  assert_eq!(
    sass(".a\n    color:   red\n    .b\n        top:0\n"),
    ".a\n  color: red\n  .b\n    top: 0\n"
  );
}

#[test]
fn formats_values_as_scss_does() {
  assert_eq!(
    sass(
      "$font: 'Roboto Mono', monospace\n.a\n  color: #FFF\n  margin: 0 $base/2\n  padding: $base 2*$base\n"
    ),
    "$font: \"Roboto Mono\", monospace\n.a\n  color: #fff\n  margin: 0 $base/2\n  padding: $base 2 * $base\n"
  );
}

#[test]
fn keeps_the_shorthands() {
  assert_eq!(
    sass("= m($a)\n  x: $a\n.a\n  +m(1)\n  @include m(2)\n"),
    "=m($a)\n  x: $a\n.a\n  +m(1)\n  @include m(2)\n"
  );
}

#[test]
fn tells_a_sibling_selector_from_an_include() {
  assert_eq!(sass(".a\n  + .b\n    x: y\n  +c\n"), ".a\n  + .b\n    x: y\n  +c\n");
}

#[test]
fn prints_else_on_its_own_line() {
  assert_eq!(
    sass("@if $a\n  x: y\n@else if $b\n  x: z\n@else\n  x: w\n"),
    "@if $a\n  x: y\n@else if $b\n  x: z\n@else\n  x: w\n"
  );
}

#[test]
fn puts_each_selector_on_its_own_line() {
  assert_eq!(sass(".a, .b > .c\n  x: y\n"), ".a,\n.b > .c\n  x: y\n");
}

#[test]
fn keeps_comments_over_several_lines() {
  assert_eq!(
    sass("// a\n    b\n.a\n  /* c\n     d */\n  x: y // e\n"),
    "// a\n    b\n.a\n  /* c\n     d */\n  x: y // e\n"
  );
}

#[test]
fn keeps_blank_lines_between_statements() {
  assert_eq!(
    sass(".a\n  x: y\n\n\n  z: w\n\n.b\n  x: y\n"),
    ".a\n  x: y\n\n  z: w\n\n.b\n  x: y\n"
  );
}

#[test]
fn breaks_a_map_inside_its_brackets_when_modern() {
  assert_eq!(sass("$m: (a: 1, b: 2) !default\n"), "$m: (\n  a: 1,\n  b: 2,\n) !default\n");
}

#[test]
fn keeps_a_map_on_one_line_when_legacy() {
  let options = Options { dialect: Dialect::Sass, sass: SassDialect::Legacy, ..Options::default() };
  assert_eq!(with("$m: (a: 1, b: 2) !default\n", options), "$m: (a: 1, b: 2) !default\n");
}

#[test]
fn keeps_a_long_list_on_one_line() {
  let shadow = "box-shadow: 0 1px 3px 0 rgba($black, 0.2), 0 1px 1px 0 rgba($black, 0.14), 0 2px 1px -1px rgba($black, 0.12)";
  assert_eq!(sass(&format!(".a\n  {shadow}\n")), format!(".a\n  {shadow}\n"));
}

#[test]
fn keeps_what_the_ignore_directive_names() {
  assert_eq!(
    sass("// prettier-ignore\n.a\n    x:   y\n.b\n    x:   y\n"),
    "// prettier-ignore\n.a\n    x:   y\n.b\n  x: y\n"
  );
}

#[test]
fn indents_with_tabs() {
  let options = Options { dialect: Dialect::Sass, tabs: true, ..Options::default() };
  assert_eq!(with(".a\n  x: y\n  // c\n    d\n", options), ".a\n\tx: y\n\t// c\n\t\t\td\n");
}

#[test]
fn keeps_front_matter() {
  assert_eq!(sass("---\n---\n.a\n  x: y\n"), "---\n---\n\n.a\n  x: y\n");
}

#[test]
fn reports_errors_where_they_are_in_the_sass() {
  let error = format(
    "a\n  b: c\n d: e\n",
    &Options { dialect: Dialect::Sass, ..Options::default() },
    &mut Verbatim,
  );
  assert!(matches!(error, Err(Error::Syntax { at: 10, .. })), "{error:?}");
  let error =
    format("  a\n", &Options { dialect: Dialect::Sass, ..Options::default() }, &mut Verbatim);
  assert!(matches!(error, Err(Error::Syntax { at: 2, .. })), "{error:?}");
}

#[cfg(feature = "config")]
#[test]
fn takes_the_css_section_and_its_own() {
  let text = ".a\n  b: \"c\"\n";
  assert_eq!(configured(text, r#"{"css":{"quote":"single"}}"#), ".a\n  b: 'c'\n");
  assert_eq!(configured(text, r#"{"sass":{"quote":"single"}}"#), ".a\n  b: 'c'\n");
  assert_eq!(
    configured(text, r#"{"css":{"quote":"single"},"sass":{"quote":"double"}}"#),
    ".a\n  b: \"c\"\n"
  );
  assert_eq!(configured(".a\n  b: c\n", r#"{"sass":{"tabs":true}}"#), ".a\n\tb: c\n");
  assert_eq!(configured("$m: (a: 1)\n", r#"{"sass":{"dialect":"legacy"}}"#), "$m: (a: 1)\n");
  assert!(tidy::config::Config::json(r#"{"sass":{"dialect":"old"}}"#).is_err());
}

#[test]
fn knows_the_files_and_the_fence() {
  assert_eq!(Language::file("theme.sass"), Some(Language::Css(Dialect::Sass)));
  assert_eq!(Language::hint("sass"), Some(Language::Css(Dialect::Sass)));
}

#[test]
fn formats_sass_in_vue_html_and_markdown() {
  let options = All::default();
  let vue =
    "<template><p>a</p></template>\n\n<style lang=\"sass\">\n.a\n    color:   red\n</style>\n";
  assert_eq!(
    tidy::format(vue, Language::Vue, &options, None, &mut Verbatim).unwrap(),
    "<template><p>a</p></template>\n\n<style lang=\"sass\">\n.a\n  color: red\n</style>\n"
  );
  let html = "<div>\n<style lang=\"sass\">\n.a\n    color: red\n</style>\n</div>\n";
  assert_eq!(
    tidy::format(html, Language::Html, &options, None, &mut Verbatim).unwrap(),
    "<div>\n  <style lang=\"sass\">\n    .a\n      color: red\n  </style>\n</div>\n"
  );
  let markdown = "```sass\n.a\n    color: red\n```\n";
  assert_eq!(
    tidy::format(markdown, Language::Markdown, &options, None, &mut Verbatim).unwrap(),
    "```sass\n.a\n  color: red\n```\n"
  );
}

#[cfg(feature = "astro")]
#[test]
fn formats_sass_in_astro() {
  let astro =
    "<h1>a</h1>\n<style lang=\"sass\">\n  $c: #FFF\n  h1\n      color: $c\n      +m\n</style>\n";
  assert_eq!(
    tidy::format(astro, Language::Astro, &All::default(), None, &mut Verbatim).unwrap(),
    "<h1>a</h1>\n<style lang=\"sass\">\n$c: #fff\nh1\n  color: $c\n  +m\n</style>\n"
  );
  let nested = "<div>\n<style lang=sass>\n  .a\n    b: c\n\n  .d\n    e: f\n</style>\n</div>\n";
  assert_eq!(
    tidy::format(nested, Language::Astro, &All::default(), None, &mut Verbatim).unwrap(),
    "<div>\n  <style lang=\"sass\">\n.a\n  b: c\n\n.d\n  e: f\n  </style>\n</div>\n"
  );
}

#[test]
fn starts_vue_sass_at_the_margin_with_indent_blocks() {
  let options = All {
    vue: tidy::html::Options { vue_indent_script_and_style: true, ..All::default().vue },
    ..All::default()
  };
  let vue = "<template><p>a</p></template>\n<style lang=\"sass\">\n  .a\n    b: c\n</style>\n<style>\n.d{e:f}\n</style>\n";
  assert_eq!(
    tidy::format(vue, Language::Vue, &options, None, &mut Verbatim).unwrap(),
    "<template><p>a</p></template>\n<style lang=\"sass\">\n.a\n  b: c\n</style>\n<style>\n  .d {\n    e: f;\n  }\n</style>\n"
  );
}

#[test]
fn gives_the_hook_sass() {
  let mut seen = Vec::new();
  let mut hook = |request: tidy::embed::Request<'_>| {
    seen.push(request.lang.to_owned());
    None
  };
  let vue = "<template><p>a</p></template>\n\n<style lang=\"sass\">\n.a\n  b: c\n</style>\n";
  tidy::format(vue, Language::Vue, &All::default(), None, &mut hook).unwrap();
  assert_eq!(seen, ["sass"]);
}

#[test]
fn keeps_a_statement_with_a_comment_inside_as_written() {
  let text = "@for $i from //\n  1 through 10\n  a:   b\n";
  assert_eq!(sass(text), "@for $i from //\n  1 through 10\n  a: b\n");
}
