---
title: Comparison
summary: tidy next to Prettier, Biome, oxfmt and dprint, on output, languages and speed.
group: About
order: 3
---

Five other formatters cover much of the same ground: Prettier, Biome, oxfmt, dprint and `bun fmt`. The difference that matters most is whether the output is Prettier's.

## At a glance

|                  | tidy     | Prettier   | Biome   | oxfmt             | dprint  |
| ---------------- | -------- | ---------- | ------- | ----------------- | ------- |
| Output           | Prettier | Prettier   | its own | close to Prettier | its own |
| Written in       | Rust     | JavaScript | Rust    | Rust              | Rust    |
| Runtime needed   | none     | Node       | none    | none              | none    |
| Plugins          | none     | many       | none    | none              | many    |
| Also lints       | no       | no         | yes     | no                | no      |
| JS, TS, JSX      | yes      | yes        | yes     | yes               | plugin  |
| CSS, SCSS, Less  | yes      | yes        | yes     | yes               | plugin  |
| Sass             | yes      | no         | no      | no                | plugin  |
| HTML, Vue        | yes      | yes        | partial | partial           | plugin  |
| Astro            | yes      | plugin     | partial | plugin            | plugin  |
| Svelte           | yes      | plugin     | partial | plugin            | plugin  |
| Markdown         | yes      | yes        | yes     | yes               | plugin  |
| YAML             | yes      | yes        | partial | yes               | plugin  |
| JSON, JSONC      | yes      | yes        | yes     | yes               | plugin  |
| TOML             | yes      | plugin     | no      | yes               | plugin  |
| XML, SVG         | yes      | plugin     | no      | no                | plugin  |
| Dockerfile       | yes      | plugin     | no      | no                | plugin  |
| INI              | yes      | plugin     | no      | no                | no      |
| GraphQL          | yes      | yes        | yes     | yes               | plugin  |
| Tailwind classes | yes      | plugin     | partial | yes               | plugin  |

In Prettier's column, "plugin" is a separate package you install and register. dprint formats every language through a plugin.

`bun fmt` is the formatter built into [Bun](https://bun.sh), the JavaScript runtime, so it needs Bun to run. Bun's docs say it prints the same output as Prettier. It's in the speed tables below, and tidy's HTML, Handlebars, CSS and JavaScript start from its Rust ports (see [Credits](/docs/credits/)).

## On output

tidy prints the same bytes as Prettier, and that's checked: tidy's oracle scripts run Prettier over a 12,000-file corpus and compare byte for byte. The places where tidy prints something else are listed in [Deviations](/docs/deviations/), each with a reason.

"Close to Prettier" is a different claim. oxfmt aims at Prettier's style and differs in enough places that switching produces a diff. Biome and dprint do not aim at it at all.

If you have no formatting to keep, any of these will do. If you do, compare this first.

## On languages

tidy puts in one binary what Prettier needs six plugins for: Astro, Svelte, XML, TOML, Dockerfiles and INI. Biome and oxfmt cover the JavaScript and style sheet core well, and little beyond it.

Prettier's plugins also reach Java, PHP, Solidity and more. tidy has no plugin system and won't get one, so its languages are the ones in the binary.

## On linting

Biome is a formatter and a linter in one tool. tidy is only a formatter, and expects a linter beside it. See [Linters](/docs/linters/) for turning off a linter's stylistic rules so the two do not fight.

## On speed

Checking every file in each corpus, all cores, on an M1 Max:

| Corpus          |  Files |       tidy | bun fmt |    oxfmt |   dprint |  Prettier |
| --------------- | -----: | ---------: | ------: | -------: | -------: | --------: |
| JavaScript      |  3,906 |  **78 ms** |  100 ms |   123 ms |          |  8,528 ms |
| TypeScript      |  3,309 |  **58 ms** |   85 ms |    96 ms |          |  7,523 ms |
| JSON            |  4,569 |  **86 ms** |  149 ms |   114 ms |   323 ms |  3,528 ms |
| Markdown        |  2,834 |  **37 ms** |   71 ms |    80 ms |   188 ms |  6,618 ms |
| **All but XML** | 12,071 | **280 ms** |  569 ms | 1,232 ms | 3,474 ms | 18,548 ms |

Every corpus, one-thread numbers, and the method are in [Benchmarks](/docs/benchmarks/).

`bun fmt` and oxfmt are fast for JavaScript and much slower for markup: on HTML, oxfmt takes 237 ms where tidy takes 6.4 ms. The ranking depends on what you format.

On Svelte, tidy is the fastest, and prints Prettier's output on more files than any other tool: 99.5% of 3,884, and each other file is a fix. See [Svelte](/docs/benchmarks/#svelte).
