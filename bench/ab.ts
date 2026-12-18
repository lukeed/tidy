import { $ } from "bun";
import { copyFile, mkdir } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { timings } from "./hyperfine";

// Usage: mise run bench:ab -- [--pgo] [--rev <rev>] [--runs <n>] <dir>...
// Times the CLI built from the working tree against the one built from <rev> (HEAD by default),
// both checking the given folders. Each pair runs in both orders, since the first command in a
// pair is slower, and medians are compared, since means swing with machine load.

let pgo = Bun.argv.includes("--pgo");
let args = Bun.argv.slice(2).filter((arg) => arg !== "--pgo");
let option = (name: string) =>
  args.includes(name) ? args[args.indexOf(name) + 1] : undefined;
let rev = option("--rev") ?? "HEAD";
let runs = Number(option("--runs")) || 60;
let dirs = args.filter(
  (arg, index) => !arg.startsWith("--") && !args[index - 1]?.startsWith("--"),
);
if (dirs.length === 0)
  throw new Error(
    "usage: mise run bench:ab -- [--pgo] [--rev <rev>] [--runs <n>] <dir>...",
  );

let root = fileURLToPath(new URL("..", import.meta.url));
let { target_directory } = await $`cargo metadata --format-version 1 --no-deps`
  .cwd(root)
  .json();
let bench = join(target_directory, "ab");
await mkdir(bench, { recursive: true });

// Use the same explicit target for both builds to keep build scripts out of PGO.
let host = pgo ? (await $`rustc --print host-tuple`.text()).trim() : "";
let target = pgo ? ["--target", host] : [];
let binary = join(host, "release", "tidy");
if (pgo) await $`bash bench/pgo.sh ${host}`.cwd(root);
else await $`cargo build --release -p tidy --features cli`.cwd(root).quiet();
await copyFile(join(target_directory, binary), join(bench, "new"));

let tree = join(bench, "tree");
await $`git worktree add --force --detach ${tree} ${rev}`.cwd(root).quiet();
try {
  let env = { ...process.env, CARGO_TARGET_DIR: join(bench, "target") };
  await $`cargo build --release -p tidy --features cli ${target}`
    .cwd(tree)
    .env(env)
    .quiet();
  await copyFile(join(bench, "target", binary), join(bench, "old"));
} finally {
  await $`git worktree remove --force ${tree}`.cwd(root).quiet();
}

// Exit 1 means some files need formatting.
let check = async (name: string) => {
  let result = await $`${join(bench, name)} check ${dirs}`.nothrow().quiet();
  if (result.exitCode !== 0 && result.exitCode !== 1)
    throw new Error(
      `${name}: check exited ${result.exitCode}: ${result.stderr}`,
    );
  return result;
};
let old = await check("old");
let next = await check("new");
if (old.exitCode !== next.exitCode || !old.stdout.equals(next.stdout))
  throw new Error("The two builds reported different files");

let file = join(bench, "run.json");
let medians: Record<string, number[]> = { old: [], new: [] };
for (let order of [
  ["old", "new"],
  ["new", "old"],
]) {
  let commands = order.flatMap((name) => [
    "--command-name",
    name,
    [join(bench, name), "check", ...dirs].map((arg) => $.escape(arg)).join(" "),
  ]);
  await $`hyperfine -N --warmup 20 --runs ${runs} --ignore-failure --style none --export-json ${file} ${commands}`.quiet();
  for (let { name, median, min } of await timings(file)) {
    medians[name].push(median);
    console.log(
      `${name.padEnd(4)} median ${(median * 1000).toFixed(2)} ms, min ${(min * 1000).toFixed(2)} ms`,
    );
  }
}

let average = (values: number[]) =>
  values.reduce((sum, value) => sum + value, 0) / values.length;
console.log(
  `new / old median: ${(average(medians.new) / average(medians.old)).toFixed(3)} (${rev})`,
);
