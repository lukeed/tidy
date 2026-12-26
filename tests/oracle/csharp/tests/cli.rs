use std::path::PathBuf;
use std::process::{Command, Output};

struct Corpus(PathBuf);

impl Corpus {
  fn new(name: &str) -> Self {
    let root =
      std::env::temp_dir().join(format!("tidy-csharp-oracle-{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join("input")).unwrap();
    std::fs::create_dir_all(root.join("expected")).unwrap();
    Self(root)
  }

  fn run(&self, mode: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_csharp-oracle"))
      .args([mode, "input", "expected"])
      .current_dir(&self.0)
      .output()
      .unwrap()
  }
}

impl Drop for Corpus {
  fn drop(&mut self) {
    std::fs::remove_dir_all(&self.0).unwrap();
  }
}

#[test]
fn refuses_empty_missing_and_mismatching_corpora() {
  let corpus = Corpus::new("coverage");
  assert!(!corpus.run("files").status.success());
  std::fs::write(corpus.0.join("input/A.cs"), "class A{}").unwrap();
  assert!(!corpus.run("files").status.success());
  std::fs::write(corpus.0.join("expected/A.cs"), "class B { }\n").unwrap();
  assert!(!corpus.run("files").status.success());
  std::fs::write(corpus.0.join("expected/A.cs"), "class A { }\n").unwrap();
  let output = corpus.run("files");
  assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
  assert!(String::from_utf8_lossy(&output.stdout).contains("1 of 1 match"));
  let output = Command::new(env!("CARGO_BIN_EXE_csharp-oracle"))
    .args(["files", "missing", "expected"])
    .current_dir(&corpus.0)
    .output()
    .unwrap();
  assert!(!output.status.success());
}

#[test]
fn counts_reference_rejections() {
  let corpus = Corpus::new("rejections");
  std::fs::write(corpus.0.join("input/A.cs"), "class {").unwrap();
  std::fs::write(corpus.0.join("expected/A.cs.error"), "syntax error").unwrap();
  assert!(corpus.run("files").status.success());
  std::fs::write(corpus.0.join("input/A.cs"), "class A {}").unwrap();
  assert!(!corpus.run("files").status.success());
}

#[test]
fn missing_tree_is_not_a_passing_subset() {
  let corpus = Corpus::new("trees");
  std::fs::write(corpus.0.join("input/A.cs"), "class {").unwrap();
  std::fs::write(corpus.0.join("expected/A.cs.error"), "syntax error").unwrap();
  let run = || {
    Command::new(env!("CARGO_BIN_EXE_csharp-oracle"))
      .args(["trees", "expected", "input"])
      .current_dir(&corpus.0)
      .output()
      .unwrap()
  };
  assert!(run().status.success());
  std::fs::write(corpus.0.join("input/B.cs"), "class B {}").unwrap();
  assert!(!run().status.success());
}
