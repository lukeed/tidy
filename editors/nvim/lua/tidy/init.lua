local files = require("tidy.files")
local M = {}

-- The extension of the name an unnamed buffer gets, so that tidy can tell its language.
local extensions = {
	astro = "astro",
	cfg = "cfg",
	css = "css",
	dockerfile = "dockerfile",
	dosini = "ini",
	editorconfig = "editorconfig",
	gitconfig = "gitconfig",
	graphql = "graphql",
	handlebars = "hbs",
	html = "html",
	ini = "ini",
	javascript = "js",
	javascriptreact = "jsx",
	jproperties = "properties",
	json = "json",
	json5 = "json5",
	jsonc = "jsonc",
	less = "less",
	markdown = "md",
	mjml = "mjml",
	postcss = "postcss",
	properties = "properties",
	sass = "sass",
	scss = "scss",
	svelte = "svelte",
	svg = "svg",
	tempura = "hbs",
	toml = "toml",
	typescript = "ts",
	typescriptreact = "tsx",
	vue = "vue",
	xhtml = "xhtml",
	xml = "xml",
	xsl = "xsl",
	xslt = "xslt",
	yaml = "yaml",
}

local function set(words)
	local lookup = {}
	for name in words:gmatch("%S+") do
		lookup[name] = true
	end
	return lookup
end

local names = set(files.names)
local suffixes = set(files.extensions)
local requires_stem = set(files.requires_stem)

local function known(path)
	local name = vim.fs.basename(path)
	if name == "Dockerfile" or name == "Containerfile" then
		return true
	end
	if name:match("^Dockerfile%.[^.]+$") or name:match("^Containerfile%.[^.]+$") then
		return true
	end
	name = name:lower()
	if names[name] then
		return true
	end
	for dot in name:gmatch("()%.") do
		local ext = name:sub(dot + 1)
		if suffixes[ext] or (dot > 1 and requires_stem[ext]) then
			return true
		end
	end
	return false
end

local defaults = {
	cmd = "tidy",
	format_on_save = true,
	timeout_ms = 2000,
}
local config = defaults

local function notify(message)
	vim.notify("tidy: " .. message, vim.log.levels.ERROR)
end

-- Binaries that passed the version check. One that failed is checked again, so a fix needs no restart.
local checked = {}
-- Problems already shown, so each is said once.
local shown = {}

--- Why `cmd` can't format, or nil once `cmd --version` shows tidy 0.4.0 or later, the first with
--- `tidy up --stdin=<path>`. macOS ships HTML Tidy as /usr/bin/tidy, which takes any flags and rewrites what it reads.
local function refused(cmd)
	if checked[cmd] then
		return nil
	end
	local ok, job = pcall(vim.system, { cmd, "--version" }, { text = true })
	if not ok then
		return ("can't run: %s"):format(job)
	end
	local result = job:wait(config.timeout_ms)
	if result.code ~= 0 then
		return ("fails: %s"):format(vim.trim(result.stderr or ""))
	end
	local first = vim.split(result.stdout or "", "\n", { plain = true })[1] or ""
	if vim.startswith(first, "HTML Tidy") then
		return "is HTML Tidy, which macOS ships as /usr/bin/tidy, not tidy"
	end
	local major, minor, patch = first:match("^tidy (%d+)%.(%d+)%.(%d+)")
	if not major then
		return ('is not tidy: it printed "%s"'):format(first)
	end
	if tonumber(major) == 0 and tonumber(minor) < 4 then
		return ("is tidy %s.%s.%s, and this plugin needs 0.4.0 or later"):format(major, minor, patch)
	end
	checked[cmd] = true
end

--- Replaces the lines of `bufnr` with `lines`, hunk by hunk, so that marks and the cursor outside a change stay.
local function apply(bufnr, before, lines)
	local diff = vim.text and vim.text.diff or vim.diff
	local old = table.concat(before, "\n") .. "\n"
	local new = table.concat(lines, "\n") .. "\n"
	local hunks = diff(old, new, { result_type = "indices", algorithm = "histogram" })
	for i = #hunks, 1, -1 do
		local start, count, from, size = unpack(hunks[i])
		local replacement = vim.list_slice(lines, from, from + size - 1)
		local first = count == 0 and start or start - 1
		vim.api.nvim_buf_set_lines(bufnr, first, first + count, false, replacement)
	end
end

--- Formats a buffer with tidy, with the config files of its path. Returns whether it worked.
---@param bufnr? integer The buffer, the current one by default
---@return boolean
function M.format(bufnr)
	bufnr = (bufnr == nil or bufnr == 0) and vim.api.nvim_get_current_buf() or bufnr
	if not vim.bo[bufnr].modifiable then
		return false
	end

	local name = vim.api.nvim_buf_get_name(bufnr)
	local path = name ~= ""
			and name
		or vim.fs.joinpath(vim.fn.getcwd(), "untitled." .. (extensions[vim.bo[bufnr].filetype] or "txt"))
	local dir = vim.fs.dirname(path)
	local lines = vim.api.nvim_buf_get_lines(bufnr, 0, -1, false)
	local input = table.concat(lines, "\n") .. "\n"

	local problem = refused(config.cmd)
	if problem then
		local message = ("`%s` %s. Install tidy, or set `cmd` in setup()."):format(config.cmd, problem)
		if not shown[message] then
			shown[message] = true
			notify(message)
		end
		return false
	end

	local args = { config.cmd, "up", "--stdin=" .. path, "--skip-unknown" }
	if vim.bo[bufnr].filetype == "tempura" then
		vim.list_extend(args, { "--lang", "tempura" })
	end
	local ok, job = pcall(vim.system, args, {
		stdin = input,
		text = true,
		cwd = vim.fn.isdirectory(dir) == 1 and dir or nil,
	})
	if not ok then
		notify(("can't run `%s`: %s"):format(config.cmd, job))
		return false
	end

	local result = job:wait(config.timeout_ms)
	if result.code ~= 0 then
		local error = vim.trim(result.stderr or ""):gsub("^tidy: ", "")
		notify(error ~= "" and error or ("`%s` exited with code %d"):format(config.cmd, result.code))
		return false
	end

	local output = result.stdout:gsub("\r\n", "\n")
	if output ~= input then
		local formatted = vim.split(output, "\n", { plain = true })
		if formatted[#formatted] == "" then
			table.remove(formatted)
		end
		apply(bufnr, lines, formatted)
	end
	return true
end

--- Sets up tidy: the `:Tidy` command, and formatting on save.
---@param opts? { cmd?: string, format_on_save?: boolean, timeout_ms?: integer, filetypes?: string[] }
function M.setup(opts)
	config = vim.tbl_extend("force", defaults, opts or {})

	vim.api.nvim_create_user_command("Tidy", function()
		M.format(0)
	end, { desc = "Format the buffer with tidy" })

	local group = vim.api.nvim_create_augroup("tidy", { clear = true })
	if config.format_on_save then
		vim.api.nvim_create_autocmd("BufWritePre", {
			group = group,
			callback = function(args)
				local buffer = vim.bo[args.buf]
				if buffer.buftype ~= "" or buffer.binary then
					return
				end
				if config.filetypes then
					if vim.tbl_contains(config.filetypes, buffer.filetype) then
						M.format(args.buf)
					end
				elseif extensions[buffer.filetype] or known(vim.api.nvim_buf_get_name(args.buf)) then
					M.format(args.buf)
				end
			end,
		})
	end
end

return M
