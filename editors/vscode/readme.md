# tidy for VS Code

Formats your files with [tidy](https://tidy.lukeed.com), on save and on paste.

The extension runs the `tidy` binary, 0.4.0 or later, so [install it](https://tidy.lukeed.com/docs/install/) first. It checks the version before it formats: macOS ships an unrelated HTML Tidy as `/usr/bin/tidy`, which the extension refuses to run. Each file uses the same `tidy.json`, `tidy.toml` and `.editorconfig` that `tidy up` would use for it.

For Astro, Sass and Svelte, use tidy 2.2.0 or later. The extension knows the file names tidy formats, even in Plain Text mode. For an untitled document, choose its language first.

## Setup

```json
{
  "editor.defaultFormatter": "lukeed.tidyup",
  "editor.formatOnSave": true,
  "editor.formatOnPaste": true
}
```

If you set the formatter per language, use `[dockercompose]` for Docker Compose files. VS Code treats them separately from `[yaml]`.

Format on paste and **Format Selection** format the whole file. If the file was already formatted, only the pasted text changes.

## Settings

| Setting     | Default          | What it does                                                                                        |
| ----------- | ---------------- | --------------------------------------------------------------------------------------------------- |
| `tidy.path` | `tidy` on `PATH` | The binary to run. A relative path, such as `node_modules/.bin/tidy`, is relative to the workspace. |

In an untrusted workspace, the extension ignores the `tidy.path` of the workspace.

## Errors

When tidy can't format a file, for example on a syntax error, the file stays as it is. The error shows in the language status item and in the **tidy** output channel.
