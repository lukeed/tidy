//! The config `tidy init` writes and the options it reports when migrating other formatters.

#![cfg(all(feature = "cli", feature = "js"))]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Folder(PathBuf);

impl Folder {
  fn new(name: &str, files: &[(&str, &str)]) -> Self {
    let root = std::env::temp_dir().join(format!("tidy-migrate-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create folder");
    for (path, text) in files {
      std::fs::write(root.join(path), text).expect("write file");
    }
    Self(root)
  }

  fn read(&self, path: &str) -> String {
    std::fs::read_to_string(self.0.join(path)).expect("read file")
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

fn stderr(output: &Output) -> String {
  String::from_utf8_lossy(&output.stderr).into_owned()
}

fn url() -> String {
  format!("https://tidy.lukeed.com/{}/schema.json", env!("CARGO_PKG_VERSION"))
}

/// Runs `tidy init` with `args` among `files`, and returns what it says and the config it writes, which must be
/// formatted already.
fn migrate(name: &str, files: &[(&str, &str)], args: &[&str], config: &str) -> (String, String) {
  let folder = Folder::new(name, files);
  let output = tidy(&[&["init"], args].concat(), &folder.0);
  assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
  let check = tidy(&["check", config], &folder.0);
  assert_eq!(check.status.code(), Some(0), "{config} is formatted: {}", stderr(&check));
  (stderr(&output), folder.read(config))
}

#[test]
fn migrates_a_prettier_config() {
  let prettierrc = r#"{
  "printWidth": 100,
  "semi": false,
  "singleQuote": true,
  "trailingComma": "es5",
  "proseWrap": "always",
  "plugins": ["@ianvs/prettier-plugin-sort-imports", "prettier-plugin-tailwindcss"],
  "importOrder": ["<TYPES>", "<THIRD_PARTY_MODULES>", "", "^@/"],
  "overrides": [
    { "files": "*.md", "options": { "printWidth": 72, "semi": true } },
    { "files": ["src/**"], "options": { "tabWidth": 4 } }
  ]
}
"#;
  let (said, config) =
    migrate("prettier", &[(".prettierrc.json", prettierrc)], &["--json"], "tidy.json");
  assert_eq!(
    said,
    "tidy: wrote tidy.json from .prettierrc.json
tidy: .prettierrc.json: `semi` in the override for markdown: it is for js only
tidy: .prettierrc.json: the override for `src/**`: tidy's sections are per language, not per file
"
  );
  let expected = format!(
    r#"{{
  "$schema": "{}",
  "width": 100,
  "quote": "single",
  "tailwind": true,
  "yaml": {{
    "wrap": "always"
  }},
  "markdown": {{
    "width": 72,
    "wrap": "always"
  }},
  "js": {{
    "trailingComma": "es5",
    "semi": false,
    "jsdoc": false,
    "sortImports": "ianvs",
    "importOrder": ["<TYPES>", "<THIRD_PARTY_MODULES>", "", "^@/"]
  }}
}}
"#,
    url()
  );
  assert_eq!(config, expected);
}

