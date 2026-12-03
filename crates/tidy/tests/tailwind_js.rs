//! Tailwind CSS class sorting in JavaScript and TypeScript, with what Prettier 3.9.9 and prettier-plugin-tailwindcss
//! 0.8.1 print for each case (`tests/oracle/tailwind-prettier.ts`).

#![cfg(all(feature = "tailwind", feature = "js"))]

use std::sync::{Arc, LazyLock};
use tidy::js::{self, Options};
use tidy::tailwind::{Names, Sort, Tailwind};

static TAILWIND: LazyLock<Arc<Tailwind>> = LazyLock::new(|| Arc::new(Tailwind::default()));

#[derive(Default)]
struct Settings<'s> {
  functions: &'s [&'s str],
  attributes: &'s [&'s str],
  preserve_whitespace: bool,
  preserve_duplicates: bool,
}

fn format(text: &str, path: &str, settings: Settings) -> String {
  let names =
    |list: &[&str]| Names::new(&list.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>());
  let sort = Sort {
    tailwind: TAILWIND.clone(),
    attributes: names(settings.attributes),
    functions: names(settings.functions),
    preserve_whitespace: settings.preserve_whitespace,
    preserve_duplicates: settings.preserve_duplicates,
  };
  let options = Options { tailwind: Some(sort), ..Options::default() };
  js::format(text, path, &options).unwrap()
}

#[test]
fn sorts_class_names() {
  let plain = Settings::default();
  assert_eq!(
    format("<div className=\"p-4 m-2 flex\" />;\n", "a.jsx", plain),
    "<div className=\"m-2 flex p-4\" />;\n"
  );
  assert_eq!(
    format("<div className={\"  p-4   m-2 flex \"} />;\n", "a.jsx", Settings::default()),
    "<div className={\"m-2 flex p-4\"} />;\n"
  );
  assert_eq!(
    format("<div className=\"p-4\n  m-2 flex\" title=\"a b\" />;\n", "a.jsx", Settings::default()),
    "<div className=\"m-2 flex p-4\" title=\"a b\" />;\n"
  );
}

#[test]
fn sorts_templates_and_concatenations() {
  assert_eq!(
    format(
      "<div className={`p-4 m-2 ${a ? \"pt-1 mt-1\" : \"b\"} flex hover:p-1`} />;\n",
      "a.jsx",
      Settings::default()
    ),
    "<div className={`m-2 p-4 ${a ? \"mt-1 pt-1\" : \"b\"} flex hover:p-1`} />;\n"
  );
  assert_eq!(
    format(
      "<div className={\"p-4 \" + (a ? \"m-2 flex\" : \"\") + \" pt-1 mt-0\"} />;\n",
      "a.tsx",
      Settings::default()
    ),
    "<div className={\"p-4 \" + (a ? \"m-2 flex\" : \"\") + \" mt-0 pt-1\"} />;\n"
  );
}

#[test]
fn sorts_the_arguments_of_functions() {
  let cn = || Settings { functions: &["cn"], ..Settings::default() };
  assert_eq!(
    format("const a = cn(\"p-4 m-2\", b && \"flex block\", { \"pt-1 mt-1\": c });\n", "a.ts", cn()),
    "const a = cn(\"m-2 p-4\", b && \"block flex\", { \"mt-1 pt-1\": c });\n"
  );
  assert_eq!(
    format(
      "const a = tw`p-4 m-2 ${b} flex block`;\n",
      "a.js",
      Settings { functions: &["tw"], ..Settings::default() }
    ),
    "const a = tw`m-2 p-4 ${b} block flex`;\n"
  );
  assert_eq!(
    format(
      "const a = clsx(\"p-4 m-2\", foo(\"flex block\"));\n",
      "a.js",
      Settings { functions: &["clsx"], ..Settings::default() }
    ),
    "const a = clsx(\"m-2 p-4\", foo(\"block flex\"));\n"
  );
  assert_eq!(
    format(
      "const x = cva(\"p-4 m-2\", { variants: { a: { b: \"flex block\" } } });\n",
      "a.ts",
      Settings { functions: &["cva"], ..Settings::default() }
    ),
    "const x = cva(\"m-2 p-4\", { variants: { a: { b: \"block flex\" } } });\n"
  );
  assert_eq!(
    format("<div className={cn(\"p-4 m-2\", `flex ${x} block`)} />;\n", "a.tsx", cn()),
    "<div className={cn(\"m-2 p-4\", `flex ${x} block`)} />;\n"
  );
  assert_eq!(
    format("const a = obj?.cn(\"p-4 m-2\");\nconst b = cn.x(\"p-4 m-2\");\n", "a.js", cn()),
    "const a = obj?.cn(\"p-4 m-2\");\nconst b = cn.x(\"m-2 p-4\");\n"
  );
}

#[test]
fn keeps_what_the_options_preserve() {
  assert_eq!(
    format(
      "const a = \"p-4 m-2\";\n<div className=\"p-4 p-4 m-2\" />;\n",
      "a.jsx",
      Settings { preserve_duplicates: true, ..Settings::default() }
    ),
    "const a = \"p-4 m-2\";\n<div className=\"m-2 p-4 p-4\" />;\n"
  );
  assert_eq!(
    format(
      "<div className=\"  p-4\n  m-2   flex  \" />;\n",
      "a.jsx",
      Settings { preserve_whitespace: true, ..Settings::default() }
    ),
    "<div\n  className=\"  m-2\n  flex   p-4  \"\n/>;\n"
  );
  assert_eq!(
    format(
      "<div myClass=\"p-4 m-2\" className=\"z-1 p-1\" />;\n",
      "a.jsx",
      Settings { attributes: &["myClass"], ..Settings::default() }
    ),
    "<div myClass=\"m-2 p-4\" className=\"z-1 p-1\" />;\n"
  );
}
