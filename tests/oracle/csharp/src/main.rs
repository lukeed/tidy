//! Compares tidy's C# parser with Roslyn 5.12.0, and its printer with CSharpier 1.4.2, with what the Roslyn oracle in
//! `roslyn/` writes. Build those first:
//!
//!   cd roslyn && dotnet run -c Release -- tree <trees> <folder>
//!   cd roslyn && dotnet run -c Release -- format <expected> --tabs=auto <folder>
//!
//! Then:
//!
//!   cargo run --release -- trees [--show=n] <trees> <folder>
//!     parses each file of <folder> that has a tree in <trees>, and compares tidy's tree with Roslyn's
//!   cargo run --release -- print [--show=n] <trees> <expected>
//!     prints each of Roslyn's trees with tidy's printer, once, and compares it with CSharpier's output
//!   cargo run --release -- fixtures [--show=n] <trees>
//!     prints Roslyn's trees of CSharpier's tests, in crates/tidy/tests/fixtures/csharp, and compares them with the
//!     tests' expected outputs
//!   cargo run --release -- files [--show=n] [--tabs=auto] <folder> <expected>
//!     formats each file of <folder> with tidy, and compares the output with CSharpier's
//!   cargo run --release -- doc <tree>
//!     prints tidy's doc of a tree, as the oracle's `doc` command prints CSharpier's
//!
//! <trees> and <expected> mirror <folder>: `a/b.cs` has `a/b.cs.tree` and `a/b.cs`.

use std::path::{Path, PathBuf};
use tidy::csharp::{Options, bench};

fn main() -> std::process::ExitCode {
  match run() {
    Ok(()) => std::process::ExitCode::SUCCESS,
    Err(error) => {
      eprintln!("{error}");
      std::process::ExitCode::FAILURE
    }
  }
}

fn run() -> Result<(), String> {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let (mut show, mut tabs_auto, mut paths) = (3usize, false, Vec::new());
  for arg in args.iter().skip(1) {
    if let Some(value) = arg.strip_prefix("--show=") {
      show = value.parse().map_err(|_| "--show needs a nonnegative integer")?;
    } else if arg == "--tabs=auto" {
      tabs_auto = true;
    } else if arg.starts_with("--") {
      return Err(format!("unknown option: {arg}"));
    } else {
      paths.push(arg);
    }
  }
  let count = match args.first().map(String::as_str) {
    Some("trees" | "print" | "files") => 2,
    Some("fixtures" | "doc") => 1,
    _ => return Err("usage: trees <trees> <folder> | print <trees> <expected> | fixtures <trees> | files <folder> <expected> | doc <tree>".into()),
  };
  if paths.len() != count {
    return Err(format!("{} needs {count} paths", args[0]));
  }
  match args.first().map(String::as_str) {
    Some("trees") => trees(Path::new(paths[0]), Path::new(paths[1]), show),
    Some("print") => print(Path::new(paths[0]), Path::new(paths[1]), show),
    Some("fixtures") => fixtures(Path::new(paths[0]), show),
    Some("files") => files(Path::new(paths[0]), Path::new(paths[1]), tabs_auto, show),
    Some("doc") => {
      let dump = read(Path::new(paths[0]))?;
      print!("{}", bench::doc_dump(&dump)?);
      Ok(())
    }
    _ => unreachable!(),
  }
}

/// The files under `dir` whose names end with `extension`, sorted.
fn walk(dir: &Path, extension: &str) -> Result<Vec<PathBuf>, String> {
  let mut out = Vec::new();
  let mut stack = vec![dir.to_path_buf()];
  while let Some(dir) = stack.pop() {
    let entries = std::fs::read_dir(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for entry in entries {
      let entry = entry.map_err(|error| format!("{}: {error}", dir.display()))?;
      if entry.file_type().map_err(|error| error.to_string())?.is_symlink() {
        continue;
      }
      let path = entry.path();
      if path.is_dir() {
        stack.push(path);
      } else if path.to_string_lossy().ends_with(extension) {
        out.push(path);
      }
    }
  }
  out.sort();
  Ok(out)
}

fn read(path: &Path) -> Result<String, String> {
  let text = read_raw(path)?;
  Ok(text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text))
}

