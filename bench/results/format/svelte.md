# Formatters: Svelte

3884 files, 5.9 MB. Each tool checks every file. A time is the mean of 10 runs in each order, or 3 for Prettier. Every tool formats the scripts and style sheets too, as the plugin can't print a component without them, but dprint, which formats only the markup.

| Tool            |       Time | Against tidy |
| --------------- | ---------: | -----------: |
| tidy            |    70.6 ms |        1.00x |
| rsvelte         |   101.5 ms |        1.44x |
| bun             |   112.9 ms |        1.60x |
| tidy (1 thread) |   362.9 ms |        5.14x |
| dprint          |   536.5 ms |        7.59x |
| oxfmt           |  4209.5 ms |       59.59x |
| prettier        | 13507.0 ms |      191.20x |

## Setup

- Date: 2026-12-03
- Commit: 3e6ecac
- Machine: Apple M1 Max, 10 cores, macOS 15.7.9
- Tools: tidy at the commit above, rsvelte 0.7.6, bun fmt 1.4.4, dprint plugins: markup_fmt 0.25.0, malva 0.16.0, dprint-plugin-json 0.25.2, pretty_yaml 0.6.0, dprint-plugin-toml 0.9.0, dprint-plugin-dockerfile 0.7.0, dprint-plugin-markdown 0.28.2, pretty_graphql 0.2.3, oxfmt 0.81.0, Prettier 3.9.9, @prettier/plugin-xml 3.4.2, prettier-plugin-sh 0.20.2, prettier-plugin-ini 1.3.0, prettier-plugin-astro 1.1.2, prettier-plugin-svelte 4.2.0
