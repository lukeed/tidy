// sass-formatter, which prettier-plugin-astro formats Sass with, checking every `.sass` file under a folder in one
// process, as its CLI does with a list of files.
//
//   bun bench/sass-formatter.ts <dir>
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { SassFormatter } from "sass-formatter";

function files(path: string): string[] {
  if (statSync(path).isFile()) return path.endsWith(".sass") ? [path] : [];
  return readdirSync(path).flatMap((name) => files(join(path, name)));
}

let changed = 0;
for (let path of files(process.argv[2])) {
  let source = readFileSync(path, "utf8");
  if (SassFormatter.Format(source) !== source) changed++;
}
process.exit(changed > 0 ? 1 : 0);
