#![cfg(feature = "js")]

use tidy::embed::Verbatim;
use tidy::js::{self, ArrowParens, Dialect, Options, TrailingComma};
use tidy::json::QuoteProps;
use tidy::{Eol, Language};

fn format(text: &str, path: &str, options: &Options) -> String {
  js::format(text, path, options).unwrap()
}

#[test]
fn formats_javascript() {
  let text = "const a = {b:1, \"c-d\": 2}\nlet f = x => x*2\nfoo(function() { return 1 })\n";
  let expected =
    "const a = { b: 1, \"c-d\": 2 };\nlet f = (x) => x * 2;\nfoo(function () {\n  return 1;\n});\n";
  assert_eq!(format(text, "a.js", &Options::default()), expected);
}

#[test]
fn keeps_array_holes_and_object_methods() {
  for (source, expected) in [
    ("let [,a,,b=1,...xs]=rows", "let [, a, , b = 1, ...xs] = rows;\n"),
    ("[a,,b,,]=rows", "[a, , b, ,] = rows;\n"),
    (
      "const o={get x(){return y},set x(v){y=v},[k](v){return v}}",
      "const o = {\n  get x() {\n    return y;\n  },\n  set x(v) {\n    y = v;\n  },\n  [k](v) {\n    return v;\n  },\n};\n",
    ),
  ] {
    let once = format(source, "a.js", &Options::default());
    assert_eq!(once, expected);
    assert_eq!(format(&once, "a.js", &Options::default()), once);
  }
}

#[test]
fn breaks_arguments_with_a_trailing_comma() {
  let text = "const veryLongVariableName = someFunction(argumentNumberOne, argumentNumberTwo, argumentNumberThree)\n";
  let expected = "const veryLongVariableName = someFunction(\n  argumentNumberOne,\n  argumentNumberTwo,\n  argumentNumberThree,\n);\n";
  assert_eq!(format(text, "a.js", &Options::default()), expected);
}

#[test]
fn follows_the_options() {
  let options = Options {
    semi: false,
    single_quote: true,
    arrow_parens: ArrowParens::Avoid,
    trailing_comma: TrailingComma::None,
    quote_props: QuoteProps::Consistent,
    ..Options::default()
  };
  let text = "const a = {b:1, \"c-d\": 2}\nlet f = x => x*2\nfoo(function() { return 1 })\n";
  let expected =
    "const a = { 'b': 1, 'c-d': 2 }\nlet f = x => x * 2\nfoo(function () {\n  return 1\n})\n";
  assert_eq!(format(text, "a.js", &options), expected);
}

#[test]
fn formats_jsx() {
  let options = Options { jsx_single_quote: true, ..Options::default() };
  let text = "const el = <div className=\"a\" id={x}>hi</div>\n";
  let expected = "const el = (\n  <div className='a' id={x}>\n    hi\n  </div>\n);\n";
  assert_eq!(format(text, "a.jsx", &options), expected);
}

#[test]
fn formats_typescript_by_dialect() {
  let text = "interface A { b: string; c?: number }\ntype U = \"a\" | \"b\"\nfunction f<T>(x: T): T { return x as T }\nconst g = <T,>(x: T) => x\n";
  let expected = "interface A {\n  b: string;\n  c?: number;\n}\ntype U = \"a\" | \"b\";\nfunction f<T>(x: T): T {\n  return x as T;\n}\nconst g = <T,>(x: T) => x;\n";
  let options = Options { dialect: Dialect::Ts, ..Options::default() };
  assert_eq!(format(text, "", &options), expected);
  assert_eq!(format(text, "a.tsx", &options), expected);
  assert!(js::format(text, "a.ts", &Options::default()).is_err());
}

#[test]
fn keeps_the_bom_and_prints_nothing_for_white_space() {
  let options = Options::default();
  assert_eq!(format("\u{FEFF} let  x = 1\r\n", "a.js", &options), "\u{FEFF}let x = 1;\n");
  assert_eq!(format("  \n\n ", "a.js", &options), "");
  let options = Options { eol: Eol::Crlf, ..options };
  assert_eq!(format("a\nb\n", "a.js", &options), "a;\r\nb;\r\n");
}

