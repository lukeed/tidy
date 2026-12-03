// Formats markup and style sheets with Prettier 3.9.9, the language's plugin and prettier-plugin-tailwindcss 0.8.1, and
// with tidy's `tailwind` option, and compares them. Only the files where the plugin changes Prettier's output, and
// where tidy prints what Prettier prints without it, are compared: they measure the sorting, not other differences.
// `bun tests/oracle/tailwind-markup.ts [dir...] [--show=n] [--limit=n]`
import {
  mkdtempSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { extname, join, resolve } from "node:path";
import { $ } from "bun";
import * as prettier from "prettier";
import * as astro from "prettier-plugin-astro";
import * as svelte from "prettier-plugin-svelte";
import * as tailwind from "prettier-plugin-tailwindcss";

let root = resolve(import.meta.dir, "../..");
let args = Bun.argv.slice(2).filter((arg) => !arg.startsWith("--"));
let option = (name: string) =>
  Bun.argv.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
let show = Number(option("show") ?? 10);
let limit = Number(option("limit") ?? Infinity);
let bench = join(tmpdir(), "tidy-bench");
let dirs = args.length
  ? args
  : [
      ...[
        "html",
        "vue",
        "handlebars",
        "css",
        "scss",
        "less",
        "astro",
        "svelte",
      ].map((it) => join(bench, it)),
      join(homedir(), "repos/oss/svelte-corpus"),
      join(homedir(), "repos/oss/astro"),
      join(homedir(), "repos/oss/starlight"),
    ];

/**
 * The plugins of each file ending, the language's before
 * prettier-plugin-tailwindcss, which must come last.
 */
let plugins: Record<string, prettier.Plugin[]> = {
  ".html": [],
  ".vue": [],
  ".hbs": [],
  ".handlebars": [],
  ".css": [],
  ".scss": [],
  ".less": [],
  ".astro": [astro],
  ".svelte": [svelte],
};

function files(path: string): string[] {
  try {
    if (statSync(path).isFile()) return extname(path) in plugins ? [path] : [];
    return readdirSync(path).flatMap((name) =>
      name === "node_modules" || name.startsWith(".")
        ? []
        : files(join(path, name)),
    );
  } catch {
    return [];
  }
}

/**
 * Prettier's output, with or without the plugin, for a file that the plugin
 * resolves Tailwind CSS from here.
 */
async function theirs(
  path: string,
  text: string,
  sorts: boolean,
): Promise<string | null> {
  let log = [console.error, console.warn];
  console.error = console.warn = () => {};
  try {
    let own = plugins[extname(path)];
    return await prettier.format(text, {
      filepath: join(root, `input${extname(path)}`),
      plugins: sorts ? [...own, tailwind] : own,
    });
  } catch {
    return null;
  } finally {
    [console.error, console.warn] = log;
  }
}

let tidy = join(root, "target/release/tidy");
await $`cargo build --release -p tidy --features cli --quiet`.cwd(root);
let scratch = mkdtempSync(join(tmpdir(), "tidy-tailwind-markup-"));
for (let [name, config] of [
  ["on", { tailwind: true }],
  ["off", {}],
] as const) {
  await $`mkdir -p ${join(scratch, name)}`;
  writeFileSync(join(scratch, name, "tidy.json"), JSON.stringify(config));
}

async function ours(
  path: string,
  text: string,
  sorts: boolean,
): Promise<string | null> {
  let child = Bun.spawn([tidy, "up", `--stdin=input${extname(path)}`], {
    cwd: join(scratch, sorts ? "on" : "off"),
    stdin: new Blob([text]),
    stdout: "pipe",
    stderr: "pipe",
  });
  let [out, code] = await Promise.all([
    new Response(child.stdout).text(),
    child.exited,
  ]);
  return code === 0 ? out : null;
}

async function pool<T, R>(
  items: T[],
  task: (item: T) => Promise<R>,
): Promise<R[]> {
  let results: R[] = [];
  let next = 0;
  let worker = async () => {
    while (next < items.length) {
      let at = next++;
      results[at] = await task(items[at]);
    }
  };
  await Promise.all(
    Array.from({ length: navigator.hardwareConcurrency }, worker),
  );
  return results;
}

let counts: Record<string, { sorted: number; eligible: number; same: number }> =
  {};
let shown = 0;
let found = dirs
  .flatMap(files)
  .filter((path) => /\bclass|@apply/.test(readFileSync(path, "utf8")));
let byEnding: Record<string, string[]> = {};
for (let path of found) (byEnding[extname(path)] ??= []).push(path);
let paths = Object.values(byEnding).flatMap((list) => list.slice(0, limit));
let results = await pool(paths, async (path) => {
  let text = readFileSync(path, "utf8");
  let [plain, sorted] = [
    await theirs(path, text, false),
    await theirs(path, text, true),
  ];
  if (plain === null || sorted === null || plain === sorted) return null;
  let [ourPlain, ourSorted] = await Promise.all([
    ours(path, text, false),
    ours(path, text, true),
  ]);
  return {
    path,
    eligible: ourPlain === plain,
    same: ourSorted === sorted,
    sorted,
    ourSorted,
  };
});
for (let result of results) {
  if (!result) continue;
  let count = (counts[extname(result.path)] ??= {
    sorted: 0,
    eligible: 0,
    same: 0,
  });
  count.sorted++;
  if (!result.eligible) continue;
  count.eligible++;
  if (result.same) {
    count.same++;
    continue;
  }
  if (shown++ >= show) continue;
  let a = result.sorted.split("\n");
  let b = (result.ourSorted ?? "ERROR").split("\n");
  let line = a.findIndex((it, at) => it !== b[at]);
  console.log(`\ndifferent: ${result.path}:${line + 1}`);
  console.log(
    `  plugin: ${JSON.stringify(a[line])}\n  tidy:   ${JSON.stringify(b[line])}`,
  );
}
console.log(`\n${paths.length} files with classes`);
for (let [ending, count] of Object.entries(counts)) {
  console.log(
    `${ending}: ${count.sorted} sorted by the plugin, ${count.eligible} that tidy formats as Prettier does, ${count.same} the same`,
  );
}
