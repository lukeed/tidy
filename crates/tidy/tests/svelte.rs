//! Svelte components, each with what Prettier 3.9.9 and prettier-plugin-svelte 4.2.0 print for it: bun's
//! `test/cli/format/svelte/cases.json`, printed again with 4.2.0. Where the plugin's output is another component, `output` is what bun prints
//! instead. A case without `output` is one that the plugin rejects. `svelte_rows.json` has the rows of bun's
//! `svelte.test.ts`: texts that all print as `output`, mostly where the plugin prints something else, and so does
//! `output` itself unless the row is `once`.

#![cfg(feature = "svelte")]

use serde_json::Value;
use tidy::embed::Verbatim;
use tidy::svelte::{Options, Part, format};
use tidy::{Eol, Whitespace};

fn sort_order(value: &str) -> Option<[Part; 4]> {
  let part = |name: &str| match name {
    "options" => Part::Options,
    "scripts" => Part::Scripts,
    "markup" => Part::Markup,
    _ => Part::Styles,
  };
  let parts: Vec<Part> = value.split('-').map(part).collect();
  <[Part; 4]>::try_from(parts).ok()
}

fn options_of(options: &Value) -> Options {
  let flag = |name: &str| options.get(name).and_then(Value::as_bool);
  let text = |name: &str| options.get(name).and_then(Value::as_str);
  let number = |name: &str| options.get(name).and_then(Value::as_u64).map(|it| it as usize);
  let defaults = Options::default();
  let js = tidy::js::Options {
    semi: flag("semi").unwrap_or(true),
    jsdoc: false,
    ..tidy::js::Options::default()
  };
  Options {
    width: number("printWidth").unwrap_or(defaults.width),
    tab_width: number("tabWidth").unwrap_or(defaults.tab_width),
    tabs: flag("useTabs").unwrap_or_default(),
    eol: match text("endOfLine") {
      Some("crlf") => Eol::Crlf,
      Some("cr") => Eol::Cr,
      _ => Eol::Lf,
    },
    single_quote: flag("singleQuote").unwrap_or_default(),
    whitespace: match text("htmlWhitespaceSensitivity") {
      Some("strict") => Whitespace::Strict,
      Some("ignore") => Whitespace::Ignore,
      _ => Whitespace::Auto,
    },
    bracket_same_line: flag("bracketSameLine").unwrap_or_default(),
    single_attribute_per_line: flag("singleAttributePerLine").unwrap_or_default(),
    sort_order: text("svelteSortOrder").map_or(defaults.sort_order, sort_order),
    allow_shorthand: flag("svelteAllowShorthand").unwrap_or(true),
    indent_blocks: flag("svelteIndentScriptAndStyle").unwrap_or(true),
    js,
    ..defaults
  }
}

/// `text` without white space.
fn unspaced(text: &str) -> String {
  text.split_whitespace().collect()
}

