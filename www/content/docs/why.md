---
title: Why tidy
summary: What tidy is for, who should use it, and when another formatter is the better answer.
group: About
order: 2
---

Most JavaScript projects already use Prettier's style, and the style is fine. What hurts is the time it takes to apply it.

## The cost of Prettier

Prettier runs on Node. Every file is read into a JavaScript string, parsed into a JavaScript tree, printed through a JavaScript document printer, and written back. On a 12,000-file repository, that's about 18 seconds with every core busy: a CI job of its own, and a pause you notice on save.

Prettier's design is fine. This is what any formatter written in JavaScript costs.

## The usual trade

The fast formatters ask you to change style. Biome, dprint and oxfmt each print something close to Prettier, and each differs in places. A formatter that prints _almost_ Prettier's output gives you a diff across every file the first time you run it, and an argument about each hunk.

For a new project that is a fine trade. For a repository with history, open branches and a team, it is a migration.

## What tidy trades instead

tidy keeps the style and replaces the engine. The same input gives the same bytes, so adopting it is a no-op diff: run `tidy up .` on a formatted repository and nothing changes.

What tidy gives up is scope. It has no plugin system, so the languages it formats are the ones compiled into the binary, and it can't be extended to cover one it doesn't know.

## Use tidy when

- You already use Prettier and want it to be fast.
- You want one binary in CI instead of a `node_modules` install.
- You format more than JavaScript: HTML, Vue, Astro, Markdown, YAML, TOML, XML and Dockerfiles are in the same binary.
- Your repository is large enough that formatting time is a line item.

## Use something else when

- **You are starting fresh and like another style.** Biome's or dprint's defaults are good, and matching Prettier buys you nothing.
- **You want one tool for formatting and linting.** tidy does not lint. Biome does both.
- **You need a formatter for a language tidy does not know.** Prettier's plugin ecosystem is the reason to stay.
- **You rely on a Prettier plugin for style.** Plugins that change printing have no equivalent here. Import sorting and Tailwind CSS class sorting are the exceptions: see [Options](/docs/options/#sorting-imports).

## On being a port

tidy ports Prettier's document printer and each of its language printers, mostly through Bun's Rust ports, and checks the result against Prettier. That's why the output matches, and why tidy tracks a specific Prettier version rather than "Prettier style" in general. See [Technical details](/docs/technical-details/) and [Credits](/docs/credits/).
