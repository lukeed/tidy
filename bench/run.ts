// Times tidy against the incumbent formatters of each language, and on all of them at once. Every tool checks the
// files of a corpus with embedded code left alone. Where a corpus has code of other languages in its files, the tools
// that can also format it run again with it formatted. Each corpus only has the files that Prettier parses.
// Each set runs in both orders; Prettier runs fewer times, since it is two orders of magnitude slower. The TOML corpus
// only has the files that taplo parses, the C# corpus the ones that Roslyn parses, without generated files, the
// Dockerfile corpus the ones that prettier-plugin-sh parses, and the INI corpus the ones that prettier-plugin-ini
// parses, with the hidden files that hold INI, such as `.editorconfig`. The GraphQL corpus is target/corpus/graphql,
// which `mise run corpus:graphql` builds: GitLab's queries and five public schemas. The Astro corpus only has the files
// that Prettier parses with prettier-plugin-astro. Prettier has no Sass, so the Sass corpus has the files that Dart
// Sass reads, where an undefined variable or a missing import, which a partial gets from elsewhere, doesn't count
// against a file.
//
// The incumbents, where they format a language:
// - Prettier 3.9.9, with @prettier/plugin-xml for XML and prettier-plugin-astro for Astro;
// - bun fmt (not XML);
// - dprint's plugins: markup_fmt for HTML, Vue, Astro and XML, malva for style sheets, dprint-plugin-json, and
//   pretty_graphql (dprint-plugin-graphql), and dprint-plugin-markdown;
// - oxc's CSS formatter and lightningcss (CSS only, which reprints rather than formats) for style sheets;
// - Biome 2.6.4 for JSON and GraphQL, with spaces, as Prettier indents;
// - for TOML, which Prettier doesn't format: taplo 0.10.0, tidy's reference, tombi 1.9.8, and dprint-plugin-toml;
// - Google's yamlfmt 0.21.0 for YAML;
// - oxfmt, oxc's formatter, for every corpus but XML, Dockerfiles and INI, with a width of 80, as Prettier's. It
//   formats HTML and Vue itself, and Handlebars and Astro (with `astro: true`) with the Prettier plugins that it
//   bundles, in Node;
// - for Dockerfiles, which Prettier only formats with a plugin: prettier-plugin-sh 0.20.2, whose formatter is
//   dockerfmt, and dprint-plugin-dockerfile, tidy's reference;
// - for INI, which Prettier only formats with a plugin: prettier-plugin-ini 1.3.0, tidy's reference;
// - for C#, which Prettier doesn't format: CSharpier 1.4.2, tidy's reference, and `dotnet format whitespace`, which
//   only fixes whitespace, and keeps line breaks where they are;
// - for Sass, which Prettier doesn't format: sass-formatter, which prettier-plugin-astro formats Sass with, and
//   malva, dprint's;
// - for Svelte: Prettier with prettier-plugin-svelte, bun fmt, oxfmt (with `svelte: true`), markup_fmt, and rsvelte,
//   a Svelte toolchain in Rust on oxc;
// - a naive formatter on @lukeed/html, as a floor for HTML in JavaScript.
//
// "all" is every corpus in one tree but Astro, which bun fmt only formats through Prettier, C# and Sass, which
// neither formats, MDX, which not every incumbent supports, and Svelte, whose embedded code is always formatted,
// and "all-but-xml" also leaves out XML, which bun fmt doesn't format. Prettier skips the TOML files
// in both, and there is no Prettier row for TOML.
//
// Each corpus's results go to bench/results/format/<corpus>.md.
//
//   mise run bench -- [--runs <n>] [--oss <dir>] [--only <corpus,...>]
import { $ } from "bun";
import { cpSync, mkdirSync, readdirSync, rmSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, extname, join } from "node:path";
import * as prettierApi from "prettier";
import * as dartSass from "sass";
import { format as tidyFormat } from "../crates/tidy_napi/index.js";
import { timings } from "./hyperfine";
import { crates, language, record, version } from "./results";

