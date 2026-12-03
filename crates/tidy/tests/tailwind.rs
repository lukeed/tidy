//! Tailwind CSS class sorting. `oracle` checks the cases that `tests/oracle/tailwind.ts` writes, with the orders that
//! prettier-plugin-tailwindcss 0.8.1 gives them.

#![cfg(all(feature = "tailwind", feature = "config"))]

use std::path::Path;
use std::sync::Arc;
use tidy::tailwind::{Sort, Tailwind};

fn sort(css: Option<&str>) -> Sort {
  let tailwind = match css {
    Some(css) => Tailwind::from_css(css, "", &mut tidy::tailwind::load).unwrap(),
    None => Tailwind::default(),
  };
  Sort::new(Arc::new(tailwind))
}

#[test]
fn sorts_by_the_order_of_the_rules() {
  let sort = sort(None);
  assert_eq!(sort.sorted("p-4 m-2 flex"), "m-2 flex p-4");
  assert_eq!(
    sort.sorted("hover:text-red-500 text-blue-500 md:p-2 p-1"),
    "p-1 text-blue-500 hover:text-red-500 md:p-2"
  );
  assert_eq!(sort.sorted("  card  p-4 btn "), "card btn p-4");
  assert_eq!(sort.sorted("p-4 ... m-2"), "m-2 p-4 ...");
  assert_eq!(sort.sorted("p-4 p-4 card card"), "card card p-4");
}

#[test]
fn reads_the_theme_of_a_style_sheet() {
  let sort = sort(Some(
    "@import \"tailwindcss\";\n@theme { --color-brand: red; }\n@utility tab-4 { tab-size: 4; }",
  ));
  assert_eq!(sort.sorted("bg-brand p-1 tab-4 nope"), "nope bg-brand p-1 tab-4");
}

#[test]
#[ignore = "reads the cases that tests/oracle/tailwind.ts writes"]
fn oracle() {
  let path = std::env::var("TIDY_TAILWIND_CASES").expect("TIDY_TAILWIND_CASES");
  let cases: serde_json::Value =
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
  let show = cases["show"].as_u64().unwrap_or(10) as usize;
  let mut failed = 0;
  for group in cases["groups"].as_array().unwrap() {
    let tailwind = match group["stylesheet"].as_str() {
      Some(file) => Tailwind::from_file(Path::new(file)).unwrap(),
      None => Tailwind::default(),
    };
    let sort = Sort::new(Arc::new(tailwind));
    let mut different = Vec::new();
    let mut reordered = 0;
    let all = group["cases"].as_array().unwrap();
    for case in all {
      let (input, expected) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
      reordered += usize::from(input != expected);
      let printed = sort.sorted(input);
      if printed != expected {
        different.push((input, expected, printed.into_owned()));
      }
    }
    println!(
      "{}: {} of {} lists the same, {reordered} of them changed by the plugin",
      group["name"].as_str().unwrap(),
      all.len() - different.len(),
      all.len()
    );
    for (input, expected, printed) in different.iter().take(show) {
      println!("  input:    {input}\n  plugin:   {expected}\n  tidy:     {printed}\n");
    }
    failed += different.len();
  }
  assert_eq!(failed, 0, "{failed} lists sort otherwise");
}
