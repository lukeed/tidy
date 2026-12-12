#![cfg(feature = "mdx")]

use tidy::{Language, Options, Shared};

fn format(source: &str, options: &Options) -> String {
  tidy::format(source, Language::Mdx, options, Some("story.mdx"), &mut |_: tidy::embed::Request<
    '_,
  >| None)
  .unwrap_or_else(|error| panic!("{error}\n{source}"))
}

fn stable(source: &str, options: &Options) -> String {
  let output = format(source, options);
  for pass in 2..=3 {
    assert_eq!(format(&output, options), output, "not idempotent at pass {pass}:\n{source}");
  }
  output
}

#[test]
fn composes_jsx_layout_without_changing_template_contents() {
  let literal = include_str!("mdx/literal.mdx").replace("\r\n", "\n");
  for (indent, tabs) in [(2, false), (4, false), (2, true), (4, true)] {
    let mut options = Options::default();
    options.share(&Shared {
      width: Some(120),
      indent: Some(indent),
      tabs: Some(tabs),
      ..Shared::default()
    });
    let output = stable(&literal, &options);
    assert_eq!(output.split('`').nth(1), literal.split('`').nth(1));
    stable(include_str!("mdx/nested.mdx"), &options);
  }
}

#[test]
fn recognizes_mdx_without_changing_markdown() {
  assert_eq!(Language::file("docs\\Story.MDX"), Some(Language::Mdx));
  assert_eq!(Language::hint("mdx"), Some(Language::Mdx));
  assert_eq!(Language::file("README.md"), Some(Language::Markdown));
  assert_eq!(Language::hint("md"), Some(Language::Markdown));
}

#[test]
fn formats_storybook_esm_and_jsx_with_shared_options() {
  let source = include_str!("mdx/story.mdx");
  let mut options = Options::default();
  options.share(&Shared { width: Some(120), indent: Some(4), ..Shared::default() });
  let output = stable(source, &options);
  assert!(output.contains(
    "export const styles = { card: { border: \"1px solid #d1d1d1\", margin: \"24px 0\" } };"
  ));
  assert!(output.contains("    if (item.count === 0) {"));
  assert!(
    output.contains("<Canvas of={Stories.Primary} story={{ inline: false, height: \"720px\" }} />")
  );
  assert!(output.contains("[links](?path=/story/a--b)"));
  assert!(output.contains("<Cell item={s} />"));
}

#[test]
fn formats_nested_markdown_and_inline_expressions() {
  for source in [
    "{}\n",
    "{/**/}\n",
    "<Card>\n\n# Title\n\n* one\n* two\n\n</Card>\n",
    "Before <Badge count={1+2}>**bold** and `code`</Badge> after {1+2}.\n",
    "<div> hello <b>world</b> ! </div>\n",
    "<div><span>a</span> <span>b</span></div>\n",
    "<><Thing a={1+2}/><Thing /></>\n",
    "> <Card>\n>\n> # Title\n>\n> * one\n>\n> </Card>\n",
    "- <Card>\n\n  # Title\n\n  * one\n\n  </Card>\n",
  ] {
    let output = stable(source, &Options::default());
    assert!(output.contains("1 + 2") || !source.contains("1+2"), "{output}");
  }
}

#[test]
fn javascript_parser_handles_real_expression_boundaries() {
  for source in [
    "{/}/.test(value) ? `a${value}` : \"b\"}\n",
    "Value {`a${{ x: '}' }.x}b`}.\n",
    "{/* a } comment */}\n",
    "{// a } comment\nvalue}\n",
    "<Thing {...{x: /}/, y: `v${value}`}} title=\"a &amp; b &quot; c\" />\n",
    "export const pick=(...names)=>names.map(name=>({name})).filter(({name})=>typeof name==='string');\n\n# Heading\n",
    "export function View() {\n\nreturn <><span>{/}/.source}</span></>;\n\n}\n\n# Heading\n",
  ] {
    stable(source, &Options::default());
  }
}

