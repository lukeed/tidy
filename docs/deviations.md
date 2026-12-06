# Deviations from Prettier

tidy prints what Prettier 3.9.9 prints, Astro what prettier-plugin-astro 1.1.2 prints, XML what `@prettier/plugin-xml` 3.4.2 prints, TOML, which Prettier doesn't format, what taplo 0.14.0 prints by default, Dockerfiles what dprint-plugin-dockerfile 0.7.0 prints on its first pass, and INI files what prettier-plugin-ini 1.3.0 prints, except where this file says otherwise. Markdown follows Prettier 3.9.10, and its deviations are in [`markdown-divergences.md`](markdown-divergences.md), which is generated from its cases. Each entry below says what tidy prints instead, why, where the rule is, and whether Luke has signed it off. `crates/tidy/tests/deviations.json` holds every input that was checked against both tools, and `cargo test --test deviations` fails if tidy stops printing what an entry says.

## Process

1. A change that makes tidy print something other than Prettier is a deviation. It is never shipped silently: add an entry here with status `proposed`, add its rows to `tests/deviations.json`, and raise it with Luke for sign-off.
2. Keep a deviation only where Prettier's output changes what the code means (it loses text, changes a value that a program reads, or no longer parses), or where it changes again when formatted again. Where the difference is only layout, print what Prettier prints.
3. Each entry is `proposed` (in the code, awaiting sign-off) or `approved` (with the date). A rejected entry is removed from the code and from this file, and its rows from the test. A deviation that is raised but not yet in the code is listed under [Raised, not in the code](#raised-not-in-the-code).

Most entries come from bun's ports, which correct the places where Prettier's output changes the meaning of the code. When HTML was ported, the corrections that are only layout (an SVG `<text>`, `<script>` and `<dialog>` on their own lines, classes split at ASCII whitespace only) were removed, so HTML prints what Prettier prints there.

## Summary

| Entry                                                                                     | Area                         | Status              |
| ----------------------------------------------------------------------------------------- | ---------------------------- | ------------------- |
| [hbs-doctype](#hbs-doctype)                                                               | handlebars                   | approved 2026-11-01 |
| [hbs-dropped-markup-kept-as-written](#hbs-dropped-markup-kept-as-written)                 | handlebars                   | approved 2026-11-01 |
| [hbs-html-comment-start-and-end](#hbs-html-comment-start-and-end)                         | handlebars                   | approved 2026-11-01 |
| [hbs-escaped-mustache](#hbs-escaped-mustache)                                             | handlebars                   | approved 2026-11-01 |
| [hbs-style-with-mustache](#hbs-style-with-mustache)                                       | handlebars                   | approved 2026-11-01 |
| [hbs-no-break-space](#hbs-no-break-space)                                                 | handlebars                   | approved 2026-11-01 |
| [hbs-no-break-space-in-class](#hbs-no-break-space-in-class)                               | handlebars                   | approved 2026-11-01 |
| [hbs-backslash-before-mustache](#hbs-backslash-before-mustache)                           | handlebars                   | approved 2026-11-01 |
| [hbs-both-quotes-in-value](#hbs-both-quotes-in-value)                                     | handlebars                   | approved 2026-11-01 |
| [hbs-script-textarea-lines](#hbs-script-textarea-lines)                                   | handlebars                   | approved 2026-11-01 |
| [hbs-pre-descendant-whitespace](#hbs-pre-descendant-whitespace)                           | handlebars                   | approved 2026-11-01 |
| [hbs-whitespace-block-in-pre-textarea](#hbs-whitespace-block-in-pre-textarea)             | handlebars                   | approved 2026-11-01 |
| [hbs-void-with-children](#hbs-void-with-children)                                         | handlebars                   | approved 2026-11-01 |
| [hbs-path-round-trip](#hbs-path-round-trip)                                               | handlebars                   | approved 2026-11-01 |
| [hbs-bracketed-segment](#hbs-bracketed-segment)                                           | handlebars                   | approved 2026-11-01 |
| [hbs-hash-key-in-brackets](#hbs-hash-key-in-brackets)                                     | handlebars                   | approved 2026-11-01 |
| [hbs-dropped-arguments](#hbs-dropped-arguments)                                           | handlebars                   | approved 2026-11-01 |
| [hbs-raw-block](#hbs-raw-block)                                                           | handlebars                   | approved 2026-11-01 |
| [hbs-number-exponent](#hbs-number-exponent)                                               | handlebars                   | approved 2026-11-01 |
| [hbs-triple-stash-strip](#hbs-triple-stash-strip)                                         | handlebars                   | approved 2026-11-01 |
| [hbs-comment-dashes](#hbs-comment-dashes)                                                 | handlebars                   | approved 2026-11-01 |
| [hbs-else-chain](#hbs-else-chain)                                                         | handlebars                   | approved 2026-11-01 |
| [hbs-line-separator-columns](#hbs-line-separator-columns)                                 | handlebars                   | approved 2026-11-01 |
| [hbs-ws-ignore-escaped-mustache](#hbs-ws-ignore-escaped-mustache)                         | handlebars                   | approved 2026-11-01 |
| [hbs-svg-layout](#hbs-svg-layout)                                                         | handlebars                   | approved 2026-12-06 |
| [css-escaped-space-before-semicolon](#css-escaped-space-before-semicolon)                 | css/scss/less                | approved 2026-11-01 |
| [css-escaped-space-in-value](#css-escaped-space-in-value)                                 | css/scss/less                | approved 2026-11-01 |
| [css-selector-without-namespace](#css-selector-without-namespace)                         | css/scss/less                | approved 2026-11-01 |
| [css-non-ascii-lowercase](#css-non-ascii-lowercase)                                       | css/scss/less                | approved 2026-11-01 |
| [less-variable-colon-without-space](#less-variable-colon-without-space)                   | less                         | approved 2026-11-01 |
| [less-variable-comment](#less-variable-comment)                                           | less                         | approved 2026-11-01 |
| [css-comment-only-at-rule-params](#css-comment-only-at-rule-params)                       | scss                         | approved 2026-11-01 |
| [css-line-comment-before-brace-or-semicolon](#css-line-comment-before-brace-or-semicolon) | scss/less                    | approved 2026-11-01 |
| [css-nth-and-keyframe-sign](#css-nth-and-keyframe-sign)                                   | css/scss/less                | approved 2026-11-01 |
| [css-hex-escape-space-in-selector](#css-hex-escape-space-in-selector)                     | css/scss/less                | approved 2026-11-01 |
| [css-attribute-value-escape](#css-attribute-value-escape)                                 | css/scss/less                | approved 2026-11-01 |
| [css-hex-escape-space-in-value](#css-hex-escape-space-in-value)                           | css/scss/less                | approved 2026-11-01 |
| [css-author-defined-names](#css-author-defined-names)                                     | css/scss/less                | approved 2026-11-01 |
| [css-custom-property-values](#css-custom-property-values)                                 | css/scss/less                | approved 2026-11-01 |
| [css-custom-property-line-breaks](#css-custom-property-line-breaks)                       | css/scss/less                | approved 2026-11-01 |
| [css-custom-property-json](#css-custom-property-json)                                     | css/scss/less                | approved 2026-11-01 |
| [css-custom-property-url](#css-custom-property-url)                                       | css/less                     | approved 2026-11-01 |
| [html-pre-without-end-tag](#html-pre-without-end-tag)                                     | html                         | approved 2026-11-01 |
| [html-unquoted-attribute-value](#html-unquoted-attribute-value)                           | html/vue                     | approved 2026-11-01 |
| [html-whitespace-only-pre-textarea](#html-whitespace-only-pre-textarea)                   | html                         | approved 2026-11-01 |
| [html-ignored-void-without-slash](#html-ignored-void-without-slash)                       | html                         | approved 2026-11-01 |
| [html-text-after-nul](#html-text-after-nul)                                               | html/vue                     | approved 2026-11-01 |
| [vue-v-pre-interpolation](#vue-v-pre-interpolation)                                       | vue                          | approved 2026-11-01 |
| [astro-sass-style](#astro-sass-style)                                                     | astro                        | approved 2026-12-02 |
| [astro-sass-margin](#astro-sass-margin)                                                   | astro                        | approved 2026-12-02 |
| [astro-sass-invalid](#astro-sass-invalid)                                                 | astro                        | approved 2026-12-02 |
| [svelte-sass-margin](#svelte-sass-margin)                                                 | svelte                       | approved 2026-12-03 |
| [svelte-stable-output](#svelte-stable-output)                                             | svelte                       | approved 2026-12-03 |
| [svelte-fill-width](#svelte-fill-width)                                                   | svelte                       | approved 2026-12-03 |
| [svelte-whitespace-children](#svelte-whitespace-children)                                 | svelte                       | approved 2026-12-03 |
| [svelte-region-end](#svelte-region-end)                                                   | svelte                       | approved 2026-12-03 |
| [svelte-pre-whitespace](#svelte-pre-whitespace)                                           | svelte                       | approved 2026-12-03 |
| [svelte-expression-comments](#svelte-expression-comments)                                 | svelte                       | approved 2026-12-03 |
| [svelte-pattern-keys](#svelte-pattern-keys)                                               | svelte                       | approved 2026-12-03 |
| [svelte-attribute-quotes](#svelte-attribute-quotes)                                       | svelte                       | approved 2026-12-03 |
| [svelte-void-elements](#svelte-void-elements)                                             | svelte                       | approved 2026-12-03 |
| [svelte-this-parts](#svelte-this-parts)                                                   | svelte                       | approved 2026-12-03 |
| [svelte-pattern-defaults](#svelte-pattern-defaults)                                       | svelte                       | approved 2026-12-03 |
| [svelte-script-regexes](#svelte-script-regexes)                                           | svelte                       | approved 2026-12-03 |
| [svelte-script-parsing](#svelte-script-parsing)                                           | svelte                       | approved 2026-12-03 |
| [svelte-svg-layout](#svelte-svg-layout)                                                   | svelte                       | approved 2026-12-06 |
| [tailwind-handlebars-concat](#tailwind-handlebars-concat)                                 | tailwind                     | approved 2026-12-03 |
| [tailwind-astro](#tailwind-astro)                                                         | tailwind                     | approved 2026-12-03 |
| [tailwind-js-plugins](#tailwind-js-plugins)                                               | tailwind                     | approved 2026-12-03 |
| [astro-unclosed-comment](#astro-unclosed-comment)                                         | astro                        | approved 2026-12-02 |
| [xml-embed-by-name](#xml-embed-by-name)                                                   | xml                          | approved 2026-11-23 |
| [xml-hex-character-reference](#xml-hex-character-reference)                               | xml                          | approved 2026-11-23 |
| [xml-ignore-trims-xml-whitespace](#xml-ignore-trims-xml-whitespace)                       | xml                          | approved 2026-11-23 |
| [xml-doctype-internal-subset](#xml-doctype-internal-subset)                               | xml                          | approved 2026-11-30 |
| [xml-ignore-next-node](#xml-ignore-next-node)                                             | xml                          | approved 2026-11-30 |
| [html-borrowed-markers-once](#html-borrowed-markers-once)                                 | html                         | approved 2026-11-01 |
| [html-svg-text-xml-space-preserve](#html-svg-text-xml-space-preserve)                     | html/vue                     | approved 2026-11-30 |
| [html-svg-text-content-inline](#html-svg-text-content-inline)                             | html/vue                     | approved 2026-12-06 |
| [toml-byte-order-mark](#toml-byte-order-mark)                                             | toml                         | approved 2026-11-01 |
| [toml-embedded](#toml-embedded)                                                           | markdown/css/html/handlebars | approved 2026-11-01 |
| [dockerfile-bare-continuation](#dockerfile-bare-continuation)                             | dockerfile                   | approved 2026-11-23 |
| [dockerfile-empty-continuation-lines](#dockerfile-empty-continuation-lines)               | dockerfile                   | approved 2026-11-23 |
| [dockerfile-quoted-env-value](#dockerfile-quoted-env-value)                               | dockerfile                   | approved 2026-11-23 |
| [dockerfile-env-value-with-tab](#dockerfile-env-value-with-tab)                           | dockerfile                   | approved 2026-11-23 |
| [dockerfile-glued-keyword](#dockerfile-glued-keyword)                                     | dockerfile                   | approved 2026-11-23 |
| [dockerfile-unparsed-continuation](#dockerfile-unparsed-continuation)                     | dockerfile                   | approved 2026-11-23 |
| [dockerfile-read-back](#dockerfile-read-back)                                             | dockerfile                   | approved 2026-11-23 |
| [dockerfile-byte-order-mark](#dockerfile-byte-order-mark)                                 | dockerfile                   | approved 2026-11-23 |
| [dockerfile-embedded](#dockerfile-embedded)                                               | markdown                     | approved 2026-11-23 |
| [ini-space-around-equals](#ini-space-around-equals)                                       | ini                          | approved 2026-11-01 |
| [ini-git-config](#ini-git-config)                                                         | ini                          | approved 2026-11-01 |
| [ini-kept-mode](#ini-kept-mode)                                                           | ini                          | approved 2026-11-23 |
| [ini-empty-section](#ini-empty-section)                                                   | ini                          | approved 2026-11-23 |
| [ini-empty-list](#ini-empty-list)                                                         | ini                          | approved 2026-11-23 |
| [ini-embedded](#ini-embedded)                                                             | markdown                     | approved 2026-11-23 |
| [graphql-block-string-padding](#graphql-block-string-padding)                             | graphql                      | approved 2026-11-02 |
| [graphql-block-string-trailing-space](#graphql-block-string-trailing-space)               | graphql                      | approved 2026-11-02 |
| [js-jsdoc](#js-jsdoc)                                                                     | babel/typescript             | approved 2026-11-02 |
| [js-markdown-fence-length](#js-markdown-fence-length)                                     | babel/typescript             | approved 2026-11-02 |
| [js-stable-output](#js-stable-output)                                                     | babel/typescript             | approved 2026-11-02 |
| [ts-as-const-comment](#ts-as-const-comment)                                               | typescript                   | approved 2026-11-23 |
| [ignore-tools](#ignore-tools)                                                             | all                          | approved 2026-11-18 |
| [the rule in step 2](#process)                                                            | all                          | approved 2026-11-23 |
| [tempura and text mode](#beyond-prettier)                                                 | handlebars                   | approved 2026-10-31 |

## Handlebars

### hbs-doctype

- Status: approved 2026-11-01
- Why: Prettier deletes the doctype, because Glimmer has no node for it. Without it the browser renders the page in quirks mode.
- Where: crates/tidy/src/handlebars/tokenizer.rs:987 (adds a `Doctype` node), printer.rs:364 (prints it as written)
- Parser: handlebars

```
input:    "<!DOCTYPE html>\n<p   ></p>\n"
Prettier: "<p></p>"
tidy:     "<!DOCTYPE html>\n<p></p>"
```

### hbs-dropped-markup-kept-as-written

- Status: approved 2026-11-01
- Why: The HTML tokenizer drops a `<` that does not start a tag, or an unfinished tag at the end, so Prettier loses that text. tidy then prints the whole template as written.
- Where: crates/tidy/src/handlebars/tokenizer.rs:608, tokenizer.rs:1192 (set `has_lost_text`), mod.rs:282 (prints the template as written)
- Parser: handlebars

```
input:    "a <3 b   ></b>\n"
Prettier: "a <b></b>"
tidy:     "a <3 b   ></b>\n"
```

### hbs-html-comment-start-and-end

- Status: approved 2026-11-01
- Why: Prettier loses a character after `<!--`, or moves a mustache out of the comment, so the comment text changes or the mustache renders.
- Where: crates/tidy/src/handlebars/tokenizer.rs:720 (dropped character), tokenizer.rs:1052 (mustache at the start or end of a comment); the comment is then printed as written
- Parser: handlebars

```
input:    "<!---a--><p   ></p>\n"
Prettier: "<!-----><p></p>"
tidy:     "<!---a--><p></p>"
```

### hbs-escaped-mustache

- Status: approved 2026-11-01
- Why: Prettier drops the backslash of `\{{`, so the text becomes a mustache that Handlebars evaluates.
- Where: crates/tidy/src/handlebars/tokenizer.rs:950-969 (comment or tag kept as written), printer.rs:717-720 (`<pre>`), printer.rs:313-335 (ignored text keeps its escapes)
- Parser: handlebars

```
input:    "<!-- \\{{a}} --><p   ></p>\n"
Prettier: "<!-- {{a}} --><p></p>"
tidy:     "<!-- \\{{a}} --><p></p>"
```

### hbs-style-with-mustache

- Status: approved 2026-11-01
- Why: In `<style>`, Prettier drops the backslash of `\{{` and the spaces next to a mustache, which changes the CSS that renders (`0{{b}}0` is one token).
- Where: crates/tidy/src/handlebars/printer.rs:557-570 (such a `<style>` stays raw text), printer.rs:514
- Parser: handlebars

```
input:    "<style   >a{b:\"\\{{c}}\"}</style>\n"
Prettier: "<style>a{b:\"{{c}}\"}</style>"
tidy:     "<style>a{b:\"\\{{c}}\"}</style>"
```

### hbs-no-break-space

- Status: approved 2026-11-01
- Why: Prettier counts U+00A0 as whitespace and deletes it, but it renders as a space. In the component case Prettier also makes `<A>` self-closing, which drops its block content.
- Where: crates/tidy/src/handlebars/printer.rs:265-268 (`is_white_space_node` uses ASCII whitespace), mod.rs:244-245 (empty template)
- Parser: handlebars

```
input:    "{{#a   }} {{/a}}\n"
Prettier: "{{#a}}{{/a}}"
tidy:     "{{#a}} {{/a}}"
```

### hbs-no-break-space-in-class

- Status: approved 2026-11-01
- Why: HTML splits classes only at ASCII whitespace, so `b\u00a0c` is one class. Prettier splits it into two.
- Where: crates/tidy/src/handlebars/printer.rs:686-701
- Parser: handlebars

```
input:    "<a   class=\"b c\"></a>\n"
Prettier: "<a class=\"b c\"></a>"
tidy:     "<a class=\"b c\"></a>"
```

### hbs-backslash-before-mustache

- Status: approved 2026-11-01
- Why: `\\{{` is a literal backslash followed by a live mustache. Prettier prints one backslash, which then escapes the mustache.
- Where: crates/tidy/src/handlebars/printer.rs:318-330 (text before a comment or block), printer.rs:677-679 (attribute value)
- Parser: handlebars

```
input:    "<a   b=\"c\\\\{{d}}\"></a>\n"
Prettier: "<a b=\"c\\{{d}}\"></a>"
tidy:     "<a b=\"c\\\\{{d}}\"></a>"
```

### hbs-both-quotes-in-value

- Status: approved 2026-11-01
- Why: Prettier writes the quote unescaped inside the quoted value, so the value ends early and the rest becomes another attribute.
- Where: crates/tidy/src/handlebars/printer.rs:203-210 (writes `&quot;` or `&apos;`)
- Parser: handlebars

```
input:    "<a   b=c\"d'e></a>\n"
Prettier: "<a b=\"c\"d'e\"></a>"
tidy:     "<a b=\"c&quot;d'e\"></a>"
```

### hbs-script-textarea-lines

- Status: approved 2026-11-01
- Why: Prettier fills the text of `<script>` and `<textarea>` like prose. In the script that puts code after a `//` comment; in the textarea it changes the value.
- Where: crates/tidy/src/handlebars/printer.rs:514-520
- Parser: handlebars

```
input:    "<script   >\n  // a\n  b()\n</script>\n"
Prettier: "<script>\n  // a b()\n</script>"
tidy:     "<script>\n  // a\n  b()\n</script>"
```

### hbs-pre-descendant-whitespace

- Status: approved 2026-11-01
- Why: Prettier keeps whitespace only in the direct text of `<pre>`. Text in a nested element is reflowed, which changes what renders.
- Where: crates/tidy/src/handlebars/printer.rs:717-720 (`pre_depth`)
- Parser: handlebars

```
input:    "<pre   ><b>a\n  b</b></pre>\n"
Prettier: "<pre><b>a b</b></pre>"
tidy:     "<pre><b>a\n  b</b></pre>"
```

### hbs-whitespace-block-in-pre-textarea

- Status: approved 2026-11-01
- Why: Prettier drops a whitespace-only block body even in `<pre>` or `<textarea>`, where the space renders or is the value.
- Where: crates/tidy/src/handlebars/printer.rs:966-967
- Parser: handlebars

```
input:    "<textarea   >{{#a}} {{/a}}</textarea>\n"
Prettier: "<textarea>{{#a}}{{/a}}</textarea>"
tidy:     "<textarea>{{#a}} {{/a}}</textarea>"
```

### hbs-void-with-children

- Status: approved 2026-11-01
- Why: Prettier treats `<imG>` as the void `<img>` and drops its children. Glimmer treats a name with an upper-case letter as a component.
- Where: crates/tidy/src/handlebars/printer.rs:275-281
- Parser: handlebars

```
input:    "<imG   >a</imG>\n"
Prettier: "<imG />"
tidy:     "<imG>a</imG>"
```

### hbs-path-round-trip

- Status: approved 2026-11-01
- Why: Prettier prints the path from the parsed parts, which drops `this/`, `@this`, empty brackets and dots, and adds or moves brackets. The result names a different value, or does not parse.
- Where: crates/tidy/src/handlebars/parser.rs:544-549 and parser.rs:610-611 (path kept as written), printer.rs:1375-1393 (`path_round_trips`)
- Parser: handlebars

```
input:    "{{this/a   }}\n"
Prettier: "{{a}}"
tidy:     "{{this/a}}"
```

### hbs-bracketed-segment

- Status: approved 2026-11-01
- Why: Prettier drops the brackets around a segment that needs them (`[true]`, `[-1]`, `[else]`, `[@b]`, `[b c]`), so it reads as a literal, a keyword, an argument or two names.
- Where: crates/tidy/src/handlebars/printer.rs:1375-1393, printer.rs:1497-1512
- Parser: handlebars

```
input:    "{{a   [true]}}\n"
Prettier: "{{a true}}"
tidy:     "{{a [true]}}"
```

### hbs-hash-key-in-brackets

- Status: approved 2026-11-01
- Why: Prettier prints `[b c]=d` as `b c=d`, which is a parameter and a different key.
- Where: crates/tidy/src/handlebars/parser.rs:378-384
- Parser: handlebars

```
input:    "{{a   [b c]=d}}\n"
Prettier: "{{a b c=d}}"
tidy:     "{{a [b c]=d}}"
```

### hbs-dropped-arguments

- Status: approved 2026-11-01
- Why: The parsers silently drop arguments after a literal, and a hash used as a callee, so Prettier deletes code.
- Where: crates/tidy/src/handlebars/parser.rs:842-845, parser.rs:416-419 (`has_dropped`, so the mustache is printed as written)
- Parser: handlebars

```
input:    "{{\"a\"   b}}\n"
Prettier: "{{\"a\"}}"
tidy:     "{{\"a\"   b}}"
```

### hbs-raw-block

- Status: approved 2026-11-01
- Why: Glimmer turns `{{{{a}}}}` into an ordinary block, so Prettier prints `{{#a}}` and escapes the body, which changes what renders.
- Where: crates/tidy/src/handlebars/parser.rs:796-799
- Parser: handlebars

```
input:    "{{{{a}}}}   {{b}} {{{{/a}}}}\n"
Prettier: "{{#a}} \\{{b}} {{/a}}"
tidy:     "{{{{a}}}}   {{b}} {{{{/a}}}}"
```

### hbs-number-exponent

- Status: approved 2026-11-01
- Why: Prettier prints `String(Number(x))`, which can be `1e+21` or `1e-7`. The Handlebars lexer does not accept exponents.
- Where: crates/tidy/src/handlebars/printer.rs:1356-1371
- Parser: handlebars

```
input:    "{{a   1000000000000000000000}}\n"
Prettier: "{{a 1e+21}}"
tidy:     "{{a 1000000000000000000000}}"
```

### hbs-triple-stash-strip

- Status: approved 2026-11-01
- Why: Prettier prints `{{{a~}}}`, which does not parse, and drops the third brace of a modifier.
- Where: crates/tidy/src/handlebars/printer.rs:1249-1261, tokenizer.rs:1006-1009
- Parser: handlebars

```
input:    "{{{a   }~}}\n"
Prettier: "{{{a~}}}"
tidy:     "{{{a}~}}"
```

### hbs-comment-dashes

- Status: approved 2026-11-01
- Why: Without the `--` form, `{{! a ~}}` reads as a strip mark and `{{!-- a }}` ends at a later `--}}`. Prettier drops the dashes in both cases.
- Where: crates/tidy/src/handlebars/printer.rs:380-383
- Parser: handlebars

```
input:    "{{!--   a ~--}}\n"
Prettier: "{{!   a ~}}"
tidy:     "{{!--   a ~--}}"
```

### hbs-else-chain

- Status: approved 2026-11-01
- Why: Prettier prints only the head of the name after `else` (`if.b` becomes `if`), and folds `{{else}}{{~#if}}` into `{{else if}}`, which loses the `~` and the inner `{{/if}}`.
- Where: crates/tidy/src/handlebars/printer.rs:860-871 (`is_else_if`), printer.rs:921-922 (whole path)
- Parser: handlebars

```
input:    "{{#a   }}{{else if.b c}}{{/a}}\n"
Prettier: "{{#a}}{{else if c}}{{/a}}"
tidy:     "{{#a}}{{else if.b c}}{{/a}}"
```

### hbs-line-separator-columns

- Status: approved 2026-11-01
- Why: Prettier slices source text by line and column, and counts U+2028 and U+2029 as line breaks there, so it cuts comments and ignored nodes at the wrong place.
- Where: No single rule: tidy slices by byte offset, for example crates/tidy/src/handlebars/printer.rs:290-294 (`ignored`)
- Parser: handlebars

```
input:    "a\n {{~! b ~}} <p {{c}} d=\"e\" {{f}} g></p> <!-- {{h}} -->\n {{! prettier-ignore }} {{  i  }} {{!-- j --~}}\n{{k\n  l}} {{~! m }}\n"
Prettier: "a  {{! b }}\n<p {{c}} d=\"e\" {{f}} g></p>\n<!--  {{h} -->\n  {{! prettier-ignore }\n {{  i  }\n{{! j }}\n{{k l}}\n{{! m }}"
tidy:     "a  {{~! b ~}}\n<p {{c}} d=\"e\" {{f}} g></p>\n<!-- {{h}} -->\n {{! prettier-ignore }}\n{{  i  }}\n{{! j ~}}\n{{k l}}\n{{~! m }}"
```

### hbs-ws-ignore-escaped-mustache

- Status: approved 2026-11-01
- Why: With `--html-whitespace-sensitivity ignore`, Prettier joins a word and the next escaped mustache (`p\{{a}}`), which changes the text.
- Where: crates/tidy/src/handlebars/printer.rs:760 (a text next to a text, from an escaped mustache)
- Parser: handlebars

```
input:    "p \\{{a}} {{q   }}\n"
Prettier: "p\\{{a}} {{q}}"
tidy:     "p \\{{a}} {{q}}"
```

### hbs-svg-layout

- Status: approved 2026-12-06
- Why: The Glimmer printer keeps the whitespace between tags as it is written, so the children of an `<svg>` stay on the line of its tags. Whitespace between SVG elements does not render, so tidy puts each one on its own line, as Prettier's HTML printer does. This is only layout, so it is an exception to rule 2 above: Luke asked for SVG to print the same in every markup language. In a `<text>`, in an element that holds text (such as `<title>`, or a block with text in it) and in a `<foreignObject>`, whitespace renders, so their content prints as the rest of the template. Blocks in an SVG print on their own lines too, as they do with `--whitespace ignore`, but an empty `{{else}}` gets no empty line.
- Where: crates/tidy/src/handlebars/svg.rs, printer.rs:322 (`children`), printer.rs:546-566 (`element`), printer.rs:1041 (an empty `{{else}}`)
- Parser: handlebars

```
input:    "<svg viewBox=\"0 0 24 24\"><circle r=\"6\" /><path d=\"m1 1\" /></svg>\n"
Prettier: "<svg viewBox=\"0 0 24 24\"><circle r=\"6\" /><path d=\"m1 1\" /></svg>"
tidy:     "<svg viewBox=\"0 0 24 24\">\n  <circle r=\"6\" />\n  <path d=\"m1 1\" />\n</svg>"

input:    "<svg><g>{{#if a}}<rect />{{/if}}</g><text x=\"0\">a<tspan>b</tspan></text></svg>\n"
Prettier: "<svg><g>{{#if a}}<rect />{{/if}}</g><text x=\"0\">a<tspan>b</tspan></text></svg>"
tidy:     "<svg>\n  <g>\n    {{#if a}}\n      <rect />\n    {{/if}}\n  </g>\n  <text x=\"0\">a<tspan>b</tspan></text>\n</svg>"
```

## CSS, SCSS and Less

### css-escaped-space-before-semicolon

- Status: approved 2026-11-01
- Why: `\ ` at the end of at-rule params is an escaped space. Prettier trims the space, so the backslash escapes the `;` or `)`.
- Where: crates/tidy/src/css/printer.rs:1091-1094 (at-rule), printer.rs:1180-1183 (media feature), printer.rs:766-768 (declaration)
- Parser: scss

```
input:    "a{@extend .a\\ ;}\n"
Prettier: "a {\n  @extend .a\\;\n}\n"
tidy:     "a {\n  @extend .a\\ ;\n}\n"
```

### css-escaped-space-in-value

- Status: approved 2026-11-01
- Why: Prettier prints nothing after a word with a backslash, so `Font\ Awesome\ 5` becomes one word, and `\b c` loses the space that ends the hex escape.
- Where: crates/tidy/src/css/value_groups.rs:491-505, value_groups.rs:1013-1015, value_groups.rs:1098, value_groups.rs:398
- Parser: css

```
input:    "a{b:Font\\ Awesome\\ 5}\n"
Prettier: "a {\n  b: Font\\Awesome\\5;\n}\n"
tidy:     "a {\n  b: Font\\ Awesome\\ 5;\n}\n"
```

### css-selector-without-namespace

- Status: approved 2026-11-01
- Why: `x |b` is a descendant `|b` (no namespace). Prettier prints `x|b` (namespace x), and turns `x,|b` into `x, ,|b`, which does not parse.
- Where: crates/tidy/src/css/selector_parser.rs:375-379, selector_parser.rs:397
- Parser: css

```
input:    "x |b{c:d}\n"
Prettier: "x|b {\n  c: d;\n}\n"
tidy:     "x |b {\n  c: d;\n}\n"
```

### css-non-ascii-lowercase

- Status: approved 2026-11-01
- Why: Prettier lowercases a media query with `toLowerCase`, which turns U+212A KELVIN SIGN into `k`. CSS is case-insensitive only for ASCII.
- Where: crates/tidy/src/css/misc.rs:240-247
- Parser: css

```
input:    "@media (KA){a{b:c}}\n"
Prettier: "@media (ka) {\n  a {\n    b: c;\n  }\n}\n"
tidy:     "@media (Ka) {\n  a {\n    b: c;\n  }\n}\n"
```

### less-variable-colon-without-space

- Status: approved 2026-11-01
- Why: postcss reads `@a:1px` as an at-rule name, and Prettier joins the value without the space after it: `1px solid` becomes `1pxsolid`.
- Where: crates/tidy/src/css/parse.rs:448-452
- Parser: less

```
input:    "@a:1px solid #ccc;\n"
Prettier: "@a: 1pxsolid #ccc;\n"
tidy:     "@a: 1px solid #ccc;\n"
```

### less-variable-comment

- Status: approved 2026-11-01
- Why: Prettier parses the value after postcss has removed comments, then reads comment text at offsets that assume nothing was removed. It deletes comments or prints garbled text such as `b d  c */ d f`.
- Where: crates/tidy/src/css/parse.rs:397-400
- Parser: less

```
input:    "@a: 1px /* why */ solid;\n"
Prettier: "@a: 1px solid;\n"
tidy:     "@a: 1px /* why */ solid;\n"
```

### css-comment-only-at-rule-params

- Status: approved 2026-11-01
- Why: If the only thing after an at-rule name is a `/* */` comment, Prettier cuts it one character short (`/* why *`), so the comment does not close.
- Where: crates/tidy/src/css/parse.rs:753-758
- Parser: scss

```
input:    "@if $a {\n  b: c;\n} @else /* why */ {\n  d: e;\n}\n"
Prettier: "@if $a {\n  b: c;\n} @else  /* why * {\n  d: e;\n}\n"
tidy:     "@if $a {\n  b: c;\n} @else /* why */ {\n  d: e;\n}\n"
```

### css-line-comment-before-brace-or-semicolon

- Status: approved 2026-11-01
- Why: When `{` or `;` is on the line after a `//` comment, Prettier moves it onto the comment line, where it becomes part of the comment. Less also blanks quotes and `*` in such comments.
- Where: crates/tidy/src/css/parse.rs:787-795 (at-rules), parse.rs:853-858 (`@media` query), parse.rs:424-430 (Less mixin call), parse.rs:666-672 (declaration)
- Parser: scss

```
input:    "@media (min-width: 1px) // Why\n{\n  a {\n    b: c;\n  }\n}\n"
Prettier: "@media (min-width: 1px) // Why {\n  a {\n    b: c;\n  }\n}\n"
tidy:     "@media (min-width: 1px) // Why\n{\n  a {\n    b: c;\n  }\n}\n"
```

### css-nth-and-keyframe-sign

- Status: approved 2026-11-01
- Why: Prettier puts a space after a leading `+` in `:nth-*()` and in a keyframe selector (`+ 50%`). Both are then invalid and the browser drops the rule.
- Where: crates/tidy/src/css/printer.rs:1371-1387
- Parser: css

```
input:    ":nth-child(+n+3){c:d}\n"
Prettier: ":nth-child(+ n + 3) {\n  c: d;\n}\n"
tidy:     ":nth-child(+n + 3) {\n  c: d;\n}\n"
```

### css-hex-escape-space-in-selector

- Status: approved 2026-11-01
- Why: The first space after a hex escape (`\31 `) ends the escape. Prettier collapses `\31  .b` to `\31 .b`, which turns a descendant selector into a compound one.
- Where: crates/tidy/src/css/printer.rs:1392-1402
- Parser: css

```
input:    ".\\31  .b{c:d}\n"
Prettier: ".\\31 .b {\n  c: d;\n}\n"
tidy:     ".\\31  .b {\n  c: d;\n}\n"
```

### css-attribute-value-escape

- Status: approved 2026-11-01
- Why: Prettier reads `\ ` or the space after a hex escape as the end of the value and the start of a flag: `[a=b\ c]` becomes `[a="b\" c]`, an unterminated string, and `[a=x\31 i]` gets a flag `i`.
- Where: crates/tidy/src/css/misc.rs:212-216
- Parser: css

```
input:    "[a=x\\31 i]{c:d}\n"
Prettier: "[a=\"x\\31\" i] {\n  c: d;\n}\n"
tidy:     "[a=\"x\\31 i\"] {\n  c: d;\n}\n"
```

### css-hex-escape-space-in-value

- Status: approved 2026-11-01
- Why: `\31 x` is one word and `\31  x` is two. Prettier drops the second space, or breaks the line after `\31`, which splits one word into two.
- Where: crates/tidy/src/css/value_groups.rs:472-484
- Parser: css

```
input:    "a{animation-name:\\31  x}\n"
Prettier: "a {\n  animation-name: \\31 x;\n}\n"
tidy:     "a {\n  animation-name: \\31  x;\n}\n"
```

### css-author-defined-names

- Status: approved 2026-11-01
- Why: Names inside `@plugin` (Tailwind options) and `@font-feature-values` blocks are case-sensitive. Prettier lowercases them (`className` becomes `classname`).
- Where: crates/tidy/src/css/printer.rs:808-815
- Parser: css

```
input:    "@plugin \"@tailwindcss/typography\" {className:wysiwyg}\n"
Prettier: "@plugin \"@tailwindcss/typography\" {\n  classname: wysiwyg;\n}\n"
tidy:     "@plugin \"@tailwindcss/typography\" {\n  className: wysiwyg;\n}\n"
```

### css-custom-property-values

- Status: approved 2026-11-01
- Why: Scripts read a custom property's value as written (`getPropertyValue`), and `style()` queries compare it as written. Prettier lowercases colors and units, rewrites numbers, requotes strings and adds spaces (`1,000` becomes `1, 000`, and a value of spaces gains one on every run).
- Where: crates/tidy/src/css/printer.rs:66-72 (`is_custom_property`), applied at printer.rs:1543, 1569, 1581, 1596 and value_groups.rs:243, 963
- Parser: css

```
input:    "a{--x:#FFF}\n"
Prettier: "a {\n  --x: #fff;\n}\n"
tidy:     "a {\n  --x: #FFF;\n}\n"
```

### css-custom-property-line-breaks

- Status: approved 2026-11-01
- Why: In a long custom property value, Prettier breaks lines and adds spaces after commas that had none (`1,000` becomes `1, 000`), which changes the value as written.
- Where: crates/tidy/src/css/value_groups.rs:1077-1080 (no line after a comma without space), printer.rs:1581
- Parser: css

```
input:    "a {\n  --x: 1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000;\n}\n"
Prettier: "a {\n  --x:\n    1, 000, 1, 000, 1, 000, 1, 000, 1, 000, 1, 000, 1, 000, 1, 000, 1, 000, 1,\n    000, 1, 000, 1, 000, 1, 000, 1, 000, 1, 000, 1, 000;\n}\n"
tidy:     "a {\n  --x:\n    1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000,1,000;\n}\n"
```

### css-custom-property-json

- Status: approved 2026-11-01
- Why: `--x: {"a":1}` is JSON for a script. Prettier parses it as a declaration block and adds a `;`, so the JSON no longer parses.
- Where: crates/tidy/src/css/parse.rs:624-628
- Parser: css

```
input:    "a{--x:{ \"a\": 1 }}\n"
Prettier: "a {\n  --x: {\n    \"a\":1;\n  };\n}\n"
tidy:     "a {\n  --x: { \"a\": 1 };\n}\n"
```

### css-custom-property-url

- Status: approved 2026-11-01
- Why: Prettier treats every `//` as a comment start: `--x: https://a` becomes `--x: https: ; //a`. CSS has no `//` comments, and Less only after a space.
- Where: crates/tidy/src/css/parse.rs:702-706
- Parser: css

```
input:    "a{--x:https://Example.com/A;c:d}\n"
Prettier: "a {\n  --x: https: ; //Example.com/A\n  c: d;\n}\n"
tidy:     "a {\n  --x: https://Example.com/A;\n  c: d;\n}\n"
```

## HTML and Vue

### html-pre-without-end-tag

- Status: approved 2026-11-01
- Why: With an element inside and no end tag, Prettier prints the contents of `<pre>` or `<listing>` as empty plus a stray `>`. Everything after the start tag is lost.
- Where: crates/tidy/src/html/tag.rs:128-136 (`is_verbatim_without_end_tag`), tag.rs:304
- Parser: html

```
input:    "<pre   ><b>a</b>\n"
Prettier: "<pre>>\n"
tidy:     "<pre><b>a</b>\n"
```

### html-unquoted-attribute-value

- Status: approved 2026-11-01
- Why: In HTML an unquoted value ends at whitespace or `>`. Prettier (Angular's lexer) ends it at the first `=`, `/` or no-break space, so `src=a.png?v=1` becomes `src="a.png?v" ="1"`. For some valid inputs Prettier fails with a syntax error; tidy formats them.
- Where: crates/tidy/src/html/lexer.rs:1098-1104 (`End::UnquotedValue` outside Angular)
- Parser: html

```
input:    "<img src=a.png?v=1>\n"
Prettier: "<img src=\"a.png?v\" =\"1\" />\n"
tidy:     "<img src=\"a.png?v=1\" />\n"
```

### html-whitespace-only-pre-textarea

- Status: approved 2026-11-01
- Why: Whitespace that is all of a `<pre>` renders, and in a `<textarea>` it is the value. Prettier collapses it to one space or deletes it.
- Where: crates/tidy/src/html/utilities.rs:254-258
- Parser: html

```
input:    "<textarea>\n\n</textarea>\n"
Prettier: "<textarea> </textarea>\n"
tidy:     "<textarea>\n\n</textarea>\n"
```

### html-ignored-void-without-slash

- Status: approved 2026-11-01
- Why: A void element under `prettier-ignore` without `/>` lends `>` to its neighbor. Prettier assumes `/>` and cuts that many characters from the source, so `src=b>` becomes `src=/>` and `<br>` becomes `<b/>`.
- Where: crates/tidy/src/html/tag.rs:120-126 (`is_verbatim_void_without_slash`), tag.rs:112
- Parser: html

```
input:    "<!-- prettier-ignore --><img   src=b><i>c</i>\n"
Prettier: "<!-- prettier-ignore --><img   src=/><i>c</i>\n"
tidy:     "<!-- prettier-ignore --><img   src=b><i>c</i>\n"
```

### html-text-after-nul

- Status: approved 2026-11-01
- Why: The parser's end-of-file is code 0, so Prettier silently drops everything after a NUL between tags. tidy refuses the file with "Unexpected NUL character" and leaves it unchanged.
- Where: crates/tidy/src/html/parser.rs:671, error.rs:21-23, error.rs:113
- Parser: html

```
input:    "<p   a>b</p>\n<p>c\u0000d</p>\n<p>e</p>\n"
Prettier: "<p a>b</p>\n<p>c</p>\n"
tidy:     "ERROR(2): tidy: Unexpected NUL character | stdout=\"\""
```

### html-borrowed-markers-once

- Status: approved 2026-11-01
- Why: Where an element's contents print as written, or it follows `<!-- prettier-ignore -->`, Prettier prints the markers that its tags borrow from the elements next to them twice: once on their own, and once in the tag. The extra `>` or `</span` is text on the page, and after `<b>a</b>` Prettier also loses the contents of a `<pre>` without an end tag.
- Where: crates/tidy/src/html/print.rs:266 (`print_child`), print.rs:442 (`print_element`)
- Parser: html

```
input:    "<span><!--[if a]><p>b<![endif]--></span>\n"
Prettier: "<span\n  >><!--[if a]><p>b<![endif]--></span</span\n>\n"
tidy:     "<span\n  ><!--[if a]><p>b<![endif]--></span\n>\n"
```

With `--whitespace strict`:

```
input:    "<a><b><!-- prettier-ignore -->\n<i></i></b></a>\n"
Prettier: "<a\n  ><b\n    ><!-- prettier-ignore -->\n    <i></i>></b\n></a>\n"
tidy:     "<a\n  ><b\n    ><!-- prettier-ignore -->\n    <i></i></b\n></a>\n"

input:    "<b>a</b><pre   ><i>x</i>\n"
Prettier: "<b>a</b>><pre>>\n"
tidy:     "<b>a</b><pre><i>x</i>\n"
```

### html-svg-text-xml-space-preserve

- Status: approved 2026-11-30
- Why: An SVG `<text>` under `xml:space="preserve"` renders each space, tab and line break as a space. Prettier collapses its whitespace and indents its lines, which changes the rendered text. tidy prints it, and the elements in it, as it prints a `<pre>`. The `preserve` can be on the `<text>` or any SVG element around it. Firefox keeps the whitespace even under a nearer `xml:space="default"`, so tidy keeps it too. Outside `<text>`, SVG does not render whitespace, so the rest of the file is still formatted.
- Where: crates/tidy/src/html/preprocess.rs:126-141 (`scope_of`), utilities.rs:87-92 (`is_pre_like`), utilities.rs:309-312, print.rs:488
- Parser: html

```
input:    "<svg><text xml:space=\"preserve\">two  spaces</text></svg>\n"
Prettier: "<svg><text xml:space=\"preserve\">two spaces</text></svg>\n"
tidy:     "<svg><text xml:space=\"preserve\">two  spaces</text></svg>\n"

input:    "<svg xml:space=\"preserve\"><text x=\"0\">a  <tspan>b  c</tspan>  d</text></svg>\n"
Prettier: "<svg xml:space=\"preserve\">\n  <text x=\"0\">\n    a\n    <tspan>b c</tspan>\n    d\n  </text>\n</svg>\n"
tidy:     "<svg xml:space=\"preserve\">\n  <text x=\"0\">a  <tspan>b  c</tspan>  d</text>\n</svg>\n"
```

### html-svg-text-content-inline

- Status: approved 2026-12-06
- Why: Prettier prints every SVG element as a block, including the `<tspan>` and `<a>` elements in a `<text>`. The line breaks it puts around them render as spaces, so `a<tspan>b</tspan>` reads "a b", and a word split over two `<tspan>` elements comes apart. tidy prints what a `<text>` holds as inline, so it breaks only where the source has whitespace. The `<text>` itself stays a block, because whitespace between `<text>` elements does not render. Astro already prints it this way.
- Where: crates/tidy/src/html/utilities.rs:434-456 (`css_display`), preprocess.rs:25 (`svg_place`)
- Parser: html, vue

```
input:    "<svg><text x=\"0\">a<tspan>b</tspan> c</text></svg>\n"
Prettier: "<svg>\n  <text x=\"0\">\n    a\n    <tspan>b</tspan>\n    c\n  </text>\n</svg>\n"
tidy:     "<svg>\n  <text x=\"0\">a<tspan>b</tspan> c</text>\n</svg>\n"

input:    "<svg><text x=\"0\">a <tspan font-weight=\"bold\">bold</tspan><tspan>er</tspan></text><text y=\"9\">b</text></svg>\n"
Prettier: "<svg>\n  <text x=\"0\">\n    a\n    <tspan font-weight=\"bold\">bold</tspan>\n    <tspan>er</tspan>\n  </text>\n  <text y=\"9\">b</text>\n</svg>\n"
tidy:     "<svg>\n  <text x=\"0\">a <tspan font-weight=\"bold\">bold</tspan><tspan>er</tspan></text>\n  <text y=\"9\">b</text>\n</svg>\n"
```

### vue-v-pre-interpolation

- Status: approved 2026-11-01
- Why: Vue does not compile anything under `v-pre`, so `{{name}}` renders as that text. Prettier formats it as an expression (`{{ name }}`), which changes the rendered text.
- Where: crates/tidy/src/html/preprocess.rs:205-208
- Parser: vue

```
input:    "<template>\n  <p v-pre>Use {{msg}} and {{a+b}} here</p>\n</template>\n"
Prettier: "<template>\n  <p v-pre>Use {{ msg }} and {{ a + b }} here</p>\n</template>\n"
tidy:     "<template>\n  <p v-pre>Use {{msg}} and {{a+b}} here</p>\n</template>\n"
```

Only visible when the embed hook formats JavaScript, so `tests/deviations.json` doesn't hold it. It was checked through the napi binding with a hook backed by Prettier, as `tests/oracle/conformance.ts` does.

## Astro

### astro-sass-style

- Status: approved 2026-12-02
- Why: tidy formats Sass in the style of its SCSS output, with the same rules for values, as `.sass` files are formatted: double quotes (or `quote`), lowercase hex colors, spaces around operators, and a map, list or call that is a whole value breaking inside its brackets, as it does in SCSS. The plugin's `sass-formatter` only fixes indentation and keeps the rest of each line as written, and it guesses how deep a line is, which changes what some files mean. The structure, the `=` and `+` shorthands and the comments print as the plugin prints them.
- Where: crates/tidy/src/astro/facts.rs (`style`), crates/tidy/src/css/sass.rs
- Parser: astro

```
input:    "<style lang=\"sass\">\n@import 'a.sass'\n.a\n  color: #FFF\n  margin: $b*2\n</style>\n"
Prettier: "<style lang=\"sass\">\n  @import 'a.sass'\n  .a\n    color: #FFF\n    margin: $b*2\n</style>\n"
tidy:     "<style lang=\"sass\">\n@import \"a.sass\"\n.a\n  color: #fff\n  margin: $b * 2\n</style>\n"
```

### astro-sass-margin

- Status: approved 2026-12-02
- Why: Astro hands the content of `<style lang="sass">` to Sass as it is written, and Dart Sass rejects a first line that is indented, so `astro build` fails on the plugin's output: "Indenting at the beginning of the document is illegal". tidy starts each line of the Sass at the margin, at any depth and whatever `indentBlocks` says. Checked with Astro 7.4.14 and Dart Sass 1.108.2.
- Where: crates/tidy/src/astro/facts.rs (`content`, `style`), crates/tidy/src/js/print/jsx/astro.rs (`write_at_margin`)
- Parser: astro

```
input:    "<div>\n<style lang=\"sass\">\n.a\n  b: c\n</style>\n</div>\n"
Prettier: "<div>\n  <style lang=\"sass\">\n    .a\n      b: c\n  </style>\n</div>\n"
tidy:     "<div>\n  <style lang=\"sass\">\n.a\n  b: c\n  </style>\n</div>\n"
```

### astro-sass-invalid

- Status: approved 2026-12-02
- Why: tidy rejects Sass whose indentation Dart Sass rejects, as `astro build` does: a first line that is indented more than the lines after it, children that are not indented the same, or tabs mixed with spaces. The plugin's `sass-formatter` guesses a structure and prints it, which can mean something else than the author wrote, since Dart Sass gives the input no meaning at all. Indentation that every line shares is removed first, as the plugin does.
- Where: crates/tidy/src/css/sass.rs (`blocks`)
- Parser: astro

```
input:    "<style lang=\"sass\">\n  .a\n    color: red\n.b\n  color: blue\n</style>\n"
Prettier: "<style lang=\"sass\">\n  .a\n    color: red\n  .b\n    color: blue\n</style>\n"
tidy:     "!error Indenting at the beginning of the document is illegal"
```

### astro-unclosed-comment

- Status: approved 2026-12-02
- Why: `@astrojs/compiler-rs` reads a `<!--` with no `-->` at the top of the template as trivia up to the next `>`, and the rest of the template after it, so Prettier deletes the text. tidy reports a syntax error instead.
- Where: crates/tidy/src/astro/scan.rs:367
- Parser: astro

```
input:    "<!-- note\n<p>a</p>\n"
Prettier: "\n"
tidy:     "!error Unterminated comment"
```

## Svelte

### svelte-sass-margin

- Status: approved 2026-12-03
- Why: The plugin keeps the content of `<style lang="sass">` as it is written, since it has no formatter for Sass. tidy formats it with its Sass formatter, without the indentation that its lines share, and starts each line at the margin: Vite, through `vitePreprocess`, hands the content to Sass as it is written, and Dart Sass rejects a first line that is indented, so `vite build` fails on indented Sass. Sass that doesn't parse stays as it is written. Checked with Svelte 5.60.0, Vite 8.4.1, `@sveltejs/vite-plugin-svelte` 7.3.3 and Dart Sass 1.108.2.
- Where: crates/tidy/src/svelte/code.rs (`sass`, `write_body`), print.rs (`embed_tag`)
- Parser: svelte

```
input:    "<style lang=\"sass\">\n  .a\n      b:   c\n</style>\n"
Prettier: "<style lang=\"sass\">\n  .a\n      b:   c\n</style>\n"
tidy:     "<style lang=\"sass\">\n.a\n  b: c\n</style>\n"
```

### svelte-stable-output

- Status: approved 2026-12-03
- Why: Where only closing brackets follow a comment in an expression of the markup, the output prints the comment after the whole expression, and the next formatting attaches it there: the expression no longer breaks around it, and the comment moves to the indent of the expression. tidy attaches it there in the first run, as `js-stable-output` does for scripts, so that a formatted component passes `tidy check`. That is a comment that only `)` of parentheses follow, and in the head of a block, a block comment on its own line that only `)` and `]` follow.
- Where: crates/tidy/src/js/ast/comments.rs (`decorate`, `closes_only`), crates/tidy/src/svelte/code.rs (`write_js_expression`)
- Parser: svelte

```
input:    "<p>\n  {ok ? b : (\n    c // or else\n  )}\n</p>\n"
Prettier: "<p>\n  {ok\n    ? b\n    : c} // or else\n</p>\n"
tidy:     "<p>\n  {ok ? b : c // or else\n  }\n</p>\n"

input:    "{#each [\n  \"x\",\n  \"y\"\n  /* \"z\" */\n] as it}\n  <p>{it}</p>\n{/each}\n"
Prettier: "{#each [\"x\", \"y\"] as it}\n  /* \"z\" */\n  <p>{it}</p>\n{/each}\n"
tidy:     "{#each [\"x\", \"y\"]\n/* \"z\" */\n as it}\n  <p>{it}</p>\n{/each}\n"
```

### svelte-fill-width

- Status: approved 2026-12-03
- Why: Where text starts with white space, the plugin puts a line first in the fill of its words. A fill alternates content and separator, so every word then sits where a separator belongs, and the fill measures each word one step late: the line goes past the width by up to a word. The next run can wrap the text another way. tidy puts an empty content before that line, so the text wraps at the width, as Prettier's HTML printer wraps it.
- Where: crates/tidy/src/svelte/doc.rs (`write`)
- Parser: svelte

```
input:    "<p>\n  <b>Tab</b>\n  in combination with the following keyboard shortcuts, everything should be\n  reachable using only your keyboard.\n</p>\n"
Prettier: "<p>\n  <b>Tab</b>\n  in combination with the following keyboard shortcuts, everything should be reachable\n  using only your keyboard.\n</p>\n"
tidy:     "<p>\n  <b>Tab</b>\n  in combination with the following keyboard shortcuts, everything should be\n  reachable using only your keyboard.\n</p>\n"
```

### svelte-whitespace-children

- Status: approved 2026-12-03
- Why: The plugin drops the children of an element that are only white space, unless the element is inline and keeps a space, but it lays the tags out otherwise than for an element without children: the `>` can't break onto its own line. Its output has no children, so the next run lays it out the other way. tidy prints such an element as one without children.
- Where: crates/tidy/src/svelte/print.rs (`drops_children`, `should_hug`)
- Parser: svelte

```
input:    "<Comp.Sub>\n</Comp.Sub>{#each items as { a: { b }, ...c }}\n{:else}\n{/each}\n"
Prettier: "<Comp.Sub></Comp.Sub>{#each items as { a: { b }, ...c }}\n\n{:else}\n\n{/each}\n"
tidy:     "<Comp.Sub\n></Comp.Sub>{#each items as { a: { b }, ...c }}\n\n{:else}\n\n{/each}\n"
```

### svelte-region-end

- Status: approved 2026-12-03
- Why: When the plugin sorts the parts of a component, an `#endregion` comment right after a script stays with that script. Where another script follows the comment, the plugin also takes it as a leading comment of that script, with the blank line after it, so its own output changes on the next run. tidy leaves an `#endregion` comment with the part before it.
- Where: crates/tidy/src/svelte/print.rs (`is_region_end_trail`, `remove_and_get_leading_comments`)
- Parser: svelte

```
input:    "<!-- #region x -->\n<script module>\n  let m;\n</script>\n<!-- #endregion -->\n\n<!-- about the script -->\n<script>\n  let a;\n</script>\n"
Prettier: "<!-- #region x -->\n<script module>\n  let m;\n</script>\n\n<!-- #endregion -->\n\n<!-- about the script -->\n<script>\n  let a;\n</script>\n"
tidy:     "<!-- #region x -->\n<script module>\n  let m;\n</script>\n<!-- #endregion -->\n\n<!-- about the script -->\n<script>\n  let a;\n</script>\n"
```

### svelte-pre-whitespace

- Status: approved 2026-12-03
- Why: White space in `<pre>` and `<textarea>` is content, also in a block of Svelte inside them. The plugin indents the content of the block, which changes the text that shows. tidy keeps it as it is written.
- Where: crates/tidy/src/svelte/print.rs
- Parser: svelte

```
input:    "<pre>{#if a}  b{/if}</pre>\n"
Prettier: "<pre>{#if a}\n    b{/if}</pre>\n"
tidy:     "<pre>{#if a}  b{/if}</pre>\n"
```

### svelte-expression-comments

- Status: approved 2026-12-03
- Why: The plugin loses a comment around an expression, or keeps a `(` of the parentheses it removes from the two functions of a `bind:`, which Svelte then rejects. tidy keeps the comment, and both parentheses or neither.
- Where: crates/tidy/src/svelte/code.rs (`write_js_expression`)
- Parser: svelte

```
input:    "<input bind:value={/* c */ (a, b)} />\n"
Prettier: "<input bind:value={/* c */ (a, b} />\n"
tidy:     "<input bind:value={/* c */ a, b} />\n"

input:    "{a // b\n}\n"
Prettier: "{a}\n"
tidy:     "{a // b\n}\n"
```

### svelte-pattern-keys

- Status: approved 2026-12-03
- Why: The plugin prints `{ x: b = 1 }` as `{ b = 1 }`, which reads another property. tidy keeps the key.
- Where: crates/tidy/src/svelte/pattern.rs
- Parser: svelte

```
input:    "{#await p then { x: b = 1 }}{b}{/await}\n"
Prettier: "{#await p then { b = 1 }}{b}{/await}\n"
tidy:     "{#await p then { x: b = 1 }}{b}{/await}\n"
```

### svelte-attribute-quotes

- Status: approved 2026-12-03
- Why: The plugin puts double quotes around a value that has a double quote in it, which ends the value early. tidy keeps the quotes the value is written in.
- Where: crates/tidy/src/svelte/print.rs
- Parser: svelte

```
input:    "<Child prop='\"' />\n"
Prettier: "<Child prop=\"\"\" />\n"
tidy:     "<Child prop='\"' />\n"
```

### svelte-void-elements

- Status: approved 2026-12-03
- Why: The plugin gives `<keygen>` an end tag, which Svelte rejects for a void element. tidy writes it as `<keygen />`.
- Where: crates/tidy/src/svelte/print.rs
- Parser: svelte

```
input:    "<keygen>\n"
Prettier: "<keygen></keygen>\n"
tidy:     "<keygen />\n"
```

### svelte-this-parts

- Status: approved 2026-12-03
- Why: The plugin keeps only the first text of `this="h{n}"` on `<svelte:element>`, which loses the expression. tidy keeps all of its parts.
- Where: crates/tidy/src/svelte/print.rs
- Parser: svelte

```
input:    "<svelte:element this=\"h{n}\" />\n"
Prettier: "<svelte:element this=\"h\" />\n"
tidy:     "<svelte:element this=\"h{n}\" />\n"
```

### svelte-pattern-defaults

- Status: approved 2026-12-03
- Why: The plugin throws on a default value that is a call or a template in a pattern of `{#each}` or `{:then}`. tidy formats the component and keeps the pattern as it is written.
- Where: crates/tidy/src/svelte/pattern.rs
- Parser: svelte

```
input:    "{#each a as { b = f() }}{b}{/each}\n"
Prettier: "!error unknown node type: CallExpression"
tidy:     "{#each a as { b = f() }}{b}{/each}\n"
```

### svelte-script-regexes

- Status: approved 2026-12-03
- Why: The plugin finds `<script>` and `<style>` with regular expressions, before Svelte parses the component. They don't know attributes, comments or strings, so a `<script>` inside an attribute's value makes the plugin throw, or empty a script. tidy parses the component as Svelte does.
- Where: crates/tidy/src/svelte/parser.rs
- Parser: svelte

```
input:    "<noscript><a href=\"</noscript><script>x()</script>\">t</a></noscript>\n"
Prettier: "!error Expected token ="
tidy:     "<noscript><a href=\"</noscript><script>x()</script>\">t</a></noscript>\n"
```

### svelte-script-parsing

- Status: approved 2026-12-03
- Why: tidy parses a script as `babel-ts` with oxc, which accepts `await` in a function that isn't `async`, as TypeScript's parser does, and leaves that error to the type checker. The plugin's Babel rejects it and keeps the script as written. tidy formats the code, and `tsc` or Svelte's compiler reports the error. oxc has no `a::b` (the function bind proposal, which Babel reads), so tidy keeps such a script as it is written.
- Where: crates/tidy/src/js/template/js.rs (`parse`)
- Parser: svelte

```
input:    "<script>\nfunction f() { await g() }\n</script>\n"
Prettier: "<script>\nfunction f() { await g() }\n</script>\n"
tidy:     "<script>\n  function f() {\n    await g();\n  }\n</script>\n"

input:    "<script>\nconst a = b::c\n</script>\n"
Prettier: "<script>\n  const a = b::c;\n</script>\n"
tidy:     "<script>\nconst a = b::c\n</script>\n"
```

### svelte-svg-layout

- Status: approved 2026-12-06
- Why: prettier-plugin-svelte treats SVG elements as inline, so the children of an `<svg>` stay on one line, with the `>` of each tag moved to hug the next. Whitespace between SVG elements does not render, so tidy treats them as block elements, as Prettier's HTML printer does. This is only layout, so it is an exception to rule 2 above: Luke asked for SVG to print the same in every markup language. Components and `<svelte:element>` in an SVG count as SVG elements. In a `<text>`, in an element that holds text (such as `<title>`) and in a `<foreignObject>`, whitespace renders, so their elements print as before. Blocks such as `{#if}` keep the plugin's layout, as they do beside a `<div>`.
- Where: crates/tidy/src/svelte/svg.rs, print.rs:490 (`is_block_element`)
- Parser: svelte

```
input:    "<svg viewBox=\"0 0 24 24\"><circle r=\"6\" /><path d=\"m1 1\" /><text x=\"0\">a<tspan>b</tspan></text></svg>\n"
Prettier: "<svg viewBox=\"0 0 24 24\"\n  ><circle r=\"6\" /><path d=\"m1 1\" /><text x=\"0\">a<tspan>b</tspan></text></svg\n>\n"
tidy:     "<svg viewBox=\"0 0 24 24\">\n  <circle r=\"6\" />\n  <path d=\"m1 1\" />\n  <text x=\"0\">a<tspan>b</tspan></text>\n</svg>\n"
```

## Tailwind CSS

### tailwind-handlebars-concat

- Status: approved 2026-12-03
- Why: `prettier-plugin-tailwindcss` sorts each string of a `{{concat}}` as a class list of its own, and removes the whitespace at its ends. The whitespace at an end that something else follows is what separates the last class from it: `{{concat "p-4 m-2 " extra}}` renders `p-4 m-2 flex`, and the plugin's `{{concat "m-2 p-4" extra}}` renders `m-2 p-4flex`, which loses two classes. tidy keeps one space at an end of a string that another argument follows, or comes before, without whitespace between them, as bun does.
- Where: crates/tidy/src/handlebars/tailwind.rs (`touches_of`)
- Parser: handlebars

```
input:    "<div class={{concat \"p-4 m-2 \" extra}}></div>\n"
Prettier: "<div class={{concat \"m-2 p-4\" extra}}></div>"
tidy:     "<div class={{concat \"m-2 p-4 \" extra}}></div>"
```

### tailwind-astro

- Status: approved 2026-12-03
- Why: `prettier-plugin-tailwindcss` 0.8.1 reads the tree of Astro's old compiler, and `prettier-plugin-astro` 1.1.2 gives it a tree of another shape, so Prettier sorts no class in an Astro component. tidy sorts them with the plugin's rules for Astro: `class`, `className` and `class:list`, as oxfmt does.
- Where: crates/tidy/src/astro/tailwind.rs
- Parser: astro

```
input:    "<div class=\"p-4 m-2\"></div>\n"
Prettier: "<div class=\"p-4 m-2\"></div>\n"
tidy:     "<div class=\"m-2 p-4\"></div>\n"
```

### tailwind-js-plugins

- Status: approved 2026-12-03
- Why: A style sheet's `@plugin` and `@config` load JavaScript, which tidy doesn't run. The classes that the script adds are unknown to tidy, so they sort first, in their order, as the plugin sorts any class that Tailwind doesn't know. tidy says which scripts it didn't run once per run.
- Where: crates/tidy/src/tailwind/stylesheet.rs (`build`)
- Parser: html, with `@import "tailwindcss"; @plugin "./plugin.js";`, where the plugin adds `.fancy { color: red }`

```
input:    "<div class=\"fancy p-4\"></div>\n"
Prettier: "<div class=\"p-4 fancy\"></div>\n"
tidy:     "<div class=\"fancy p-4\"></div>\n"
```

## XML

### xml-embed-by-name

- Status: approved 2026-11-23
- Why: The plugin formats the content of any element that is named after one of Prettier's parsers as code in that language: `<remark>` as Markdown, `<yaml>`, `<json>`, `<html>`, `<css>`. These are ordinary elements whose text is data, such as DocBook's `<remark>`, and formatting it changes the text. tidy formats code only in `<style>` and `<script>` with a `type` of `text/...`, as the plugin does there.
- Where: crates/tidy/src/xml/print.rs:392 (`embedded_language`)
- Parser: xml

```
input:    "<article>\n  <remark>Use *this*   or  _that_.</remark>\n</article>\n"
Prettier: "<article>\n  <remark>\nUse _this_ or _that_.\n  </remark>\n</article>\n"
tidy:     "<article>\n  <remark>Use *this*   or  _that_.</remark>\n</article>\n"
```

Found in `docbook/xslt10-stylesheets`, where these are the only files that `tests/oracle/xml.ts` prints differently. The oracle limits the plugin's embedding to `<style>` and `<script>` unless `--plugin-embed` is set.

### xml-hex-character-reference

- Status: approved 2026-11-23
- Why: The plugin's lexer reads only the first digit of a hexadecimal character reference (`&#x[a-fA-F0-9]`), so `&#x41;` is the reference `&#x4` and then the text `1;`. With `--whitespace ignore`, a space goes between them, and the output is no longer well-formed XML. tidy reads `&#x41;` as one reference. A reference without `;` is read as the plugin reads it, so the same files parse. With `--whitespace preserve`, an element that only holds such a reference now has no text, and prints as the plugin prints one that holds `&#65;`.
- Where: crates/tidy/src/xml/lexer.rs:120
- Parser: xml, with `--whitespace ignore` or `preserve`

```
input:    "<a>one &amp; two &#65; three &#x41; four</a>\n"
Prettier: "<a>\n  one &amp; two &#65; three &#x4 1; four\n</a>\n"
tidy:     "<a>\n  one &amp; two &#65; three &#x41; four\n</a>\n"
```

With `--whitespace preserve`:

```
input:    "<a><b>&#x41;</b><c>&#65;</c></a>\n"
Prettier: "<a>\n  <b>&#x41;</b>\n  <c>\n    &#65;\n  </c>\n</a>\n"
tidy:     "<a>\n  <b>\n    &#x41;\n  </b>\n  <c>\n    &#65;\n  </c>\n</a>\n"
```

In the corpus of `tests/oracle/xml.ts`, this changes 67 files with `--whitespace ignore` or `preserve`, most in `docbook/xslt10-stylesheets`, where `&#x2022;` (a bullet) becomes `&#x2 022;`.

### xml-ignore-trims-xml-whitespace

- Status: approved 2026-11-23
- Why: With `--whitespace ignore`, the plugin trims text with JavaScript's `\s`, which also matches a no-break space and other characters that XML doesn't count as whitespace. An element that holds only a no-break space loses it. tidy trims only space, tab and line feed.
- Where: crates/tidy/src/xml/print.rs:204 (`words`)
- Parser: xml, with `--whitespace ignore`

```
input:    "<a><b>\u00a0</b><c>\u00a0x\u00a0</c></a>\n"
Prettier: "<a>\n  <b></b>\n  <c>x</c>\n</a>\n"
tidy:     "<a>\n  <b>\u00a0</b>\n  <c>\u00a0x\u00a0</c>\n</a>\n"
```

In the corpus of `tests/oracle/xml.ts`, this changes 9 files. One is an SVG of Vite's documentation, where `<tspan>` elements that hold a no-break space put the spaces between "Vite", "Dev" and "Server", and the plugin removes them.

### xml-doctype-internal-subset

- Status: approved 2026-11-30
- Why: A DOCTYPE can declare entities in an internal subset (`[ <!ENTITY ...> ]`), as SVG exporters such as Illustrator write. The plugin's parser has no rule for it and rejects the file. tidy keeps the subset as written.
- Where: crates/tidy/src/xml/lexer.rs:165, lexer.rs:178-207 (`subset`, `declaration`), parser.rs:76-79, print.rs:94-97
- Parser: xml

```
input:    "<!DOCTYPE svg [\n  <!ENTITY ns \"http://ns.adobe.com/Flows/1.0/\">\n]>\n<svg xmlns:x=\"&ns;\"><rect/></svg>\n"
Prettier: "ERROR: SyntaxError: unexpected character: ->[<- at offset: 14, skipped 1 characters. (1:15)"
tidy:     "<!DOCTYPE svg [\n  <!ENTITY ns \"http://ns.adobe.com/Flows/1.0/\">\n]>\n<svg xmlns:x=\"&ns;\"><rect /></svg>\n"
```

### xml-ignore-next-node

- Status: approved 2026-11-30
- Why: The plugin keeps only ranges as written (`prettier-ignore-start` and `-end` between the children of one element). It formats the node after `<!-- prettier-ignore -->`, so a generated file, such as an icon sprite or an exported diagram, cannot be kept as written. tidy keeps that node as written, as Prettier does in HTML. Before the root element, the directive keeps the whole element.
- Where: crates/tidy/src/xml/print.rs:110-112 (`item`), print.rs:214 (`fragment`), print.rs:478-516 (`ignored_items`)
- Parser: xml

```
input:    "<!-- prettier-ignore -->\n<svg><g><rect/><rect/></g></svg>\n"
Prettier: "<!-- prettier-ignore -->\n<svg><g><rect /><rect /></g></svg>\n"
tidy:     "<!-- prettier-ignore -->\n<svg><g><rect/><rect/></g></svg>\n"

input:    "<a>\n  <!-- prettier-ignore -->\n  <b   c=\"d\"/>\n  <e   f=\"g\"/>\n</a>\n"
Prettier: "<a>\n  <!-- prettier-ignore -->\n  <b c=\"d\" />\n  <e f=\"g\" />\n</a>\n"
tidy:     "<a>\n  <!-- prettier-ignore -->\n  <b   c=\"d\"/>\n  <e f=\"g\" />\n</a>\n"
```

## TOML

The reference is the taplo 0.14.0 crate, run as `taplo fmt` runs it. `tests/oracle/toml` compares the two, and checks tidy's lexer against logos 0.12, which taplo's is built with.

### toml-byte-order-mark

- Status: approved 2026-11-01
- Why: taplo's lexer has no token for U+FEFF, so `taplo fmt` rejects a file that starts with a byte order mark. tidy keeps the mark, as it does in every other language, and formats the rest.
- Where: crates/tidy/src/toml/mod.rs (`Formatter::format`)
- Parser: toml

```
input:  "\u{feff}a=1"
taplo:  error: unexpected token
tidy:   "\u{feff}a = 1\n"
```

Found in `vlang/v`, `vlib/toml/tests/testdata/toml_with_utf8_bom.toml`, the only file of the corpus that the oracle prints differently.

### toml-embedded

- Status: approved 2026-11-01
- Why: Prettier has no TOML formatter, so it leaves TOML front matter (`+++`) and ` ```toml ` code blocks as they are written. tidy formats them with taplo's style, as it formats YAML front matter and JSON code blocks with Prettier's.
- Where: crates/tidy/src/embed.rs (`own`, `builtin`)
- Parser: markdown, css, scss, less, html, vue, handlebars

````
input:    "+++\ntitle=\"x\"\n+++\n\n```toml\na=1\n```\n"
Prettier: "+++\ntitle=\"x\"\n+++\n\n```toml\na=1\n```\n"
tidy:     "+++\ntitle = \"x\"\n+++\n\n```toml\na = 1\n```\n"
````

## Dockerfile

dprint-plugin-dockerfile's output often reads back differently: on 202 of 342 corpus files, formatting it again changes it, and the later passes can break a file. tidy prints dprint's first pass, except where that pass changes what Docker reads, or where dprint would read it back differently. tidy's output then doesn't change when it is formatted again, on the plugin's specs and the corpus.

### dockerfile-bare-continuation

- Status: approved 2026-11-23
- Why: dprint's parser ends an instruction at a line with only a line continuation, so the lines after it become instructions of their own. Docker continues the instruction. dprint's first pass writes such lines itself, from lines of only whitespace, so its second pass breaks official images such as `httpd` and `buildpack-deps`.
- Where: crates/tidy/src/dockerfile/parse.rs (`breakable`)
- Parser: dockerfile

```
input:  "RUN a \\\n\\\n  b\n"
dprint: "RUN a\n\nb\n"
tidy:   "RUN a \\\n\\\n  b\n"
```

### dockerfile-empty-continuation-lines

- Status: approved 2026-11-23
- Why: Docker skips the empty lines after a line continuation, so the instruction goes on. dprint ends it there, drops the continuation, and the next lines become instructions of their own. tidy keeps one instruction, without the empty lines that Docker ignores. A continuation at the end of the file still drops, as dprint drops it.
- Where: crates/tidy/src/dockerfile/parse.rs (`breakable`)
- Parser: dockerfile

```
input:  "RUN a \\\n\n  b\n"
dprint: "RUN a\n\nb\n"
tidy:   "RUN a \\\n  b\n"
```

### dockerfile-quoted-env-value

- Status: approved 2026-11-23
- Why: dprint quotes an `ENV` value that has a space again, from its content without escapes: `'a $HOME b'` becomes `"a $HOME b"`, which expands `$HOME`, and `"say \"hi\" now"` loses its escapes, so its quotes no longer match. A quoted value over lines is joined into one line, and a comment line in it becomes part of the value. tidy keeps a quoted value as it is written.
- Where: crates/tidy/src/dockerfile/print.rs (`breakable`)
- Parser: dockerfile

```
input:  "ENV A='a $HOME b' B=\"say \\\"hi\\\" now\"\n"
dprint: "ENV A=\"a $HOME b\" B=\"say \"hi\" now\"\n"
tidy:   "ENV A='a $HOME b' B=\"say \\\"hi\\\" now\"\n"
```

```
input:  "ENV A=\"a \\\n  b\"\n"
dprint: "ENV A=\"a   b\"\n"
tidy:   "ENV A=\"a \\\n  b\"\n"
```

### dockerfile-env-value-with-tab

- Status: approved 2026-11-23
- Why: dprint quotes the value of `ENV name value` when it has a space, but not when it has a tab only. Without quotes, the tab separates two variables.
- Where: crates/tidy/src/dockerfile/print.rs (`breakable`)
- Parser: dockerfile

```
input:  "ENV A a\tb\n"
dprint: "ENV A=a\tb\n"
tidy:   "ENV A=\"a\tb\"\n"
```

### dockerfile-glued-keyword

- Status: approved 2026-11-23
- Why: dprint reads a keyword glued to its text, as in `RUN-script` or `bzip2`, as an instruction without a grammar, and puts a space after the keyword. That turns an invalid line into a different instruction, `RUN -script`, and splits words such as `bzip2` in template lines. tidy keeps the line as it is written.
- Where: crates/tidy/src/dockerfile/parse.rs (`misc`)
- Parser: dockerfile

```
input:  "RUN-script is not one\n"
dprint: "RUN -script is not one\n"
tidy:   "RUN-script is not one\n"
```

### dockerfile-unparsed-continuation

- Status: approved 2026-11-23
- Why: dprint keeps a line that doesn't parse as it is written, but parses the lines it continues to on their own, so they lose their indent and can become instructions. tidy keeps the line with the lines it continues to.
- Where: crates/tidy/src/dockerfile/parse.rs (`unknown_line`), crates/tidy/src/dockerfile/print.rs (`instruction`)
- Parser: dockerfile

```
input:  "COPY --from=build \\\n  only-one\n"
dprint: "COPY --from=build \\\nonly -one\n"
tidy:   "COPY --from=build \\\n  only-one\n"
```

### dockerfile-read-back

- Status: approved 2026-11-23
- Why: Some of dprint's choices depend on whitespace that its own output changes, so formatting again moves the text. tidy makes each choice from what reads back the same: a comment takes its indent from the nearest line with text, but not from the first line, whose whitespace is the gap after the keyword; a first line of only whitespace prints as a bare continuation; a comment inside a quote keeps its indent; and with `indentStages`, the indent that a stage adds isn't read back as content. These change dprint's first pass only where dprint would change its own output.
- Where: crates/tidy/src/dockerfile/print.rs (`breakable`, `indent_around`)
- Parser: dockerfile

The input is dprint's first pass of a line from the official nginx image:

```
input:  "RUN set -x \\\n            && tempDir=1 \\\n            # (note)\n \\\n            # next\n            && b\n"
dprint: "RUN set -x \\\n            && tempDir=1 \\\n # (note)\n \\\n            # next\n            && b\n"
tidy:   "RUN set -x \\\n            && tempDir=1 \\\n            # (note)\n \\\n            # next\n            && b\n"
```

### dockerfile-byte-order-mark

- Status: approved 2026-11-23
- Why: dprint drops a byte order mark. tidy keeps it, as it does in every other language.
- Where: crates/tidy/src/dockerfile/mod.rs (`Formatter::format`)
- Parser: dockerfile

```
input:  "﻿FROM a\n"
dprint: "FROM a\n"
tidy:   "﻿FROM a\n"
```

### dockerfile-embedded

- Status: approved 2026-11-23
- Why: Prettier has no Dockerfile formatter, so it leaves ` ```dockerfile ` code blocks as they are written. tidy formats them as it formats a Dockerfile, at the start of a line only, since indenting a heredoc would change it.
- Where: crates/tidy/src/embed.rs (`own`, `builtin`)
- Parser: markdown

````
input:    "```dockerfile\nfrom   node\n```\n"
Prettier: "```dockerfile\nfrom   node\n```\n"
tidy:     "```dockerfile\nFROM node\n```\n"
````

## INI

tidy formats the files that prettier-plugin-ini formats, but `.pro`, which is mostly qmake's, and `.reg`, which regedit writes in UTF-16. It also formats `.npmrc`. A file that the plugin reads prints as the plugin prints it, with the deviations below. Where an entry shows the plugin's output, it is with `iniSpaceAroundEquals`, but in ini-space-around-equals. `tests/oracle/ini.ts` checks this on a corpus and on generated files, with the plugin's tree changed by ini-empty-section and ini-empty-list.

### ini-space-around-equals

- Status: approved 2026-11-01
- Why: `key = value` is the more common style in INI files. The option `ini.spaceAroundEquals: false` prints `key=value`, the plugin's default.
- Where: crates/tidy/src/ini/mod.rs (`Options::default`)
- Parser: ini

```
input:  "a=1\n"
plugin: "a=1\n"
tidy:   "a = 1\n"
```

### ini-git-config

- Status: approved 2026-11-01
- Why: git writes its config with an indent, and the plugin removes it. In `.gitconfig`, `.gitmodules` and `*.gitconfig`, tidy keeps the indent of each line, in kept mode (see ini-kept-mode).
- Where: crates/tidy/src/ini/parse.rs (`parse`)
- Parser: gitconfig

```
input:  "[core]\n\tbare = false\n"
plugin: "[core]\nbare = false\n"
tidy:   "[core]\n\tbare = false\n"
```

### ini-kept-mode

- Status: approved 2026-11-23
- Why: The plugin rejects a file with a line that isn't a key, a section, a comment or a value of a list: a bare key, `key: value`, a comment after a section, a `]` in a section's name, or a value over lines. tidy formats the file, but keeps the indent of each line, since in such files the indent can carry meaning, as in web-platform-tests metadata. A line indented deeper than the key above it continues that key's value, as in Python's configparser, and stays as written. Keys get the spaces around `=`, sections and comments lose the spaces at their ends, and runs of blank lines become one. This replaces the plan to print these lines in the plugin's style: the plugin removes indents, so a file it can't read would change its meaning.
- Where: crates/tidy/src/ini/parse.rs (`kept`)
- Parser: ini

```
input:  "[a]\nkey = first\n  x=1\n  bare\n"
plugin: error
tidy:   "[a]\nkey = first\n  x=1\n  bare\n"
```

```
input:  "[*.out]   # editor\nindent_size=4\n"
plugin: error
tidy:   "[*.out] # editor\nindent_size = 4\n"
```

### ini-empty-section

- Status: approved 2026-11-23
- Why: The plugin ends an empty section with a line break of its own, so a blank line before the next section becomes two, and each pass adds one more. tidy prints one blank line after an empty section. Where the next line follows directly, this is the plugin's output.
- Where: crates/tidy/src/ini/print.rs (`nodes`)
- Parser: ini

```
input:  "[a]\n\n[b]\nx=1\n"
plugin: "[a]\n\n\n[b]\nx = 1\n"
tidy:   "[a]\n\n[b]\nx = 1\n"
```

### ini-empty-list

- Status: approved 2026-11-23
- Why: After `key =`, the plugin reads a line of only white space as the start of a list without values, and prints a blank line after it that it reads back as the end of the section. tidy prints a key with an empty value, so a second pass doesn't change the file.
- Where: crates/tidy/src/ini/parse.rs (`plugin`)
- Parser: ini

```
input:  "a =\n  \nb = 1\n"
plugin: "a =\n\n\nb = 1\n"
tidy:   "a =\n\nb = 1\n"
```

### ini-embedded

- Status: approved 2026-11-23
- Why: Prettier has no INI formatter of its own, so it leaves ` ```ini ` code blocks as they are written. tidy formats them as it formats an INI file, at the start of a line only, since an indent can continue a value.
- Where: crates/tidy/src/embed.rs (`own`, `builtin`)
- Parser: markdown

````
input:    "```ini\na=1\n```\n"
Prettier: "```ini\na=1\n```\n"
tidy:     "```ini\na = 1\n```\n"
````

## GraphQL

tidy's GraphQL is a port of bun's, which corrects the two places where Prettier changes the value of a block string. `tests/oracle/graphql.ts` compares tidy with Prettier on its fixtures and on a corpus: GitLab's queries and five public schemas. Apart from these entries, tidy prints what Prettier prints there.

### graphql-block-string-padding

- Status: approved 2026-11-02
- Why: The value of a block string of one line keeps its leading and trailing white space. Prettier trims the line, which changes the value. tidy keeps such a string as it is written.
- Where: crates/tidy/src/graphql/print.rs (`block_string`)
- Parser: graphql

```
input:    "\"\"\" padded \"\"\"\nscalar A\n"
Prettier: "\"\"\"\npadded\n\"\"\"\nscalar A\n"
tidy:     "\"\"\" padded \"\"\"\nscalar A\n"
```

### graphql-block-string-trailing-space

- Status: approved 2026-11-02
- Why: The spaces and tabs at the end of a line of a block string are part of its value. Prettier's line breaks drop them. tidy keeps them. In the corpus, Saleor's schema has such lines.
- Where: crates/tidy/src/graphql/print.rs (`block_string`)
- Parser: graphql

```
input:    "\"\"\"\nends in a space \nlast\n\"\"\"\nscalar A\n"
Prettier: "\"\"\"\nends in a space\nlast\n\"\"\"\nscalar A\n"
tidy:     "\"\"\"\nends in a space \nlast\n\"\"\"\nscalar A\n"
```

## JavaScript and TypeScript

### js-jsdoc

- Status: approved 2026-11-02
- Why: Luke decided JSDoc comments are formatted by default, as prettier-plugin-jsdoc does; `js.jsdoc: false` turns it off. The output is oxfmt's with `jsdoc: true`, which follows prettier-plugin-jsdoc. Prettier without the plugin keeps the comments as written. oxfmt and the plugin wrap a comment for the indent it has in the input; a comment that moves to another indent is wrapped again on the next run. tidy wraps it for the indent it has in the output, as in [js-stable-output](#js-stable-output), and keeps the indents of an `@example` object with quoted keys, which oxfmt flattens on the next run. It also indents the lines inside a template literal of a fenced `@example`, which oxfmt leaves at the start of the line, so that the next run finds no fence. And it keeps a comment as written when its new line breaks would hide a tag: a quote in text ends at a line break, but the code span or brace that it hid stays open, so oxfmt reads the tag as text on the next run. It keeps a regular expression in a `@default` value as written, as prettier-plugin-jsdoc does, where oxfmt adds a space after each `:` and `,` in it. It keeps the whole info string of a code fence as written (`ts ignore`, `js {1,3}`), and makes the fence longer than any fence in its code, or of tildes when the info string holds a backtick. oxfmt and the plugin keep only the language and always print three backticks, so a tool loses the meta it reads (starship type-checked its `ts ignore` examples), and an inner fence ends the block early.
- Where: crates/tidy/src/js/jsdoc/ (`write_comment`), crates/tidy/src/js/mod.rs (`Options::jsdoc`)
- Parser: babel, typescript

```
input:    "/**\n * @param {string}   a   the thing\n */\nfunction f(a) {}\n"
Prettier: "/**\n * @param {string}   a   the thing\n */\nfunction f(a) {}\n"
tidy:     "/** @param {string} a The thing */\nfunction f(a) {}\n"
```

### js-markdown-fence-length

- Status: approved 2026-11-02
- Why: Luke decided tidy must not break Markdown. In a `md` or `markdown` template, Prettier picks the length of a `~` fence from the code as written, before the code in it is formatted. When the formatted code has a `~~~` fence of its own (a nested `md` template does), that inner fence closes the outer one, and the rest of the block becomes text. tidy picks the length from the formatted code, so the outer fence is longer than any run of `~` inside it.
- Where: crates/tidy/src/markdown/writer/code.rs (`fenced`)
- Parser: babel, typescript

```
input:    "md`\n\\`\\`\\`js\nmarkdown\\`\n    \\\\\\`\\\\\\`\\\\\\`js\n    console.log('hi');\n    \\\\\\`\\\\\\`\\\\\\`\n\\`\n\\`\\`\\`\n`;\n"
Prettier: "md`\n~~~js\nmarkdown\\`\n  ~~~js\n  console.log(\"hi\");\n  ~~~\n\\`;\n~~~\n`;\n"
tidy:     "md`\n~~~~js\nmarkdown\\`\n  ~~~js\n  console.log(\"hi\");\n  ~~~\n\\`;\n~~~~\n`;\n"
```

### js-stable-output

- Status: approved 2026-11-02
- Why: Luke decided tidy's output must not change when it is formatted again, so that a formatted file passes `tidy check` in CI. Where Prettier's output changes when formatted again, tidy prints Prettier's fixed point: what Prettier prints when it formats its own output until that stays the same. A comment after an expression, inside parentheses around it, is printed after the parentheses; there the next formatting finds it before the `)` of the expression around it, or before the `;` of the statement, and moves it on. tidy places it where it ends up, in one pass. Prettier attaches a comment by where it sits: on a line of its own, at the end of a line, or between code, and by whether a block comment spans lines. Where the output places a comment differently than the input did, as a comment on its own line after `satisfies` that is printed after it, tidy formats its output once more and prints that. A one-line block comment before the first `|` of a union that breaks is printed after the `|`, where the next formatting puts it.
- Where: crates/tidy/src/js/settle.rs and mod.rs (`Formatter::format`), print/union_type.rs (`write_ts_union_type_in`), ast/comments.rs (`decorate`, `keeps_comments_in_parentheses`, `lead_left_side`), trivia.rs (`lines_before`), print/template.rs (`write_tagged_template_expression`), attach/rules.rs (`handle_call_expression_comments`), print/type_parameters.rs (`FormatTypeArguments`), utils/member_chain/groups.rs and mod.rs, utils/conditional.rs (`write_comment_after_operator`), ir/printer/mod.rs (`Fallback::FlattestOnceExpanded`)
- Parser: babel, typescript

```
input:    "x = (a ? b : c /* a */);\n"
Prettier: "x = a ? b : c /* a */;\n"
tidy:     "x = a ? b : c; /* a */\n"
```

### ts-as-const-comment

- Status: approved 2026-11-23
- Why: `const` in `a as const` isn't a node, so a multiline comment before it trails the whole expression, and Prettier prints it after `const`. Formatted again, the comment trails the statement and moves past the `;`, so Prettier's output changes when it is formatted again. tidy prints the comment before `const`, where it was written, as it does before a type; that stays.
- Where: crates/tidy/src/js/print/as_or_satisfies_expression.rs (`write_const`)
- Parser: typescript

```
input:    "1 as /*\ncomment\n*/const;\n"
Prettier: "1 as const /*\ncomment\n*/;\n"
tidy:     "1 as /*\ncomment\n*/ const;\n"
```

## All languages

### ignore-tools

- Status: approved 2026-11-18
- Why: The ignore directive can name the tools it applies to, as `starship-ignore format,lint`, so that one comment can serve a formatter and a linter. It applies when `format` is one of them. Prettier only recognizes the name alone, so `prettier-ignore format` ignores the next node in tidy and not in Prettier.
- Where: crates/tidy/src/directive.rs (`is`), markdown/directive.rs (`parse`)
- Parser: all

```
input:    "// prettier-ignore format\nconst  a = 1\n"
Prettier: "// prettier-ignore format\nconst a = 1;\n"
tidy:     "// prettier-ignore format\nconst  a = 1;\n"
```

## Beyond Prettier

Prettier rejects tempura templates, and formats a template of another language as HTML. These decisions are Luke's, from 2026-10-31.

- Status: approved 2026-10-31
- Every `.hbs` file goes through one formatter: Glimmer's parser and printer, with tempura's syntax added. The dialect is tempura when a template uses syntax that only tempura has, or when its tags aren't Handlebars at all.
- Tempura values print with a space inside the braces (`{{ value }}`, `{{{ value }}}`). Handlebars prints `{{value}}`, as Prettier does.
- Tempura's JavaScript (values, conditions, `#each` lists, `#var` values) goes to the embed hook as an expression. The arguments of a custom block stay `key=value` as written.
- `#each` names print as `as item, index`, without parentheses, with a space after the comma.
- Tempura comments print as written. Handlebars' rule for `{{!-- --}}` applies to Handlebars only.
- A template of another language than HTML (`robots.txt.hbs`, `sitemap.xml.hbs`) keeps its text as written. Only the block tags that are alone on their lines are indented by depth, which doesn't change what renders.

Prettier has no parser for Sass's indented syntax: it rejects a `.sass` file, and keeps `<style lang="sass">` in Vue and HTML and a `sass` code block in Markdown as written. tidy formats all of them. These decisions are Luke's, from 2026-12-02.

- Status: approved 2026-12-02
- Sass prints in the style of tidy's SCSS output, without braces and semicolons. The `css` section of a config reaches Sass, and a `sass` section overrides it.
- A line breaks only where Sass allows it. With `sass.dialect` `"modern"`, the default, a map, list or call that is a whole value breaks inside its brackets as it does in SCSS, which Dart Sass 1.84.0 and later read. With `"legacy"`, only a selector list breaks, after its commas, so older Dart Sass and LibSass read the output too.
- The `=` and `+` shorthands, a `\` before a selector, and comments over several lines print as written.
- In Vue and Astro, the Sass of `<style lang="sass">` starts at the margin, whatever `indentBlocks` says: Vite hands it to Sass as it is written, and Sass rejects an indented first line. In HTML, which no Sass compiler reads, it is indented with the markup.
- `mise run oracle:sass` checks that Dart Sass compiles each output to the same CSS as its input, that legacy output compiles on Dart Sass 1.83.4, and that a second run changes nothing.

## Raised, not in the code

None.