let args = Bun.argv.slice(2);
let option = (name: string) =>
  args.includes(name) ? args[args.indexOf(name) + 1] : undefined;
let runs = Number(option("--runs") ?? 10);
let oss = option("--oss") ?? join(homedir(), "repos", "oss");
let only = option("--only")?.split(",");

let root = new URL("..", import.meta.url).pathname;
let target = join(root, "target");
let build = (dir: string, out: string) =>
  $`cargo build --release`
    .cwd(join(root, dir))
    .env({ ...process.env, CARGO_TARGET_DIR: join(target, out) })
    .quiet();
await $`cargo build --release -p tidy --features cli`
  .cwd(root)
  .env({ ...process.env, CARGO_TARGET_DIR: target })
  .quiet();
await build("bench/dprint", "dprint");
await build("bench/css", "css");

/**
 * Where each corpus comes from: repositories and the extensions to take from
 * them.
 */
/** The names of Dockerfiles, as tidy finds them. */
let dockerfile = (name: string) =>
  (/^(Dockerfile|Containerfile)(\.[\w-]+)?$/.test(name) &&
    !/\.(json|md|ya?ml|toml|txt|sh|go)$/i.test(name)) ||
  /\.(dockerfile|containerfile)$/i.test(name);

/**
 * The names of C# files, as tidy finds them: not the generated ones, as
 * CSharpier.
 */
let csharp = (name: string) =>
  !/^TemporaryGeneratedFile_|\.(designer|generated|g|g\.i)\.cs$/i.test(name);

/** The names of INI files, as tidy finds them. */
let ini = (name: string) => {
  let lower = name.toLowerCase();
  let names = [
    ".coveragerc",
    ".flake8",
    ".pylintrc",
    "pylintrc",
    "buildozer.spec",
    "vlcrc",
    ".editorconfig",
  ];
  names.push(
    ".shellcheckrc",
    ".npmrc",
    ".gitconfig",
    ".gitmodules",
    "gitconfig",
  );
  let extensions = [
    "ini",
    "cfg",
    "cnf",
    "dof",
    "lektorproject",
    "prefs",
    "properties",
    "url",
    "sfv",
    "mc",
  ];
  extensions.push(
    "editorconfig",
    "gitconfig",
    "outjob",
    "pcbdoc",
    "prjpcb",
    "schdoc",
  );
  return names.includes(lower) || extensions.includes(lower.split(".").pop()!);
};

let sources: Record<
  string,
  {
    repo: string;
    extensions: string[];
    path?: string;
    names?: (name: string) => boolean;
  }[]