#[test]
fn finds_scripts_by_name() {
  let of = |path| Language::file(path);
  assert_eq!(of("src/a.mjs"), Some(Language::Js(Dialect::Js)));
  assert_eq!(of("Jakefile"), Some(Language::Js(Dialect::Js)));
  assert_eq!(of("a.start.frag"), Some(Language::Js(Dialect::Js)));
  assert_eq!(of("a.d.ts"), Some(Language::Js(Dialect::Ts)));
  assert_eq!(of("A.TSX"), Some(Language::Js(Dialect::Ts)));
  assert_eq!(of("a.js.flow"), None);
}

#[test]
fn formats_through_the_language() {
  let mut options = tidy::Options::default();
  options.share(&tidy::Shared {
    tabs: Some(true),
    trailing_comma: Some(false),
    ..Default::default()
  });
  let text = "foo(function() { return [aaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccccccccc] })\n";
  let expected = "foo(function () {\n\treturn [\n\t\taaaaaaaaaaaaaaaaaaaa,\n\t\tbbbbbbbbbbbbbbbbbbbbbbbb,\n\t\tcccccccccccccccccccccccc\n\t];\n});\n";
  let language = Language::Js(Dialect::Js);
  let output = tidy::format(text, language, &options, Some("a.js"), &mut Verbatim).unwrap();
  assert_eq!(output, expected);
}

#[test]
fn formats_what_prettier_parsers_recover_from() {
  let options = Options { dialect: Dialect::Ts, ..Options::default() };
  let text = "declare module m { class C { field = \"f\" } }\n";
  let expected = "declare module m {\n  class C {\n    field = \"f\";\n  }\n}\n";
  assert_eq!(format(text, "a.ts", &options), expected);
  let text = "class C { public abstract readonly readonly x }\n";
  assert_eq!(format(text, "a.ts", &options), "class C {\n  public abstract readonly x;\n}\n");
  assert_eq!(
    format("const a\nlet b; let b\n", "a.js", &Options::default()),
    "const a;\nlet b;\nlet b;\n"
  );
  let text = "import a from \"./a.json\" with { type: \"json\", type: \"b\" };\n";
  assert_eq!(format(text, "a.js", &Options::default()), text);
}

#[test]
fn honors_the_ignore_directive_of_the_options() {
  let options = Options { ignore: "starship-ignore".into(), ..Options::default() };
  for directive in ["starship-ignore", "starship-ignore format", "starship-ignore lint,format"] {
    let text = format!("// {directive}\nconst  a = [\n  1, 0,\n];\nconst  b = 1\n");
    let expected = format!("// {directive}\nconst  a = [\n  1, 0,\n];\nconst b = 1;\n");
    assert_eq!(format(&text, "a.js", &options), expected, "{directive}");
  }
  for directive in ["starship-ignore lint", "prettier-ignore"] {
    let text = format!("// {directive}\nconst  a = 1\n");
    assert_eq!(format(&text, "a.js", &options), format!("// {directive}\nconst a = 1;\n"));
  }
}

#[test]
fn rejects_what_the_tree_cannot_hold() {
  let options = Options { dialect: Dialect::Ts, ..Options::default() };
  assert!(js::format("class C { declare accessor a: number }\n", "a.ts", &options).is_err());
  assert!(js::format("class C { abstract m() {} }\n", "a.ts", &options).is_err());
}

#[test]
fn prints_prettier_fixed_point_for_comments_in_parentheses() {
  let cases = [
    ("x = (a ? b : c /* a */);\n", "x = a ? b : c; /* a */\n"),
    (
      "f((a & (16 /* b */ | 32 /* c */)) !== 32);\n",
      "f((a & (16 /* b */ | 32)) /* c */ !== 32);\n",
    ),
    ("if ((0, 0 /* c */)) {\n}\n", "if ((0, 0) /* c */) {\n}\n"),
    ("!(x /* c */);\n", "!(x /* c */);\n"),
    ("const x = (a, b /* c */);\n", "const x = (a, b /* c */);\n"),
    (
      "function f() {\n  return (\n    a || // a\n    b // b\n  );\n}\n",
      "function f() {\n  return (\n    a || // a\n    b // b\n  );\n}\n",
    ),
    (
      "function f() {\n  throw (a + b // b\n  );\n}\n",
      "function f() {\n  throw (\n    a + b // b\n  );\n}\n",
    ),
    (
      "function f() {\n  return (a || b /* b */\n  );\n}\n",
      "function f() {\n  return a || b; /* b */\n}\n",
    ),
  ];
  for (text, expected) in cases {
    let once = format(text, "a.js", &Options::default());
    assert_eq!(once, expected);
    assert_eq!(format(&once, "a.js", &Options::default()), once);
  }
}

