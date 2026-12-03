# Formatters: Sass

422 files, 678 KB. Each tool checks every file. A time is the mean of 10 runs in each order.

| Tool            |    Time | Against tidy |
| --------------- | ------: | -----------: |
| tidy            | 10.1 ms |        1.00x |
| tidy (1 thread) | 34.8 ms |        3.45x |
| dprint          | 38.3 ms |        3.80x |
| sass-formatter  | 58.0 ms |        5.76x |

## Setup

- Date: 2026-12-02
- Commit: c6f0548
- Machine: Apple M1 Max, 10 cores, macOS 15.7.9
- Tools: tidy at the commit above, dprint plugins: markup_fmt 0.25.0, malva 0.16.0, dprint-plugin-json 0.25.2, pretty_yaml 0.6.0, dprint-plugin-toml 0.9.0, dprint-plugin-dockerfile 0.7.0, dprint-plugin-markdown 0.28.2, pretty_graphql 0.2.3, sass-formatter 0.8.0
