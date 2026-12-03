// Formats Svelte files with Prettier and prettier-plugin-svelte, and with tidy, and compares the outputs. Both rejecting
// a file counts as the same, and with `--stable`, tidy's outputs must read back the same. The plugin's fixtures get the
// options its tests give them; `--options` takes Prettier's options for every file. `TIDY_SVELTE_BIN` names an
// executable that takes tidy's arguments in place of tidy.
// `bun tests/oracle/svelte.ts [dir...] [--show=n] [--only=fixtures|corpus] [--options=json] [--stable]`
import {
  existsSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { $ } from "bun";
import * as prettier from "prettier";
import * as svelte from "prettier-plugin-svelte";

let args = Bun.argv.slice(2).filter((arg) => !arg.startsWith("--"));
let option = (name: string) =>
  Bun.argv.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
let show = Number(option("show") ?? 5);
let oss = join(homedir(), "repos", "oss");
let fixtures = join(oss, "prettier-plugin-svelte/test");
let fixtureDirs = ["printer/samples", "formatting/samples"].map((it) =>
  join(fixtures, it),
);
let corpus = [join(oss, "svelte-corpus")];
let dirs = args.length
  ? args
  : ({ fixtures: fixtureDirs, corpus }[option("only") ?? ""] ?? [
      ...fixtureDirs,
      ...corpus,
    ]);
let extra: Record<string, unknown> = JSON.parse(option("options") ?? "{}");

let isFixture = (path: string) => path.startsWith(`${fixtures}/`);

function files(path: string): string[] {
  try {
    if (statSync(path).isFile())
      return path.endsWith(".svelte") ||
        (isFixture(path) &&
          path.endsWith(".html") &&
          basename(path) !== "output.html")
        ? [path]
        : [];
    return readdirSync(path).flatMap((name) =>
      name === "node_modules" || name.startsWith(".") || name.endsWith(".skip")
        ? []
        : files(join(path, name)),
    );
  } catch {
    return [];
  }
}

/**
 * A file's Prettier options: for a fixture, the plugin tests' `tabWidth: 4` and
 * its `options.json`, without the tests' own `expectSyntaxErrors`.
 */
function optionsOf(path: string): Record<string, unknown> {
  if (!isFixture(path)) return extra;
  let json =
    basename(path) === "input.html"
      ? join(dirname(path), "options.json")
      : path.replace(/\.html$/, ".options.json");
  let { expectSyntaxErrors, ...own } = existsSync(json)
    ? JSON.parse(readFileSync(json, "utf8"))
    : {};
  return { tabWidth: 4, ...own, ...extra };
}

/** The output a fixture expects, which for a printer sample is its input. */
function expectedOf(path: string, input: string): string | undefined {
  if (!isFixture(path)) return undefined;
  if (basename(path) !== "input.html") return input;
  return readFileSync(join(dirname(path), "output.html"), "utf8").replace(
    /\r?\n/g,
    "\n",
  );
}

let shared: Record<string, string> = {
  printWidth: "width",
  tabWidth: "indent",
  useTabs: "tabs",
  bracketSpacing: "bracketSpacing",
  bracketSameLine: "bracketSameLine",
  singleAttributePerLine: "singleAttributePerLine",
};
let scripts = [
  "semi",
  "jsxSingleQuote",
  "quoteProps",
  "arrowParens",
  "objectWrap",
  "experimentalTernaries",
  "experimentalOperatorPosition",
];
let plugin: Record<string, string> = {
  svelteSortOrder: "sortOrder",
  svelteStrictMode: "strictMode",
  svelteAllowShorthand: "allowShorthand",
  svelteIndentScriptAndStyle: "indentBlocks",
};

/**
 * Prettier's `options` as tidy's config, which throws on an option tidy has no
 * key for. Prettier runs without prettier-plugin-jsdoc, so `js.jsdoc` is off.
 */
function configOf(options: Record<string, unknown>) {
  let top: Record<string, unknown> = {};
  let js: Record<string, unknown> = { jsdoc: false };
  let section: Record<string, unknown> = {};
  for (let [name, value] of Object.entries(options)) {
    if (name in shared) top[shared[name]] = value;
    else if (name in plugin) section[plugin[name]] = value;
    else if (scripts.includes(name)) js[name] = value;
    else if (name === "singleQuote") top.quote = value ? "single" : "double";
    else if (name === "htmlWhitespaceSensitivity")
      top.whitespace = value === "css" ? "auto" : value;
    else if (name === "embeddedLanguageFormatting")
      top.embedded = value !== "off";
    else if (name === "endOfLine" && value !== "auto") top.eol = value;
    else if (name === "trailingComma") {
      top.trailingComma = value !== "none";
      js.trailingComma = value;
    } else
      throw new Error(
        `tidy has no option for ${name}: ${JSON.stringify(value)}`,
      );
  }
  return Object.keys(section).length
    ? { ...top, js, svelte: section }
    : { ...top, js };
}

let found = dirs.flatMap(files);
let options = new Map(found.map((path) => [path, optionsOf(path)] as const));
// A pragma fixture tests Prettier's `requirePragma` and `insertPragma`, which tidy doesn't support.
let paths = found.filter(
  (path) =>
    !options.get(path)?.requirePragma && !options.get(path)?.insertPragma,
);
let sources = paths.map((path) => {
  let text = readFileSync(path, "utf8");
  return isFixture(path) ? text.replace(/\r?\n/g, "\n") : text;
});

let tidy = process.env.TIDY_SVELTE_BIN;
if (!tidy) {
  await $`cargo build --release -p tidy --features cli --quiet`.cwd(
    import.meta.dir,
  );
  let metadata = await $`cargo metadata --format-version 1 --no-deps`
    .cwd(import.meta.dir)
    .json();
  tidy = join(metadata.target_directory, "release/tidy");
}

let scratch = mkdtempSync(join(tmpdir(), "tidy-svelte-"));
let configs = new Map<string, string[]>();
for (let path of paths) {
  let key = JSON.stringify(options.get(path));
  if (configs.has(key)) continue;
  let file = join(scratch, `${configs.size}.json`);
  writeFileSync(file, JSON.stringify(configOf(options.get(path) ?? {})));
  configs.set(key, ["--config", file]);
}

/** Formats `text` as the Svelte file at `path` with tidy, or `ERROR` and why. */
async function ours(path: string, text: string): Promise<string> {
  let name = basename(path).replace(/\.html$/, ".svelte");
  let flags = configs.get(JSON.stringify(options.get(path))) ?? [];
  let child = Bun.spawn([tidy!, "up", `--stdin=${name}`, ...flags], {
    cwd: scratch,
    stdin: new Blob([text]),
    stdout: "pipe",
    stderr: "pipe",
  });
  let [out, err, code] = await Promise.all([
    // `text()` would drop a byte order mark, which tidy keeps as Prettier does.
    new Response(child.stdout)
      .arrayBuffer()
      .then((it) => new TextDecoder("utf-8", { ignoreBOM: true }).decode(it)),
    new Response(child.stderr).text(),
    child.exited,
  ]);
  return code === 0 ? out : `ERROR ${err.trim() || `exit ${code}`}`;
}

/** Runs `task` on each item, as many at a time as there are cores. */
async function pool<T, R>(
  items: T[],
  task: (item: T, index: number) => Promise<R>,
): Promise<R[]> {
  let results: R[] = [];
  let next = 0;
  let worker = async () => {
    while (next < items.length) {
      let at = next++;
      results[at] = await task(items[at], at);
    }
  };
  await Promise.all(
    Array.from({ length: navigator.hardwareConcurrency }, worker),
  );
  return results;
}

/**
 * Prettier's output for `text`, without the errors the plugin logs for a script
 * it can't parse and keeps as it is.
 */
async function theirs(path: string, text: string): Promise<string> {
  let log = console.error;
  console.error = () => {};
  try {
    return await prettier.format(text, {
      parser: "svelte",
      plugins: [svelte],
      ...options.get(path),
    });
  } catch (error) {
    return `ERROR ${String(error).split("\n")[0]}`;
  } finally {
    console.error = log;
  }
}

let formatted = await pool(paths, (path, at) => ours(path, sources[at]));

let counts = {
  same: 0,
  different: 0,
  rejected: 0,
  "tidy rejects": 0,
  "tidy accepts": 0,
};
let shown = 0;
let mismatched: string[] = [];
for (let [at, path] of paths.entries()) {
  let expected = await theirs(path, sources[at]);
  let fixture = expectedOf(path, sources[at]);
  if (fixture !== undefined && fixture !== expected) mismatched.push(path);
  let actual = formatted[at];
  let theyReject = expected.startsWith("ERROR");
  let weReject = actual.startsWith("ERROR");
  let kind: keyof typeof counts =
    theyReject && weReject
      ? "rejected"
      : weReject
        ? "tidy rejects"
        : theyReject
          ? "tidy accepts"
          : expected === actual
            ? "same"
            : "different";
  counts[kind]++;
  if (kind === "same" || kind === "rejected" || shown >= show) continue;
  shown++;
  console.log(`\n${kind}: ${path}`);
  if (kind !== "different") {
    console.log(`  prettier: ${expected.split("\n")[0].slice(0, 200)}`);
    console.log(`  tidy:     ${actual.split("\n")[0].slice(0, 200)}`);
    continue;
  }
  let a = expected.split("\n");
  let b = actual.split("\n");
  let i = a.findIndex((line, index) => line !== b[index]);
  console.log(`  line ${i + 1}`);
  for (
    let at = Math.max(0, i - 2);
    at < Math.min(Math.max(a.length, b.length), i + 3);
    at++
  ) {
    if (a[at] === b[at]) console.log(`    ${JSON.stringify(a[at])}`);
    else
      console.log(`  - ${JSON.stringify(a[at])}\n  + ${JSON.stringify(b[at])}`);
  }
}
for (let path of mismatched.slice(0, show))
  console.log(`prettier misses its fixture: ${path}`);
console.log(`\n${paths.length} files`, counts);

// With `--stable`, each output of tidy must read back the same.
if (Bun.argv.includes("--stable")) {
  let again = await pool(paths, (path, at) =>
    formatted[at].startsWith("ERROR")
      ? Promise.resolve(formatted[at])
      : ours(path, formatted[at]),
  );
  let unstable = paths.filter((_, at) => again[at] !== formatted[at]);
  for (let path of unstable.slice(0, show)) console.log(`unstable: ${path}`);
  console.log(`${unstable.length} unstable`);
}
