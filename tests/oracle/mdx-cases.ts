// Records Prettier's MDX output. Rust tests compare parsed structure and normalized
// JavaScript, not byte identity with Markdown's deliberately different cosmetics.
//
//   bun tests/oracle/mdx-cases.ts
//   cargo test -p tidy --lib mdx::tests
import { join } from "node:path";
import * as prettier from "prettier";

let path = join(import.meta.dir, "../../crates/tidy/tests/mdx/cases.json");
let cases: {
  name: string;
  invalid?: boolean;
  referenceIssue?: "structure" | "syntax";
  input: string;
  options?: prettier.Options;
  output?: string;
}[] = await Bun.file(path).json();
for (let test of cases) {
  try {
    test.output = await prettier.format(test.input, {
      parser: "mdx",
      ...test.options,
    });
  } catch {
    test.output = "!error";
  }
}
await Bun.write(path, `${JSON.stringify(cases, null, 2)}\n`);
console.log(`Recorded ${cases.length} MDX reference cases.`);