#[test]
fn prints_what_the_plugin_prints() {
  let cases: Vec<Value> = serde_json::from_str(include_str!("svelte.json")).unwrap();
  let mut failures = Vec::new();
  for case in &cases {
    let name = case["name"].as_str().unwrap();
    let input = case["input"].as_str().unwrap();
    let options = options_of(&case.get("options").cloned().unwrap_or_default());
    let printed = format(input, &options, &mut Verbatim);
    let Some(expected) = case.get("output").and_then(Value::as_str) else {
      if let Ok(printed) = printed {
        failures.push(format!("{name}: the plugin rejects it, tidy prints\n{printed}"));
      }
      continue;
    };
    let printed = printed.unwrap_or_else(|error| format!("!error {error:?}"));
    // The plugin prints some components so that the next run changes their white space, or with text past the width.
    // tidy prints what it prints for the plugin's output right away.
    let expected = match case.get("respaced").is_some() {
      true => {
        let again = format(expected, &options, &mut Verbatim).unwrap_or_default();
        if unspaced(&again) != unspaced(expected) {
          failures.push(format!("{name}: the output of the plugin formats to\n{again}"));
        }
        again
      }
      false => expected.to_owned(),
    };
    if printed != expected {
      failures.push(format!("{name}\n  expected {expected:?}\n  printed  {printed:?}"));
    }
  }
  assert!(failures.is_empty(), "{} cases:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn formats_its_output_the_same() {
  let cases: Vec<Value> = serde_json::from_str(include_str!("svelte.json")).unwrap();
  let mut failures = Vec::new();
  for case in &cases {
    let name = case["name"].as_str().unwrap();
    let options = options_of(&case.get("options").cloned().unwrap_or_default());
    let Ok(once) = format(case["input"].as_str().unwrap(), &options, &mut Verbatim) else {
      continue;
    };
    let twice = format(&once, &options, &mut Verbatim).unwrap_or_else(|error| format!("{error:?}"));
    if twice != once {
      failures.push(format!("{name}\n  once  {once:?}\n  twice {twice:?}"));
    }
  }
  assert!(failures.is_empty(), "{} cases:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn prints_what_bun_prints() {
  let rows: Vec<Value> = serde_json::from_str(include_str!("svelte_rows.json")).unwrap();
  let mut failures = Vec::new();
  for row in &rows {
    let name = row["name"].as_str().unwrap();
    let expected = row["output"].as_str().unwrap();
    let inputs = row["inputs"].as_array().unwrap().iter().filter_map(Value::as_str);
    // The output of a `once` row reads otherwise: a JavaScript script that sorting puts first makes the markup so.
    let again = row.get("once").is_none().then_some(expected);
    for input in inputs.chain(again) {
      let printed = format(input, &Options::default(), &mut Verbatim)
        .unwrap_or_else(|error| format!("!error {error:?}"));
      if printed != expected {
        failures
          .push(format!("{name}: {input:?}\n  expected {expected:?}\n  printed  {printed:?}"));
      }
    }
  }
  assert!(failures.is_empty(), "{} rows:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn knows_svelte_files() {
  assert_eq!(tidy::Language::file("src/App.svelte"), Some(tidy::Language::Svelte));
  assert_eq!(tidy::Language::hint("svelte"), Some(tidy::Language::Svelte));
}

#[test]
fn hands_scripts_and_style_sheets_to_the_hook() {
  let mut asked = Vec::new();
  let mut embed = |request: tidy::embed::Request<'_>| {
    asked.push((request.lang.to_owned(), request.host, request.indent));
    Some(format!("/* {} */", request.lang))
  };
  let text = "<script lang=\"ts\">let a</script>\n<p>{a}</p>\n<style>p{color:red}</style>\n";
  let printed = format(text, &Options::default(), &mut embed).unwrap();
  assert_eq!(
    printed,
    "<script lang=\"ts\">\n  /* ts */\n</script>\n\n<p>{a}</p>\n\n<style>\n  /* css */\n</style>\n"
  );
  assert_eq!(asked[..2], [("ts".into(), Some("svelte"), 1), ("css".into(), Some("svelte"), 1)]);
}

#[test]
fn keeps_a_script_that_does_not_parse() {
  let text = "<script>let = ;</script>\n";
  assert_eq!(
    format(text, &Options::default(), &mut Verbatim).unwrap(),
    "<script>\nlet = ;\n</script>\n"
  );
}

#[test]
fn reports_errors_where_they_are() {
  let error = format("<p>\r\n{#if a}\r\n{/each}\r\n", &Options::default(), &mut Verbatim);
  let Err(tidy::Error::Syntax { at, .. }) = error else { panic!("{error:?}") };
  assert_eq!(at, 16);
}

#[test]
fn takes_another_ignore_directive() {
  let options = Options { ignore: "tidy-ignore".into(), ..Options::default() };
  let text =
    "<!-- tidy-ignore -->\n<p   a=\"b\">c</p>\n<!-- prettier-ignore -->\n<p   a=\"b\">c</p>\n";
  assert_eq!(
    format(text, &options, &mut Verbatim).unwrap(),
    "<!-- tidy-ignore -->\n<p   a=\"b\">c</p>\n<!-- prettier-ignore -->\n<p a=\"b\">c</p>\n"
  );
}

#[test]
fn formats_svelte_code_blocks_in_markdown() {
  let block = |text: &str| format!("# a\n\n```svelte\n{text}```\n");
  let options = tidy::Options::default();
  let markdown = |text: &str| {
    tidy::format(&block(text), tidy::Language::Markdown, &options, None, &mut Verbatim).unwrap()
  };
  let formatted = "<script>\n  let a;\n</script>\n\n<p>a</p>\n";
  assert_eq!(markdown("<p   >a</p>\n<script>let  a</script>\n"), block(formatted));
  assert_eq!(markdown("<p   >{a +}</p>\n"), block("<p   >{a +}</p>\n"));
}

#[test]
fn removes_line_breaks_in_a_head_unless_a_comment_would_move() {
  let svelte = |text: &str| format(text, &Options::default(), &mut Verbatim).unwrap();
  assert_eq!(svelte("{#each f(//c\n d) as k}{k}{/each}\n"), "{#each f(//c\n  d) as k}{k}{/each}\n");
  assert_eq!(svelte("{#if a && // c\n b}x{/if}\n"), "{#if a && // c\n  b}x{/if}\n");
}

#[test]
fn formats_sass_at_the_margin() {
  let svelte = |text: &str| format(text, &Options::default(), &mut Verbatim).unwrap();
  let top = "<style lang=\"sass\">\n  $n: 4px\n  .a\n      margin: 0 $n*2\n</style>\n";
  assert_eq!(svelte(top), "<style lang=\"sass\">\n$n: 4px\n.a\n  margin: 0 $n * 2\n</style>\n");
  let nested = "<div><style lang=\"sass\">\n.a\n  b:   c\n</style></div>\n";
  assert_eq!(svelte(nested), "<div>\n  <style lang=\"sass\">\n.a\n  b: c\n  </style>\n</div>\n");
  let invalid = "<style lang=\"sass\">\n  .a\n b: c\n</style>\n";
  assert_eq!(svelte(invalid), invalid);
}

#[test]
fn wraps_text_after_an_inline_element_at_the_width() {
  let svelte = |text: &str| format(text, &Options::default(), &mut Verbatim).unwrap();
  let wrapped = "<p>\n  <b>Tab</b>\n  in combination with the following keyboard shortcuts, everything should be\n  reachable using only your keyboard.\n</p>\n";
  assert_eq!(svelte(wrapped), wrapped);
  let spaced = "<p>\n  <b>Tab</b> in combination with the following keyboard shortcuts, everything should be reachable using only your keyboard.\n</p>\n";
  assert_eq!(
    svelte(spaced),
    "<p>\n  <b>Tab</b> in combination with the following keyboard shortcuts, everything\n  should be reachable using only your keyboard.\n</p>\n"
  );
  let blank = "<p>\n  <b>Tab</b>\n\n  in combination with the following keyboard shortcuts, everything should be\n  reachable.\n</p>\n";
  assert_eq!(svelte(blank), blank);
}

#[test]
fn prints_a_whitespace_child_as_no_child() {
  let svelte = |text: &str, width: usize| {
    format(text, &Options { width, ..Options::default() }, &mut Verbatim).unwrap()
  };
  let long = "<Typography.Text variant=\"m-500\" color=\"--fgcolor-neutral-primary-and-more\">\n</Typography.Text>\n";
  let hugged = "<Typography.Text variant=\"m-500\" color=\"--fgcolor-neutral-primary-and-more\"\n></Typography.Text>\n";
  assert_eq!(svelte(long, 80), hugged);
  assert_eq!(svelte(hugged, 80), hugged);
  let named = "<Comp.Sub>\n</Comp.Sub>{#each items as { a: { b }, ...c }}\n{:else}\n{/each}\n";
  assert_eq!(
    svelte(named, 40),
    "<Comp.Sub\n></Comp.Sub>{#each items as { a: { b }, ...c }}\n\n{:else}\n\n{/each}\n"
  );
  assert_eq!(svelte("<b>\n</b>\n", 80), "<b> </b>\n");
}

#[test]
fn keeps_a_region_end_with_the_script_before_it() {
  let svelte = |text: &str| format(text, &Options::default(), &mut Verbatim).unwrap();
  let sorted = "<!-- #region x -->\n<script module>\n  let m;\n</script>\n<!-- #endregion -->\n\n<!-- about the script -->\n<script>\n  let a;\n</script>\n\n<p>a</p>\n";
  assert_eq!(svelte(sorted), sorted);
}

#[test]
fn keeps_a_comment_in_brackets_of_an_expression() {
  let svelte = |text: &str| format(text, &Options::default(), &mut Verbatim).unwrap();
  for stable in [
    "{a(\n  c, // or else\n)}\n",
    "{a(\n  c,\n  /* or else */\n)}\n",
    "{[\n  a,\n  b, // c\n]}\n",
    "{#if test(\n  b, // c\n)}\n  <p>y</p>\n{/if}\n",
  ] {
    assert_eq!(svelte(stable), stable);
  }
}

#[test]
fn lays_out_svg_as_html_does() {
  let cases = [
    (
      "<div><svg viewBox=\"0 0 24 24\"><circle r=\"6\" /><path d=\"m1 1\" /><text x=\"0\">a<tspan>b</tspan> {name}</text><foreignObject><span>hi</span><b>x</b></foreignObject></svg></div>\n",
      "<div>\n  <svg viewBox=\"0 0 24 24\">\n    <circle r=\"6\" />\n    <path d=\"m1 1\" />\n    <text x=\"0\">a<tspan>b</tspan> {name}</text>\n    <foreignObject><span>hi</span><b>x</b></foreignObject>\n  </svg>\n</div>\n",
    ),
    (
      "<svg><title>Icon  name</title><path d=\"m1 1\"></path></svg>\n",
      "<svg>\n  <title>Icon name</title>\n  <path d=\"m1 1\"></path>\n</svg>\n",
    ),
    ("<svg><path d=\"m1 1\">\n</path></svg>\n", "<svg><path d=\"m1 1\"></path></svg>\n"),
    (
      "<svg><svelte:element this={t}/><Foo/></svg>\n",
      "<svg>\n  <svelte:element this={t} />\n  <Foo />\n</svg>\n",
    ),
  ];
  let svelte = |text: &str| format(text, &Options::default(), &mut Verbatim).unwrap();
  for (input, expected) in cases {
    assert_eq!(svelte(input), expected, "{input}");
    assert_eq!(svelte(expected), expected, "{expected}");
  }
}