#[test]
fn prints_prettier_fixed_point_for_comments_before_links() {
  let ts = Options { dialect: Dialect::Ts, ..Options::default() };
  let cases = [
    (
      "a = b\n  .c()[0]\n  .d\n\n  // e\n  .f(g)\n  .h(i);\n",
      "a = b\n  .c()[0]\n  .d // e\n  .f(g)\n  .h(i);\n",
    ),
    ("foo\n// a\n<string>(1);\n", "foo // a\n<string>(1);\n"),
    ("foo/* b */\n<string>(1);\n", "foo/* b */ <string>(1);\n"),
    ("foo\n/* c */\n<string>();\n", "foo/* c */ <string>();\n"),
  ];
  for (text, expected) in cases {
    let once = format(text, "a.ts", &ts);
    assert_eq!(once, expected);
    assert_eq!(format(&once, "a.ts", &ts), once);
  }
}

#[test]
fn prints_prettier_fixed_point_for_comments_before_left_sides() {
  let cases = [
    ("x = (\n  // c\n  42\n) * 84 + 2;\n", "x =\n  // c\n  42 * 84 + 2;\n"),
    ("x = (\n  // c\n  a.b(1)\n).c();\n", "x = a\n  .b // c\n  (1)\n  .c();\n"),
    ("x = (\n  // c\n  a.b\n).c();\n", "x = a.b // c\n  .c();\n"),
    ("x = (/* c */ a.b()).c();\n", "x = a\n  .b /* c */\n  ()\n  .c();\n"),
    ("x = (\n  // c\n  a\n).c();\n", "x = a\n  // c\n  .c();\n"),
    ("foo /* c */\n`\n`;\n", "foo /* c */ `\n`;\n"),
  ];
  for (text, expected) in cases {
    let once = format(text, "a.js", &Options::default());
    assert_eq!(once, expected);
    assert_eq!(format(&once, "a.js", &Options::default()), once);
  }
}

#[test]
fn prints_prettier_fixed_point_for_comments_before_branches() {
  let text = "y = a ? b : (\n  /* c */\n  d\n);\n";
  let once = format(text, "a.js", &Options::default());
  assert_eq!(once, "y = a ? b : /* c */ d;\n");
  assert_eq!(format(&once, "a.js", &Options::default()), once);
}

#[test]
fn prints_prettier_fixed_point_for_chains_with_objects() {
  let ts = Options { dialect: Dialect::Ts, ..Options::default() };
  let text = "model = types\n  .model({ something: mxSomething })\n  .volatile<[foo]>((self) => ({ loading: false, savingStatus: \"idle\", undoDisabled: false, aiFocused: false, online: true }));\n";
  let expected = "model = types.model({ something: mxSomething }).volatile<[foo]>((self) => ({\n  loading: false,\n  savingStatus: \"idle\",\n  undoDisabled: false,\n  aiFocused: false,\n  online: true,\n}));\n";
  let once = format(text, "a.ts", &ts);
  assert_eq!(once, expected);
  assert_eq!(format(&once, "a.ts", &ts), once);
  let fits = "a = b.c({ d: 1 }).e((f) => ({ g: 1 }));\n";
  assert_eq!(format(fits, "a.ts", &ts), fits);
}

#[test]
fn follows_the_options_of_other_languages() {
  let mut options = tidy::Options::default();
  options.share(&tidy::Shared { single_attribute_per_line: Some(true), ..Default::default() });
  let text = "<a b=\"1\" c=\"2\" d=\"333333333333333333333333333333\" e=\"444444444444444444444444444\" />;\n";
  let formatted = tidy::Formatter::default()
    .format(text, Language::Js(Dialect::Js), &options, Some("a.jsx"), &mut Verbatim)
    .unwrap()
    .to_owned();
  assert_eq!(
    formatted,
    "<a\n  b=\"1\"\n  c=\"2\"\n  d=\"333333333333333333333333333333\"\n  e=\"444444444444444444444444444\"\n/>;\n"
  );
}

