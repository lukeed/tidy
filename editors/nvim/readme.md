# tidy for Neovim

Formats buffers with [tidy](https://tidy.lukeed.com) on save, and with `:Tidy`. Needs Neovim 0.10 or later and the `tidy` binary.

Each buffer uses the same `tidy.json`, `tidy.toml` and `.editorconfig` that `tidy up` would use for its file. Only the lines that change are replaced, so the cursor and marks stay. Before it formats, the plugin checks that the binary is tidy 0.4.0 or later: macOS ships an unrelated HTML Tidy as `/usr/bin/tidy`, which it refuses to run.

For Astro, Sass and Svelte, use tidy 2.2.0 or later. The plugin uses the file name even if Neovim hasn't set a filetype. For an unnamed buffer, set the filetype first, e.g. `:setfiletype svelte`.

## Install

With lazy.nvim:

```lua
{
	"lukeed/tidy",
	config = function(plugin)
		vim.opt.rtp:append(plugin.dir .. "/editors/nvim")
		require("tidy").setup()
	end,
}
```

To pin a release, set `tag` to its `nvim@<version>` tag. If you use `tidy.nvim.tar.gz` instead, unpack it into a directory on your `runtimepath` and call `require("tidy").setup()`.

## Options

```lua
require("tidy").setup({
	cmd = "tidy", -- the binary to run
	format_on_save = true,
	timeout_ms = 2000,
	filetypes = { "css", "html", "markdown", "typescript" }, -- default: every filetype tidy formats
})
```

See `:help tidy`.
