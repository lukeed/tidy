#![cfg(feature = "js")]

use tidy::js::host::{Note, Notes, format};

fn print(tsx: &str, notes: &[(&str, Note)]) -> String {
  let mut all = Notes::default();
  for (at, note) in notes {
    all.add(tsx.find(at).expect("offset") as u32, note.clone());
  }
  let options = tidy::js::Options { dialect: tidy::js::Dialect::Ts, ..Default::default() };
  format(tsx, &all, &options).expect("format")
}

#[test]
fn prints_heads_keywords_and_output() {
  let tsx = "async function* A(){let  n=1;cleanup: {a()} throw b();<p>{n}</p>}";
  let out = print(
    tsx,
    &[
      ("async", Note::Head("view A".into())),
      ("let", Note::Keyword("state".into())),
      ("cleanup:", Note::Keyword("cleanup".into())),
      ("throw", Note::Keyword("cleanup".into())),
      ("<p>", Note::Output),
    ],
  );
  assert_eq!(
    out,
    "view A() {\n  state n = 1;\n  cleanup {\n    a();\n  }\n  cleanup b();\n  <p>{n}</p>\n}\n"
  );
}

#[test]
fn prints_blocks_among_children() {
  let tsx = "<ul>{() => {for (const a of b) {<><li>{a}</li></>}}}<a x={x} /></ul>;";
  let out = print(
    tsx,
    &[
      ("<ul>", Note::Output),
      ("{() =>", Note::Statements),
      ("<><li>", Note::Region),
      ("x={x}", Note::Shorthand),
    ],
  );
  assert_eq!(out, "<ul>\n  for (const a of b) {\n    <li>{a}</li>\n  }\n  <a {x} />\n</ul>\n");
}

#[test]
fn prints_cases_text_and_parentheses() {
  let tsx = "switch (a) {case 0: <p/>; case 1: {b()} case 2: c()}const o = ({ a: 1 });void 0;";
  let out = print(
    tsx,
    &[
      ("switch", Note::Keyword("choose".into())),
      ("case 0", Note::Head("1 =>".into())),
      ("<p/>", Note::Output),
      ("case 1", Note::Head("2 =>".into())),
      ("case 2", Note::Head("_ =>".into())),
      ("{ a: 1 }", Note::Parentheses),
      ("void 0", Note::Text("kept   as  written".into())),
    ],
  );
  assert_eq!(
    out,
    "choose (a) {\n  1 => <p />\n  2 => {\n    b();\n  }\n  _ => {\n    c();\n  }\n}\nconst o = ({ a: 1 });\nkept   as  written\n"
  );
}

#[test]
fn keeps_line_breaks_around_lines() {
  let tsx = "<p>{}<b /> a{} b</p>;";
  let out = print(
    tsx,
    &[
      ("<p>", Note::Output),
      ("{}<b", Note::Text("// note".into())),
      ("{} b", Note::Text("// two".into())),
    ],
  );
  assert_eq!(out, "<p>\n  // note\n  <b /> a\n  // two\n  b\n</p>\n");
}

#[test]
fn prints_host_text_for_an_ignored_statement() {
  let tsx = "// prettier-ignore\nvoid 0;\nlet  a=1;";
  let out = print(tsx, &[("void", Note::Text("x  =  1".into()))]);
  assert_eq!(out, "// prettier-ignore\nx  =  1\nlet a = 1;\n");
}

#[test]
fn keeps_trailing_text_after_the_child_before_it() {
  let tsx = "<p><b /> {}\n a {} b {}<i /></p>;";
  let out = print(
    tsx,
    &[
      ("<p>", Note::Output),
      ("{}\n", Note::Trailing("// note".into())),
      ("{} b", Note::Trailing("// two".into())),
      ("{}<i", Note::Trailing("// three".into())),
    ],
  );
  assert_eq!(out, "<p>\n  <b /> // note\n  a // two\n  b // three\n  <i />\n</p>\n");
}

#[test]
fn prints_trailing_text_first_on_its_own_line() {
  let tsx = "<p>{}<b /></p>;";
  let out = print(tsx, &[("<p>", Note::Output), ("{}", Note::Trailing("// note".into()))]);
  assert_eq!(out, "<p>\n  // note\n  <b />\n</p>\n");
}

#[test]
fn prints_an_inline_case_statement_on_its_head_line() {
  let tsx = "switch (a) {case 0: close(); case 1: (b || c).run(); case 2: report(aaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbb, ccccccccccccccccccccc); case 3: (d || e).run(aaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbb, ccccccccccccccccccccc)}";
  let notes = [
    ("case 0", Note::Head("1 =>".into())),
    ("close", Note::Inline),
    ("case 1", Note::Head("2 =>".into())),
    ("(b", Note::Inline),
    ("case 2", Note::Head("_ =>".into())),
    ("report", Note::Inline),
    ("case 3", Note::Head("3 =>".into())),
    ("(d", Note::Inline),
  ];
  for (semi, expected) in [
    (
      true,
      "switch (a) {\n  1 => close()\n  2 => (b || c).run()\n  _ => {\n    report(aaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbb, ccccccccccccccccccccc);\n  }\n  3 => {\n    (d || e).run(\n      aaaaaaaaaaaaaaaaaaaaa,\n      bbbbbbbbbbbbbbbbbbbbb,\n      ccccccccccccccccccccc,\n    );\n  }\n}\n",
    ),
    (
      false,
      "switch (a) {\n  1 => close()\n  2 => (b || c).run()\n  _ => {\n    report(aaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbb, ccccccccccccccccccccc)\n  }\n  3 => {\n    ;(d || e).run(\n      aaaaaaaaaaaaaaaaaaaaa,\n      bbbbbbbbbbbbbbbbbbbbb,\n      ccccccccccccccccccccc,\n    )\n  }\n}\n",
    ),
  ] {
    let mut all = Notes::default();
    for (at, note) in &notes {
      all.add(tsx.find(at).expect("offset") as u32, note.clone());
    }
    let options = tidy::js::Options { dialect: tidy::js::Dialect::Ts, semi, ..Default::default() };
    assert_eq!(format(tsx, &all, &options).expect("format"), expected);
  }
}
