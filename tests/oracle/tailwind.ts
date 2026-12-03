// Sorts Tailwind CSS classes with prettier-plugin-tailwindcss 0.8.1 and Tailwind CSS 4.3.5, and with tidy, and compares
// the results. The class lists come from the class attributes in the corpora, and from Tailwind's own lists of classes
// and variants. Each style sheet in `tests/oracle/tailwind` gets a design system of its own, as does Tailwind's theme.
// `bun tests/oracle/tailwind.ts [--show=n] [--only=corpus|classes|sheets] [--seed=n]`
import {
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
  mkdtempSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { $ } from "bun";
import { __unstable__loadDesignSystem } from "tailwindcss";
import { createSorter } from "prettier-plugin-tailwindcss/sorter";

let root = resolve(import.meta.dir, "../..");
let option = (name: string) =>
  Bun.argv.find((arg) => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
let show = Number(option("show") ?? 10);
let only = option("only");
let seed = Number(option("seed") ?? 1);
let oss = join(homedir(), "repos", "oss");

/** Mulberry32: the same lists on every run with the same seed. */
function random(state: number) {
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function files(path: string, endings: string[]): string[] {
  try {
    if (statSync(path).isFile())
      return endings.some((it) => path.endsWith(it)) ? [path] : [];
    return readdirSync(path).flatMap((name) =>
      name === "node_modules" || name.startsWith(".")
        ? []
        : files(join(path, name), endings),
    );
  } catch {
    return [];
  }
}

/**
 * The values of the class attributes in the corpora, without template
 * expressions.
 */
function corpusLists(): string[] {
  let found = new Set<string>();
  let sources = [
    [join(oss, "svelte-corpus"), [".svelte"]],
    [join(oss, "astro"), [".astro"]],
    [join(oss, "starlight"), [".astro"]],
    [join(tmpdir(), "tidy-bench"), [".html", ".vue", ".tsx", ".jsx"]],
  ] as const;
  let pattern = /\bclass(?:Name)?=(?:"([^"]*)"|'([^']*)')/g;
  for (let [dir, endings] of sources) {
    for (let file of files(dir, [...endings])) {
      for (let match of readFileSync(file, "utf8").matchAll(pattern)) {
        let value = match[1] ?? match[2];
        if (/[{}<>`$]/.test(value) || value.trim() === "") continue;
        found.add(value);
      }
    }
  }
  return [...found];
}

type Design = Awaited<ReturnType<typeof __unstable__loadDesignSystem>>;

/**
 * Lists of Tailwind's own classes, each with up to two of its variants, and
 * arbitrary values.
 */
function classLists(design: Design, next: () => number): string[] {
  let classes = design.getClassList().map(([name]) => name);
  let variants = design.getVariants().flatMap((variant) => {
    if (variant.isArbitrary) return [`${variant.name}-[.a]`];
    let values = variant.values.map((value) =>
      variant.hasDash ? `${variant.name}-${value}` : `${variant.name}${value}`,
    );
    return [
      ...(variant.values.length && !variant.hasDash ? [] : [variant.name]),
      ...values,
    ];
  });
  let pick = <T>(list: T[]) => list[Math.floor(next() * list.length)];
  let arbitrary = [
    "w-[calc(100%-2rem)]",
    "bg-[#fff]",
    "bg-[#fff]/50",
    "text-[12px]",
    "text-[#123]",
    "text-(--my-color)",
    "text-[length:var(--a)]",
    "bg-[url(/a.png)]",
    "[color:red]",
    "[--a:1px]",
    "grid-cols-[1fr_auto]",
    "-mt-[3px]",
    "m-[-2px]",
    "p-[--spacing(4)]",
    "shadow-[0_0_0_1px_red]",
    "translate-x-1/2",
    "w-1/3",
    "opacity-[.5]",
    "z-[1]",
    "!flex",
    "flex!",
    "hover:!underline",
    "[&>*]:p-2",
    "[@media(min-width:10px)]:p-1",
    "data-[open]:flex",
    "aria-[expanded=true]:block",
    "group-hover/item:flex",
    "peer-checked:bg-red-500",
    "has-[:checked]:p-2",
    "not-hover:p-1",
    "in-focus:p-1",
    "@container",
    "@md:flex",
    "@max-md:flex",
    "max-lg:flex",
    "min-[100px]:flex",
    "supports-[display:grid]:grid",
    "nth-3:p-1",
    "*:p-1",
    "**:p-1",
    "dark:hover:text-white",
    "md:hover:focus:p-1",
    "card",
    "btn-primary",
    "...",
    "…",
    "bg-gradient-to-r",
    "from-red-500",
    "via-50%",
  ];
  let prefix = design.theme.prefix ? `${design.theme.prefix}:` : "";
  let lists: string[] = [];
  let shuffled = [...classes].sort(() => next() - 0.5);
  for (let at = 0; at < shuffled.length; at += 8)
    lists.push(
      shuffled
        .slice(at, at + 8)
        .map((it) => prefix + it)
        .join(" "),
    );
  for (let variant of variants) {
    let list = Array.from(
      { length: 6 },
      () => `${prefix}${variant}:${pick(classes)}`,
    );
    list.push(
      prefix + pick(classes),
      `${prefix}${pick(variants)}:${variant}:${pick(classes)}`,
    );
    lists.push(list.join(" "));
  }
  for (let count = 0; count < 2000; count++) {
    let list = Array.from({ length: 2 + Math.floor(next() * 10) }, () => {
      let stack = Array.from(
        { length: Math.floor(next() * 3) },
        () => `${pick(variants)}:`,
      ).join("");
      return prefix + stack + (next() < 0.15 ? pick(arbitrary) : pick(classes));
    });
    lists.push(list.join(" "));
  }
  lists.push(arbitrary.join(" "), [...arbitrary].reverse().join(" "));
  return lists;
}

type Group = {
  name: string;
  stylesheet: string | null;
  cases: [string, string][];
};

async function group(
  name: string,
  stylesheet: string | null,
  lists: string[],
): Promise<Group> {
  let sorter = await createSorter({
    base: root,
    stylesheetPath: stylesheet ?? undefined,
  });
  let sorted = sorter.sortClassAttributes(lists);
  return {
    name,
    stylesheet,
    cases: lists.map((list, at) => [list, sorted[at]]),
  };
}

let next = random(seed);
let themeCss = readFileSync(
  join(root, "node_modules/tailwindcss/theme.css"),
  "utf8",
);
let design = await __unstable__loadDesignSystem(themeCss, { base: root });
let groups: Group[] = [];
if (!only || only === "corpus")
  groups.push(await group("corpus", null, corpusLists()));
if (!only || only === "classes")
  groups.push(await group("classes", null, classLists(design, next)));
if (!only || only === "sheets") {
  let dir = join(import.meta.dir, "tailwind");
  for (let file of files(dir, [".css"])) {
    let css = readFileSync(file, "utf8");
    let sheet = await __unstable__loadDesignSystem(css, {
      base: dir,
      loadStylesheet: async (id: string, base: string) => {
        let path =
          id === "tailwindcss"
            ? join(root, "node_modules/tailwindcss/index.css")
            : resolve(base, id);
        return { path, base, content: readFileSync(path, "utf8") };
      },
    });
    let extra = (css.match(/\/\* classes: (.*?) \*\//)?.[1] ?? "")
      .split(" ")
      .filter(Boolean);
    let lists = [
      ...classLists(sheet, next).slice(-500),
      extra.join(" "),
      [...extra].reverse().join(" "),
    ];
    groups.push(
      await group(`sheet ${file.slice(dir.length + 1)}`, file, lists),
    );
  }
}

let scratch = mkdtempSync(join(tmpdir(), "tidy-tailwind-"));
let path = join(scratch, "cases.json");
writeFileSync(path, JSON.stringify({ show, groups }));
for (let { name, cases } of groups)
  console.log(`${name}: ${cases.length} lists`);
let result =
  await $`cargo test -q -p tidy --features tailwind,config --test tailwind oracle -- --ignored --nocapture`
    .cwd(root)
    .env({ ...process.env, TIDY_TAILWIND_CASES: path })
    .nothrow();
process.exit(result.exitCode);