> = {
  html: ["vite", "storybook"].map((repo) => ({ repo, extensions: ["html"] })),
  svelte: ["bits-ui", "skeleton", "layerchart", "shadcn-svelte"].map(
    (repo) => ({
      repo,
      extensions: ["svelte"],
    }),
  ),
  astro: ["astro", "starlight"].map((repo) => ({
    repo,
    extensions: ["astro"],
  })),
  vue: ["vite", "storybook", "npmx.dev"].map((repo) => ({
    repo,
    extensions: ["vue"],
  })),
  handlebars: [{ repo: "ghost", extensions: ["hbs"] }],
  css: ["vite", "svelte", "rolldown", "BrowserBox"].map((repo) => ({
    repo,
    extensions: ["css"],
  })),
  scss: ["snowpack", "tastejs", "vite", "storybook"].map((repo) => ({
    repo,
    extensions: ["scss"],
  })),
  less: ["bootstrap3", "antd4", "pwa", "vite", "taskr", "freshie"].map(
    (repo) => ({ repo, extensions: ["less"] }),
  ),
  sass: ["bulma", "quasar", "furo", "sass-fairy", "han.css", "pwa"].map(
    (repo) => ({ repo, extensions: ["sass"] }),
  ),
  xml: [
    { repo: "maven", extensions: ["xml"] },
    { repo: "lucide", extensions: ["svg"] },
    { repo: "docbook-xsl", extensions: ["xsl", "xml"] },
  ],
  json: ["vite", "storybook", "rolldown", "oxc", "deno", "prettier"].map(
    (repo) => ({
      repo,
      extensions: ["json", "jsonc", "json5"],
    }),
  ),
  toml: ["bun", "taplo", "aspire", "deno", "oxc", "rolldown"].map((repo) => ({
    repo,
    extensions: ["toml"],
  })),
  // The official images: github.com/docker-library/{python,golang,postgres,redis,php,ruby,buildpack-deps,mysql,httpd},
  // nodejs/docker-node and nginxinc/docker-nginx.
  dockerfile: [
    "python",
    "docker-node",
    "golang",
    "postgres",
    "redis",
    "php",
    "ruby",
    "buildpack-deps",
    "docker-nginx",
    "mysql",
    "httpd",
    "bun",
    "v",
    "jsc-rs",
    "BrowserBox",
    "lagon",
    "buzz",
    "taplo",
  ].map((repo) => ({ repo, extensions: [], names: dockerfile })),
  ini: [
    "maven",
    "bun",
    "aspire",
    "deno",
    "angular-html-parser",
    "nowinandroid",
    "twinkleplop",
  ].map((repo) => ({
    repo,
    extensions: [],
    names: ini,
  })),
  yaml: [
    "vite",
    "storybook",
    "bun",
    "deno",
    "oxc",
    "rolldown",
    "prettier",
    "aspire",
  ].map((repo) => ({
    repo,
    extensions: ["yml", "yaml"],
  })),
  markdown: ["vite", "storybook", "shadcn-svelte", "bun"].map((repo) => ({
    repo,
    extensions: ["md"],
  })),
  mdx: ["storybook", "starlight"].map((repo) => ({
    repo,
    extensions: ["mdx"],
  })),
  csharp: [
    "Newtonsoft.Json",
    "AutoMapper",
    "Polly",
    "serilog",
    "MessagePack-CSharp",
    "csharpier",
    "aspire",
  ].map((repo) => ({ repo, extensions: ["cs"], names: csharp })),
};

/**
 * Whether Dart Sass reads `source` as Sass. Its imports load as empty, and an
 * error that isn't about the syntax, such as an undefined variable, still
 * counts as read.
 */
function readsAsSass(source: string): boolean {
  let empty = {
    canonicalize: (url: string) => new URL(`empty:${url}`),
    load: () => ({ contents: "", syntax: "indented" as const }),
  };
  try {
    dartSass.compileString(source, {
      syntax: "indented",
      importers: [empty],
      logger: dartSass.Logger.silent,
    });
    return true;
  } catch (error) {
    return !/expected|indent|mixed|unexpected|not allowed|isn't allowed|aren't allowed|unmatched|unterminated/i.test(
      String(error),
    );
  }
}

/** Whether the reference formatter of the file's language parses it. */
async function parses(file: string, source: string, path: string) {
  if (file.endsWith(".sass")) return readsAsSass(source);
  // prettier-plugin-sh's Dockerfile parser ends the process on a syntax error, so it runs on its own.
  if (dockerfile(file.split("/").pop()!)) {
    let prettier = join(root, "node_modules/.bin/prettier");
    let run = await $`${prettier} --check ${path} --plugin prettier-plugin-sh`
      .cwd(root)
      .nothrow()
      .quiet();
    return run.exitCode === 0 || run.exitCode === 1;
  }
  if (ini(file.split("/").pop()!)) {
    return prettierApi
      .format(source, { parser: "ini", plugins: ["prettier-plugin-ini"] })
      .then(
        () => true,
        () => false,
      );
  }
  if (file.endsWith(".toml") || file.endsWith(".cs")) {
    try {
      tidyFormat(source, { lang: extname(file).slice(1) });
      return true;
    } catch {
      return false;
    }
    // Prettier's older MDX grammar accepts malformed expressions and legacy HTML.
    // Time formatting of current MDX, not fast error returns.
    if (file.endsWith(".mdx")) {
      try {
        tidyFormat(source, { lang: "mdx", embedded: false });
      } catch {
        return false;
      }
    }
  }
  let parser = parsers[extname(file)] ?? { filepath: file };
  return prettierApi.format(source, parser).then(
    () => true,
    () => false,
  );
}

