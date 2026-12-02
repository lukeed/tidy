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
| CSS, SCSS, Less                              | Prettier                 |
| JSON, JSONC, JSON5                           | Prettier                 |
| YAML                                         | Prettier                 |
| GraphQL                                      | Prettier                 |
| Markdown                                     | Prettier                 |
| XML, SVG                                     | `@prettier/plugin-xml`   |
| TOML                                         | taplo                    |
| Dockerfiles                                  | dprint-plugin-dockerfile |
| INI, `.editorconfig`, `.npmrc`, `.gitconfig` | `prettier-plugin-ini`    |

Five of those are separate plugins in Prettier: Astro, XML, TOML, Dockerfiles and INI.

## File names

Walking a folder, tidy picks up:

| Language               | Names                                                                                                              |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------ |
| JavaScript, TypeScript | `.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts`, `.cts`, and the rest Prettier formats                        |
| HTML                   | `.html`, `.htm`                                                                                                    |
| Vue                    | `.vue`                                                                                                             |
| Astro                  | `.astro`                                                                                                           |
| Handlebars             | `.hbs`, `.handlebars`                                                                                              |
| Style sheets           | `.css`, `.scss`, `.less`                                                                                           |
| JSON                   | `.json`, `.jsonc`, `.json5`, `package.json`, and the rest Prettier formats                                         |
| YAML                   | `.yml`, `.yaml`                                                                                                    |
| TOML                   | `.toml`                                                                                                            |
| GraphQL                | `.graphql`, `.gql`, `.graphqls`                                                                                    |
| Markdown               | `.md`, `.markdown`                                                                                                 |
| MJML                   | `.mjml`                                                                                                            |
| Dockerfile             | `Dockerfile`, `Containerfile`, `Dockerfile.dev`, `.dockerfile`                                                     |
| INI                    | `.ini`, `.cfg`, `.editorconfig`, `.npmrc`, `.gitconfig`, `.gitmodules`, and the rest `prettier-plugin-ini` formats |
| XML                    | `.xml`, `.svg`, `.plist`, `.csproj`, `pom.xml`, and the rest `@prettier/plugin-xml` formats                        |

A file whose name tidy doesn't recognise is skipped, so pointing tidy at a folder of mixed content is never an error.

To format something whose name does not say what it is, name the language:

```sh
$ tidy up --lang yaml .github/dependabot.yaml.tpl
$ cat config | tidy up --stdin --lang ini
```

## Language names

`--lang` takes the name you would put on a code fence, the same names tidy reads from the code blocks of Markdown:

`css`, `scss`, `less`, `html`, `vue`, `astro`, `mjml`, `hbs`, `tempura`, `js`, `jsx`, `ts`, `tsx`, `json`, `jsonc`, `json5`, `yaml`, `toml`, `md`, `graphql`, `dockerfile`, `ini`, `gitconfig`.

Other names work too, such as `javascript`, `typescript`, `yml`, `handlebars` and `markdown`. So does a file extension, such as `xml`, `svg` or `mts`: tidy takes the language a file with that extension would get.

`tempura` is Handlebars in tempura's dialect, which tidy otherwise tells from the template.

## Dialects within a language

Some languages have variants that change parsing but share a config section:

- **`css`** covers CSS, SCSS and Less. The dialect comes from the file extension.
- **`json`** covers JSON, JSONC and JSON5.
- **`js`** covers JavaScript, TypeScript, JSX and TSX.
- **`ini`** covers plain INI and git's config dialect, which differ in how sections and values are written.
- **`handlebars`** has a `dialect` option: `auto`, `handlebars` or `tempura`.

## Not formatted

tidy has no plugin system, so this list is the list. Svelte, Java, PHP, Solidity, Ruby and everything else Prettier reaches through plugins are not supported and cannot be added.

If that is what you need, Prettier remains the right tool for those files. The two can live in the same repository: point tidy at what it knows, and Prettier at the rest.

## Code inside code

Styles and scripts inside HTML, Markdown code blocks, front matter, and some JavaScript template literals are formatted as their own language. See [Embedded code](/docs/embedded/).
