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
| Markdown                                     | Prettier                 |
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

`css`, `scss`, `sass`, `less`, `html`, `vue`, `astro`, `svelte`, `mjml`, `hbs`, `tempura`, `js`, `jsx`, `ts`, `tsx`, `json`, `jsonc`, `json5`, `yaml`, `toml`, `md`, `graphql`, `dockerfile`, `ini`, `gitconfig`, `cs`.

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

## C#

tidy formats `.cs` files like CSharpier 1.4.3, with 100 columns, four spaces and the first line ending in each file. It runs without the .NET SDK. C# scripts (`.csx`) and Razor files are unsupported.

tidy skips generated files unless you set `csharp.generated` to `true` or pass `--include-generated`. It recognizes a leading `<auto-generated` or `<autogenerated` comment, the prefix `TemporaryGeneratedFile_` and the suffixes `.g.cs`, `.g.i.cs`, `.designer.cs` and `.generated.cs`.

### CSharpier migration

Import your settings once with [`tidy init --from .csharpierrc`](/docs/cli/#init). Project files use tidy's XML style. For an unrecognized XML file, use `tidy up --lang xml settings.config`.

If your build enforces Roslyn's IDE0055, check for style conflicts before enabling [MSBuild checks](/docs/ci/#msbuild).

## Not formatted

tidy has no plugin system, so this list is the list. Java, PHP, F#, Solidity, Ruby and everything else Prettier reaches through plugins are not supported and cannot be added.

If that is what you need, Prettier remains the right tool for those files. The two can live in the same repository: point tidy at what it knows, and Prettier at the rest.

## Code inside code

Styles and scripts inside HTML, Markdown code blocks, front matter, and some JavaScript template literals are formatted as their own language. See [Embedded code](/docs/embedded/).
