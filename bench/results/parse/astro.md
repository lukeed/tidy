# Parsers: Astro

1769 of 1772 files, 0.83 MB: the files that every tool accepts. Each tool parses them on one thread, from memory, and drops what it builds. A time is the median of 40 passes. The tools build different things: a tree for a formatter keeps comments and positions, and a value keeps only the data.

| Tool                 | Builds            |    Time |    Speed | Against fastest | Rejects |
| -------------------- | ----------------- | ------: | -------: | --------------: | ------: |
| tidy                 | TSX tree, scripts | 5.54 ms | 150 MB/s |           2.67x |       3 |
| tidy (scanner only)  | TSX text          | 2.07 ms | 401 MB/s |           1.00x |       2 |
| @astrojs/compiler-rs | tree, scripts     | 5.32 ms | 156 MB/s |           2.57x |       0 |

## Setup

- Date: 2026-12-02
- Commit: 52738a6
- Machine: Apple M1 Max, 10 cores, macOS 15.7.9
- Tools: tidy at the commit above, @astrojs/compiler-rs: its parser, withastro/oxc at e5e100a
