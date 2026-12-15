//! Formats C# files that are already in memory with tidy, with no process to start and no files to read or write: what
//! `bench/csharp/csharpier` does for CSharpier, so the two compare formatter to formatter.
//!
//!   csharp-bench <paths...> [--runs <n>] [--threads <n,...>]
//!   csharp-bench --cli <tidy> <paths...> [--include <glob>] [--exclude <glob>] [--include-generated] [--hidden]
//!
//! It reads every `.cs` file under the paths, formats them all once to warm up, and then, for each count of threads,
//! formats them `--runs` times. Each worker takes the next file and keeps one `csharp::Formatter`, as `tidy check`
//! does. It prints a line of JSON: the files, their bytes, how many tidy rejects, and the best and median time of
//! each count of threads, in milliseconds.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use tidy::csharp::{Formatter, Options};

fn main() {
  let mut args: Vec<String> = std::env::args().skip(1).collect();
  let mut option = |name: &str| {
    let at = args.iter().position(|arg| arg == name)?;
    args.drain(at..at + 2).nth(1)
  };
  let runs = option("--runs").map(|it| it.parse::<usize>().expect("a run count")).unwrap_or(5);
  let threads: Vec<usize> = match option("--threads") {
    Some(list) => list.split(',').map(|it| it.parse().expect("a thread count")).collect(),
    None => vec![1, std::thread::available_parallelism().map_or(1, |count| count.get())],
  };
  let cli = option("--cli");
  let mut flags = Vec::new();
  for flag in ["--include", "--exclude"] {
    while let Some(value) = option(flag) {
      flags.extend([flag.to_owned(), value]);
    }
  }
  for flag in ["--include-generated", "--hidden"] {
    if let Some(at) = args.iter().position(|it| it == flag) {
      flags.push(args.remove(at));
    }
  }
  assert!(runs > 0 && !threads.is_empty() && threads.iter().all(|&count| count > 0));
  assert!(!args.is_empty(), "name at least one corpus");
  if let Some(cli) = cli {
    command(&cli, &args, &flags, runs, &threads);
    return;
  }
  assert!(flags.is_empty(), "file selection flags need --cli");
  let mut texts = Vec::new();
  for arg in &args {
    read(Path::new(arg), &mut texts);
  }
  let bytes: usize = texts.iter().map(String::len).sum();
  assert!(!texts.is_empty(), "no UTF-8 .cs files in the corpus");
  let options = Options::default();
  let rejects = pass(&texts, &options, 1);
  let mut results = Vec::new();
  for &count in &threads {
    let mut times: Vec<f64> = (0..runs)
      .map(|_| {
        let start = Instant::now();
        pass(&texts, &options, count);
        start.elapsed().as_secs_f64() * 1000.0
      })
      .collect();
    times.sort_by(f64::total_cmp);
    results.push(serde_json::json!({
      "threads": count,
      "best": times[0],
      "median": times[times.len() / 2],
    }));
  }
  let report = serde_json::json!({
    "files": texts.len(),
    "bytes": bytes,
    "rejects": rejects,
    "results": results,
  });
  println!("{report}");
}

/// Includes process startup, discovery, config resolution and disk decoding. Neither command writes files.
fn command(cli: &str, paths: &[String], flags: &[String], runs: usize, threads: &[usize]) {
  let mut results = Vec::new();
  for count in threads {
    let pass = || {
      let output = std::process::Command::new(cli)
        .arg("check")
        .args(paths)
        .args(flags)
        .args(["--threads", &count.to_string()])
        .output()
        .expect("run tidy");
      assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "tidy failed: {}",
        String::from_utf8_lossy(&output.stderr)
      );
      std::hint::black_box(output);
    };
    pass();
    let mut times: Vec<_> = (0..runs)
      .map(|_| {
        let start = Instant::now();
        pass();
        start.elapsed().as_secs_f64() * 1000.0
      })
      .collect();
    times.sort_by(f64::total_cmp);
    results.push(serde_json::json!({
      "threads": count,
      "best": times[0],
      "median": times[times.len() / 2],
    }));
  }
  println!(
    "{}",
    serde_json::json!({ "mode": "cli", "paths": paths, "flags": flags, "results": results })
  );
}

/// Formats every text once on `threads` workers, and returns how many failed to format.
fn pass(texts: &[String], options: &Options, threads: usize) -> usize {
  let next = AtomicUsize::new(0);
  let rejects = AtomicUsize::new(0);
  std::thread::scope(|scope| {
    for _ in 0..threads.clamp(1, texts.len().max(1)) {
      scope.spawn(|| {
        let mut formatter = Formatter::default();
        while let Some(text) = texts.get(next.fetch_add(1, Ordering::Relaxed)) {
          if std::hint::black_box(formatter.format(text, options)).is_err() {
            rejects.fetch_add(1, Ordering::Relaxed);
          }
        }
      });
    }
  });
  rejects.into_inner()
}

/// Reads the `.cs` files under `path`, in a stable order.
fn read(path: &Path, texts: &mut Vec<String>) {
  if path.is_file() {
    if path.extension().is_some_and(|it| it == "cs")
      && let Ok(text) = std::fs::read_to_string(path)
    {
      texts.push(text);
    }
    return;
  }
  let Ok(entries) = std::fs::read_dir(path) else { return };
  let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
  paths.sort();
  for path in paths {
    read(&path, texts);
  }
}