/// The text of a file with its byte order mark, as the command lines read it.
fn read_raw(path: &Path) -> Result<String, String> {
  let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
  if bytes.starts_with(&[0xff, 0xfe, 0, 0]) || bytes.starts_with(&[0, 0, 0xfe, 0xff]) {
    let little = bytes[0] == 0xff;
    let (chunks, remainder) = bytes[4..].as_chunks::<4>();
    if !remainder.is_empty() {
      return Err(format!("{}: incomplete UTF-32 code unit", path.display()));
    }
    return chunks
      .iter()
      .map(|&unit| {
        let value = if little { u32::from_le_bytes(unit) } else { u32::from_be_bytes(unit) };
        char::from_u32(value).ok_or_else(|| format!("{}: invalid UTF-32 scalar", path.display()))
      })
      .collect();
  }
  // Roslyn's File.ReadAllText decodes the BOM-marked UTF-16 upstream fixture before parsing it.
  if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
    let little = bytes[0] == 0xff;
    let (chunks, remainder) = bytes[2..].as_chunks::<2>();
    if !remainder.is_empty() {
      return Err(format!("{}: incomplete UTF-16 code unit", path.display()));
    }
    return char::decode_utf16(
      chunks.iter().map(
        |&pair| {
          if little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) }
        },
      ),
    )
    .collect::<Result<String, _>>()
    .map_err(|error| format!("{}: {error}", path.display()));
  }
  String::from_utf8(bytes).map_err(|error| format!("{}: {error}", path.display()))
}

/// Where two texts first differ, with some lines of context.
fn diff(expected: &str, actual: &str) -> String {
  let (a, b): (Vec<&str>, Vec<&str>) = (expected.lines().collect(), actual.lines().collect());
  let at = a.iter().zip(&b).position(|(a, b)| a != b).unwrap_or(a.len().min(b.len()));
  let from = at.saturating_sub(3);
  let mut out = String::new();
  for line in a.iter().take(at + 4).skip(from) {
    out.push_str(&format!("    - {line}\n"));
  }
  for line in b.iter().take(at + 4).skip(from) {
    out.push_str(&format!("    + {line}\n"));
  }
  format!("  line {}:\n{out}", at + 1)
}

struct Tally {
  name: &'static str,
  passed: usize,
  failed: Vec<String>,
  show: usize,
}

impl Tally {
  fn new(name: &'static str, show: usize) -> Self {
    Tally { name, passed: 0, failed: Vec::new(), show }
  }

  fn check(&mut self, path: &Path, expected: &str, actual: Result<String, String>) {
    match actual {
      Ok(actual) if actual == expected => self.passed += 1,
      Ok(actual) => {
        if self.failed.len() < self.show {
          eprintln!("{}\n{}", path.display(), diff(expected, &actual));
        }
        self.failed.push(path.display().to_string());
      }
      Err(error) => {
        if self.failed.len() < self.show {
          eprintln!("{}\n  error: {error}", path.display());
        }
        self.failed.push(path.display().to_string());
      }
    }
  }

  fn report(&self) -> Result<(), String> {
    let total = self.passed + self.failed.len();
    println!("{}: {} of {total} match", self.name, self.passed);
    if !self.failed.is_empty() && self.failed.len() <= 40 {
      for path in &self.failed {
        println!("  {path}");
      }
    }
    if total == 0 {
      Err(format!("{}: no cases compared", self.name))
    } else if !self.failed.is_empty() {
      Err(format!("{}: {} cases failed", self.name, self.failed.len()))
    } else {
      Ok(())
    }
  }
}

