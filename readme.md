# tidy

> Prettier's style, at native speed.

tidy is a code formatter written in Rust. It's a single binary that prints what Prettier prints for every language below. It does not delegate to Node, but there's a Node binding if you want one.

It's _fast_.<br>On a 12,000-file corpus of every language (except XML), tidy checks everything in 280ms. bun fmt takes 569ms. oxfmt 1.2s. Prettier 18.5s.

- **Matches Prettier**<br>100% of 3,906 JavaScript files and 3,308 of 3,309 TypeScript files in the bench corpus (with JSDoc formatting off)
- **Formats the code inside your code**<br>styles and scripts in HTML, Vue, Astro and Svelte, Markdown code blocks and front matter, CSS, GraphQL, HTML and Markdown in JS templates
- **Sorts Tailwind CSS classes**<br>as prettier-plugin-tailwindcss does, in markup, JSX and `@apply`, with no JavaScript: it reads your theme from your style sheet
- **Configurable, if needed**<br>Reads `tidy.json`, `tidy.jsonc` or `tidy.toml`, plus `.editorconfig`
- **Stable JS and TS output**<br>where Prettier's output would change on its next run, tidy prints where it settles, so `tidy check` stays green in CI

## Languages

| Language                                     | Style                    |
| -------------------------------------------- | ------------------------ |
| JavaScript, TypeScript, JSX                  | Prettier                 |
| HTML, Vue, Handlebars, MJML                  | Prettier                 |
| Astro                                        | `prettier-plugin-astro`  |
| Svelte                                       | `prettier-plugin-svelte` |
| CSS, SCSS, Less                              | Prettier                 |
| Sass                                         | tidy's SCSS style        |
| JSON, JSONC, JSON5                           | Prettier                 |
| YAML, GraphQL, Markdown                      | Prettier                 |
| XML, SVG                                     | `@prettier/plugin-xml`   |
| TOML                                         | taplo                    |
| Dockerfiles                                  | dprint-plugin-dockerfile |
| INI, `.editorconfig`, `.npmrc`, `.gitconfig` | `prettier-plugin-ini`    |

## Install

```sh
$ cargo binstall tidy    # command, from the release's prebuilt archive
$ cargo add tidy         # library
$ bun add tidyrs         # Node binding
```

The command is the crate's `cli` feature, which is off by default. To build it from source, use `cargo install tidy --features cli`. See [Install](https://tidy.lukeed.com/docs/install/) for the install script and the prebuilt archives.

## Usage

```sh
# list what isn't formatted below here; exits 1 if any
$ tidy check

# rewrite it all in place
$ tidy up

# or name the paths
$ tidy up src tests
```

`up` and `check` take this folder when you name none, or stdin with `--stdin`. Run `tidy --help` for every flag.

### Config

Each file uses the nearest `tidy.json`, `tidy.jsonc` or `tidy.toml`, on top of `.editorconfig`. `tidy init` writes one for you, and if you've got a Prettier or oxfmt config, it migrates that instead. Shared keys apply everywhere, and a language section overrides them:

```json
{
  "width": 100,
  "js": { "semi": false, "quote": "single" },
  "markdown": { "wrap": "always" }
}
```

### Node

```js
import { format, check } from "tidyrs";

let output = format("<p   >hi</p>", { filepath: "index.html" });
//=> "<p>hi</p>\n"

check(output, { filepath: "index.html" });
//=> true
```

### Rust

```rust
use tidy::{Language, Options, embed::Verbatim};

let language = Language::file("App.vue").unwrap();
let output = tidy::format(source, language, &Options::default(), Some("App.vue"), &mut Verbatim)?;
```

## Development

