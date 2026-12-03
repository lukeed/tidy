// Formats Sass indented-syntax files with tidy, and compiles the input and the output with Dart Sass: the CSS must stay
// the same. The legacy dialect's output must also compile the same on Dart Sass 1.83.4, the last version without
// newlines inside expressions. With `--stable`, tidy's outputs must read back the same. `TIDY_SASS_BIN` names a command
// that formats stdin in place of tidy.
// `bun tests/oracle/sass.ts [dir...] [--show=n] [--only=spec|corpus] [--options=json] [--stable]`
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
import { pathToFileURL } from "node:url";
import { $ } from "bun";
import * as sass from "sass";
import * as sass183 from "sass-1.83";

let args = Bun.argv.slice(2).filter((arg) => !arg.startsWith("--"));
let option = (name: string) =>
  Bun.argv.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
let show = Number(option("show") ?? 5);
let oss = join(homedir(), "repos", "oss");
let spec = [join(oss, "sass-spec-sass")];
let corpus = [
  "bulma",
  "quasar",
  "sass-fairy",
  "furo",
  "han.css",
  "pwa",
  "preact-starter",
  "astro",
  "vite",
  "rollup-plugin-postcss",
  "taskr",
  "jest",
  "freshie",
].map((it) => join(oss, it));
let dirs = args.length
  ? args
  : ({ spec, corpus }[option("only") ?? ""] ?? [...spec, ...corpus]);
let options: { sass?: Record<string, unknown> } = JSON.parse(
  option("options") ?? "{}",
);

function files(path: string): string[] {
  try {
    if (statSync(path).isFile()) return path.endsWith(".sass") ? [path] : [];
    return readdirSync(path).flatMap((name) =>
      name === "node_modules" || name.startsWith(".")
        ? []
        : files(join(path, name)),
    );
  } catch {
    return [];
  }
}

type Result = { text: string; error?: undefined } | { error: string };
type Compiler = typeof sass | typeof sass183;

let paths = dirs.flatMap(files);
let sources = paths.map((path) => readFileSync(path, "utf8"));
let stub = process.env.TIDY_SASS_BIN;
let tidy = "";
if (!stub) {
  await $`cargo build --release -p tidy --features cli --quiet`.cwd(
    import.meta.dir,
  );
  let metadata = await $`cargo metadata --format-version 1 --no-deps`
    .cwd(import.meta.dir)
    .json();
  tidy = join(metadata.target_directory, "release/tidy");
}

let scratch = mkdtempSync(join(tmpdir(), "tidy-sass-"));
let config = (name: string, options: object) => {
  let path = join(scratch, `${name}.json`);
  writeFileSync(path, JSON.stringify(options));
  return ["--config", path];
};
let modern = Object.keys(options).length
  ? config("modern", options)
  : ["--no-config"];
let legacy = config("legacy", {
  ...options,
  sass: { ...options.sass, dialect: "legacy" },
});

/**
 * Formats `text` as the Sass file at `path`, with tidy or `TIDY_SASS_BIN`, and
 * tidy's config `flags`.
 */
async function format(
  path: string,
  text: string,
  flags: string[],
): Promise<Result> {
  let child = Bun.spawn(
    stub
      ? ["sh", "-c", stub]
      : [tidy, "up", `--stdin=${basename(path)}`, ...flags],
    { cwd: scratch, stdin: new Blob([text]), stdout: "pipe", stderr: "pipe" },
  );
  let [out, err, code] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ]);
  return code === 0 ? { text: out } : { error: err.trim() || `exit ${code}` };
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
 * The folder of `path`, then each `node_modules` above it, as Node resolves
 * packages.
 */
function loadPaths(path: string): string[] {
  let paths = [dirname(path)];
  for (let dir = dirname(path); dir !== dirname(dir); dir = dirname(dir)) {
    let modules = join(dir, "node_modules");
    if (existsSync(modules)) paths.push(modules);
  }
  return paths;
}

/**
 * Compiles `text` as the indented file at `path`, so that its loads resolve
 * next to it, in `style`.
 */
