//! Prints tidy's parse of Astro files, and formats them, for `tests/oracle/astro-parse.ts` and `astro.ts`.

use std::io::{BufRead, Write};

fn main() {
  let args: Vec<String> = std::env::args().skip(1).collect();
  match args.first().map(String::as_str) {
    Some("dump") => each(|text, _| tidy::bench::astro_dump(text)),
    Some("format") => each(|text, options| format(text, options)),
    Some("twice") => each(|text, options| {
      let once = format(text, options);
      match once.starts_with("ERROR") {
        true => once,
        false => format(&once, options),
      }
    }),
    Some("fuzz") => fuzz(args.get(1).and_then(|it| it.parse().ok()).unwrap_or(20)),
    Some("tsx") => match tidy::bench::astro_tsx(&read(&args[1])) {
      Ok(tsx) => println!("{tsx}"),
      Err(error) => println!("ERROR {error}"),
    },
    _ => eprintln!("usage: dump < paths | format < paths | twice < paths | tsx <file>"),
  }
}

fn format(text: &str, options: &serde_json::Value) -> String {
  let mut embed = tidy::embed::Verbatim;
  match tidy::astro::format(text, &astro_options(options), &mut embed) {
    Ok(formatted) => formatted,
    Err(error) => format!("ERROR {error}\n"),
  }
}

fn read(path: &str) -> String {
  std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// Each line of stdin is a path, then a tab and Prettier's options as JSON.
fn each(run: impl Fn(&str, &serde_json::Value) -> String) {
  let mut out = std::io::stdout().lock();
  for line in std::io::stdin().lock().lines().map_while(Result::ok) {
    let (path, options) = line.split_once('\t').unwrap_or((&line, "{}"));
    let options = serde_json::from_str(options).unwrap_or_default();
    let result = run(&read(path), &options);
    write!(out, "\0{path}\n{result}").ok();
  }
}

/// tidy's options for Prettier's `options`.
fn astro_options(options: &serde_json::Value) -> tidy::astro::Options {
  let get = |name: &str| options.get(name);
  let flag = |name: &str| get(name).and_then(serde_json::Value::as_bool);
  let number = |name: &str| get(name).and_then(serde_json::Value::as_u64).map(|it| it as usize);
  let string = |name: &str| get(name).and_then(serde_json::Value::as_str);
  let mut js = tidy::js::Options::default();
  js.semi = flag("semi").unwrap_or(true);
  js.single_quote = flag("singleQuote").unwrap_or(false);
  js.jsx_single_quote = flag("jsxSingleQuote").unwrap_or(false);
  js.bracket_spacing = flag("bracketSpacing").unwrap_or(true);
  js.jsdoc = false;
  js.arrow_parens = match string("arrowParens") {
    Some("avoid") => tidy::js::ArrowParens::Avoid,
    _ => tidy::js::ArrowParens::Always,
  };
  js.quote_props = match string("quoteProps") {
    Some("consistent") => tidy::json::QuoteProps::Consistent,
    Some("preserve") => tidy::json::QuoteProps::Preserve,
    _ => tidy::json::QuoteProps::AsNeeded,
  };
  js.trailing_comma = match string("trailingComma") {
    Some("none") => tidy::js::TrailingComma::None,
    Some("es5") => tidy::js::TrailingComma::Es5,
    _ => tidy::js::TrailingComma::All,
  };
  tidy::astro::Options {
    width: number("printWidth").unwrap_or(80),
    tab_width: number("tabWidth").unwrap_or(2),
    tabs: flag("useTabs").unwrap_or(false),
    whitespace: match string("htmlWhitespaceSensitivity") {
      Some("strict") => tidy::Whitespace::Strict,
      Some("ignore") => tidy::Whitespace::Ignore,
      _ => tidy::Whitespace::Auto,
    },
    bracket_same_line: flag("bracketSameLine").unwrap_or(false),
    single_attribute_per_line: flag("singleAttributePerLine").unwrap_or(false),
    format_embedded: string("embeddedLanguageFormatting") != Some("off"),
    shorthand: flag("astroAllowShorthand"),
    front_matter: !flag("astroSkipFrontmatter").unwrap_or(false),
    compress: match get("astroCompressHTML") {
      Some(serde_json::Value::String(mode)) if mode == "html" => tidy::astro::Compress::Html,
      Some(serde_json::Value::String(mode)) if mode == "none" => tidy::astro::Compress::None,
      Some(serde_json::Value::Bool(true)) => tidy::astro::Compress::Html,
      Some(serde_json::Value::Bool(false)) => tidy::astro::Compress::None,
      _ => tidy::astro::Compress::Jsx,
    },
    js,
    ..tidy::astro::Options::default()
  }
}

/// Formats each file of stdin cut and changed at random places, and prints the inputs that panic.
fn fuzz(count: usize) {
  let pieces = [
    "<", ">", "{", "}", "\"", "'", "`", "---", "<!--", "-->", "/", "=", "\n", "<script>", "</", "é",
  ];
  let mut seed = 0x2545_f491_4f6c_dd1d_u64;
  let mut random = move |below: usize| {
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    (seed % below.max(1) as u64) as usize
  };
  std::panic::set_hook(Box::new(|_| {}));
  let (mut runs, mut panics) = (0, 0);
  for path in std::io::stdin().lock().lines().map_while(Result::ok) {
    let text = read(&path);
    for _ in 0..count {
      let boundary = |at: usize| (0..=at).rev().find(|it| text.is_char_boundary(*it)).unwrap_or(0);
      let (a, b) = (boundary(random(text.len() + 1)), boundary(random(text.len() + 1)));
      let (a, b) = (a.min(b), a.max(b));
      let input = match random(3) {
        0 => text[..a].to_owned(),
        1 => format!("{}{}{}", &text[..a], pieces[random(pieces.len())], &text[a..]),
        _ => format!("{}{}", &text[..a], &text[b..]),
      };
      for compress in [tidy::astro::Compress::Jsx, tidy::astro::Compress::Html] {
        runs += 1;
        let options = tidy::astro::Options { compress, ..tidy::astro::Options::default() };
        let result = std::panic::catch_unwind(|| {
          tidy::astro::format(&input, &options, &mut tidy::embed::Verbatim)
        });
        if result.is_err() {
          panics += 1;
          if panics <= 5 {
            println!("panic in {path}: {input:?}");
          }
        }
      }
    }
  }
  println!("{runs} runs, {panics} panics");
}