#[test]
fn migrates_csharpier_without_changing_other_languages() {
  for (name, text) in [
    (".csharpierrc", "printWidth: 120\nindentSize: 2\nuseTabs: true\nendOfLine: Auto\n"),
    (".csharpierrc.json", r#"{"printWidth":120,"indentSize":2,"useTabs":true,"endOfLine":"auto"}"#),
    (".csharpierrc.yaml", "printWidth: 120\nindentSize: 2\nuseTabs: true\n"),
    (".csharpierrc.yml", "printWidth: 120\nindentSize: 2\nuseTabs: true\n"),
  ] {
    let (said, config) = migrate(name, &[(name, text)], &["--json"], "tidy.json");
    assert_eq!(said, format!("tidy: wrote tidy.json from {name}\n"));
    let config: serde_json::Value = serde_json::from_str(&config).unwrap();
    assert_eq!(config["csharp"], serde_json::json!({"width":120,"indent":2,"tabs":true}));
    assert_eq!(config.as_object().unwrap().len(), 2);
  }
}

#[test]
fn warns_when_csharpier_ignores_need_review() {
  let rules = "vendor/\n!vendor/ours.cs\n";
  for config in [false, true] {
    let mut files = vec![(".csharpierignore", rules)];
    if config {
      files.push((".csharpierrc", "{}"));
    }
    let folder = Folder::new("csharpier-ignore", &files);
    let output = tidy(&["init"], &folder.0);
    assert!(output.status.success(), "{}", stderr(&output));
    let said = stderr(&output);
    assert!(said.contains(".csharpierignore") && said.contains("--exclude"), "{said}");
    assert!(!said.contains("--exclude '"), "{said}");
    assert_eq!(folder.read(".csharpierignore"), rules);
    assert!(!folder.0.join(".gitignore").exists());
  }
}

#[test]
fn reports_csharpier_options_that_do_not_carry_over() {
  let text = r#"{"overrides":[{"files":"*.csx","formatter":"csharpscript"}],"xmlWhitespaceSensitivity":"ignore","endOfLine":"CRLF"}"#;
  let (said, config) =
    migrate("csharpier-notes", &[(".csharpierrc", text)], &["--toml"], "tidy.toml");
  assert!(said.contains("`overrides`"), "{said}");
  assert!(said.contains("tidy keeps its own XML formatter"), "{said}");
  assert!(config.contains("[csharp]"), "{config}");
  assert!(config.contains("eol = \"crlf\""), "{config}");
  assert!(!config.contains("[xml]"), "{config}");

  let folder = Folder::new("csharpier-invalid", &[(".csharpierrc", r#"{"useTabs":"yes"}"#)]);
  let output = tidy(&["init"], &folder.0);
  assert_eq!(output.status.code(), Some(2));
  assert!(stderr(&output).contains("`csharp.tabs` must be true or false"));
  assert!(!folder.0.join("tidy.jsonc").exists());
}

#[test]
fn formats_with_what_it_migrated() {
  let prettierrc =
    r#"{ "semi": false, "singleQuote": true, "plugins": ["@ianvs/prettier-plugin-sort-imports"] }"#;
  let folder = Folder::new("formats", &[(".prettierrc.json", prettierrc)]);
  assert_eq!(tidy(&["init"], &folder.0).status.code(), Some(0));
  let mut child = Command::new(env!("CARGO_BIN_EXE_tidy"))
    .args(["up", "--stdin=a.ts"])
    .current_dir(&folder.0)
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .spawn()
    .expect("run tidy");
  use std::io::Write;
  let input = "import b from \"b\"\nimport a from \"a\"\nlet c = \"x\"\n";
  child.stdin.take().expect("stdin").write_all(input.as_bytes()).expect("write");
  let output = child.wait_with_output().expect("wait");
  assert_eq!(
    String::from_utf8_lossy(&output.stdout),
    "import a from 'a'\nimport b from 'b'\n\nlet c = 'x'\n"
  );
}

#[test]
fn migrates_yaml_into_toml() {
  let prettierrc = "printWidth: 120\nuseTabs: true\nendOfLine: auto\nhtmlWhitespaceSensitivity: ignore\noverrides:\n  - files: \"**/*.{yml,yaml}\"\n    options:\n      singleQuote: true\n";
  let (said, config) = migrate("yaml", &[(".prettierrc", prettierrc)], &["--toml"], "tidy.toml");
  assert_eq!(
    said,
    "tidy: wrote tidy.toml from .prettierrc
tidy: .prettierrc: `endOfLine: \"auto\"`: tidy writes the line ending that `eol` names
"
  );
  let expected = format!(
    "#:schema {}
# https://tidy.lukeed.com/docs/configuration/

width = 120
tabs = true

[html]
whitespace = \"ignore\"

[vue]
whitespace = \"ignore\"

[astro]
whitespace = \"ignore\"

[svelte]
whitespace = \"ignore\"

[handlebars]
whitespace = \"ignore\"

[yaml]
quote = \"single\"

[js]
jsdoc = false
",
    url()
  );
  assert_eq!(config, expected);
}

#[test]
fn reads_a_script_without_running_it() {
  let script = "/** @type {import(\"prettier\").Config} */\nconst config = {\n  semi: false,\n  arrowParens: `avoid`,\n  tabWidth: -(-4),\n  plugins: [\"prettier-plugin-jsdoc\"],\n};\nexport default config;\n";
  let (said, config) = migrate("script", &[("prettier.config.mjs", script)], &[], "tidy.jsonc");
  assert_eq!(
    said,
    "tidy: wrote tidy.jsonc from prettier.config.mjs
tidy: prettier.config.mjs: `tabWidth`: line 5: tidy can't read a computed number without running the file; set it by hand
"
  );
  assert!(
    config.contains("\"js\": {\n    \"semi\": false,\n    \"arrowParens\": \"avoid\",\n  },"),
    "{config}"
  );

  let script = "module.exports = { ...require(\"./base\"), semi: false };\n";
  let (said, config) = migrate("spread", &[(".prettierrc.cjs", script)], &[], "tidy.jsonc");
  assert!(said.ends_with(
    "tidy: .prettierrc.cjs: line 1: tidy can't read a spread without running the file; set it by hand\n"
  ));
  assert!(config.contains("\"semi\": false"), "{config}");
}

#[test]
fn migrates_the_options_of_tailwind_sorting() {
  let prettierrc = r#"{
  "plugins": ["prettier-plugin-tailwindcss"],
  "tailwindStylesheet": "./src/app.css",
  "tailwindFunctions": ["clsx", "cn"],
  "tailwindAttributes": ["/^data-/"],
  "tailwindPreserveWhitespace": true
}
"#;
  let (said, config) =
    migrate("prettier-tailwind", &[(".prettierrc.json", prettierrc)], &["--json"], "tidy.json");
  assert_eq!(said, "tidy: wrote tidy.json from .prettierrc.json\n");
  assert!(
    config.contains(
      r#""tailwind": {
    "attributes": ["/^data-/"],
    "functions": ["clsx", "cn"],
    "preserve": { "whitespace": true },
    "stylesheet": "./src/app.css"
  }"#
    ),
    "{config}"
  );

  let prettierrc = "{ \"tailwindFunctions\": [\"clsx\"] }\n";
  let (said, _) =
    migrate("prettier-no-plugin", &[(".prettierrc.json", prettierrc)], &[], "tidy.jsonc");
  assert!(said.contains("`tailwindFunctions`: no plugin in `plugins` reads it"), "{said}");

  let oxfmtrc =
    "{ \"sortTailwindcss\": { \"config\": \"./tailwind.config.js\", \"functions\": [\"tw\"] } }\n";
  let (said, config) =
    migrate("oxfmt-tailwind", &[(".oxfmtrc.json", oxfmtrc)], &["--json"], "tidy.json");
  assert!(said.contains("`config`: tidy reads the style sheet of Tailwind CSS 4"), "{said}");
  assert!(config.contains("\"tailwind\": { \"functions\": [\"tw\"] }"), "{config}");
}

#[test]
fn migrates_an_oxfmt_config() {
  let oxfmtrc = r#"{
  "$schema": "./node_modules/oxfmt/configuration_schema.json",
  "sortImports": { "groups": ["builtin", "external"] },
  "ignorePatterns": ["dist"]
}
"#;
  let (said, config) = migrate("oxfmt", &[(".oxfmtrc.json", oxfmtrc)], &[], "tidy.jsonc");
  assert_eq!(
    said,
    "tidy: wrote tidy.jsonc from .oxfmtrc.json
tidy: .oxfmtrc.json: `ignorePatterns`: tidy skips what .gitignore lists; move them there
tidy: .oxfmtrc.json: `sortImports`: tidy sorts as `bun fmt` does: also the names inside braces, merging the imports of a module, and never across a side-effect import
tidy: .oxfmtrc.json: `sortPackageJson`: tidy keeps the keys of package.json in their order
"
  );
  let expected = format!(
    r#"// https://tidy.lukeed.com/docs/configuration/
{{
  "$schema": "{}",
  "width": 100,
  "js": {{
    "jsdoc": false,
    "sortImports": {{ "groups": ["builtin", "external"] }},
  }},
}}
"#,
    url()
  );
  assert_eq!(config, expected);

  let script = "import { defineConfig } from \"oxfmt\";\nexport default defineConfig({ printWidth: 80, jsdoc: true, sortPackageJson: false } satisfies object);\n";
  let (said, config) =
    migrate("oxfmt-ts", &[("oxfmt.config.ts", script)], &["--toml"], "tidy.toml");
  assert_eq!(said, "tidy: wrote tidy.toml from oxfmt.config.ts\n");
  assert!(config.ends_with("\n\nwidth = 80\n"), "{config}");
}

#[test]
fn keeps_editorconfig_width_when_oxfmt_leaves_it_unset() {
  let input = "const result = call(firstArgument, secondArgument, thirdArgument, fourthArgument, fifthArgument, sixthArgument);\n";
  assert!(input.trim_end().len() > 100 && input.trim_end().len() <= 120);
  let folder = Folder::new(
    "oxfmt-editorconfig",
    &[
      (".oxfmtrc.json", r#"{"sortPackageJson":false}"#),
      (".editorconfig", "root = true\n\n[*.ts]\nmax_line_length = 120\n"),
      ("a.ts", input),
    ],
  );
  let output = tidy(&["init", "--json"], &folder.0);
  assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
  assert!(stderr(&output).contains("`printWidth`: left unset"), "{}", stderr(&output));
  assert!(!folder.read("tidy.json").contains("width"));
  let output = tidy(&["up", "a.ts"], &folder.0);
  assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
  assert_eq!(folder.read("a.ts"), input);
}

#[test]
fn reads_the_prettier_key_of_package_json() {
  let package =
    r#"{ "name": "a", "prettier": { "tabWidth": 4, "vueIndentScriptAndStyle": true } }"#;
  let (_, config) = migrate("package", &[("package.json", package)], &["--json"], "tidy.json");
  assert!(
    config.contains("    \"indent\": 4,\n    \"vue\": {\n        \"indentBlocks\": true\n    },"),
    "{config}"
  );

  let (said, _) =
    migrate("no-prettier", &[("package.json", r#"{ "name": "a" }"#)], &[], "tidy.jsonc");
  assert_eq!(said, "tidy: wrote tidy.jsonc\n", "a package.json without `prettier` is no config");

  let folder =
    Folder::new("shared", &[("package.json", r#"{ "prettier": "@acme/prettier-config" }"#)]);
  let output = tidy(&["init"], &folder.0);
  assert_eq!(
    stderr(&output),
    "tidy: package.json: it names the shared config `@acme/prettier-config`: pass that config's file with `--from`\n"
  );
  assert_eq!(output.status.code(), Some(2));
}

#[test]
fn asks_which_config_when_there_are_two() {
  let files =
    [(".prettierrc.json", r#"{ "semi": false }"#), (".oxfmtrc.json", r#"{ "printWidth": 90 }"#)];
  let folder = Folder::new("two", &files);
  let output = tidy(&["init"], &folder.0);
  assert_eq!(
    stderr(&output),
    "tidy: found .prettierrc.json, .oxfmtrc.json: pick one with `tidy init --from <file>`\n"
  );
  assert_eq!(output.status.code(), Some(2));
  let output = tidy(&["init", "--from", ".prettierrc.json"], &folder.0);
  assert_eq!(stderr(&output), "tidy: wrote tidy.jsonc from .prettierrc.json\n");
  assert!(folder.read("tidy.jsonc").contains("\"semi\": false"));
  let output = tidy(&["init", "--from=missing.json"], &Folder::new("missing", &[]).0);
  assert!(stderr(&output).starts_with("tidy: missing.json: "), "{}", stderr(&output));
}

#[test]
fn says_what_an_override_loses() {
  let json5 = "// comment\n{ semi: false, overrides: [{ files: \"*.scss\", excludeFiles: \"vendor/*\", options: { tabWidth: 4 } }] }\n";
  let (said, config) = migrate("json5", &[(".prettierrc.json5", json5)], &[], "tidy.jsonc");
  assert!(
    said.ends_with(
      "tidy: .prettierrc.json5: the override for `*.scss`: tidy has no `excludeFiles`\n"
    ),
    "{said}"
  );
  assert!(!config.contains("\"css\""), "{config}");
}

#[test]
fn translates_csharpier_exclusions_for_the_cli() {
  let rules =
    "\u{feff}# built files\nvendor/\n/Top.cs\n*.Copy.cs\nsrc/**/*.Temp.cs\nunsafe[12].cs\n";
  let folder = Folder::new("exclusions", &[(".csharpierignore", rules)]);
  let output = tidy(&["init"], &folder.0);
  let said = stderr(&output);
  assert!(output.status.success() && said.contains(".csharpierignore:6"), "{said}");
  let flags = ["**/vendor/**", "/Top.cs", "*.Copy.cs", "src/**/*.Temp.cs"];
  let mut args = vec!["up", ".", "--include", "*.cs"];
  for flag in flags {
    assert!(said.contains(&format!("--exclude '{flag}'")), "{said}");
    args.extend(["--exclude", flag]);
  }
  let paths = [
    "src/vendor/A.cs",
    "Top.cs",
    "src/X.Copy.cs",
    "src/X.Temp.cs",
    "src/sub/X.Temp.cs",
    "src/Top.cs",
  ];
  for path in paths {
    let file = folder.0.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "class C{}").unwrap();
  }
  let output = tidy(&args, &folder.0);
  assert!(output.status.success(), "{}", stderr(&output));
  for path in &paths[..5] {
    assert_eq!(folder.read(path), "class C{}", "{path}");
  }
  assert_ne!(folder.read("src/Top.cs"), "class C{}");
}

#[test]
fn migrates_whole_csharp_subtrees_with_last_match_winning() {
  let rules = r#"{"indentSize":4,"useTabs":true,"overrides":[
    {"files":"**/*.cs","formatter":"csharp","indentSize":8},
    {"files":"src/sub/**/*.cs","formatter":"csharp","printWidth":80},
    {"files":"src/**/*.cs","formatter":"CSharp","indentSize":2},
    {"files":"/src/lib/**/*.cs","formatter":"csharp","printWidth":120},
    {"files":"existing/**/*.cs","formatter":"csharp","indentSize":3},
    {"files":"../outside/**/*.cs","formatter":"csharp"},
    {"files":"src/*.cs","formatter":"csharp"}
  ]}"#;
  let folder = Folder::new("subtrees", &[(".csharpierrc", rules)]);
  for dir in ["src/sub", "src/lib", "existing"] {
    std::fs::create_dir_all(folder.0.join(dir)).unwrap();
  }
  std::fs::write(folder.0.join("existing/tidy.toml"), "# untouched").unwrap();
  let output = tidy(&["init", "--json"], &folder.0);
  let said = stderr(&output);
  assert!(output.status.success(), "{said}");
  for rule in ["existing/**/*.cs", "../outside/**/*.cs", "src/*.cs"] {
    assert!(said.contains(rule), "{said}");
  }
  assert!(!folder.0.join("src/sub/tidy.json").exists());
  assert!(!folder.0.join("existing/tidy.json").exists());
  assert_eq!(folder.read("existing/tidy.toml"), "# untouched");
  for (path, expected) in [
    ("tidy.json", serde_json::json!({"indent":8})),
    ("src/tidy.json", serde_json::json!({"indent":2})),
    ("src/lib/tidy.json", serde_json::json!({"width":120})),
  ] {
    let value: serde_json::Value = serde_json::from_str(&folder.read(path)).unwrap();
    assert_eq!(value["csharp"], expected);
  }
}

#[test]
fn validates_nested_csharp_options_before_writing() {
  let rules = r#"{"overrides":[{"files":"src/**/*.cs","formatter":"csharp","useTabs":3}]}"#;
  let folder = Folder::new("invalid-nested", &[(".csharpierrc", rules)]);
  std::fs::create_dir(folder.0.join("src")).unwrap();
  let output = tidy(&["init"], &folder.0);
  assert_eq!(output.status.code(), Some(2));
  assert!(!folder.0.join("tidy.jsonc").exists());
  assert!(!folder.0.join("src/tidy.jsonc").exists());
}