function compile(
  compiler: Compiler,
  path: string,
  text: string,
  style: "expanded" | "compressed" = "expanded",
): Result {
  try {
    var css = compiler.compileString(text, {
      syntax: "indented",
      style,
      url: pathToFileURL(path),
      loadPaths: loadPaths(path),
      logger: compiler.Logger.silent,
    }).css;
  } catch (error) {
    return { error: error instanceof Error ? error.message : String(error) };
  }
  return { text: css };
}

/**
 * What the CSS of `text` means: compressed, where the layout of a selector list
 * doesn't show, with each string in double quotes, and without the white space
 * that plain CSS at-rules pass through inside brackets.
 */
function meaning(compiler: Compiler, path: string, text: string) {
  let css = compile(compiler, path, text, "compressed").text ?? "";
  return css
    .replace(/'([^'"\\\n]*)'/g, '"$1"')
    .replace(/\s+/g, " ")
    .replace(/([(,]) /g, "$1")
    .replace(/ \)/g, ")");
}

/** The first lines where `a` and `b` differ, with two lines of context. */
function diff(a: string, b: string): string {
  let left = a.split("\n");
  let right = b.split("\n");
  let i = left.findIndex((line, index) => line !== right[index]);
  if (i < 0) i = left.length;
  let lines = [`  line ${i + 1}`];
  let end = Math.min(Math.max(left.length, right.length), i + 3);
  for (let at = Math.max(0, i - 2); at < end; at++) {
    if (left[at] === right[at]) lines.push(`    ${JSON.stringify(left[at])}`);
    else
      lines.push(
        `  - ${JSON.stringify(left[at])}`,
        `  + ${JSON.stringify(right[at])}`,
      );
  }
  return lines.join("\n");
}

let indent = (text: string, lines = 6) =>
  text
    .split("\n")
    .slice(0, lines)
    .map((line) => `  ${line}`)
    .join("\n");

/**
 * Compiles each input and its output with `compiler`, then counts and shows how
 * the CSS compares.
 */
function check(label: string, compiler: Compiler, outputs: Result[]) {
  let counts = {
    same: 0,
    changed: 0,
    breaks: 0,
    rejected: 0,
    "tidy rejects": 0,
  };
  let shown = { changed: 0, breaks: 0, "tidy rejects": 0 };
  paths.forEach((path, at) => {
    let input = compile(compiler, path, sources[at]);
    if (input.error !== undefined) return counts.rejected++;
    let output = outputs[at];
    let css =
      output.error === undefined
        ? compile(compiler, path, output.text)
        : undefined;
    let kind: keyof typeof shown | "same" =
      output.error !== undefined
        ? "tidy rejects"
        : css?.error !== undefined
          ? "breaks"
          : css?.text === input.text ||
              meaning(compiler, path, sources[at]) ===
                meaning(compiler, path, output.text!)
            ? "same"
            : "changed";
    counts[kind]++;
    if (kind === "same" || shown[kind] >= show) return;
    shown[kind]++;
    console.log(`\n${label}${kind}: ${path}`);
    if (output.error !== undefined) console.log(indent(output.error, 1));
    else if (css?.error !== undefined) console.log(indent(css.error));
    else console.log(diff(input.text, css?.text ?? ""));
  });
  return counts;
}

let formatted = await pool(paths, (path, at) =>
  format(path, sources[at], modern),
);
let legacyFormatted = await pool(paths, (path, at) =>
  format(path, sources[at], legacy),
);
let counts = check("", sass, formatted);
let legacyCounts = check("legacy ", sass183, legacyFormatted);
console.log(`\n${paths.length} files`, counts);
console.log(
  `legacy, on Dart Sass ${sass183.info.split("\t")[1]}`,
  legacyCounts,
);

if (Bun.argv.includes("--stable")) {
  let again = await pool(paths, (path, at) => {
    let first = formatted[at];
    return first.error === undefined
      ? format(path, first.text, modern)
      : Promise.resolve(first);
  });
  let unstable = paths.flatMap((path, at) => {
    let first = formatted[at];
    let second = again[at];
    if (first.error !== undefined || second.text === first.text) return [];
    return [{ path, first: first.text, second }];
  });
  for (let { path, first, second } of unstable.slice(0, show)) {
    console.log(`\nunstable: ${path}`);
    console.log(
      second.error === undefined
        ? diff(first, second.text)
        : indent(second.error, 1),
    );
  }
  console.log(`${unstable.length} unstable`);
}