fn trees(trees: &Path, folder: &Path, show: usize) -> Result<(), String> {
  let mut tally = Tally::new("trees", show);
  for source in sources(folder)? {
    let output = trees.join(source.strip_prefix(folder).unwrap());
    let text = read(&source)?;
    let actual = bench::parse_dump(&text).map_err(|error| format!("{error:?}"));
    let error = suffix(&output, ".error");
    if error.is_file() {
      read(&error)?;
      tally.check(
        &source,
        "",
        match actual {
          Ok(_) => Err("tidy parses it, but Roslyn doesn't".into()),
          Err(_) => Ok(String::new()),
        },
      );
    } else {
      tally.check(&source, &read(&suffix(&output, ".tree"))?, actual);
    }
  }
  tally.report()
}

fn print(trees: &Path, expected: &Path, show: usize) -> Result<(), String> {
  let mut tally = Tally::new("print", show);
  for tree in walk(trees, ".tree")? {
    let relative = tree.strip_prefix(trees).unwrap();
    let output = expected.join(relative.to_string_lossy().strip_suffix(".tree").unwrap());
    let (dump, expected) = (read(&tree)?, read(&output)?);
    let tabs = output.file_stem().is_some_and(|it| it.to_string_lossy().ends_with("_Tabs"));
    let options = Options { tabs, ..Options::default() };
    tally.check(&output, &expected, bench::print_dump(&dump, &options));
  }
  tally.report()
}

fn fixtures(trees: &Path, show: usize) -> Result<(), String> {
  let fixtures =
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../crates/tidy/tests/fixtures/csharp");
  let mut tally = Tally::new("fixtures", show);
  for source in sources(&fixtures)? {
    let name = source.file_stem().unwrap().to_string_lossy();
    let tree = suffix(&trees.join(source.strip_prefix(&fixtures).unwrap()), ".tree");
    let expected = fixtures.join(format!("{name}.expected.test"));
    let expected = if expected.exists() { expected } else { fixtures.join(format!("{name}.test")) };
    let (dump, expected_text) = (read(&tree)?, read(&expected)?);
    let options = Options { tabs: name.ends_with("_Tabs"), ..Options::default() };
    tally.check(&expected, &expected_text, bench::format_dump(&dump, &options));
  }
  tally.report()
}

fn files(folder: &Path, expected: &Path, tabs_auto: bool, show: usize) -> Result<(), String> {
  let mut tally = Tally::new("files", show);
  for source in sources(folder)? {
    let relative = source.strip_prefix(folder).unwrap();
    let output = expected.join(relative);
    let text = read_raw(&source)?;
    let tabs =
      tabs_auto && source.file_stem().is_some_and(|it| it.to_string_lossy().ends_with("_Tabs"));
    let options = Options { tabs, ..Options::default() };
    let actual = tidy::csharp::format(&text, &options).map_err(|error| format!("{error:?}"));
    let rejected = suffix(&output, ".error");
    if rejected.is_file() {
      // A reference rejection is a case too, never a missing expected output to skip.
      read(&rejected)?;
      tally.check(
        &source,
        "",
        match actual {
          Err(_) => Ok(String::new()),
          Ok(_) => Err("tidy formats it, but CSharpier rejects it".into()),
        },
      );
    } else {
      tally.check(&source, &read_raw(&output)?, actual);
    }
  }
  tally.report()
}

fn suffix(path: &Path, suffix: &str) -> PathBuf {
  let mut name = path.as_os_str().to_os_string();
  name.push(suffix);
  PathBuf::from(name)
}

fn sources(folder: &Path) -> Result<Vec<PathBuf>, String> {
  let mut sources = walk(folder, ".cs")?;
  sources.extend(walk(folder, ".test")?.into_iter().filter(|it| {
    let name = it.to_string_lossy();
    !name.ends_with(".expected.test") && !name.ends_with(".actual.test")
  }));
  Ok(sources)
}
