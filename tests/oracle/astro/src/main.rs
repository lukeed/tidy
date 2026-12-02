//! Prints tidy's parse of Astro files for `tests/oracle/astro-parse.ts`: `dump < paths`, or `tsx <file>`.

use std::io::{BufRead, Write};

fn main() {
  let args: Vec<String> = std::env::args().skip(1).collect();
  match args.first().map(String::as_str) {
    Some("dump") => dump(),
    Some("tsx") => match tidy::bench::astro_tsx(&read(&args[1])) {
      Ok(tsx) => println!("{tsx}"),
      Err(error) => println!("ERROR {error}"),
    },
    _ => eprintln!("usage: dump < paths | tsx <file>"),
  }
}

fn read(path: &str) -> String {
  std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn dump() {
  let mut out = std::io::stdout().lock();
  for path in std::io::stdin().lock().lines().map_while(Result::ok) {
    let dump = tidy::bench::astro_dump(&read(&path));
    write!(out, "\0{path}\n{dump}").ok();
  }
}

