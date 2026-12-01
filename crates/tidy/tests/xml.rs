//! Edge cases of XML, each with what `@prettier/plugin-xml` prints for it, recorded by `tests/oracle/xml-cases.ts`.

use serde_json::Value;
use tidy::Whitespace;
use tidy::embed::Verbatim;
use tidy::xml::{Options, Quotes, format};

fn options_of(options: &Value) -> Options {
  let flag = |name: &str| options.get(name).and_then(Value::as_bool);
  let text = |name: &str| options.get(name).and_then(Value::as_str);
  let defaults = Options::default();
  Options {
    width: options
      .get("printWidth")
      .and_then(Value::as_u64)
      .map_or(defaults.width, |width| width as usize),
    tabs: flag("useTabs").unwrap_or_default(),
    whitespace: match text("xmlWhitespaceSensitivity") {
      Some("ignore") => Whitespace::Ignore,
      Some("preserve") => Whitespace::Auto,
      _ => Whitespace::Strict,
    },
    self_closing_space: flag("xmlSelfClosingSpace").unwrap_or(true),
    sort_attributes: flag("xmlSortAttributesByKey").unwrap_or_default(),
    quotes: match text("xmlQuoteAttributes") {
      Some("single") => Quotes::Single,
      Some("double") => Quotes::Double,
      _ => Quotes::Preserve,
    },
    bracket_same_line: flag("bracketSameLine").unwrap_or_default(),
    single_attribute_per_line: flag("singleAttributePerLine").unwrap_or_default(),
    format_embedded: text("embeddedLanguageFormatting") != Some("off"),
    ..defaults
  }
}

#[test]
fn prints_what_the_plugin_prints() {
  let cases: Vec<Value> = serde_json::from_str(include_str!("xml.json")).unwrap();
  let mut failures = Vec::new();
  for case in &cases {
    let input = case["input"].as_str().unwrap();
    let options = case.get("options").cloned().unwrap_or_default();
    let printed =
      format(input, &options_of(&options), &mut Verbatim).unwrap_or_else(|_| "!error".into());
    let expected = case["output"].as_str().unwrap();
    if printed != expected {
      failures
        .push(format!("{input:?} {options}\n  expected {expected:?}\n  printed  {printed:?}"));
    }
  }
  assert!(failures.is_empty(), "{} cases:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn knows_xml_paths() {
  for path in
    ["a.xml", "icons/b.svg", "Info.plist", "app.csproj", "x/pom.xml", "Web.config", "a.xml.dist"]
  {
    assert_eq!(tidy::Language::file(path), Some(tidy::Language::Xml), "{path}");
  }
  for path in ["main.rs", "a.html", "a.mjml", "xml", ".xml", "pom.xml.bak"] {
    assert_ne!(tidy::Language::file(path), Some(tidy::Language::Xml), "{path}");
  }
}

#[test]
fn takes_another_ignore_directive() {
  let options = Options { ignore: "tidy-ignore".into(), ..Options::default() };
  let text = "<a>\n  <!-- tidy-ignore-start -->\n  <b   c=\"d\"   />\n  <!-- tidy-ignore-end -->\n  <!-- prettier-ignore-start -->\n  <e   f=\"g\"/>\n  <!-- prettier-ignore-end -->\n</a>\n";
  assert_eq!(
    format(text, &options, &mut Verbatim).unwrap(),
    "<a>\n  <!-- tidy-ignore-start -->\n  <b   c=\"d\"   />\n  <!-- tidy-ignore-end -->\n  <!-- prettier-ignore-start -->\n  <e f=\"g\" />\n  <!-- prettier-ignore-end -->\n</a>\n"
  );
}

#[test]
fn keeps_the_node_after_an_ignore_comment() {
  let strict = Options::default();
  let ignore = Options { whitespace: Whitespace::Ignore, ..Options::default() };
  let tidy = Options { ignore: "tidy-ignore".into(), ..Options::default() };
  let cases = [
    (
      &strict,
      "<!-- prettier-ignore -->\n<svg><g><rect/><rect/></g></svg>\n",
      "<!-- prettier-ignore -->\n<svg><g><rect/><rect/></g></svg>\n",
    ),
    (
      &strict,
      "<a>\n  <!-- prettier-ignore -->\n  <b   c=\"d\"/>\n  <e   f=\"g\"/>\n</a>\n",
      "<a>\n  <!-- prettier-ignore -->\n  <b   c=\"d\"/>\n  <e f=\"g\" />\n</a>\n",
    ),
    (
      &ignore,
      "<a><!-- prettier-ignore --><b>\n    <c/>   </b><e   f=\"g\"/><!-- prettier-ignore -->x   y</a>\n",
      "<a>\n  <!-- prettier-ignore -->\n  <b>\n    <c/>   </b>\n  <e f=\"g\" />\n  <!-- prettier-ignore -->\n  x   y\n</a>\n",
    ),
    (
      &strict,
      "<a><!-- prettier-ignore format --><b/><!-- prettier-ignore lint --><b/></a>\n",
      "<a><!-- prettier-ignore format --><b/><!-- prettier-ignore lint --><b /></a>\n",
    ),
    (
      &strict,
      "<a><!-- prettier-ignore-start --><b/></a>\n",
      "<a><!-- prettier-ignore-start --><b /></a>\n",
    ),
    (
      &tidy,
      "<a><!-- tidy-ignore --><b/><!-- prettier-ignore --><b/></a>\n",
      "<a><!-- tidy-ignore --><b/><!-- prettier-ignore --><b /></a>\n",
    ),
  ];
  for (options, input, expected) in cases {
    assert_eq!(format(input, options, &mut Verbatim).unwrap(), expected, "{input}");
  }
}

#[test]
fn keeps_the_internal_subset_of_a_doctype() {
  let cases = [
    (
      "<?xml version=\"1.0\"?>\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\" [\n\t<!ENTITY ns_flows \"http://ns.adobe.com/Flows/1.0/\">\n]>\n<svg xmlns:x=\"&ns_flows;\"><rect/></svg>\n",
      "<?xml version=\"1.0\" ?>\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\"\n  \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\" [\n\t<!ENTITY ns_flows \"http://ns.adobe.com/Flows/1.0/\">\n]>\n<svg xmlns:x=\"&ns_flows;\"><rect /></svg>\n",
    ),
    (
      "<!DOCTYPE a [<!ENTITY b \"x]>y\"><!-- ] > --><?pi ]?>%c;]><a>&b;</a>\n",
      "<!DOCTYPE a [<!ENTITY b \"x]>y\"><!-- ] > --><?pi ]?>%c;]>\n<a>&b;</a>\n",
    ),
    ("<!DOCTYPE a SYSTEM \"a.dtd\"  [ ]  ><a/>\n", "<!DOCTYPE a SYSTEM \"a.dtd\" [ ]>\n<a />\n"),
  ];
  for (input, expected) in cases {
    assert_eq!(format(input, &Options::default(), &mut Verbatim).unwrap(), expected, "{input}");
  }
  for input in ["<!DOCTYPE a [<!ENTITY b \"x\">\n<a/>\n", "<!DOCTYPE a [ x ]><a/>\n", "<a [b]/>\n"]
  {
    assert!(format(input, &Options::default(), &mut Verbatim).is_err(), "{input}");
  }
}
