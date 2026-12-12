import { describe, expect, test } from "bun:test";

import { check, format } from "./index.js";

let markdown = { lang: "md" } as const;

describe("markdown", () => {
  test("uses the Prettier preset by default", () => {
    expect(format("* one\n* two\n", markdown)).toBe("- one\n- two\n");
    expect(format("* one\n", { filepath: "notes/a.md" })).toBe("- one\n");
  });

  test("applies a preset and overrides", () => {
    expect(
      format("* one\n", { ...markdown, markdown: { preset: "preserve" } }),
    ).toBe("* one\n");
    expect(
      format("* one\n", {
        ...markdown,
        markdown: { preset: "preserve", bullet: "plus" },
      }),
    ).toBe("+ one\n");
    expect(
      format("one\ntwo\n", { ...markdown, markdown: { wrap: "never" } }),
    ).toBe("one two\n");
  });

  test("rejects unknown option values", () => {
    expect(() =>
      // @ts-expect-error: not a wrap
      format("x\n", { ...markdown, markdown: { wrap: "sometimes" } }),
    ).toThrow("unknown wrap `sometimes`");
  });

  test("hands code blocks in a language Prettier knows to the hook", () => {
    let seen: [string, string, number][] = [];
    let output = format("```js\nlet  x\n```\n\n```txt\nkeep  me\n```\n", {
      ...markdown,
      embed: (request) => {
        seen.push([request.lang, request.code, request.width]);
        return request.code.replace("  ", " ");
      },
    });
    expect(output).toBe("```js\nlet x\n```\n\n```txt\nkeep  me\n```\n");
    expect(seen).toEqual([["js", "let  x\n", 80]]);
  });

  test("formats style sheets itself when the hook declines", () => {
    expect(format("```css\na{color:red}\n```\n", markdown)).toBe(
      "```css\na {\n  color: red;\n}\n```\n",
    );
    expect(
      format("```css\na{color:red}\n```\n", { ...markdown, embedded: false }),
    ).toBe("```css\na{color:red}\n```\n");
  });

  test("throws what the hook throws", () => {
    expect(() =>
      format("```js\nx\n```\n", {
        ...markdown,
        embed: () => {
          throw new Error("boom");
        },
      }),
    ).toThrow("boom");
  });
});

describe("check", () => {
  test("tells whether a file is formatted", () => {
    expect(check("- one\n", markdown)).toBe(true);
    expect(check("* one\n", markdown)).toBe(false);
    expect(
      check("* one\n", { ...markdown, markdown: { preset: "preserve" } }),
    ).toBe(true);
    expect(check("<p>x</p>\n", { lang: "html" })).toBe(true);
  });
});

describe("mdx", () => {
  test("dispatches by language and filename with shared script options", () => {
    const source = "export const value={x:1};\n\n# Title\n\n<Thing a={1+2}/>\n";
    const options = { lang: "mdx", width: 120, indent: 4 } as const;
    const output = format(source, options);
    expect(output).toContain("export const value = { x: 1 };");
    expect(output).toContain("<Thing a={1 + 2} />");
    expect(format(output, { ...options, filepath: "docs/story.mdx" })).toBe(
      output,
    );
    expect(
      format(source, { filepath: "docs/story.mdx", width: 120, indent: 4 }),
    ).toBe(output);
  });

  test("rejects malformed MDX rather than returning partial output", () => {
    expect(() => format("# Title\n\n<A></B>\n", { lang: "mdx" })).toThrow();
    expect(() => format("# Title\n\n{value +}\n", { lang: "mdx" })).toThrow();
  });
});