#[test]
fn does_not_parse_code_fences_or_inline_code_as_mdx() {
  let source = "# Title\n\n```text\nimport this is not JS\n<unclosed>{ invalid\n```\n\n`{ invalid <tag>`\n\n```js\nconst a={x:1};\n```\n";
  let output = stable(source, &Options::default());
  assert!(output.contains("import this is not JS\n<unclosed>{ invalid"));
  assert!(output.contains("const a = { x: 1 };"));
}

#[test]
fn keeps_empty_template_lines_empty() {
  let source = "<style>{`\na {}\n\nb {}\n`}</style>\n";
  for (indent, tabs) in [(2, false), (4, false), (4, true)] {
    let mut options = Options::default();
    options.share(&Shared { indent: Some(indent), ..Shared::default() });
    options.js.tabs = tabs;
    let output = stable(source, &options);
    assert!(output.lines().all(|line| line == line.trim_end()), "{output:?}");
  }
}

#[test]
fn supports_front_matter_bom_fences_and_disabled_embeds() {
  let source =
    "\u{feff}---\ntitle: Story\n---\n\n<Meta title='Story'/>\n\n```js\nconst a={x:1};\n```\n";
  let mut options = Options::default();
  options.markdown.format_embedded = false;
  let output = stable(source, &options);
  assert!(output.starts_with("\u{feff}---\n"));
  assert!(output.contains("<Meta title=\"Story\" />"));
  assert!(output.contains("const a={x:1};"));
  let output = tidy::format(
    "```mdx\n<Thing x={1+2}/>\n```\n",
    Language::Markdown,
    &Options::default(),
    None,
    &mut tidy::embed::Verbatim,
  )
  .unwrap();
  assert_eq!(output, "```mdx\n<Thing x={1 + 2} />\n```\n");
}

#[test]
fn respects_javascript_style_and_markdown_wrap() {
  let mut options = Options::default();
  options.share(&Shared { width: Some(35), indent: Some(4), ..Shared::default() });
  options.js.semi = false;
  options.js.single_quote = true;
  options.markdown.wrap = tidy::Wrap::Always;
  let output = stable(
    "export const message=\"hello\";\n\nA paragraph before <Badge count={1+2}/> and after the badge with more words.\n\n<Thing a='first' b='second' c='third' />\n",
    &options,
  );
  assert!(output.contains("export const message = 'hello'\n"));
  assert!(output.contains("    a=\"first\""));
}

#[cfg(feature = "config")]
#[test]
fn bindings_dispatch_mdx_and_apply_shared_options() {
  let (language, _) = tidy::host::language(None, Some("docs\\story.mdx")).unwrap();
  assert_eq!(language, Language::Mdx);
  assert_eq!(tidy::host::language(Some("mdx"), None).unwrap().0, Language::Mdx);
  let config = serde_json::json!({ "width": 35, "indent": 4, "js": { "semi": false } });
  let options = tidy::host::options(config.as_object().unwrap().clone(), None).unwrap();
  assert_eq!(options.js.tab_width, 4);
  assert_eq!(options.markdown.width, 35);
  assert!(stable("export const a=1;\n", &options).contains("export const a = 1\n"));
}

#[test]
fn rejects_malformed_input_without_a_partial_result() {
  for source in [
    "# Title\n\n<div>\n",
    "<A></B>\n",
    "{a +}\n",
    "{a; b}\n",
    "<A value={}/>\n",
    "<A {notASpread}/>\n",
    "import { from 'x';\n",
    "export const x = () => {\n",
    "export const x = 1;\nconst y = 2;\n",
  ] {
    assert!(
      tidy::format(
        source,
        Language::Mdx,
        &Options::default(),
        None,
        &mut |_: tidy::embed::Request<'_>| None
      )
      .is_err(),
      "{source}"
    );
  }
}

#[test]
fn locates_errors_after_a_byte_order_mark() {
  for (source, at) in [("\u{FEFF}{", 3), ("\u{FEFF}Text\n\n{a +}\n", 9)] {
    let error = tidy::format(
      source,
      Language::Mdx,
      &Options::default(),
      None,
      &mut |_: tidy::embed::Request<'_>| None,
    )
    .unwrap_err();
    let tidy::Error::Syntax { at: found, .. } = error else { panic!("{error}") };
    assert!(source.is_char_boundary(found) && found >= at, "{source:?}: {found}");
  }
}
