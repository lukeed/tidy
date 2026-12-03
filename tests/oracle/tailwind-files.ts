// Formats scripts with Prettier 3.9.9 and prettier-plugin-tailwindcss 0.8.1, and with tidy, and compares what the
// plugin changes. Only the files that both print the same without sorting count, so that a difference is the sorting's.
// Each file runs twice: with the plugin's defaults, and with `tailwindFunctions: ["clsx", "cn", "cva", "tw"]`.
// `bun tests/oracle/tailwind-files.ts [dir...] [--show=n] [--limit=n]`
import {
  mkdtempSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { $ } from "bun";
import * as prettier from "prettier";

let root = resolve(import.meta.dir, "../..");
let option = (name: string) =>
  Bun.argv.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
let show = Number(option("show") ?? 5);
let limit = Number(option("limit") ?? 3000);
let oss = join(homedir(), "repos", "oss");
let args = Bun.argv.slice(2).filter((arg) => !arg.startsWith("--"));
let dirs = args.length
  ? args
  : ["shadcn-ui", "buzz", "paperclip", "skeleton", "linear", "lagon"].map(
      (it) => join(oss, it),
    );

function files(path: string): string[] {
  try {
    if (statSync(path).isFile())
      return /\.(jsx|tsx|js|ts)$/.test(path) && !path.endsWith(".d.ts")
        ? [path]
        : [];
    return readdirSync(path).flatMap((name) =>
      name === "node_modules" || name.startsWith(".") || name === "dist"
        ? []
        : files(join(path, name)),
    );
  } catch {
    return [];
  }
}

let paths = dirs
  .flatMap(files)
  .filter((path) =>
    /className|\b(cn|clsx|cva|tw)\(|\btw`/.test(readFileSync(path, "utf8")),
  )
  .slice(0, limit);

await $`cargo build --release -p tidy --features cli --quiet`.cwd(root);
let metadata = await $`cargo metadata --format-version 1 --no-deps`
  .cwd(root)
  .json();
let tidy = join(metadata.target_directory, "release/tidy");
let scratch = mkdtempSync(join(tmpdir(), "tidy-tailwind-files-"));
let functions = ["clsx", "cn", "cva", "tw"];
let configs = {
  plain: { tidy: {}, prettier: {} },
  sorted: {
    tidy: { tailwind: true },
    prettier: { plugins: ["prettier-plugin-tailwindcss"] },
  },
  functions: {
    tidy: { tailwind: { functions } },
    prettier: {
      plugins: ["prettier-plugin-tailwindcss"],
      tailwindFunctions: functions,
    },
  },
};
for (let [name, { tidy: config }] of Object.entries(configs)) {
  writeFileSync(join(scratch, `${name}.json`), JSON.stringify(config));
}

async function ours(
  path: string,
  text: string,
  config: string,
): Promise<string> {
  let child = Bun.spawn(
    [
      tidy,
      "up",
      `--stdin=${basename(path)}`,
      "--config",
      join(scratch, `${config}.json`),
    ],
    {
      cwd: scratch,
      stdin: new Blob([text]),
      stdout: "pipe",
      stderr: "pipe",
    },
  );
  let [out, err, code] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ]);
  return code === 0 ? out : `ERROR ${err.trim()}`;
}

async function theirs(
  path: string,
  text: string,
  options: object,
): Promise<string> {
  try {
    // At the repository's root, the plugin finds the Tailwind CSS that is installed there, not the one it bundles.
    return await prettier.format(text, {
      filepath: join(root, basename(path)),
      ...options,
    });
  } catch (error) {
    return `ERROR ${String(error).split("\n")[0]}`;
  }
}

let counts = {
  files: paths.length,
  comparable: 0,
  changed: 0,
  same: 0,
  different: 0,
};
let shown = 0;
for (let path of paths) {
  let text = readFileSync(path, "utf8");
  let plain = await theirs(path, text, configs.plain.prettier);
  if (plain.startsWith("ERROR") || plain !== (await ours(path, text, "plain")))
    continue;
  counts.comparable++;
  for (let config of ["sorted", "functions"] as const) {
    let expected = await theirs(path, text, configs[config].prettier);
    if (expected === plain) continue;
    counts.changed++;
    let actual = await ours(path, text, config);
    if (actual === expected) {
      counts.same++;
      continue;
    }
    counts.different++;
    if (shown++ >= show) continue;
    let a = expected.split("\n");
    let b = actual.split("\n");
    let at = a.findIndex((line, index) => line !== b[index]);
    console.log(`\n${config}: ${path}:${at + 1}`);
    console.log(`  - ${JSON.stringify(a.slice(Math.max(0, at - 1), at + 2))}`);
    console.log(`  + ${JSON.stringify(b.slice(Math.max(0, at - 1), at + 2))}`);
  }
}
console.log("\n", counts);
