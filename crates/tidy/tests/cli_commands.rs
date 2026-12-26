//! The commands, their help, and `tidy init`.

#![cfg(feature = "cli")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Folder(PathBuf);

impl Folder {
  fn new(name: &str, files: &[(&str, &str)]) -> Self {
    let root = std::env::temp_dir().join(format!("tidy-commands-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create folder");
    for (path, text) in files {
      std::fs::create_dir_all(root.join(path).parent().unwrap()).expect("create parent");
      std::fs::write(root.join(path), text).expect("write file");
    }
    Self(root)
  }

  fn read(&self, path: &str) -> String {
    std::fs::read_to_string(self.0.join(path)).expect("read file")
  }
}

#[test]
fn filters_files_without_forcing_a_language() {
  let folder = Folder::new(
    "selection",
    &[
      ("src/A.cs", "class   A{}"),
      ("src/App.csproj", "<Project><PropertyGroup><A>1</A></PropertyGroup></Project>"),
      ("src/app.ts", "let   x=1"),
      ("src/bin/B.cs", "class {"),
      ("src/obj/O.cs", "class {"),
      ("other.txt", "not C#"),
    ],
  );
  // Unselected input is never decoded or parsed, even when explicitly named.
  std::fs::write(folder.0.join("other.txt"), [0xff]).unwrap();
  let filters = ["--include", "*.cs", "--include", "*.csproj", "--exclude", "**/{bin,obj}/**"];
  let output = tidy(&[&["check", "."][..], &filters].concat(), &folder.0);
  assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
  let listed = stdout(&output).replace('\\', "/");
  assert!(listed.contains("src/A.cs\n"), "{listed}");
  assert!(listed.contains("src/App.csproj\n"), "{listed}");
  assert_eq!(listed.lines().count(), 2, "{listed}");
  for paths in [&[".", "other.txt"][..], &["src", "src/obj/O.cs", "src/bin/B.cs"][..]] {
    let output = tidy(&[&["up"], paths, &filters].concat(), &folder.0);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
  }
  assert_eq!(folder.read("src/A.cs"), "class A { }\n");
  let xml = tidy::xml::format(
    "<Project><PropertyGroup><A>1</A></PropertyGroup></Project>",
    &tidy::xml::Options::default(),
    &mut tidy::embed::Verbatim,
  )
  .unwrap();
  assert_eq!(folder.read("src/App.csproj"), xml);
  assert_eq!(folder.read("src/app.ts"), "let   x=1");
  assert_eq!(folder.read("src/obj/O.cs"), "class {");
  assert_eq!(folder.read("src/bin/B.cs"), "class {");
  assert_eq!(tidy(&[&["check", "."][..], &filters].concat(), &folder.0).status.code(), Some(0));
  let missing = tidy(&[&["check", "missing.cs"][..], &filters].concat(), &folder.0);
  assert_eq!(missing.status.code(), Some(2));
}

#[test]
fn includes_hidden_folders_only_when_requested() {
  let folder = Folder::new(
    "hidden",
    &[
      ("src/.docs/a.md", "* a\n"),
      (".tools/b.md", "* b\n"),
      (".git/keep.md", "* untouched\n"),
      ("node_modules/keep.md", "* untouched\n"),
      (".tools/node_modules/keep.md", "* untouched\n"),
      (".gitignore", ".ignored/\n"),
      (".ignored/c.md", "* c\n"),
    ],
  );
  assert!(
    Command::new("git")
      .args(["init", "--quiet"])
      .current_dir(&folder.0)
      .status()
      .unwrap()
      .success()
  );
  let output = tidy(&["check", "."], &folder.0);
  assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
  let output = tidy(&["check", ".", "--hidden", "--include", "*.md"], &folder.0);
  assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
  let listed = stdout(&output).replace('\\', "/");
  assert!(listed.contains("src/.docs/a.md\n"), "{listed}");
  assert!(listed.contains(".tools/b.md\n"), "{listed}");
  assert_eq!(listed.lines().count(), 2, "{listed}");
  let output = tidy(&["up", ".", "--hidden", "--exclude", ".tools/**"], &folder.0);
  assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
  assert_eq!(folder.read("src/.docs/a.md"), "- a\n");
  assert_eq!(folder.read(".tools/b.md"), "* b\n");
  let output = tidy(&["up", ".", "--hidden", "--no-gitignore"], &folder.0);
  assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
  assert_eq!(folder.read(".tools/b.md"), "- b\n");
  assert_eq!(folder.read(".ignored/c.md"), "- c\n");
  for path in [".git/keep.md", "node_modules/keep.md", ".tools/node_modules/keep.md"] {
    assert_eq!(folder.read(path), "* untouched\n");
  }
}

#[test]
fn skips_unknown_binary_files_before_decoding() {
  let folder = Folder::new("unknown-bytes", &[]);
  let bytes = [0x89, b'P', b'N', b'G', 0xff];
  std::fs::write(folder.0.join("image.png"), bytes).unwrap();
  for command in ["up", "check"] {
    let output = tidy(&[command, "image.png", "--skip-unknown"], &folder.0);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).is_empty());
    assert_eq!(std::fs::read(folder.0.join("image.png")).unwrap(), bytes);
  }
  let output = tidy(&["check", "image.png", "--skip-unknown", "--lang", "json"], &folder.0);
  assert_eq!(output.status.code(), Some(2), "--lang still forces decoding");
  std::fs::write(folder.0.join("invalid.json"), bytes).unwrap();
  assert_eq!(tidy(&["up", "invalid.json", "--skip-unknown"], &folder.0).status.code(), Some(2));
}

