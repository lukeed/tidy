---
title: Benchmarks
summary: Every corpus, every tool, and the method behind the numbers on this site.
group: Misc
order: 1
---

Every tool checks every file of each corpus, using all cores, on an M1 Max. Times are the mean of both run orders. **Embedded code is excluded**, so that every tool does the same amount of work.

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

`bun fmt` is the formatter built into Bun; see [Comparison](/docs/comparison/). Prettier formats XML, Dockerfiles and INI through the plugins listed under [Versions](#versions).

A blank cell means the bench doesn't run that tool on that corpus. Most are languages the tool doesn't format. dprint runs with the plugins listed under Versions, which leave out its TypeScript plugin, so it has no JavaScript or TypeScript time. Prettier has no TOML printer, and the bench gives it no TOML plugin.

## With embedded code

Formatting the code inside each file as well (styles and scripts in HTML, code blocks in Markdown) widens the gap, because that's more parsing for everyone and not every tool does it:

| Tool     | All but XML |
| -------- | ----------: |
| tidy     |  **286 ms** |
| bun fmt  |      609 ms |
| oxfmt    |       2.4 s |
| Prettier |      30.9 s |

tidy adds 6 ms to do it. Prettier adds 12 seconds.

## Svelte

Svelte has its own table because prettier-plugin-svelte can't print a component without its scripts and style sheets. So every tool formats the embedded code here, except dprint. The corpus is 3,884 files from bits-ui, skeleton, layerchart and shadcn-svelte:

| Tool     |      Time |  Same as Prettier |
| -------- | --------: | ----------------: |
| tidy     | **71 ms** | **3,866 (99.5%)** |
| rsvelte  |    102 ms |     3,840 (98.9%) |
| bun fmt  |    113 ms |     3,592 (92.5%) |
| dprint   |    537 ms |                   |
| oxfmt    |  4,210 ms |     3,580 (92.2%) |
| Prettier | 13,507 ms |         reference |

**tidy is the fastest, and the most accurate.** "Same as Prettier" counts the files that a tool formats to the same bytes as prettier-plugin-svelte. tidy prints something else on 18 files, and each one is a fix. On 17, Prettier wraps text past the width; rsvelte prints the same fix there. On one, Prettier indents a block in a `<pre>`, which changes the text that shows. See [Deviations](/docs/deviations/). The other 27 differences of rsvelte, and those of bun fmt and oxfmt, are layouts that Prettier doesn't print. dprint's markup_fmt has its own style, and runs without the embedded code.

tidy ran with `js.jsdoc` off for these counts, because Prettier doesn't format JSDoc comments.

## Reading these numbers

**XML is listed apart** because its corpus is 6,784 files, over half the total, which would dominate a combined figure and flatter whichever tool is best at XML.

**Astro is not in the total** because bun fmt formats it only through Prettier, so the bench does not run bun fmt on it, and a total with Astro would not compare the same work.

**The ranking depends on what you format.** `bun fmt` and oxfmt are fast on JavaScript and slow on markup: oxfmt takes 237 ms on 151 HTML files, where tidy takes 6.4 ms. A JavaScript-only repository sees a much smaller gap than these totals suggest.

**Throughput, not latency.** Every number is a whole corpus with every core busy. Formatting one file on save is a different measurement, dominated by process start, which is where a native binary is furthest ahead of a Node process.

## Method

- All cores, unless the full results say otherwise. The repository also has one-thread numbers.
- Each pair of tools is run in both orders and the two means averaged, so that a warm page cache does not favour whichever ran second.
- Every tool runs in check mode where it has one, so none of them pays for writing files.
- The corpora are real files from open-source projects, not generated input.

## The full results

Tables with one-thread times, and with Biome, taplo, yamlfmt, lightningcss and oxc's CSS formatter, are in [`bench/results/format`](https://github.com/lukeed/tidy/tree/main/bench/results/format).

The scripts are [`bench/run.ts`](https://github.com/lukeed/tidy/blob/main/bench/run.ts) and [`bench/js.ts`](https://github.com/lukeed/tidy/blob/main/bench/js.ts). Run them yourself:

```sh
$ bun bench/run.ts
```

## Versions

| Tool     | Version                                 |
| -------- | --------------------------------------- |
| Prettier | 3.9.9                                   |
| bun fmt  | 1.4.4                                   |
| oxfmt    | 0.75.0, and 0.81.0 for Astro and Svelte |
| rsvelte  | 0.7.6                                   |
| dprint   | the plugins below                       |

Prettier and dprint ran with these plugins. dprint ran as the plugins' crates, built into one binary in `bench/dprint`, not through the dprint command.

| Plugin                     | Version | For                                      |
| -------------------------- | ------- | ---------------------------------------- |
| `@prettier/plugin-xml`     | 3.4.2   | Prettier: XML                            |
| `prettier-plugin-sh`       | 0.20.2  | Prettier: Dockerfiles                    |
| `prettier-plugin-ini`      | 1.3.0   | Prettier: INI                            |
| `prettier-plugin-astro`    | 1.1.2   | Prettier and oxfmt: Astro                |
| `prettier-plugin-svelte`   | 4.2.0   | Prettier: Svelte                         |
| `markup_fmt`               | 0.25.0  | dprint: HTML, Vue, Astro, Svelte and XML |
| `malva`                    | 0.16.0  | dprint: CSS, SCSS and Less               |
| `dprint-plugin-json`       | 0.25.2  | dprint: JSON                             |
| `pretty_yaml`              | 0.6.0   | dprint: YAML                             |
| `dprint-plugin-toml`       | 0.9.0   | dprint: TOML                             |
| `dprint-plugin-dockerfile` | 0.7.0   | dprint: Dockerfiles                      |
| `dprint-plugin-markdown`   | 0.28.2  | dprint: Markdown                         |
| `pretty_graphql`           | 0.2.3   | dprint: GraphQL                          |

Numbers move as these tools change. If a result here is stale, the scripts above are the way to check.
