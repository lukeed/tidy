---
title: Languages
summary: Every language tidy formats, the file names it recognises, and whose style it follows.
group: Languages
order: 1
---

tidy formats these, all from the same binary. Nothing to install, nothing to register.

| Language                                     | Style follows            |
| -------------------------------------------- | ------------------------ |
| JavaScript, TypeScript, JSX, TSX             | Prettier                 |
| HTML, Vue, Handlebars, MJML                  | Prettier                 |
| Astro                                        | `prettier-plugin-astro`  |
| Svelte                                       | `prettier-plugin-svelte` |
| CSS, SCSS, Less                              | Prettier                 |
| Sass                                         | tidy's SCSS style        |
| JSON, JSONC, JSON5                           | Prettier                 |
| YAML                                         | Prettier                 |
| GraphQL                                      | Prettier                 |
| Markdown, MDX                                | Prettier                 |
| XML, SVG                                     | `@prettier/plugin-xml`   |
| TOML                                         | taplo                    |
| Dockerfiles                                  | dprint-plugin-dockerfile |
| INI, `.editorconfig`, `.npmrc`, `.gitconfig` | `prettier-plugin-ini`    |
| C#                                           | CSharpier                |

Six of those are separate plugins in Prettier: Astro, Svelte, XML, TOML, Dockerfiles and INI. Prettier doesn't format C# or Sass. tidy prints Sass's indented syntax the way it prints SCSS, without braces and semicolons: see [Sass](#sass).

## File names

Walking a folder, tidy picks up:

| Language               | Names                                                                                                              |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------ |
| JavaScript, TypeScript | `.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts`, `.cts`, and the rest Prettier formats                        |
| HTML                   | `.html`, `.htm`                                                                                                    |
| Vue                    | `.vue`                                                                                                             |
| Astro                  | `.astro`                                                                                                           |
| Svelte                 | `.svelte`                                                                                                          |
| Handlebars             | `.hbs`, `.handlebars`                                                                                              |
| Style sheets           | `.css`, `.scss`, `.sass`, `.less`                                                                                  |
| JSON                   | `.json`, `.jsonc`, `.json5`, `package.json`, and the rest Prettier formats                                         |
| YAML                   | `.yml`, `.yaml`                                                                                                    |
| TOML                   | `.toml`                                                                                                            |
| GraphQL                | `.graphql`, `.gql`, `.graphqls`                                                                                    |
| Markdown               | `.md`, `.markdown`                                                                                                 |
| MDX                    | `.mdx`                                                                                                             |
| MJML                   | `.mjml`                                                                                                            |
| Dockerfile             | `Dockerfile`, `Containerfile`, `Dockerfile.dev`, `.dockerfile`                                                     |
| INI                    | `.ini`, `.cfg`, `.editorconfig`, `.npmrc`, `.gitconfig`, `.gitmodules`, and the rest `prettier-plugin-ini` formats |
| C#                     | `.cs`; generated filenames and headers are skipped by default                                                      |
| XML                    | `.xml`, `.svg`, `.plist`, `.csproj`, `pom.xml`, and the rest `@prettier/plugin-xml` formats                        |

A file whose name tidy doesn't recognise is skipped, so pointing tidy at a folder of mixed content is never an error.

To format something whose name does not say what it is, name the language:

```sh
$ tidy up --lang yaml .github/dependabot.yaml.tpl
$ cat config | tidy up --stdin --lang ini
```

## Language names

`--lang` takes the name you would put on a code fence, the same names tidy reads from the code blocks of Markdown:

`css`, `scss`, `sass`, `less`, `html`, `vue`, `astro`, `svelte`, `mjml`, `hbs`, `tempura`, `js`, `jsx`, `ts`, `tsx`, `json`, `jsonc`, `json5`, `yaml`, `toml`, `md`, `mdx`, `graphql`, `dockerfile`, `ini`, `gitconfig`, `cs`.

Other names work too, such as `javascript`, `typescript`, `yml`, `handlebars`, `markdown` and `csharp`. So does a file extension, such as `xml`, `svg` or `mts`: tidy takes the language a file with that extension would get.

`tempura` is Handlebars in tempura's dialect, which tidy otherwise tells from the template.

## Dialects within a language

Some languages have variants that change parsing but share a config section:

- **`css`** covers CSS, SCSS, Less and Sass. The dialect comes from the file extension. Sass also has a `sass` section, which overrides `css` for Sass.
- **`json`** covers JSON, JSONC and JSON5.
- **`js`** covers JavaScript, TypeScript, JSX and TSX.
- **`ini`** covers plain INI and git's config dialect, which differ in how sections and values are written.
- **`handlebars`** has a `dialect` option: `auto`, `handlebars` or `tempura`.

## Sass

Sass prints in the style of tidy's SCSS output: the same quotes, numbers and spacing in values, with indentation for blocks and line breaks for statements. The `=` and `+` shorthands, and comments over several lines, stay as written.

A line can break only where Sass allows it, and that depends on the compiler, so `sass.dialect` names it:

- `"modern"`, the default, is Dart Sass 1.84.0 or later. A map, list or call that is a whole value breaks inside its brackets as it does in SCSS: a map in a variable always, and the rest when they don't fit the width.
- `"legacy"` is older Dart Sass and LibSass. Each statement stays on one line, and only a selector list breaks, after its commas.

In Vue and Astro, a `<style lang="sass">` starts at the margin, whatever `indentBlocks` says: Vite hands it to Sass as it is written, and Sass rejects an indented first line. tidy removes indentation that every line of the block shares, so a block indented with the markup builds after formatting.

tidy reads indentation as Dart Sass does, and rejects what Dart Sass rejects there: a first line that is indented, children that are not indented the same, and tabs mixed with spaces.

## MDX

MDX is parsed natively, not treated as Markdown or sent to an external formatter. It supports JavaScript imports and exports, JSX components and fragments, expressions, Markdown children inside JSX, GFM tables, and fenced code.

The `markdown` section controls prose and line width; `js` controls JavaScript, JSX attributes and indentation. Shared settings, including EditorConfig's width and indentation, reach both. `embedded: false` leaves fenced code alone, but still formats MDX's own JavaScript and JSX.

MDX uses the current MDX grammar: HTML comments and autolinks are not MDX syntax; use JSX comments (`{/* comment */}`) and Markdown links instead. JavaScript, not TypeScript, is the language of MDX expressions and ESM. Invalid MDX is rejected without returning partial output. Markdown cosmetics can differ from Prettier; significant whitespace inside JSX is preserved.

## CSharpier migration

C# follows CSharpier 1.4.2 and Roslyn 5.12.0, with 100 columns, four-space indentation and the first line ending of each file by default. Its `csharp` config section takes the shared style keys and `generated`, which defaults to `false`.

Generated filenames (`.g.cs`, `.g.i.cs`, `.designer.cs`, `.generated.cs` and `TemporaryGeneratedFile_*`) are still recognized as C#. They are left unchanged, as are files with leading `<auto-generated` or `<autogenerated` comments, even when their generated source is malformed. Set `"csharp": { "generated": true }` or pass `--include-generated` to format them. This works for disk files, path-aware stdin and path-aware library calls.

To migrate a .NET repository:

```sh
$ tidy init --from .csharpierrc
$ tidy check . --include "*.cs" --include "*.{csproj,props,targets,slnx}" --exclude "**/{bin,obj}/**"
```

After reviewing the migration notes and selected files, use `tidy up` with the same filters. Existing XML project extensions continue through tidy's `@prettier/plugin-xml` formatter, with its own defaults and ignore directives, not CSharpier's XML printer. The filters are ordinary CLI options, available to every language.

Unlike CSharpier, tidy does not assume every `.config` file is XML. It recognizes standard names such as `app.config`, `NuGet.config`, `web.config` and `packages.config`, and the `.dll.config` suffix. For another XML `.config` file, select it explicitly with `tidy up --lang xml path/to/settings.config`. `--lang` chooses a parser, not a file filter; do not apply it to a mixed-language directory.

Formatting reads tidy's normal config and EditorConfig, not `.csharpierrc` at runtime. Per-glob CSharpier overrides need deliberate translation into nested tidy configs; nested configs replace, rather than merge with, parent configs. `.csharpierignore` is not read: carry applicable exclusions into Git ignore rules or explicit `--exclude` flags. Build folders are not a new global exclusion; use the filters above even outside a Git repository.

Use the same pinned native tidy binary and file filters in the editor, hook and CI. VS Code's `tidy.path` and Neovim's `cmd` select that binary. `up` replaces CSharpier's formatting command and `check` enforces formatting without writes. tidy retains its exit codes: `0` for success, `1` for an unformatted check and `2` for syntax, config or I/O failures.

When a C# pass changes a file, tidy parses the result with the same preprocessor symbols and compares the two syntax trees. It allows formatting changes such as sorting usings and modifiers and adding trailing commas. If the result fails to parse or the trees differ unexpectedly, tidy reports an error and leaves that file alone. Unchanged passes skip this check. A preprocessor condition that exceeds the search limit also fails without a write.

Run `tidy check` again after the first rewrite, then build and test the solution under each supported configuration. Syntax checks cannot establish semantic equivalence or cover every combination of conditional symbols. Review any IDE0055 diagnostics against the repository’s Roslyn formatting policy before removing the existing CI check.

tidy does not parse `.csx` scripts or provide CSharpier's warning-only policies or its MSBuild, Visual Studio and Rider integrations. Razor and F# are other languages; keep their own tools.

## Not formatted

tidy has no plugin system, so this list is the list. Java, PHP, F#, Solidity, Ruby and everything else Prettier reaches through plugins are not supported and cannot be added.

If that is what you need, Prettier remains the right tool for those files. The two can live in the same repository: point tidy at what it knows, and Prettier at the rest.

## Code inside code

Styles and scripts inside HTML, Markdown code blocks, front matter, and some JavaScript template literals are formatted as their own language. See [Embedded code](/docs/embedded/).