/**
 * Prettier's options for each extension. JSON's parser depends on the file
 * name, which Prettier infers.
 */
let parsers: Record<string, Record<string, unknown>> = {
  ".html": { parser: "html" },
  ".vue": { parser: "vue" },
  ".astro": { parser: "astro", plugins: ["prettier-plugin-astro"] },
  ".svelte": { parser: "svelte", plugins: ["prettier-plugin-svelte"] },
  ".hbs": { parser: "glimmer" },
  ".css": { parser: "css" },
  ".scss": { parser: "scss" },
  ".less": { parser: "less" },
  ".xml": { parser: "xml", plugins: ["@prettier/plugin-xml"] },
  ".svg": { parser: "xml", plugins: ["@prettier/plugin-xml"] },
  ".xsl": { parser: "xml", plugins: ["@prettier/plugin-xml"] },
  ".md": { parser: "markdown" },
  ".mdx": { parser: "mdx" },
  ".graphql": { parser: "graphql" },
  ".gql": { parser: "graphql" },
  ".yml": { parser: "yaml" },
  ".yaml": { parser: "yaml" },
};

let corpus = join(tmpdir(), "tidy-bench");
rmSync(corpus, { recursive: true, force: true });
for (let [name, list] of Object.entries(sources)) {
  for (let { repo, extensions, names } of list) {
    let patterns = extensions.map((extension) => `*.${extension}`);
    let listed = await $`git -C ${join(oss, repo)} ls-files -z -- ${patterns}`
      .nothrow()
      .text();
    for (let file of listed.split("\0").filter(Boolean)) {
      if (names && !names(file.split("/").pop()!)) continue;
      let hidden = name === "ini" ? /(^|\/)\.[^/]*\// : /(^|\/)\./;
      if (
        /node_modules|\/dist\/|\/build\/|\.min\.css$/.test(file) ||
        hidden.test(file)
      )
        continue;
      let source = await Bun.file(join(oss, repo, file))
        .text()
        .catch(() => undefined);
      if (source === undefined) continue;
      if (!(await parses(file, source, join(oss, repo, file)))) continue;
      let to = join(corpus, name, repo, file);
      mkdirSync(dirname(to), { recursive: true });
      cpSync(join(oss, repo, file), to);
    }
  }
}
cpSync(join(oss, "html/bench/corpus"), join(corpus, "pages"), {
  recursive: true,
});
let graphql = join(root, "target/corpus/graphql");
for (let file of readdirSync(graphql)) {
  let source = await Bun.file(join(graphql, file)).text();
  if (!(await parses(file, source, join(graphql, file)))) continue;
  mkdirSync(join(corpus, "graphql"), { recursive: true });
  cpSync(join(graphql, file), join(corpus, "graphql", file));
}
let corpora = Object.keys(sources).filter(
  (name) =>
    name !== "astro" &&
    name !== "csharp" &&
    name !== "sass" &&
    name !== "mdx" &&
    name !== "svelte",
);
for (let name of [...corpora, "pages", "graphql"]) {
  cpSync(join(corpus, name), join(corpus, "all", name), { recursive: true });
  if (name !== "xml")
    cpSync(join(corpus, name), join(corpus, "all-but-xml", name), {
      recursive: true,
    });
}

let megabytes = (bytes: number) =>
  bytes < 1024 * 1024
    ? `${Math.round(bytes / 1024)} KB`
    : `${(bytes / 1024 / 1024).toFixed(1)} MB`;

