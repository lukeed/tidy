//! The schema and the config parser must know the same keys.

#![cfg(feature = "config")]

#[cfg(all(feature = "js", feature = "astro"))]
use std::collections::BTreeSet;

use tidy::config::Config;
use tidy::schema::{schema, section, sections, shared};

/// Every `"key" =>` whose nearest enclosing `match` is on a config key.
///
/// The parser also matches on values, such as `"lf"`, in blocks nested inside
/// those arms; tracking which kind of block an arm sits in keeps those out.
#[cfg(all(feature = "js", feature = "astro"))]
fn parsed_keys() -> BTreeSet<String> {
  let source = include_str!("../src/config.rs");
  let mut keys = BTreeSet::new();
  let mut depth = 0i32;
  let mut blocks: Vec<(i32, bool)> = Vec::new();

  for line in source.lines() {
    let trimmed = line.trim();

    if let Some(rest) = trimmed.strip_prefix('"')
      && let Some((key, after)) = rest.split_once('"')
      && after.trim_start().starts_with("=>")
      && blocks.last().is_some_and(|&(_, on_key)| on_key)
    {
      keys.insert(key.to_owned());
    }

    let opened = depth;
    depth += trimmed.matches('{').count() as i32;
    depth -= trimmed.matches('}').count() as i32;

    if let Some(at) = trimmed.find("match ") {
      let subject = trimmed[at + "match ".len()..].trim_start();
      blocks.push((opened, subject.starts_with("key")));
    }
    while blocks.last().is_some_and(|&(start, _)| depth <= start) {
      blocks.pop();
    }
  }
  keys
}

/// Every key the schema describes, at the top level or in a section, read from the schema itself.
#[cfg(all(feature = "js", feature = "astro"))]
fn schema_keys() -> BTreeSet<String> {
  let document: serde_json::Value = serde_json::from_str(&schema()).expect("the schema is JSON");
  let root = document["properties"].as_object().expect("the schema has properties");
  let mut keys: BTreeSet<String> = root.keys().cloned().collect();
  for value in root.values() {
    nested_keys(value, &mut keys);
  }
  keys
}

/// The names of the properties of `value`, at any depth: an option's own settings are in an `anyOf`.
#[cfg(all(feature = "js", feature = "astro"))]
fn nested_keys(value: &serde_json::Value, keys: &mut BTreeSet<String>) {
  match value {
    serde_json::Value::Object(map) => {
      if let Some(properties) = map.get("properties").and_then(|it| it.as_object()) {
        keys.extend(properties.keys().cloned());
      }
      map.values().for_each(|it| nested_keys(it, keys));
    }
    serde_json::Value::Array(items) => items.iter().for_each(|it| nested_keys(it, keys)),
    _ => {}
  }
}

/// `key` set to `value` in the section `name`, with the `sortImports` that the option needs.
fn section_json(name: &str, option: &tidy::schema::Opt, value: &str) -> String {
  let sorter =
    option.needs.first().map(|it| format!(", \"sortImports\": {it:?}")).unwrap_or_default();
  format!("{{ {name:?}: {{ {:?}: {value}{sorter} }} }}", option.name)
}

/// The values of a choice are part of the contract too, so a renamed variant fails here.
#[test]
fn the_parser_accepts_every_key_the_schema_describes() {
  for option in shared() {
    let json = format!("{{ {:?}: {} }}", option.name, option.default);
    Config::json(&json).unwrap_or_else(|error| panic!("shared `{}`: {error}", option.name));
  }
  for name in sections() {
    for option in shared().into_iter().chain(section(name)) {
      let json = section_json(name, &option, &option.default.to_string());
      Config::json(&json).unwrap_or_else(|error| panic!("{name}.{}: {error}", option.name));
    }
  }
}

/// The parser's source has the keys of every feature, so this checks a build with all of them.
#[cfg(all(feature = "js", feature = "astro"))]
#[test]
fn the_schema_describes_every_key_the_parser_accepts() {
  let missing: Vec<String> = parsed_keys().difference(&schema_keys()).cloned().collect();
  assert!(missing.is_empty(), "keys the parser accepts but the schema omits: {missing:?}");
}

#[test]
fn every_choice_is_one_the_parser_takes() {
  for name in sections() {
    for option in shared().into_iter().chain(section(name)) {
      let tidy::schema::Kind::Choice(values) = option.kind else { continue };
      for value in values {
        let json = section_json(name, &option, &format!("{value:?}"));
        Config::json(&json)
          .unwrap_or_else(|error| panic!("{name}.{} = {value:?}: {error}", option.name));
      }
    }
  }
}

#[test]
fn the_schema_is_json() {
  let text = schema();
  let value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
  assert_eq!(value["title"], "tidy");
  assert_eq!(value["additionalProperties"], false);
  assert_eq!(value["properties"]["width"]["default"], 80);
  if cfg!(feature = "js") {
    assert_eq!(value["properties"]["js"]["properties"]["semi"]["default"], true);
  }
  // A section takes the shared options as well as its own.
  assert_eq!(value["properties"]["markdown"]["properties"]["width"]["default"], 80);
}
