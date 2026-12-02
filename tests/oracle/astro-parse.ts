// Compares the template nodes of @astrojs/compiler-rs and tidy: `bun tests/oracle/astro-parse.ts [dir...] [--show=n]`.
import { parse } from "@astrojs/compiler-rs";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { $ } from "bun";

let args = Bun.argv.slice(2).filter((arg) => !arg.startsWith("--"));
let option = (name: string) =>
  Bun.argv.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
let show = Number(option("show") ?? 5);
let oss = join(homedir(), "repos", "oss");
let dirs = args.length
  ? args
  : ["prettier-plugin-astro/test/fixtures", "astro", "starlight"].map((it) =>
      join(oss, it),
    );

function files(path: string): string[] {
  try {
    if (statSync(path).isFile()) return path.endsWith(".astro") ? [path] : [];
    return readdirSync(path).flatMap((name) =>
      name === "node_modules" ? [] : files(join(path, name)),
    );
  } catch {
    return [];
  }
}

type Node = {
  type: string;
  start: number;
  end: number;
  [key: string]: unknown;
};

let isNode = (value: unknown): value is Node =>
  typeof value === "object" &&
  value !== null &&
  typeof (value as Node).type === "string";

/** Byte offsets for the UTF-16 offsets that compiler-rs gives. */
function bytes(text: string): (offset: number) => number {
  let table = new Uint32Array(text.length + 1);
  let byte = 0;
  for (let i = 0; i < text.length; i++) {
    table[i] = byte;
    let code = text.charCodeAt(i);
    byte +=
      code < 0x80
        ? 1
        : code < 0x800
          ? 2
          : code >= 0xd800 && code < 0xdc00
            ? 4
            : 3;
    if (code >= 0xd800 && code < 0xdc00) table[++i] = byte;
  }
  table[text.length] = byte;
  return (offset) => table[offset];
}

let listed = new Set([
  "JSXElement",
  "JSXFragment",
  "JSXExpressionContainer",
  "JSXAttribute",
  "JSXSpreadAttribute",
  "JSXSpreadChild",
  "JSXText",
  "AstroComment",
  "AstroDoctype",
]);

let tagName = (node: Node) => {
  let name = (node.openingElement as Node | undefined)?.name as
    Node | undefined;
  return name?.type === "JSXIdentifier" ? (name.name as string) : null;
};

let isRaw = (node: Node) =>
  tagName(node) === "style" ||
  tagName(node) === "script" ||
  (
    (node.openingElement as Node | undefined)?.attributes as Node[] | undefined
  )?.some(
    (it) => it.type === "JSXAttribute" && (it.name as Node).name === "is:raw",
  );

function dump(text: string): string {
  let { ast, diagnostics } = parse(text) as unknown as {
    ast: Node;
    diagnostics: { severity: string; text: string }[];
  };
  let failure = diagnostics.find((it) => it.severity === "error");
  if (failure) return `ERROR ${failure.text}\n`;
  let at = bytes(text);
  let lines: [number, number, string][] = [];
  let shorthand = -1;
  let push = (type: string, node: { start: number; end: number }) =>
    lines.push([at(node.start), at(node.end), type]);
  let walk = (node: Node, raw: Node | null) => {
    if (node.type === "AstroScript" || (node.type === "JSXText" && raw)) {
      let start = (raw!.openingElement as Node).end;
      let end = (raw!.closingElement as Node | null)?.start ?? start;
      if (end > start) push("Raw", { start, end });
      return;
    }
    if (
      node.type === "JSXFragment" &&
      (node.openingFragment as Node).start ===
        (node.openingFragment as Node).end
    ) {
      let children = node.children as Node[];
      push("JSXFragment", {
        start: children[0].start,
        end: children.at(-1)!.end,
      });
    } else if (node.type === "JSXExpressionContainer") {
      if (node.start !== shorthand) push(node.type, node);
    } else if (listed.has(node.type)) {
      push(node.type, node);
    }
    if (node.type === "JSXAttribute" && text[node.start] === "{") {
      shorthand = (node.value as Node).start;
      push("JSXExpressionContainer", node);
    }
    if (
      node.type === "JSXAttribute" &&
      (node.value as Node | null)?.type === "Literal"
    ) {
      push("Literal", node.value as Node);
    }
    if (node.type === "AstroComment" || node.type === "AstroDoctype") return;
    let children = node.type === "JSXElement" && isRaw(node);
    for (let [key, value] of Object.entries(node)) {
      if (key === "frontmatter" || key === "comments") continue;
      let inner = children && key === "children" ? node : null;
      for (let item of Array.isArray(value) ? value : [value]) {
        if (isNode(item)) walk(item, inner);
      }
    }
  };
  walk(ast, null);
  lines.sort(
    (a, b) =>
      a[0] - b[0] || a[1] - b[1] || (a[2] < b[2] ? -1 : a[2] > b[2] ? 1 : 0),
  );
  return lines
    .map(([start, end, type]) => `${type} ${start} ${end}\n`)
    .join("");
}

let paths = dirs.flatMap(files);
let root = join(import.meta.dir, "astro");
await $`cargo build --release --quiet`.cwd(root);
let target = (
  await $`cargo metadata --format-version 1 --no-deps`.cwd(root).json()
).target_directory;
let output =
  await $`${join(target, "release/astro-oracle")} dump < ${new Response(paths.join("\n"))}`.text();
let ours = new Map(
  output
    .split("\0")
    .slice(1)
    .map((chunk) => {
      let newline = chunk.indexOf("\n");
      return [chunk.slice(0, newline), chunk.slice(newline + 1)] as const;
    }),
);

let counts = {
  same: 0,
  different: 0,
  rejected: 0,
  "tidy rejects": 0,
  "tidy accepts": 0,
};
let shown = 0;
for (let path of paths) {
  let theirs = dump(readFileSync(path, "utf8"));
  let mine = ours.get(path) ?? "";
  let theyReject = theirs.startsWith("ERROR");
  let weReject = mine.startsWith("ERROR");
  let kind: keyof typeof counts =
    theyReject && weReject
      ? "rejected"
      : weReject
        ? "tidy rejects"
        : theyReject
          ? "tidy accepts"
          : theirs === mine
            ? "same"
            : "different";
  counts[kind]++;
  if (kind === "same" || kind === "rejected" || shown >= show) continue;
  shown++;
  console.log(`\n${kind}: ${path}`);
  if (kind !== "different") {
    console.log(`  compiler-rs: ${theirs.split("\n")[0].slice(0, 200)}`);
    console.log(`  tidy:        ${mine.split("\n")[0].slice(0, 200)}`);
    continue;
  }
  let a = theirs.split("\n");
  let b = mine.split("\n");
  let i = a.findIndex((line, index) => line !== b[index]);
  console.log(`  first difference at line ${i + 1}`);
  console.log(
    `  compiler-rs: ${a.slice(Math.max(0, i - 2), i + 3).join(" | ")}`,
  );
  console.log(
    `  tidy:        ${b.slice(Math.max(0, i - 2), i + 3).join(" | ")}`,
  );
}
console.log(`\n${paths.length} files`, counts);