function size(path: string): [number, number] {
  if (statSync(path).isFile()) return [1, statSync(path).size];
  return readdirSync(path)
    .map((name) => size(join(path, name)))
    .reduce(
      ([files, bytes], [more, extra]) => [files + more, bytes + extra],
      [0, 0],
    );
}

let prettier = join(root, "node_modules/.bin/prettier");
let taplo = (await $`mise which taplo`.cwd(root).text()).trim();
let yamlfmt = (await $`mise which yamlfmt`.cwd(root).text()).trim();
let off = "--no-config --embedded-language-formatting off";
let oxfmt = join(corpus, "oxfmtrc.json");
await Bun.write(
  oxfmt,
  JSON.stringify({
    printWidth: 80,
    embeddedLanguageFormatting: "off",
    astro: true,
    svelte: true,
  }),
);
let oxfmtEmbedded = join(corpus, "oxfmtrc-embedded.json");
await Bun.write(
  oxfmtEmbedded,
  JSON.stringify({
    printWidth: 80,
    embeddedLanguageFormatting: "auto",
    astro: true,
    svelte: true,
  }),
);
let plugins =
  "--plugin @prettier/plugin-xml --plugin prettier-plugin-sh --plugin prettier-plugin-ini";
/**
 * Prettier's plugins for the corpus in `dir`: the Astro and Svelte corpora only
 * load their own plugin.
 */
let pluginsFor = (dir: string) =>
  dir.endsWith("/astro")
    ? "--plugin prettier-plugin-astro"
    : dir.endsWith("/svelte")
      ? "--plugin prettier-plugin-svelte"
      : plugins;
let commands = (dir: string): Record<string, string> => ({
  tidy: `${target}/release/tidy check ${dir} --no-config --no-embedded`,
  "tidy (1 thread)": `${target}/release/tidy check ${dir} --no-config --no-embedded --threads 1`,
  bun: `bun fmt --cwd=${dir} --check --no-editorconfig --no-script ${off}`,
  dprint: `${target}/dprint/release/dprint-bench ${dir}`,
  oxc: `${target}/css/release/css-bench oxc ${dir}`,
  lightningcss: `${target}/css/release/css-bench lightningcss ${dir}`,
  naive: `bun ${root}/bench/naive.ts ${dir}`,
  oxfmt: `${root}/node_modules/.bin/oxfmt --check -c ${oxfmt} --disable-nested-config ${dir}`,
  biome: `${root}/node_modules/.bin/biome format --indent-style=space --max-diagnostics=0 ${dir}`,
  taplo: `${taplo} fmt --check ${dir}/**/*.toml`,
  tombi: `${root}/node_modules/@tombi-toml/cli-darwin-arm64/tombi format --check ${dir}`,
  yamlfmt: `${yamlfmt} -lint ${dir}`,
  prettier: `${prettier} --check ${dir} ${off} --log-level silent ${pluginsFor(dir)}`,
  csharpier: `csharpier check ${dir}`,
  "dotnet format": `dotnet format whitespace ${dir} --folder --verify-no-changes`,
  "sass-formatter": `bun ${root}/bench/sass-formatter.ts ${dir}`,
});

/** The commands of the tools that can also format embedded code, formatting it. */
let embedding = (dir: string): Record<string, string> => ({
  tidy: `${target}/release/tidy check ${dir} --no-config`,
  "tidy (1 thread)": `${target}/release/tidy check ${dir} --no-config --threads 1`,
  bun: `bun fmt --cwd=${dir} --check --no-editorconfig --no-script --no-config`,
  oxfmt: `${root}/node_modules/.bin/oxfmt --check -c ${oxfmtEmbedded} --disable-nested-config ${dir}`,
  prettier: `${prettier} --check ${dir} --no-config --log-level silent ${pluginsFor(dir)}`,
});

