// Prints what Prettier 3.9.9 with prettier-plugin-tailwindcss 0.8.1 makes of each case, as JSON, for writing tests.
// `bun tests/oracle/tailwind-prettier.ts <cases.json>`, where each case is `{ text, path, options? }`.
import { readFileSync } from "node:fs";
import * as prettier from "prettier";

let cases: { text: string; path: string; options?: Record<string, unknown> }[] =
  JSON.parse(readFileSync(Bun.argv[2], "utf8"));
let printed = [];
for (let { text, path, options } of cases) {
  try {
    printed.push(
      await prettier.format(text, {
        filepath: path,
        plugins: ["prettier-plugin-tailwindcss"],
        ...options,
      }),
    );
  } catch (error) {
    printed.push(`ERROR ${String(error).split("\n")[0]}`);
  }
}
console.log(JSON.stringify(printed, null, 2));
