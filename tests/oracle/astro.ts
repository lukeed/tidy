// Formats Astro files with Prettier and prettier-plugin-astro, and with tidy, and compares the outputs. Both rejecting
// a file counts as the same, and with `--stable`, tidy's outputs must read back the same.
// `bun tests/oracle/astro.ts [dir...] [--show=n] [--only=fixtures|corpus] [--options=json] [--stable]`
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { $ } from "bun";
import * as prettier from "prettier";
import * as astro from "prettier-plugin-astro";

let args = Bun.argv.slice(2).filter((arg) => !arg.startsWith("--"));
let option = (name: string) =>
  Bun.argv.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
let show = Number(option("show") ?? 5);
let oss = join(homedir(), "repos", "oss");
let fixtures = join(oss, "prettier-plugin-astro/test/fixtures");
let dirs = args.length
  ? args
  : ({
      fixtures: [fixtures],
      corpus: ["astro", "starlight"].map((it) => join(oss, it)),
    }[option("only") ?? ""] ?? [
      fixtures,
      ...["astro", "starlight"].map((it) => join(oss, it)),
    ]);

function files(path: string): string[] {
  try {
    if (statSync(path).isFile()) return path.endsWith(".astro") ? [path] : [];
    return readdirSync(path).flatMap((name) =>
      name === "node_modules" || name.startsWith(".")
        ? []
        : files(join(path, name)),
    );
  } catch {
    return [];
  }
}

/** A fixture's options, from the `options.json` or `options.js` next to it. */
async function optionsOf(path: string): Promise<Record<string, unknown>> {
  let json = join(dirname(path), "options.json");
  if (existsSync(json)) return JSON.parse(readFileSync(json, "utf8"));
  let js = join(dirname(path), "options.js");
  if (existsSync(js)) return (await import(js)).default;
  return {};
}

let found = dirs
  .flatMap(files)
  .filter((path) => !path.endsWith("/output.astro"));
let options = new Map(
  await Promise.all(
    found.map(async (path) => [path, await optionsOf(path)] as const),
  ),
);
// A fixture with its own plugins tests Prettier's plugin API, which tidy's embed hook stands in for.
let paths = found.filter((path) => !options.get(path)?.plugins);

let root = join(import.meta.dir, "astro");
await $`cargo build --release --quiet`.cwd(root);
let target = (
  await $`cargo metadata --format-version 1 --no-deps`.cwd(root).json()
).target_directory;
let input = paths
  .map((path) => `${path}\t${JSON.stringify(options.get(path))}`)
  .join("\n");
let oracle = join(target, "release/astro-oracle");
let output = await $`${oracle} format < ${new Response(input)}`.text();
let ours = new Map(
  output
    .split("\0")
    .slice(1)
    .map((chunk) => {
      let newline = chunk.indexOf("\n");
      return [chunk.slice(0, newline), chunk.slice(newline + 1)] as const;
    }),
);

async function theirs(path: string): Promise<string> {
  try {
    return await prettier.format(readFileSync(path, "utf8"), {
      parser: "astro",
      plugins: [astro],
      ...options.get(path),
    });
  } catch (error) {
    return `ERROR ${String(error).split("\n")[0]}`;
  }
}

let counts = {
  same: 0,
  different: 0,
  rejected: 0,
  "tidy rejects": 0,
  "tidy accepts": 0,
};
let shown = 0;
for (let path of paths) {
  let expected = await theirs(path);
  let actual = ours.get(path) ?? "";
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
console.log(`\n${paths.length} files`, counts);

// With `--stable`, each output of tidy must read back the same.
if (Bun.argv.includes("--stable")) {
  let again = await $`${oracle} twice < ${new Response(input)}`.text();
  let unstable = again
    .split("\0")
    .slice(1)
    .filter((chunk) => {
      let newline = chunk.indexOf("\n");
      return chunk.slice(newline + 1) !== ours.get(chunk.slice(0, newline));
    });
  for (let chunk of unstable.slice(0, show))
    console.log(`unstable: ${chunk.slice(0, chunk.indexOf("\n"))}`);
  console.log(`${unstable.length} unstable`);
}