/**
 * The commands for Svelte, whose embedded code every tool formats but dprint:
 * the plugin can't print a component's scripts and style sheets as written.
 */
let svelteCommands = (dir: string): Record<string, string> => ({
  ...embedding(dir),
  dprint: commands(dir).dprint,
  rsvelte: `${root}/node_modules/.bin/rsvelte format --check -c ${oxfmtEmbedded} --disable-nested-config ${dir}`,
});

/** The corpora with code of other languages in their files. */
let embeds = [
  "all",
  "all-but-xml",
  "html",
  "vue",
  "astro",
  "pages",
  "handlebars",
  "markdown",
  "mdx",
];

/** What each tool is, with its version. */
let versions: Record<string, string> = {
  tidy: "tidy at the commit above",
  bun: `bun fmt ${await version(["bun", "--version"])}`,
  dprint: `dprint plugins: ${(await crates("bench/dprint/Cargo.lock", ["markup_fmt", "malva", "dprint-plugin-json", "pretty_yaml", "dprint-plugin-toml", "dprint-plugin-dockerfile", "dprint-plugin-markdown", "pretty_graphql"])).join(", ")}`,
  oxc: (await crates("bench/css/Cargo.lock", ["oxc_formatter_css"]))[0],
  lightningcss: (await crates("bench/css/Cargo.lock", ["lightningcss"]))[0],
  oxfmt: `oxfmt ${await version([join(root, "node_modules/.bin/oxfmt"), "--version"])}`,
  naive: `a naive formatter on @lukeed/html ${(await import("@lukeed/html/package.json")).version}`,
  biome: `Biome ${await version([join(root, "node_modules/.bin/biome"), "--version"])}`,
  taplo: `taplo ${await version([taplo, "--version"])}`,
  tombi: `tombi ${await version([join(root, "node_modules/@tombi-toml/cli-darwin-arm64/tombi"), "--version"])}`,
  yamlfmt: `yamlfmt ${await version([yamlfmt, "-version"])}`,
  csharpier: `CSharpier ${await version(["csharpier", "--version"])}`,
  "dotnet format": `dotnet format ${await version(["dotnet", "format", "--version"])}`,
  "sass-formatter": `sass-formatter ${(await import("sass-formatter/package.json")).version}`,
  rsvelte: `rsvelte ${await version([join(root, "node_modules/.bin/rsvelte"), "--version"])}`,
  prettier: `Prettier ${prettierApi.version}, @prettier/plugin-xml ${(await import("@prettier/plugin-xml/package.json")).version}, prettier-plugin-sh ${(await import("prettier-plugin-sh/package.json")).version}, prettier-plugin-ini ${(await import("prettier-plugin-ini/package.json")).version}, prettier-plugin-astro ${(await import("prettier-plugin-astro/package.json")).version}, prettier-plugin-svelte ${(await import("prettier-plugin-svelte/package.json")).version}`,
};

/** The corpora that each tool formats; the others leave them out. */
let markup = ["html", "vue", "pages"];
let sheets = ["css", "scss", "less"];
let formats: Record<string, string[]> = {
  bun: [
    ...markup,
    "svelte",
    "handlebars",
    ...sheets,
    "json",
    "yaml",
    "toml",
    "graphql",
    "markdown",
    "all-but-xml",
  ],
  dprint: [
    ...markup,
    "svelte",
    "astro",
    ...sheets,
    "sass",
    "json",
    "yaml",
    "toml",
    "dockerfile",
    "graphql",
    "xml",
    "markdown",
    "all",
    "all-but-xml",
  ],
  yamlfmt: ["yaml"],
  oxfmt: [
    ...markup,
    "svelte",
    "astro",
    "handlebars",
    ...sheets,
    "json",
    "yaml",
    "toml",
    "graphql",
    "markdown",
    "mdx",
    "all",
    "all-but-xml",
  ],
  biome: ["json", "graphql"],
  csharpier: ["csharp"],
  "dotnet format": ["csharp"],
  taplo: ["toml"],
  tombi: ["toml"],
  oxc: sheets,
  lightningcss: ["css"],
  naive: markup,
  "sass-formatter": ["sass"],
  rsvelte: ["svelte"],
};

