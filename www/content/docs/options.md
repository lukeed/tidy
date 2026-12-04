---
title: Options
summary: Every option tidy accepts, the Prettier option it matches, and the languages it reaches.
group: Configuration
order: 2
---

Options go in a [config file](/docs/configuration/), at the top level or inside a language section. Most also have a command-line flag; see [CLI](/docs/cli/).

Names are shorter than Prettier's, because the prefix is implied: `width`, not `printWidth`. The behaviour is Prettier's.

## Completion in your editor

tidy ships a JSON Schema for its own config. Point `$schema` at it and an editor completes every key, shows its default, and marks a typo before tidy does:

```json [tidy.json]
{
  "$schema": "https://tidy.lukeed.com/schema.json",
  "width": 100
}
```

`/schema.json` is the latest release's schema. Each version also has its own, which never changes, such as `https://tidy.lukeed.com/0.4.0/schema.json`. `tidy init` writes the one for the version that runs it.

The same file is in the `tidyrs` package, for a project that would rather not fetch it:

```json [tidy.json]
{
  "$schema": "./node_modules/tidyrs/tidy.schema.json"
}
```

Or print it from the binary:

```sh
$ tidy schema > tidy.schema.json
```

The schema is generated from the same table the parser is checked against, so it cannot describe an option tidy does not take, or miss one it does. The [playground](/playground/) completes the config pane from it.

## Shared options

These are valid at the top level and inside any language section.

| Option                   | Type                             | Default             | Prettier                      |
| ------------------------ | -------------------------------- | ------------------- | ----------------------------- |
| `width`                  | number                           | `80`                | `printWidth`                  |
| `indent`                 | number                           | `2`                 | `tabWidth`                    |
| `tabs`                   | boolean                          | `false`             | `useTabs`                     |
| `eol`                    | `"lf"`, `"crlf"`, `"cr"`         | `"lf"`              | `endOfLine`                   |
| `whitespace`             | `"strict"`, `"auto"`, `"ignore"` | `"auto"`            | `htmlWhitespaceSensitivity`   |
| `quote`                  | `"double"`, `"single"`           | `"double"`          | `singleQuote`                 |
| `trailingComma`          | boolean                          | `true`              | `trailingComma`               |
| `bracketSpacing`         | boolean                          | `true`              | `bracketSpacing`              |
| `bracketSameLine`        | boolean                          | `false`             | `bracketSameLine`             |
| `singleAttributePerLine` | boolean                          | `false`             | `singleAttributePerLine`      |
| `ignore`                 | string                           | `"prettier-ignore"` | —                             |
| `embedded`               | boolean                          | `true`              | `embeddedLanguageFormatting`  |
| `tailwind`               | boolean, object                  | `false`             | `prettier-plugin-tailwindcss` |

`width`, `indent`, `tabs`, `eol`, `ignore` and `embedded` reach every language. `width` defaults to 120 for Dockerfiles, and `whitespace` to `"strict"` for XML. The rest reach only where the idea applies:

- `whitespace`: HTML, Vue, Handlebars, Astro, Svelte and XML.
- `quote`: Handlebars, style sheets, JSON5, YAML, Svelte and JS.
- `trailingComma`: SCSS, Sass, JSONC, JSON5, YAML flow collections, TOML arrays and JS.
- `bracketSpacing`: JSON and JS objects, and YAML flow mappings.
- `bracketSameLine`, `singleAttributePerLine`: HTML, Vue, Astro, Svelte, XML and JSX.
- `tailwind`: HTML, Vue, Handlebars, Astro, Svelte, JS and JSX, and `@apply` in style sheets.

