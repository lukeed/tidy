//! Tailwind CSS class sorting in markup and style sheets. `fixtures/tailwind` has each case with the output of Prettier
//! 3.9.9 and prettier-plugin-tailwindcss 0.8.1, from `tests/oracle/tailwind-markup`.

#![cfg(all(feature = "tailwind", feature = "svelte", feature = "astro"))]

use std::sync::Arc;
use tidy::embed::Verbatim;
use tidy::tailwind::{Sort, Tailwind};
use tidy::{Language, Options, css};

fn options() -> Options {
  let sort = Some(Sort::new(Arc::new(Tailwind::default())));
  let mut options = Options::default();
  options.html.tailwind = sort.clone();
  options.vue.tailwind = sort.clone();
  options.vue.css.tailwind = sort.clone();
  options.handlebars.tailwind = sort.clone();
  options.css.tailwind = sort.clone();
  options.svelte.tailwind = sort.clone();
  options.svelte.css.tailwind = sort.clone();
  options.astro.tailwind = sort;
  options
}

fn language(name: &str) -> Language {
  match name.rsplit('.').next().unwrap_or_default() {
    "html" => Language::Html,
    "vue" => Language::Vue,
    "hbs" => Language::Handlebars,
    "svelte" => Language::Svelte,
    "scss" => Language::Css(css::Dialect::Scss),
    "less" => Language::Css(css::Dialect::Less),
    _ => Language::Css(css::Dialect::Css),
  }
}

#[test]
fn sorts_as_the_plugin_does() {
  let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tailwind");
  let options = options();
  let mut failures = Vec::new();
  for entry in std::fs::read_dir(&dir).unwrap() {
    let path = entry.unwrap().path();
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    if name.ends_with(".out") {
      continue;
    }
    let input = std::fs::read_to_string(&path).unwrap();
    let expected = std::fs::read_to_string(dir.join(format!("{name}.out"))).unwrap();
    let printed =
      tidy::format(&input, language(&name), &options, Some(&name), &mut Verbatim).unwrap();
    if printed != expected {
      failures.push(format!("{name}\n  expected {expected:?}\n  printed  {printed:?}"));
    }
  }
  assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn keeps_the_space_that_separates_a_string_from_the_next_argument() {
  let text = "<div class={{concat \"p-4 m-2 \" extra}}></div>\n<div class={{concat \"p-4 m-2 \"}}></div>\n<div class={{concat extra \" p-4 m-2\"}}></div>\n<div class=\"a{{if b 'p-4 flex'}}\"></div>\n";
  let printed = tidy::format(text, Language::Handlebars, &options(), None, &mut Verbatim).unwrap();
  assert_eq!(
    printed,
    "<div class={{concat \"m-2 p-4 \" extra}}></div>\n<div class={{concat \"m-2 p-4\"}}></div>\n<div class={{concat extra \" m-2 p-4\"}}></div>\n<div class=\"a{{if b 'p-4 flex'}}\"></div>"
  );
}

#[test]
fn sorts_class_attributes_in_astro() {
  let text = "<div class=\"p-4 m-2 flex\" className=\"p-4 m-2\">a</div>\n<!-- prettier-ignore -->\n<div class=\"p-4 m-2\">b</div>\n{x && <span class=\"p-4 m-2\">c</span>}\n";
  let printed = tidy::format(text, Language::Astro, &options(), None, &mut Verbatim).unwrap();
  assert_eq!(
    printed,
    "<div class=\"m-2 flex p-4\" className=\"m-2 p-4\">\n  a\n</div>\n<!-- prettier-ignore -->\n<div class=\"p-4 m-2\">b</div>\n{x && <span class=\"m-2 p-4\">c</span>}\n"
  );
}

#[test]
fn sorts_class_expressions_in_astro() {
  let text = "---\nconst x = 1;\n---\n<div class:list={[\"p-4 m-2\", { \"flex p-1\": x }]}>a</div>\n<div className={x ? \"p-4 m-2\" : `p-2 m-1 ${x}`}>b</div>\n<!-- prettier-ignore -->\n<div class:list={[\"p-4 m-2\"]}>c</div>\n<span class:list={[\"m-2 p-4\"]}>d</span>\n";
  let printed = tidy::format(text, Language::Astro, &options(), None, &mut Verbatim).unwrap();
  assert_eq!(
    printed,
    "---\nconst x = 1;\n---\n\n<div class:list={[\"m-2 p-4\", { \"flex p-1\": x }]}>a</div>\n<div className={x ? \"m-2 p-4\" : `m-1 p-2 ${x}`}>b</div>\n<!-- prettier-ignore -->\n<div class:list={[\"p-4 m-2\"]}>c</div>\n<span class:list={[\"m-2 p-4\"]}>d</span>\n"
  );
}

#[test]
fn sorts_more_attributes_by_name_and_pattern() {
  let mut sort = Sort::new(Arc::new(Tailwind::default()));
  sort.attributes = tidy::tailwind::Names::new(&["data-x".into(), "/.*Class$/".into()]);
  let mut options = Options::default();
  options.html.tailwind = Some(sort);
  let text = "<div data-x=\"p-4 m-2\" wrapperClass=\"p-4 m-2\" data-y=\"p-4 m-2\"></div>\n";
  let printed = tidy::format(text, Language::Html, &options, None, &mut Verbatim).unwrap();
  assert_eq!(
    printed,
    "<div data-x=\"m-2 p-4\" wrapperClass=\"m-2 p-4\" data-y=\"p-4 m-2\"></div>\n"
  );
}

#[test]
fn keeps_white_space_and_duplicates_if_asked() {
  let mut sort = Sort::new(Arc::new(Tailwind::default()));
  (sort.preserve_whitespace, sort.preserve_duplicates) = (true, true);
  let mut options = Options::default();
  options.html.tailwind = Some(sort);
  let text = "<div class=\" p-4  m-2 p-4 \" data-x=\"a\"></div>\n";
  let printed = tidy::format(text, Language::Html, &options, None, &mut Verbatim).unwrap();
  assert_eq!(printed, "<div class=\"m-2 p-4 p-4\" data-x=\"a\"></div>\n");
  let text = "<div class=\" p-4  m-2 p-4 {x}\"></div>\n";
  let mut options = Options::default();
  options.svelte.tailwind = (options.html.tailwind.take()).or(Some({
    let mut sort = Sort::new(Arc::new(Tailwind::default()));
    (sort.preserve_whitespace, sort.preserve_duplicates) = (true, true);
    sort
  }));
  let printed = tidy::format(text, Language::Svelte, &options, None, &mut Verbatim).unwrap();
  assert_eq!(printed, "<div class=\" m-2 p-4 p-4 {x}\"></div>\n");
}
