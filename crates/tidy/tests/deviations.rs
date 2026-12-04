//! Every known deviation from Prettier 3.9.9 and prettier-plugin-astro 1.1.2, from taplo for TOML, from dprint-plugin-dockerfile for Dockerfiles and
//! from prettier-plugin-ini for INI, listed in `docs/deviations.md`. Each row holds an
//! input, what the reference prints and what tidy prints. A row fails if tidy prints something else, or if the
//! reference's output is now the same.

use serde_json::Value;
use tidy::embed::Verbatim;
#[cfg(feature = "js")]
use tidy::js;
use tidy::{Language, css, dockerfile, graphql, handlebars, html, ini, toml, xml};

/// Tailwind CSS class sorting with the style sheet `css`, whose imports are the bundled files of the `tailwindcss`
/// package. `None` without it, or without the feature.
#[cfg(feature = "tailwind")]
fn sort(css: Option<&str>) -> Option<tidy::tailwind::Sort> {
  use tidy::tailwind::{Loaded, Sort, Tailwind};
  let mut load = |id: &str, base: &str| match Tailwind::bundled(id) {
    Some(content) => Ok(Loaded { content: content.to_owned(), base: base.to_owned() }),
    None => Err(format!("Can't resolve '{id}'")),
  };
  let tailwind = match css? {
    "" => Tailwind::default(),
    css => Tailwind::from_css(css, "", &mut load).unwrap(),
  };
  Some(Sort::new(std::sync::Arc::new(tailwind)))
}

fn format(
  parser: &str,
  input: &str,
  option: Option<&str>,
  width: Option<usize>,
  tailwind: Option<&str>,
) -> String {
  #[cfg(not(feature = "svelte"))]
  let _ = width;
  #[cfg(not(feature = "tailwind"))]
  let _ = tailwind;
  let whitespace = match option {
    Some("ignore") => tidy::Whitespace::Ignore,
    Some("strict") => tidy::Whitespace::Strict,
    _ => tidy::Whitespace::Auto,
  };
  let result = match parser {
    "html" | "vue" if input.starts_with("+++") => {
      let options = tidy::Options::default();
      tidy::format(input, Language::Html, &options, None, &mut Verbatim)
        .map_err(|error| error.to_string())
    }
    "html" | "vue" => {
      let parser = if parser == "vue" { html::Parser::Vue } else { html::Parser::Html };
      let options = html::Options {
        parser,
        whitespace,
        format_embedded: false,
        #[cfg(feature = "tailwind")]
        tailwind: sort(tailwind),
        ..html::Options::default()
      };
      html::format(input, &options, &mut Verbatim).map_err(|error| error.to_string())
    }
    "markdown" => {
      let options = tidy::Options::default();
      tidy::format(input, Language::Markdown, &options, None, &mut Verbatim)
        .map_err(|error| error.to_string())
    }
    "toml" => toml::format(input, &toml::Options::default()).map_err(|error| error.to_string()),
    "dockerfile" => {
      dockerfile::format(input, &dockerfile::Options::default()).map_err(|error| error.to_string())
    }
    "graphql" => {
      graphql::format(input, &graphql::Options::default()).map_err(|error| error.to_string())
    }
    "ini" | "gitconfig" => {
      let dialect = if parser == "gitconfig" { ini::Dialect::Git } else { ini::Dialect::Ini };
      ini::format(input, &ini::Options { dialect, ..ini::Options::default() })
        .map_err(|error| error.to_string())
    }
    "handlebars" => {
      let dialect = handlebars::Dialect::Handlebars;
      let options = handlebars::Options {
        dialect,
        whitespace,
        #[cfg(feature = "tailwind")]
        tailwind: sort(tailwind),
        ..handlebars::Options::default()
      };
      handlebars::format(input, &options, &mut Verbatim).map_err(|error| error.to_string())
    }
    "css" | "scss" | "less" => {
      let dialect = match parser {
        "scss" => css::Dialect::Scss,
        "less" => css::Dialect::Less,
        _ => css::Dialect::Css,
      };
      let options = css::Options { dialect, ..css::Options::default() };
      css::format(input, &options, &mut Verbatim).map_err(|error| error.to_string())
    }
    "xml" => {
      let whitespace = match option {
        Some("ignore") => tidy::Whitespace::Ignore,
        Some("preserve") => tidy::Whitespace::Auto,
        _ => tidy::Whitespace::Strict,
      };
      let options = xml::Options { whitespace, ..xml::Options::default() };
      xml::format(input, &options, &mut Verbatim).map_err(|error| error.to_string())
    }
    #[cfg(feature = "svelte")]
    "svelte" => {
      let defaults = tidy::svelte::Options::default();
      let width = width.unwrap_or(defaults.width);
      let options = tidy::svelte::Options { whitespace, width, ..defaults };
      tidy::svelte::format(input, &options, &mut Verbatim).map_err(|error| error.to_string())
    }
    #[cfg(feature = "astro")]
    "astro" => {
      let options = tidy::astro::Options {
        #[cfg(feature = "tailwind")]
        tailwind: sort(tailwind),
        ..tidy::astro::Options::default()
      };
      tidy::astro::format(input, &options, &mut Verbatim).map_err(|error| error.to_string())
    }
    #[cfg(feature = "js")]
    "babel" | "typescript" => {
      let (dialect, path) =
        if parser == "babel" { (js::Dialect::Js, "a.js") } else { (js::Dialect::Ts, "a.ts") };
      js::format(input, path, &js::Options { dialect, ..js::Options::default() })
        .map_err(|error| error.to_string())
    }
    other => panic!("unknown parser {other}"),
  };
  result.unwrap_or_else(|error| format!("!error {error}"))
}

#[test]
fn every_deviation_holds() {
  let entries: Vec<Value> = serde_json::from_str(include_str!("deviations.json")).unwrap();
  let mut failures = Vec::new();
  for entry in &entries {
    let id = entry["id"].as_str().unwrap();
    for row in entry["rows"].as_array().unwrap() {
      let input = row["input"].as_str().unwrap();
      let whitespace = row.get("whitespace").and_then(Value::as_str);
      let width = row.get("width").and_then(Value::as_u64).map(|it| it as usize);
      let tailwind = row.get("tailwind").and_then(Value::as_str);
      for parser in row["parsers"].as_array().unwrap() {
        let parser = parser.as_str().unwrap();
        let skipped = (!cfg!(feature = "js") && matches!(parser, "babel" | "typescript"))
          || (!cfg!(feature = "astro") && parser == "astro")
          || (!cfg!(feature = "svelte") && parser == "svelte")
          || (!cfg!(feature = "tailwind") && tailwind.is_some());
        if skipped {
          continue;
        }
        let printed = format(parser, input, whitespace, width, tailwind);
        if printed != row["tidy"].as_str().unwrap() {
          failures.push(format!(
            "{id} [{parser}] {input:?}\n  expected {:?}\n  printed  {printed:?}",
            row["tidy"]
          ));
        } else if printed == row["prettier"].as_str().unwrap() {
          failures.push(format!("{id} [{parser}] {input:?}: the same as Prettier now"));
        }
      }
    }
  }
  assert!(failures.is_empty(), "{} rows:\n{}", failures.len(), failures.join("\n"));
}
