import { existsSync } from "node:fs";
import * as path from "node:path";

import { expect, test } from "bun:test";

import * as languages from "./languages";
import manifest from "../package.json";
import cases from "../../cases.json";

test("activates on each language it formats", () => {
  let events = Object.keys(languages.EXTENSIONS).map(
    (id) => `onLanguage:${id}`,
  );
  expect(manifest.activationEvents.toSorted()).toEqual(
    ["onLanguage", ...events].toSorted(),
  );
});

test("both editors have a case for each CLI language", () => {
  let bin = process.env.TIDY_BIN || built();
  let help = Bun.spawnSync([bin, "up", "--help"]);
  expect(help.success).toBe(true);
  let names = help.stdout
    .toString()
    .split("\n  Languages\n")[1]
    .split("\n\n")[0]
    .trim()
    .split(/,\s*/);
  expect(Object.keys(cases).toSorted()).toEqual(names.toSorted());
});

test("tidy knows the name of each untitled document", () => {
  let bin = process.env.TIDY_BIN || built();
  expect(
    existsSync(bin),
    `${bin} is missing: run cargo build -p tidy --features cli`,
  ).toBe(true);
  for (let extension of Object.values(languages.EXTENSIONS)) {
    let run = Bun.spawnSync([bin, "up", `--stdin=untitled.${extension}`], {
      stdin: Buffer.from(""),
    });
    expect(run.exitCode, `${extension}: ${run.stderr}`).toBe(0);
    expect(run.stderr.toString(), extension).toBe("");
  }
});

/**
 * The repository's debug build, never the `tidy` on the PATH, which on macOS is
 * HTML Tidy.
 */
function built(): string {
  let metadata = Bun.spawnSync(
    ["cargo", "metadata", "--format-version=1", "--no-deps"],
    {
      cwd: import.meta.dir,
    },
  );
  let target: unknown = JSON.parse(metadata.stdout.toString()).target_directory;
  if (typeof target !== "string")
    throw new Error("cargo metadata has no target_directory");
  return path.join(target, "debug", "tidy");
}