`ignore` names the [ignore directive](/docs/ignore/); `embedded` turns [embedded code](/docs/embedded/) on and off. `tailwind` is in [Sorting Tailwind CSS classes](#sorting-tailwind-css-classes).

```json [tidy.json]
{
  "width": 100,
  "tabs": true,
  "quote": "single",
  "css": { "quote": "double" }
}
```

## Sorting Tailwind CSS classes

Off by default. `tailwind` turns it on, and sorts classes in the order that `prettier-plugin-tailwindcss` gives them: the order in which Tailwind CSS emits their rules. tidy runs no JavaScript to find that order. It has its own port of the parts of Tailwind CSS 4.3.5 that decide it, and reads your theme from your style sheet.

```json [tidy.json]
{
  "tailwind": {
    "stylesheet": "./src/app.css",
    "functions": ["clsx", "cn", "cva"]
  }
}
```

| Option                | Type    | Default | Prettier                     |
| --------------------- | ------- | ------- | ---------------------------- |
| `stylesheet`          | string  | none    | `tailwindStylesheet`         |
| `attributes`          | strings | `[]`    | `tailwindAttributes`         |
| `functions`           | strings | `[]`    | `tailwindFunctions`          |
| `preserve.whitespace` | boolean | `false` | `tailwindPreserveWhitespace` |
| `preserve.duplicates` | boolean | `false` | `tailwindPreserveDuplicates` |

- `stylesheet` is your entry style sheet, from the config's folder. tidy follows its `@import`s, from `node_modules` too, and reads `@theme`, `@utility`, `@custom-variant` and the options of `@import "tailwindcss"`, such as `prefix(…)`. Without it, tidy sorts with Tailwind's own theme.
- `attributes` adds to `class`, `className` and the attributes each framework has, such as Vue's `:class`. `functions` names the calls whose arguments are classes. An entry in slashes is a regular expression: `"/^data-/"`.
- `preserve: true` keeps both whitespace and duplicate classes.

A section's settings override the top-level ones one by one. This turns sorting off for Svelte only:

```json [tidy.json]
{
  "tailwind": true,
  "svelte": { "tailwind": false }
}
```

Sorting reads Tailwind CSS 4. A style sheet's `@plugin` and `@config` load JavaScript, which tidy doesn't run, so the classes they add sort as classes that Tailwind doesn't know: first, in the order they were in. See [Deviations](/docs/deviations/).

## Language sections

Each section takes every shared option, plus its own.

### `js`

Covers JavaScript, TypeScript, JSX and TSX, and JavaScript wherever tidy formats it inside another language.

| Option                         | Type                                        | Default       | Prettier                       |
| ------------------------------ | ------------------------------------------- | ------------- | ------------------------------ |
| `semi`                         | boolean                                     | `true`        | `semi`                         |
| `jsxSingleQuote`               | boolean                                     | `false`       | `jsxSingleQuote`               |
| `quoteProps`                   | `"as-needed"`, `"consistent"`, `"preserve"` | `"as-needed"` | `quoteProps`                   |
| `trailingComma`                | `"all"`, `"es5"`, `"none"`, or boolean      | `"all"`       | `trailingComma`                |
| `arrowParens`                  | `"always"`, `"avoid"`                       | `"always"`    | `arrowParens`                  |
| `objectWrap`                   | `"preserve"`, `"collapse"`                  | `"preserve"`  | `objectWrap`                   |
| `experimentalTernaries`        | boolean                                     | `false`       | `experimentalTernaries`        |
| `experimentalOperatorPosition` | `"start"`, `"end"`                          | `"end"`       | `experimentalOperatorPosition` |
| `jsdoc`                        | boolean                                     | `true`        | —                              |
| `preserveBreaks`               | boolean                                     | `false`       | —                              |

`jsdoc` formats JSDoc comments the way `prettier-plugin-jsdoc` does. It is on by default, which is tidy's one departure from Prettier's defaults; see [Option philosophy](/docs/option-philosophy/). Turn it off with `"js": { "jsdoc": false }`.

`preserveBreaks` keeps a list broken where the source breaks it, as `objectWrap: "preserve"` keeps an object: call and `new` arguments, parameters and arrays with a line break after the `(` or `[`, and a union type with a line break between two of its types. Prettier has no such option, so it is off by default and the output is then Prettier's.

<!-- prettier-ignore -->
```ts
// "js": { "preserveBreaks": true } keeps this as it is.
// Prettier joins it: items.map((item) => item.id);
items.map(
  (item) => item.id,
);
```

#### Sorting imports

Off by default. `sortImports` turns it on, and picks how imports sort:

| `sortImports`        | Sorts as                                                                                               |
| -------------------- | ------------------------------------------------------------------------------------------------------ |
| `true`               | `bun fmt`: in groups, with the names inside braces sorted and the imports of a module merged into one. |
| `"trivago"`          | `@trivago/prettier-plugin-sort-imports`                                                                |
| `"ianvs"`            | `@ianvs/prettier-plugin-sort-imports`                                                                  |
| `"organize-imports"` | `prettier-plugin-organize-imports`, which also removes the imports that are not used.                  |

`true` never moves an import across a side-effect import, such as `import "./polyfill"`, because that can change what runs first. An object turns it on with options:

```json [tidy.json]
{
  "js": {
    "sortImports": {
      "groups": [
        "builtin",
        "external",
        "internal",
        ["parent", "sibling", "index"]
      ],
      "newlinesBetween": false
    }
  }
}
```

The other three take the options of their plugin, by the same names, next to `sortImports`:

```json [tidy.json]
{
  "js": {
    "sortImports": "ianvs",
    "importOrder": ["<BUILTIN_MODULES>", "<THIRD_PARTY_MODULES>", "", "^[./]"]
  }
}
```

| Options                                                                                                                                                                                                                                    | For                    |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------- |
| `importOrder`, `importOrderParserPlugins`                                                                                                                                                                                                  | `"trivago"`, `"ianvs"` |
| `importOrderSeparation`, `importOrderSortSpecifiers`, `importOrderGroupNamespaceSpecifiers`, `importOrderCaseInsensitive`, `importOrderSideEffects`, `importOrderSortByLength`, `importOrderImportAttributesKeyword`, `importOrderExclude` | `"trivago"`            |
| `importOrderTypeScriptVersion`, `importOrderCaseSensitive`, `importOrderSafeSideEffects`                                                                                                                                                   | `"ianvs"`              |
| `organizeImportsSkipDestructiveCodeActions`, `organizeImportsTypeOrder`                                                                                                                                                                    | `"organize-imports"`   |

tidy runs no plugins: it has its own port of each sorter. An option for a sorter that `sortImports` doesn't pick is an error, so a typo can't silently do nothing.

### `markdown`

The one section with more than Prettier offers. The default is Prettier's behaviour exactly.

| Option      | Type                                             | Default        | What it sets                                     |
| ----------- | ------------------------------------------------ | -------------- | ------------------------------------------------ |
| `preset`    | `"prettier"`, `"preserve"`                       | `"prettier"`   | A starting set of the options below.             |
| `wrap`      | `"preserve"`, `"always"`, `"never"`              | `"preserve"`   | Prettier's `proseWrap`.                          |
| `bullet`    | `"keep"`, `"dash"`, `"asterisk"`, `"plus"`       | `"dash"`       | The bullet marker.                               |
| `emphasis`  | `"keep"`, `"underscore"`, `"asterisk"`           | `"underscore"` | The emphasis delimiter.                          |
| `strong`    | `"keep"`, `"asterisk"`, `"underscore"`           | `"asterisk"`   | The strong delimiter.                            |
| `numbering` | `"keep"`, `"auto"`                               | `"auto"`       | The numbers of ordered items.                    |
| `rule`      | `"keep"`, `"dash"`, `"asterisk"`, `"underscore"` | `"dash"`       | Thematic breaks.                                 |
| `fence`     | `"keep"`, `"backtick"`, `"tilde"`                | `"backtick"`   | Code fences.                                     |
| `heading`   | `"keep"`, `"atx"`                                | `"keep"`       | `"atx"` turns setext headings into `#` prefixes. |

`"preset": "preserve"` sets every marker option to `"keep"`, so tidy normalises the layout of blocks and leaves your markers alone. It also renames the ignore directive to `tidy-ignore`; set `markdown.ignore` to change it back.

```json [tidy.json]
{
  "markdown": { "preset": "preserve", "wrap": "always", "width": 80 }
}
```

Adjacent sibling lists alternate markers, so that two lists in a row stay two lists.

### `json`

Covers JSON, JSONC, JSON5 and `package.json`.

| Option       | Type                                        | Default       | Prettier     |
| ------------ | ------------------------------------------- | ------------- | ------------ |
| `quoteProps` | `"as-needed"`, `"consistent"`, `"preserve"` | `"as-needed"` | `quoteProps` |
| `objectWrap` | `"preserve"`, `"collapse"`                  | `"preserve"`  | `objectWrap` |

### `yaml`

| Option | Type                                | Default      | Prettier    |
| ------ | ----------------------------------- | ------------ | ----------- |
| `wrap` | `"preserve"`, `"always"`, `"never"` | `"preserve"` | `proseWrap` |

### `vue`

| Option         | Type    | Default | Prettier                  |
| -------------- | ------- | ------- | ------------------------- |
| `indentBlocks` | boolean | `false` | `vueIndentScriptAndStyle` |

### `astro`

| Option         | Type                        | Default | Prettier                              |
| -------------- | --------------------------- | ------- | ------------------------------------- |
| `shorthand`    | boolean                     | unset   | `astroAllowShorthand`                 |
| `frontMatter`  | boolean                     | `true`  | `astroSkipFrontmatter`, the other way |
| `compress`     | `"jsx"`, `"html"`, `"none"` | `"jsx"` | `astroCompressHTML`                   |
| `indentBlocks` | boolean                     | `true`  | none, the plugin always indents       |

Unset, `shorthand` keeps each attribute as it is written: `true` writes `name={name}` as `{name}`, and `false` the other way. Set `compress` to your project's `compressHTML`, since it decides which whitespace Astro renders. `indentBlocks: false` starts the content of a top-level `<script>` or `<style>` at the margin, as Vue's does. A `<style lang="sass">` always starts at the margin, in Vue too, since Sass rejects an indented first line.

### `svelte`

| Option           | Type                                           | Default                           | Prettier                     |
| ---------------- | ---------------------------------------------- | --------------------------------- | ---------------------------- |
| `sortOrder`      | `"options-scripts-markup-styles"` and the like | `"options-scripts-markup-styles"` | `svelteSortOrder`            |
| `allowShorthand` | boolean                                        | `true`                            | `svelteAllowShorthand`       |
| `indentBlocks`   | boolean                                        | `true`                            | `svelteIndentScriptAndStyle` |

`sortOrder` puts `<svelte:options>`, the scripts, the markup and the style sheet in its order, and `"none"` keeps each where it is written. `allowShorthand: false` writes `{name}` as `name={name}`.

### `sass`

| Option    | Type                   | Default    | What it sets                   |
| --------- | ---------------------- | ---------- | ------------------------------ |
| `dialect` | `"modern"`, `"legacy"` | `"modern"` | The Sass compilers to support. |

`"modern"` is Dart Sass 1.84.0 and later, which let a map, list or call that is a whole value break inside its brackets. `"legacy"` keeps each statement on one line, for older Dart Sass and LibSass. The section also takes the shared options, which override those of `css` for Sass. See [Sass](/docs/languages/#sass).

### `handlebars`

| Option    | Type                                  | Default  | What it sets                     |
| --------- | ------------------------------------- | -------- | -------------------------------- |
| `dialect` | `"auto"`, `"handlebars"`, `"tempura"` | `"auto"` | Which mustache grammar to parse. |

### `xml`

Covers XML, SVG and the other file types `@prettier/plugin-xml` handles. Its options keep that plugin's names.

| Option             | Type                                 | Default      | Plugin                   |
| ------------------ | ------------------------------------ | ------------ | ------------------------ |
| `selfClosingSpace` | boolean                              | `true`       | `xmlSelfClosingSpace`    |
| `sortAttributes`   | boolean                              | `false`      | `xmlSortAttributesByKey` |
| `attributeQuotes`  | `"preserve"`, `"single"`, `"double"` | `"preserve"` | `xmlQuoteAttributes`     |

### `toml`

taplo's settings, in camel case. Defaults are taplo's.

`alignEntries`, `alignComments`, `alignSingleComments`, `arrayAutoExpand`, `arrayAutoCollapse`, `inlineTableExpand`, `compactArrays`, `compactInlineTables`, `compactEntries`, `indentTables`, `indentEntries`, `trailingNewline`, `reorderKeys`, `reorderArrays`, `reorderInlineTables` are booleans. `allowedBlankLines` is a number.

```json [tidy.json]
{
  "toml": { "alignEntries": true, "reorderKeys": false }
}
```

### `dockerfile`

dprint-plugin-dockerfile's settings.

| Option                  | Type    | Default |
| ----------------------- | ------- | ------- |
| `indentStages`          | boolean | `false` |
| `healthcheckCmdNewLine` | boolean | `false` |

### `ini`

Covers `.ini`, `.cfg`, `.editorconfig`, `.npmrc`, `.gitconfig` and the rest.

| Option              | Type    | Default | Plugin                 |
| ------------------- | ------- | ------- | ---------------------- |
| `spaceAroundEquals` | boolean | `true`  | `iniSpaceAroundEquals` |

### `html`, `css`, `graphql`

Shared options only. `css` covers SCSS, Less and Sass.

## Prettier options with no equivalent

| Prettier                        | Why not                                                                                     |
| ------------------------------- | ------------------------------------------------------------------------------------------- |
| `parser`                        | A command-line flag, `--lang`, which takes a code fence's name.                             |
| `filepath`                      | A flag, `--stdin=<path>`.                                                                   |
| `plugins`                       | tidy runs no plugins. Import sorters are `js.sortImports`, and class sorting is `tailwind`. |
| `rangeStart`, `rangeEnd`        | Not supported. Use an [ignore directive](/docs/ignore/).                                    |
| `requirePragma`, `insertPragma` | Not supported.                                                                              |
| `endOfLine: "auto"`             | Not supported. Name the ending you want.                                                    |
| `overrides`                     | A language's section, or a `tidy.json` in the folder.                                       |
| `jsxBracketSameLine`            | Removed in Prettier 3. Use `bracketSameLine`.                                               |