[hk](https://hk.jdx.dev) runs the formatters, as a git hook and in CI. `hk.pkl` declares the steps; install the hook once per clone:

```sh
$ mise install
$ hk install
```

`mise.toml` pins the tools. [mbx](https://mr-boxington.jdx.dev) caches compiler output in one store, so building one worktree warms the next; it wraps `cargo` through mise, which needs mise's wrapper directory ahead of `~/.cargo/bin` on your `PATH`.

A commit then formats what it staged, with tidy itself, and stages the result. To run the same steps by hand:

```sh
$ mise run ci     # everything CI runs
$ mise run fix    # format, and apply the lints that can be fixed
```

### Editors

Each editor has its own version. Preview a release from the root:

```sh
$ bunx bump minor --cwd editors/vscode --dryrun
$ bunx bump minor --cwd editors/nvim --dryrun
```

Run the command for one editor without `--dryrun` to commit and tag it. Push that tag by name. A `vscode@<version>` tag publishes to the VS Code Marketplace and Open VSX. Neovim users can pin an `nvim@<version>` tag directly. The private `editors/nvim/package.json` holds the version for bump. There's no npm package.

For a standalone Neovim download, run `mise run package:nvim` at the tag. It tests the plugin and packs `target/tidy.nvim.tar.gz`. If you attach it to a GitHub release, use `--latest=false` to keep the CLI as the latest release.

When you add a language, give it a row in `editors/cases.json`: the VS Code language ID, Neovim filetype and an input that needs formatting. Run `mise run editor:files` to refresh the file names, then `mise run test:vscode` and `mise run test:nvim` to check both editors against the CLI.

### Profile-guided builds

Profile-guided optimization (PGO) is opt-in. The first build trains on a temporary copy of tidy's own files. The second build runs without profiling code. Ordinary `cargo build` and the bindings skip training.

To compare builds on macOS or Linux, install `hyperfine` 2 and run:

```sh
$ mise x -- rustup component add llvm-tools
$ mise run bench:ab -- --pgo --rev origin/main /path/to/project
```

This builds both versions and times `tidy check`. The project you time isn't part of training. Omit `--pgo` to compare just the source changes. To build the optimized CLI alone, run `mise run build:pgo`. The binary is at `target/<host>/release/tidy`.

## Benchmarks

Every tool checks every file of each corpus, using all cores, on an M1 Max. Times are the mean of both run orders. **Embedded code is excluded** so that every tool does the same amount of work.

| Corpus          |  Files |       tidy | bun fmt |    oxfmt |   dprint |  Prettier |
| --------------- | -----: | ---------: | ------: | -------: | -------: | --------: |
| JavaScript      |  3,906 |  **78 ms** |  100 ms |   123 ms |          |  8,528 ms |
| TypeScript      |  3,309 |  **58 ms** |   85 ms |    96 ms |          |  7,523 ms |
| JSON            |  4,569 |  **86 ms** |  149 ms |   114 ms |   323 ms |  3,528 ms |
| CSS             |    300 | **7.2 ms** |   35 ms |    47 ms |    25 ms |    654 ms |
| SCSS            |    101 | **4.6 ms** |   32 ms |    46 ms |    11 ms |    340 ms |
| Less            |    396 | **9.7 ms** |   37 ms |    48 ms |    58 ms |  1,491 ms |
| HTML            |    151 | **6.4 ms** |   34 ms |   237 ms |    14 ms |    327 ms |
| Vue             |    230 | **7.3 ms** |   34 ms |   435 ms |   205 ms |    684 ms |
| Astro           |  1,772 |  **37 ms** |         |   667 ms |   108 ms |  1,738 ms |
| Handlebars      |     57 | **3.7 ms** |   30 ms |   201 ms |          |    279 ms |
| Markdown        |  2,834 |  **37 ms** |   71 ms |    80 ms |   188 ms |  6,618 ms |
| YAML            |    435 |  **24 ms** |   35 ms |    46 ms |   104 ms |  1,271 ms |
| TOML            |    375 | **8.6 ms** |   36 ms |    49 ms |    22 ms |           |
| GraphQL         |  2,511 |  **37 ms** |   63 ms |    72 ms |   271 ms |  1,988 ms |
| XML             |  6,784 | **130 ms** |         |          |   616 ms |  6,017 ms |
| Dockerfiles     |     25 | **3.6 ms** |         |          |   3.7 ms |    458 ms |
| INI             |     75 | **3.7 ms** |         |          |          |    147 ms |
| **All but XML** | 12,071 | **280 ms** |  569 ms | 1,232 ms | 3,474 ms | 18,548 ms |

The total leaves out Astro, which bun fmt formats only through Prettier, so the bench does not run bun fmt on it.

On 3,884 Svelte files, with their scripts and style sheets, tidy checks them in 71 ms, rsvelte in 102 ms, bun fmt in 113 ms, dprint in 537 ms, oxfmt in 4.2 s and Prettier in 13.5 s. tidy also prints Prettier's output on more of them than any other tool: 3,866 (99.5%), against 3,840 for rsvelte, 3,592 for bun fmt and 3,580 for oxfmt. Each of the other 18 is a fix, where Prettier wraps past the width or changes the text in a `<pre>`. See [`bench/results/format/svelte.md`](https://github.com/lukeed/tidy/blob/main/bench/results/format/svelte.md).

With embedded code formatted too, the gap grows: on all but XML, tidy takes 286 ms, bun fmt 609 ms, oxfmt 2.4 s, and Prettier 30.9 s.

The full tables, with one-thread times, Biome, taplo, yamlfmt, lightningcss and oxc's CSS formatter, are in [`bench/results/format`](https://github.com/lukeed/tidy/tree/main/bench/results/format). The scripts are [`bench/run.ts`](https://github.com/lukeed/tidy/blob/main/bench/run.ts) and [`bench/js.ts`](https://github.com/lukeed/tidy/blob/main/bench/js.ts).

## Differences from Prettier

tidy prints something else on purpose in a few places: where Prettier's output changes what your code means, where it would change again on the next run, and a few choices, like formatting JSDoc comments by default, as `prettier-plugin-jsdoc` does. Turn that off with `"js": { "jsdoc": false }`. Each case is listed, with an example, in [`docs/deviations.md`](https://github.com/lukeed/tidy/blob/main/docs/deviations.md).

## Credits

tidy ports a lot of great work: Prettier, Biome, oxc, Bun's Rust ports, taplo, dprint, and more. See [`docs/credits.md`](https://github.com/lukeed/tidy/blob/main/docs/credits.md) for all of them.

## License

MIT © [Luke Edwards](https://lukeed.com)