async function time(
  names: string[],
  all: Record<string, string>,
  count: number,
) {
  let means: Record<string, number[]> = {};
  for (let order of [names, names.toReversed()]) {
    let file = join(target, "bench.json");
    let list = order.flatMap((tool) => ["--command-name", tool, all[tool]]);
    await $`hyperfine --warmup ${Math.min(2, count)} --runs ${count} --ignore-failure --style none --export-json ${file} ${list}`.quiet();
    for (let result of await timings(file))
      (means[result.name] ??= []).push(result.mean);
  }
  return means;
}

let average = (values: number[]) =>
  (values.reduce((sum, value) => sum + value, 0) / values.length) * 1000;
let names = [
  "all",
  "all-but-xml",
  "html",
  "vue",
  "astro",
  "svelte",
  "pages",
  "handlebars",
  "css",
  "scss",
  "less",
  "sass",
  "json",
  "yaml",
  "toml",
  "dockerfile",
  "ini",
  "graphql",
  "xml",
  "markdown",
  "mdx",
  "csharp",
];
let rows: string[] = [];
for (let name of names.filter((name) => !only || only.includes(name))) {
  let dir = join(corpus, name);
  let [files, bytes] = size(dir);
  let measure = async (all: Record<string, string>) => {
    let fast = Object.keys(all).filter(
      (tool) =>
        tool !== "prettier" && (!formats[tool] || formats[tool].includes(name)),
    );
    let slow =
      name === "toml" || name === "csharp" || name === "sass"
        ? {}
        : await time(["prettier"], all, Math.min(runs, 3));
    return { ...(await time(fast, all, runs)), ...slow };
  };
  let means = await measure(
    name === "svelte" ? svelteCommands(dir) : commands(dir),
  );
  let embedded = embeds.includes(name)
    ? await measure(embedding(dir))
    : undefined;
  let sorted = Object.entries(means).sort(
    ([, left], [, right]) => average(left) - average(right),
  );
  let cells = (values: number[] | undefined, base: number) =>
    values
      ? [
          `${average(values).toFixed(1)} ms`,
          `${(average(values) / base).toFixed(2)}x`,
        ]
      : ["", ""];
  let table = sorted.map(([tool, values]) => [
    tool,
    ...cells(values, average(means.tidy)),
    ...(embedded ? cells(embedded[tool], average(embedded.tidy)) : []),
  ]);
  rows.push(
    `\n${name}: ${files} files, ${megabytes(bytes)}`,
    ...table.map((row) => `  ${row.join("  ")}`),
  );
  console.log(rows.slice(-table.length - 1).join("\n"));
  let prettierRuns = means.prettier
    ? `, or ${Math.min(runs, 3)} for Prettier`
    : "";
  let summary = `${files} files, ${megabytes(bytes)}. Each tool checks every file. A time is the mean of ${runs} runs in each order${prettierRuns}.`;
  if (name === "svelte")
    summary +=
      " Every tool formats the scripts and style sheets too, as the plugin can't print a component without them, but dprint, which formats only the markup.";
  if (embedded)
    summary +=
      " With embedded code formatted, only tidy, bun fmt, oxfmt and Prettier run, as the other tools can't format it.";
  let head = embedded
    ? ["Tool", "Embedded off", "Against tidy", "Embedded on", "Against tidy"]
    : ["Tool", "Time", "Against tidy"];
  let used = sorted
    .map(([tool]) => tool)
    .filter((tool) => !tool.includes("(1 thread)"));
  await record(
    `format/${name}.md`,
    `Formatters: ${language(name)}`,
    [{ summary, head, rows: table }],
    used.map((tool) => versions[tool] ?? tool),
  );
}