#[test]
fn generated_files_follow_the_config_and_flag() {
  let input = "class   A{}";
  let folder = Folder::new(
    "generated",
    &[
      ("Api.g.cs", input),
      ("Header.cs", "// <auto-generated>\nclass {"),
      ("nested/tidy.json", r#"{"csharp":{"generated":true}}"#),
      ("nested/Api.g.cs", input),
      ("tidy.json", r#"{"csharp":{"generated":false}}"#),
    ],
  );
  std::fs::write(folder.0.join("invalid.g.cs"), [0xff]).unwrap();
  let output = tidy(&["up", ".", "--include", "*.cs"], &folder.0);
  assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
  assert_eq!(folder.read("Api.g.cs"), input);
  assert_eq!(folder.read("Header.cs"), "// <auto-generated>\nclass {");
  assert_eq!(folder.read("nested/Api.g.cs"), "class A { }\n");
  assert_eq!(tidy(&["check", "invalid.g.cs"], &folder.0).status.code(), Some(0));
  assert_eq!(std::fs::read(folder.0.join("invalid.g.cs")).unwrap(), [0xff]);
  assert_eq!(
    tidy(&["check", "invalid.g.cs", "--include-generated"], &folder.0).status.code(),
    Some(2),
  );
  assert_eq!(tidy(&["check", "Api.g.cs"], &folder.0).status.code(), Some(0));
  let output = tidy(&["up", "Api.g.cs", "--include-generated"], &folder.0);
  assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
  assert_eq!(folder.read("Api.g.cs"), "class A { }\n");
  let output = tidy(&["up", "Header.cs", "--include-generated"], &folder.0);
  assert_eq!(output.status.code(), Some(2));
  assert_eq!(folder.read("Header.cs"), "// <auto-generated>\nclass {");
}

#[test]
fn rejects_invalid_file_filters() {
  let folder = Folder::new("bad-selection", &[]);
  for args in [
    vec!["check", "--include"],
    vec!["check", "--exclude", "!*.cs"],
    vec!["check", "--include", ""],
    vec!["check", "--include", "["],
  ] {
    let output = tidy(&args, &folder.0);
    assert_eq!(output.status.code(), Some(2), "{args:?}: {}", stderr(&output));
  }
}

#[test]
fn preserves_bom_encodings_and_rejects_invalid_units() {
  let folder = Folder::new("encodings", &[]);
  let input = "class   A{string Value=\"\u{1f600}\";}";
  let expected = "class A\n{\n    string Value = \"\u{1f600}\";\n}\n";
  let encode = |text: &str, width, little| {
    let mut bytes = Vec::new();
    for char in std::iter::once('\u{feff}').chain(text.chars()) {
      if width == 2 {
        let mut units = [0; 2];
        for unit in char.encode_utf16(&mut units) {
          bytes.extend_from_slice(&if little { unit.to_le_bytes() } else { unit.to_be_bytes() });
        }
      } else {
        let unit = char as u32;
        bytes.extend_from_slice(&if little { unit.to_le_bytes() } else { unit.to_be_bytes() });
      }
    }
    bytes
  };
  for width in [2, 4] {
    for little in [false, true] {
      let name = format!("{width}-{little}.cs");
      let path = folder.0.join(&name);
      let bytes = encode(input, width, little);
      std::fs::write(&path, &bytes).unwrap();
      assert_eq!(tidy(&["check", &name], &folder.0).status.code(), Some(1));
      assert_eq!(std::fs::read(&path).unwrap(), bytes);
      let output = tidy(&["up", &name], &folder.0);
      assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
      let formatted = encode(expected, width, little);
      assert_eq!(std::fs::read(&path).unwrap(), formatted);
      let output = tidy(&["up", &name], &folder.0);
      assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
      assert!(stdout(&output).is_empty());
      assert_eq!(std::fs::read(&path).unwrap(), formatted);
    }
  }
  // The same shared I/O path serves project XML, without replacing its formatter.
  std::fs::write(folder.0.join("App.csproj"), encode("<Project  />", 2, false)).unwrap();
  assert_eq!(tidy(&["up", "App.csproj"], &folder.0).status.code(), Some(0));
  assert_eq!(
    std::fs::read(folder.0.join("App.csproj")).unwrap(),
    encode("<Project />\n", 2, false)
  );
  for bytes in [
    vec![0xff, 0xfe, 1],
    vec![0xff, 0xfe, 0, 0xd8],
    vec![0xfe, 0xff, 0xdc, 0],
    vec![0xff, 0xfe, 0, 0, 1],
    vec![0, 0, 0xfe, 0xff, 0, 0x11, 0, 0],
    vec![0xff, 0xfe, 0, 0, 0, 0xd8, 0, 0],
  ] {
    std::fs::write(folder.0.join("invalid.cs"), &bytes).unwrap();
    assert_eq!(tidy(&["up", "invalid.cs"], &folder.0).status.code(), Some(2));
    assert_eq!(std::fs::read(folder.0.join("invalid.cs")).unwrap(), bytes);
  }
}

impl Drop for Folder {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

fn tidy(args: &[&str], cwd: &Path) -> Output {
  Command::new(env!("CARGO_BIN_EXE_tidy")).args(args).current_dir(cwd).output().expect("run tidy")
}

fn stdout(output: &Output) -> String {
  String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
  String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The names the help lists for `--lang`: those of code fences, and extensions.
const LANGUAGES: [&str; 27] = [
  "css",
  "scss",
  "sass",
  "less",
  "html",
  "vue",
  "astro",
  "svelte",
  "mjml",
  "hbs",
  "tempura",
  "js",
  "jsx",
  "ts",
  "tsx",
  "json",
  "jsonc",
  "json5",
  "yaml",
  "toml",
  "md",
  "graphql",
  "xml",
  "dockerfile",
  "ini",
  "gitconfig",
  "cs",
];
#[test]
fn prints_help_without_a_command() {
  let folder = Folder::new("help", &[]);
  for args in [&[][..], &["-h"][..], &["--help"][..]] {
    let output = tidy(args, &folder.0);
    let help = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{args:?}");
    assert!(help.contains("Documentation: https://tidy.lukeed.com/docs/cli/"), "{help}");
    for section in ["Usage", "Available Commands", "Options", "Examples"] {
      assert!(help.contains(&format!("\n  {section}\n")), "{section} in {help}");
    }
    for only_up_and_check in
      ["Formatting Options", "Languages", "--lang <name>", "--width", "--staged"]
    {
      assert!(
        !help.contains(only_up_and_check),
        "{only_up_and_check} stays out of the global help"
      );
    }
    assert!(help.contains("tidy up --stdin --lang ts"), "{help}");
    assert!(help.lines().all(|line| line.len() <= 100), "no long lines: {help}");
  }
}

#[test]
fn up_and_check_list_everything_they_take() {
  let folder = Folder::new("format-help", &[]);
  for command in ["up", "check"] {
    let output = tidy(&[command, "--help"], &folder.0);
    let help = stdout(&output);
    assert_eq!(output.status.code(), Some(0), "{command}");
    assert!(help.contains("Documentation: https://tidy.lukeed.com/docs/cli/"), "{help}");
    for section in ["Usage", "Options", "Formatting Options", "Languages", "Examples"] {
      assert!(help.contains(&format!("\n  {section}\n")), "{command}: {section} in {help}");
    }
    for flag in [
      "--stdin",
      "--staged",
      "--lang <name>",
      "--config",
      "--skip-unknown",
      "--include <glob>",
      "--exclude <glob>",
      "--include-generated",
      "--width",
      "--no-embedded",
    ] {
      assert!(help.contains(flag), "{command}: {flag} in {help}");
    }
    for language in LANGUAGES {
      assert!(help.contains(language), "{command}: {language} in {help}");
    }
    assert!(help.contains(&format!("tidy {command} --stdin --lang ts")), "{help}");
    assert!(help.lines().all(|line| line.len() <= 100), "no long lines: {help}");
  }
}

#[test]
fn reports_a_broken_config_once() {
  let config = r#"{ "vue": { "indentBlocks": 3 } }"#;
  let files = [("tidy.json", config), ("a.vue", "<p>a</p>\n"), ("b.astro", "<p>b</p>\n")];
  let folder = Folder::new("broken-config", &files);
  let output = tidy(&["check", "."], &folder.0);
  assert_eq!(output.status.code(), Some(2));
  assert_eq!(stderr(&output), "tidy: tidy.json: `vue.indentBlocks` must be true or false\n");
}

#[test]
fn reports_errors_where_they_are_whatever_the_line_breaks() {
  let cases = [
    ("astro", "<a>\n<b>\n<c>\n</e>\n", "4:1"),
    ("svelte", "<a>\n<b>\n{#if a}\n{/each}\n", "4:3"),
    ("yaml", "a: 1\nb: 2\nc: [\n", "4:1"),
    ("graphql", "query {\n  a\n  b(\n}\n", "4:1"),
    ("json", "{\n  \"a\": 1,\n  \"b\": ]\n}\n", "3:8"),
    ("css", "a {\n  color: red;\n}\n}\n", "4:1"),
    ("sass", "a\n  b: c\n\n d: e\n", "4:2"),
    ("html", "<div>\n<p>\n</span </div>\n", "3:8"),
    ("xml", "<a>\n<b>\n</c>\n", "4:1"),
    ("toml", "a = 1\nb = 2\nc = = 3\n", "3:5"),
    ("hbs", "<p>\n{{#if a}}\nx\n{{/each}}\n", "4:1"),
    ("ts", "let a = ;\n", "1:9"),
  ];
  let mut files = Vec::new();
  for (extension, text, _) in cases {
    files.push((format!("lf.{extension}"), text.to_owned()));
    files.push((format!("crlf.{extension}"), text.replace('\n', "\r\n")));
    files.push((format!("bom.{extension}"), format!("\u{FEFF}{text}")));
  }
  let files: Vec<(&str, &str)> =
    files.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
  let folder = Folder::new("error-places", &files);
  let said = stderr(&tidy(&["check"], &folder.0));
  for (extension, _, place) in cases {
    for kind in ["lf", "crlf", "bom"] {
      let line = format!("tidy: {kind}.{extension}:{place}:");
      assert!(said.lines().any(|it| it.starts_with(&line)), "{line} in\n{said}");
    }
  }
}

#[test]
fn every_language_in_the_help_works() {
  let folder = Folder::new("languages", &[]);
  for language in LANGUAGES {
    let output = tidy(&["check", "--stdin", "--lang", language], &folder.0);
    assert!(!stderr(&output).contains("unknown language"), "{language}: {}", stderr(&output));
  }
}

#[test]
fn takes_the_names_of_code_fences_and_extensions() {
  let folder = Folder::new("lang-names", &[]);
  let cases = [
    ("typescript", "const a   =1", "const a = 1;\n"),
    ("javascript", "const a   =1", "const a = 1;\n"),
    ("yml", "a:   1", "a: 1\n"),
    ("markdown", "*  a", "- a\n"),
    ("svg", "<svg  />", "<svg />\n"),
    ("mts", "export   const a=1", "export const a = 1;\n"),
  ];
  for (name, input, output) in cases {
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_tidy"))
      .args(["up", "--stdin", "--lang", name])
      .current_dir(&folder.0)
      .stdin(std::process::Stdio::piped())
      .stdout(std::process::Stdio::piped())
      .stderr(std::process::Stdio::piped())
      .spawn()
      .expect("run tidy");
    use std::io::Write;
    child.stdin.take().expect("stdin").write_all(input.as_bytes()).expect("write");
    let result = child.wait_with_output().expect("wait");
    assert_eq!(
      String::from_utf8_lossy(&result.stdout),
      output,
      "{name}: {}",
      String::from_utf8_lossy(&result.stderr)
    );
  }
  // Handlebars prints `{{value}}`, and tempura `{{ value }}`; neither adds a final newline, as in Prettier.
  let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_tidy"))
    .args(["up", "--stdin", "--lang", "tempura"])
    .current_dir(&folder.0)
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .spawn()
    .expect("run tidy");
  use std::io::Write;
  child.stdin.take().expect("stdin").write_all(b"<p>{{value}}</p>").expect("write");
  let result = child.wait_with_output().expect("wait");
  assert_eq!(String::from_utf8_lossy(&result.stdout), "<p>{{ value }}</p>");

  for name in ["cobol", "json.stringify", "babel"] {
    let output = tidy(&["check", "--stdin", "--lang", name], &folder.0);
    assert_eq!(
      stderr(&output),
      format!("tidy: unknown language `{name}`, see `tidy check --help`\n")
    );
  }
  let output = tidy(&["check", "--stdin", "--parser", "css"], &folder.0);
  assert_eq!(stderr(&output), "tidy: unknown flag `--parser`, see `tidy check --help`\n");
}

#[test]
fn prints_each_commands_help() {
  let folder = Folder::new("command-help", &[]);
  for (command, flag) in
    [("check", "--staged"), ("up", "--stdin"), ("init", "--toml"), ("schema", "Schema")]
  {
    let output = tidy(&[command, "--help"], &folder.0);
    assert_eq!(output.status.code(), Some(0), "{command}");
    assert!(
      stdout(&output).contains(&format!("$ tidy {command}")),
      "{command}: {}",
      stdout(&output)
    );
    assert!(stdout(&output).contains(flag), "{command}: {}", stdout(&output));
  }
}

#[test]
fn rejects_what_is_not_a_command() {
  let folder = Folder::new("unknown", &[("a.css", "a{}")]);
  let output = tidy(&["a.css"], &folder.0);
  assert_eq!(stderr(&output), "tidy: unknown command `a.css`, see `tidy --help`\n");
  assert_eq!(output.status.code(), Some(2));
}

/// Runs `tidy init` with `args`, and checks the file it writes: its name, its first lines, the options it holds,
/// that tidy reads it, and that it is formatted already.
fn init(args: &[&str], name: &str, head: &[String], key: impl Fn(&str) -> String) {
  let folder = Folder::new(&format!("init-{name}"), &[("a.css", "a{color:red}\n")]);
  let output = tidy(&[&["init"], args].concat(), &folder.0);
  assert_eq!(output.status.code(), Some(0), "{args:?}: {}", stderr(&output));
  assert_eq!(stderr(&output), format!("tidy: wrote {name}\n"));

  let config = folder.read(name);
  let lines: Vec<&str> = config.lines().collect();
  for (index, line) in head.iter().enumerate() {
    assert_eq!(lines[index], line, "{args:?}: line {} of {config}", index + 1);
  }
  for option in ["tabs", "quote", "trailingComma", "bracketSpacing", "ignore", "embedded"] {
    assert!(config.contains(&key(option)), "{option} in {config}");
  }
  for option in ["width", "whitespace", "indent", "eol"] {
    assert!(!config.contains(&key(option)), "{option} differs by language, so it stays out");
  }

  let output = tidy(&["check"], &folder.0);
  assert_eq!(
    (stdout(&output).as_str(), output.status.code()),
    ("a.css\n", Some(1)),
    "{}",
    stderr(&output)
  );
  let output = tidy(&["check", name], &folder.0);
  assert_eq!(
    output.status.code(),
    Some(0),
    "the config it writes is formatted: {}",
    stdout(&output)
  );
}

#[test]
fn init_keeps_csharp_defaults() {
  let folder = Folder::new("init-csharp", &[("A.cs", "class A\r\n{\r\n    int x;\r\n}\r\n")]);
  assert_eq!(tidy(&["init"], &folder.0).status.code(), Some(0));
  let output = tidy(&["check", "A.cs"], &folder.0);
  assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
}

const DOCS: &str = "https://tidy.lukeed.com/docs/configuration/";

fn schema_url() -> String {
  format!("https://tidy.lukeed.com/{}/schema.json", env!("CARGO_PKG_VERSION"))
}

#[test]
fn init_writes_jsonc_with_a_link_to_the_docs() {
  let head = [format!("// {DOCS}"), "{".into(), format!("  \"$schema\": \"{}\",", schema_url())];
  init(&[], "tidy.jsonc", &head, |option| format!("\"{option}\":"));
}

#[test]
fn init_writes_json_when_asked() {
  let head = ["{".into(), format!("  \"$schema\": \"{}\",", schema_url())];
  init(&["--json"], "tidy.json", &head, |option| format!("\"{option}\":"));
}

#[test]
fn init_writes_toml_when_asked() {
  let head = [format!("#:schema {}", schema_url()), format!("# {DOCS}")];
  init(&["--toml"], "tidy.toml", &head, |option| format!("{option} = "));
}

#[test]
fn init_takes_one_format() {
  let folder = Folder::new("init-both", &[]);
  let output = tidy(&["init", "--json", "--toml"], &folder.0);
  assert_eq!(stderr(&output), "tidy: pick one of --json and --toml\n");
  assert_eq!(output.status.code(), Some(2));
  let output = tidy(&["init", "--yaml"], &folder.0);
  assert_eq!(stderr(&output), "tidy: unknown flag `--yaml`, see `tidy init --help`\n");
}

#[test]
fn init_leaves_a_config_alone() {
  for name in ["tidy.json", "tidy.jsonc", "tidy.toml"] {
    let folder = Folder::new("init-exists", &[(name, "{}\n")]);
    let output = tidy(&["init", "--toml"], &folder.0);
    assert_eq!(stderr(&output), format!("tidy: {name} is here already\n"));
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(folder.read(name), "{}\n");
  }
}

#[test]
fn takes_a_schema_key_in_a_config() {
  let folder = Folder::new(
    "schema-key",
    &[
      ("tidy.json", "{ \"$schema\": \"https://tidy.lukeed.com/schema.json\", \"indent\": 4 }\n"),
      ("a.css", "a{color:red}"),
    ],
  );
  let output = tidy(&["up", "a.css"], &folder.0);
  assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
  assert_eq!(folder.read("a.css"), "a {\n    color: red;\n}\n");
}

#[test]
fn prints_a_versioned_schema() {
  let folder = Folder::new("schema", &[]);
  let output = tidy(&["schema"], &folder.0);
  let id =
    format!("\"$id\": \"https://tidy.lukeed.com/{}/schema.json\"", env!("CARGO_PKG_VERSION"));
  assert!(stdout(&output).contains(&id), "{}", stdout(&output));
}