/// Inputs from Prettier's tests whose Prettier output changes when it is formatted again.
#[test]
fn formats_to_output_that_stays() {
  let inputs = [
    ("a.ts", "const t = {\n    prop1: 1,\n} satisfies\n// Comment\nRecord<string, number>;\n"),
    ("a.js", "for (x\n/*1a*/\nin //1b\ny) //1c\n;\n\nfor (x in //4a\ny);\n"),
    (
      "a.jsx",
      "<div attr=/* comment */\n\"foo\"></div>;\n\n<div attr=// comment\n\"foo\"></div>;\n",
    ),
    (
      "a.ts",
      "type A = {\n  \"prefer-destructuring3\": // comment\n  typeof import(\"./long/long/long/long/long/path/to/rules/prefer-destructuring\");\n};\n",
    ),
    ("a.ts", "type A = {\n  [\n    A in // prettier-ignore\n    B\n  ]: C | D;\n};\n"),
    ("a.ts", "export const foo = (\n  // prettier-ignore\n  bar as Baz\n).qux;\n"),
    ("a.ts", "1 as /*\ncomment\n*/const;\n"),
    ("a.ts", "type A =\n  /*1*/ | (\n    | A\n    // force\n    | B\n  );\n"),
  ];
  for (path, input) in inputs {
    let dialect = js::Dialect::of_path(path).unwrap();
    let options = js::Options { dialect, ..js::Options::default() };
    let once = js::format(input, path, &options).unwrap();
    assert_eq!(js::format(&once, path, &options).unwrap(), once, "{input}");
  }
}

#[test]
fn preserved_breaks_settle_in_a_member_chain() {
  let keep = Options { dialect: Dialect::Ts, preserve_breaks: true, ..Options::default() };
  let text = "const shown = store.lines().filter((line) =>\n  (!only || line.name === only) &&\n  is(line, filter) &&\n  (!needle || line.text.includes(needle)));\n";
  let once = format(text, "a.ts", &keep);
  assert_eq!(
    once,
    "const shown = store\n  .lines()\n  .filter(\n    (line) =>\n      (!only || line.name === only) &&\n      is(line, filter) &&\n      (!needle || line.text.includes(needle)),\n  );\n"
  );
  assert_eq!(format(&once, "a.ts", &keep), once);
  let joined = "const shown = store.lines().filter(\n  (line) => is(line, filter),\n);\n";
  assert_eq!(format(joined, "a.ts", &keep), joined);
}

#[test]
fn preserves_breaks_when_asked() {
  let ts = Options { dialect: Dialect::Ts, ..Options::default() };
  let keep = Options { preserve_breaks: true, ..ts.clone() };
  let cases = [
    ("foo(\n  a,\n  b,\n);\n", "foo(a, b);\n"),
    ("items.map(\n  (item) => item.id,\n);\n", "items.map((item) => item.id);\n"),
    ("new Foo(\n  a,\n);\n", "new Foo(a);\n"),
    ("function f(\n  a: string,\n  b: number,\n) {}\n", "function f(a: string, b: number) {}\n"),
    ("let a = [\n  \"a\",\n  \"b\",\n];\n", "let a = [\"a\", \"b\"];\n"),
    ("type A =\n  | \"a\"\n  | \"b\";\n", "type A = \"a\" | \"b\";\n"),
    ("type A = \"a\" |\n  \"b\";\n", "type A = \"a\" | \"b\";\n"),
  ];
  for (text, prettier) in cases {
    assert_eq!(format(text, "a.ts", &ts), prettier, "default: {text}");
    let once = format(text, "a.ts", &keep);
    let expected = match text {
      "type A = \"a\" |\n  \"b\";\n" => "type A =\n  | \"a\"\n  | \"b\";\n",
      _ => text,
    };
    assert_eq!(once, expected, "preserve: {text}");
    assert_eq!(format(&once, "a.ts", &keep), once, "stable: {text}");
  }
  for text in [
    "foo(a, b);\n",
    "foo(() => {\n  a();\n});\n",
    "type A =\n  \"aaaaaaaaaaaaaaaaaaaa\" | \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\";\n",
    "let a = [1, 2];\n",
  ] {
    assert_eq!(format(text, "a.ts", &keep), format(text, "a.ts", &ts), "unbroken: {text}");
  }
}
