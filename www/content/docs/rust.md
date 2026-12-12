---
title: Rust API
summary: The tidy crate: format a string, reuse a formatter across files, and handle embedded code yourself.
group: API
order: 3
---

```toml [Cargo.toml]
[dependencies]
tidy = "2"
```

## format

```rust
use tidy::{Language, Options, embed::Verbatim};

let language = Language::file("App.vue").unwrap();
let output = tidy::format(source, language, &Options::default(), Some("App.vue"), &mut Verbatim)?;
```

```rust
pub fn format(
    text: &str,
    language: Language,
    options: &Options,
    path: Option<&str>,
    embed: &mut dyn Embed,
) -> Result<String, Error>
```

`path` is optional. It only decides details a name settles, such as whether a `.hbs` file is HTML. `Language::file` returns `None` for a name tidy does not format.

## Formatter

`format` allocates fresh buffers each call. Formatting many files reuses them:

```rust
use tidy::{Formatter, Language, Options, embed::Verbatim};

let mut formatter = Formatter::default();
let options = Options::default();

for path in paths {
    let source = std::fs::read_to_string(&path)?;
    let Some(language) = Language::file(&path) else { continue };
    let output = formatter.format(&source, language, &options, Some(&path), &mut Verbatim)?;
    std::fs::write(&path, output)?;
}
```

`Formatter::format` returns a `&str` borrowed from the formatter, so it is valid until the next call. That borrow is what makes the reuse possible; `tidy::format` copies it into a `String` for you.

A `Formatter` is not `Sync`. Give each thread its own.

## Options

`Options` holds every language's options. `Options::default()` is Prettier's defaults. `Shared` is the subset that applies to all of them:

```rust
use tidy::Options;

let mut options = Options::default();
options.share(&tidy::Shared { width: Some(100), ..Default::default() });
options.js.semi = false;
```

An options struct can gain fields in a minor release, so build one from its default, as above, not with every field written out.

To read a project's config instead, use `tidy::config`, which needs the `config` feature:

```toml [Cargo.toml]
[dependencies]
tidy = { version = "2", features = ["config"] }
```

```rust
use tidy::config::Resolver;

let resolver = Resolver::default();
let options = resolver.options(std::path::Path::new("src/app.ts"))?;
```

A `Resolver` looks at each folder once and is safe to share across threads, so one serves a whole walk.

## One language at a time

Each language is its own module, with its own `Options` and `format`:

```rust
let output = tidy::css::format(source, &tidy::css::Options::default(), &mut Verbatim)?;
```

The modules are `astro`, `csharp`, `css`, `dockerfile`, `graphql`, `handlebars`, `html`, `ini`, `js`, `json`, `markdown`, `mdx`, `svelte`, `toml`, `xml` and `yaml`. Use these when you know the language and want to skip the dispatch.

MDX uses `mdx::Formatter::format`, taking Markdown options, JavaScript options, and a fenced-code callback. The default `mdx` feature enables the native markdown-rs parser and the `js` feature. Builds with `default-features = false` only recognize `.mdx` when `mdx` is enabled.

## Tailwind CSS classes

`tidy::tailwind` sorts classes as `prettier-plugin-tailwindcss` does. Build a `Tailwind` once, from a style sheet or with Tailwind's own theme, and set a `Sort` on the options of each language:

```rust
use std::path::Path;
use std::sync::Arc;
use tidy::tailwind::{Names, Sort, Tailwind};

let tailwind = Arc::new(Tailwind::from_file(Path::new("src/app.css"))?); // or Tailwind::default()
let mut options = tidy::Options::default();
options.html.tailwind = Some(Sort::new(tailwind.clone()));
options.js.tailwind = Some(Sort { functions: Names::new(&["cn".into()]), ..Sort::new(tailwind) });

let classes = Sort::new(Arc::new(Tailwind::default())).sorted("p-4 m-2 flex"); // "m-2 flex p-4"
```

`Tailwind::from_file` needs the `config` feature, which reads files. `Tailwind::from_css` takes the style sheet's text and a function that loads its imports, so it works without a file system.

## Embedded code

The last argument implements `Embed`:

```rust
pub trait Embed {
    fn format(&mut self, request: Request<'_>) -> Option<String>;
}
```

`embed::Verbatim` leaves every embedded piece as written. A closure works too:

```rust
let mut embed = |request: tidy::embed::Request<'_>| {
    (request.lang == "scss").then(|| my_scss_formatter(request.code))
};
let output = tidy::format(source, language, &options, None, &mut embed)?;
```

tidy asks the hook first. `Request` has the code, its `lang` (`js`, `ts`, `css`, …), its `kind`, its `host` (`vue`, `ng`, `astro` or `svelte`, if any), whether it is an `attribute` value, and where it sits. Returning `None` declines: tidy then formats the piece itself if it knows the language and `format_embedded` is on, and leaves it as written if not.

## Errors

```rust
pub enum Error {
    Syntax { message: String, at: usize },
    TooDeep,
}
```

`at` is a byte offset into the input. `TooDeep` means the input nests deeper than the parser's stack allows, which is a guard against hostile input rather than something real code hits.

## Features

| Feature    | Default | What it adds                                                                                                                                        |
| ---------- | ------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `js`       | on      | oxc's parser, for JavaScript and TypeScript. Without it, scripts go to the embed hook instead.                                                      |
| `mdx`      | on      | `tidy::mdx`: MDX with markdown-rs and Oxc. It turns on `js`.                                                                                        |
| `astro`    | on      | `tidy::astro`: Astro components. It turns on `js`.                                                                                                  |
| `svelte`   | on      | `tidy::svelte`: Svelte components. It turns on `js`.                                                                                                |
| `csharp`   | on      | `tidy::csharp`: C#, as CSharpier formats it.                                                                                                        |
| `tailwind` | on      | `tidy::tailwind`: Tailwind CSS class sorting in markup, scripts and style sheets.                                                                   |
| `config`   | off     | `tidy::config`: reading `tidy.json`, `tidy.toml` and `.editorconfig`.                                                                               |
| `walk`     | off     | `tidy::walk`: a parallel walk that reads each file under some paths, works on it, and writes it back.                                               |
| `cli`      | off     | The `tidy` binary. It turns on `js`, `mdx`, `astro`, `svelte`, `csharp`, `tailwind`, `config` and `walk`. `cargo binstall tidy` installs its build. |

Markup, style sheets, data formats and Markdown are always built in. Turning `js` off makes the crate smaller and much faster to build:

```toml [Cargo.toml]
[dependencies]
tidy = { version = "2", default-features = false }
```

## The command

The same crate builds the `tidy` binary, behind its `cli` feature:

```sh
$ cargo install --git https://github.com/lukeed/tidy tidy --features cli
```
