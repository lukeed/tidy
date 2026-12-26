// Writes crates/tidy/src/csharp/syntax/kind.rs and nodes.rs from Roslyn's SyntaxKind.cs and Syntax.xml, so tidy's C#
// tree has Roslyn's kinds and the same fields, in the same order, as Roslyn's syntax nodes:
//
//   mise run generate:csharp -- <roslyn>/src/Compilers/CSharp/Portable/Syntax
//
// The files come from Roslyn 5.12.0 (commit 1324e1d34a0490454837a22370e75bbaeecffb87), the version CSharpier 1.4.3
// parses with.

import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const dir = process.argv[2];
if (!dir)
  throw new Error(
    "usage: generate.ts <roslyn>/src/Compilers/CSharp/Portable/Syntax",
  );
const here = dirname(fileURLToPath(import.meta.url));
const syntax = join(here, "../../../crates/tidy/src/csharp/syntax");

// ───────────────────────────── kinds ─────────────────────────────

type Kind = { name: string; value: number; text: string };
const kinds: Kind[] = [];
{
  const lines = readFileSync(join(dir, "SyntaxKind.cs"), "utf8").split(/\r?\n/);
  let comment = "";
  for (const line of lines) {
    const doc = line.match(/^\s*\/\/\/(.*)$/);
    if (doc) {
      comment += doc[1];
      continue;
    }
    const kind = line.match(/^\s*(\w+)\s*=\s*(\d+|GreenNode\.ListKind)\s*,/);
    if (kind) {
      const value = kind[2] === "GreenNode.ListKind" ? 1 : Number(kind[2]);
      let text = "";
      const code = comment.match(/<c>(.*?)<\/c>/);
      if (code && /(Token|Keyword)$/.test(kind[1])) {
        text = code[1]
          .replace(/&lt;/g, "<")
          .replace(/&gt;/g, ">")
          .replace(/&amp;/g, "&");
      }
      kinds.push({ name: kind[1], value, text });
    }
    if (!/^\s*\[/.test(line)) comment = "";
  }
}
const kindNames = new Set(kinds.map((it) => it.name));

// ───────────────────────────── a small XML reader ─────────────────────────────

type El = { name: string; attrs: Record<string, string>; children: El[] };

function parseXml(text: string): El {
  text = text.replace(/<!--[\s\S]*?-->/g, "").replace(/<\?[\s\S]*?\?>/g, "");
  const root: El = { name: "#root", attrs: {}, children: [] };
  const stack = [root];
  const tag = /<(\/?)([\w:.]+)((?:\s+[\w:.]+\s*=\s*"[^"]*")*)\s*(\/?)>/g;
  for (let m; (m = tag.exec(text));) {
    const [, close, name, rawAttrs, selfClose] = m;
    if (close) {
      stack.pop();
      continue;
    }
    const attrs: Record<string, string> = {};
    for (const a of rawAttrs.matchAll(/([\w:.]+)\s*=\s*"([^"]*)"/g)) {
      attrs[a[1]] = a[2]
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/&amp;/g, "&");
    }
    const el: El = { name, attrs, children: [] };
    stack[stack.length - 1].children.push(el);
    if (!selfClose) stack.push(el);
  }
  return root;
}

const xml = parseXml(readFileSync(join(dir, "Syntax.xml"), "utf8"));
const tree = xml.children.find((it) => it.name === "Tree")!;

type Field = { name: string; type: string; optional: boolean };
type Type = {
  name: string;
  base: string;
  abstract: boolean;
  kinds: string[];
  fields: Field[];
};

function fieldsOf(el: El, optional = false): Field[] {
  const out: Field[] = [];
  for (const child of el.children) {
    // The flags of directives, `IsActive`, `BranchTaken` and `ConditionValue`, aren't slots: see `Node::flags`.
    if (child.name === "Field" && child.attrs.Type === "bool") continue;
    if (child.name === "Field") {
      out.push({
        name: child.attrs.Name,
        type: child.attrs.Type,
        optional: optional || child.attrs.Optional === "true",
      });
    } else if (child.name === "Choice") {
      // One field of a choice is set: each is optional on its own.
      out.push(...fieldsOf(child, true));
    } else if (child.name === "Sequence") {
      out.push(...fieldsOf(child, optional));
    }
  }
  return out;
}

const types = new Map<string, Type>();
for (const el of tree.children) {
  if (el.name !== "Node" && el.name !== "AbstractNode") continue;
  types.set(el.attrs.Name, {
    name: el.attrs.Name,
    base: el.attrs.Base,
    abstract: el.name === "AbstractNode",
    kinds: el.children
      .filter((it) => it.name === "Kind")
      .map((it) => it.attrs.Name),
    fields: fieldsOf(el),
  });
}
for (const type of types.values()) {
  for (const kind of type.kinds) {
    if (!kindNames.has(kind))
      throw new Error(`unknown kind ${kind} of ${type.name}`);
  }
}

function concreteOf(name: string): Type[] {
  const out: Type[] = [];
  for (const type of types.values()) {
    let at: Type | undefined = type;
    while (at && at.name !== name) at = types.get(at.base);
    if (at && !type.abstract) out.push(type);
  }
  return out;
}

/// The fields of an abstract type and its bases that some concrete subtype has. The others don't have them set.
function sharedFields(name: string): string[] {
  const concrete = concreteOf(name);
  if (concrete.length === 0) return [];
  const declared: string[] = [];
  for (let at = types.get(name); at; at = types.get(at.base)) {
    declared.unshift(...at.fields.map((it) => it.name));
  }
  const names: string[] = [];
  for (const field of declared) {
    if (names.includes(field)) continue;
    if (concrete.some((it) => it.fields.some((f) => f.name === field)))
      names.push(field);
  }
  return names;
}

// ───────────────────────────── Rust names ─────────────────────────────

const reserved = new Set(
  (
    "type else ref in where as async await static default override struct let self box final dyn match use mod " +
    "move loop fn for if impl return true false const crate enum extern mut pub super trait unsafe while yield try " +
    "macro abstract become do priv typeof unsized virtual break continue gen"
  ).split(" "),
);

function snake(name: string): string {
  const out = name
    .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1_$2")
    .toLowerCase();
  return reserved.has(out) ? `${out}_` : out;
}

/// An abstract type without fields, such as `ExpressionSyntax`, is just a `Node`.
function hasWrapper(name: string): boolean {
  const type = types.get(name);
  if (!type || concreteOf(name).length === 0) return false;
  return !type.abstract || sharedFields(name).length > 0;
}

function accessorType(field: Field): string {
  if (field.type === "SyntaxToken") return "Token<'t>";
  if (field.type === "SyntaxList<SyntaxToken>") return "TokenList<'t>";
  if (field.type === "SyntaxNodeOrTokenList") return "SyntaxList<'t>";
  const list = field.type.match(/^(SyntaxList|SeparatedSyntaxList)<(\w+)>$/);
  if (list) {
    const name = list[1] === "SyntaxList" ? "SyntaxList" : "SeparatedList";
    return hasWrapper(list[2]) ? `${name}<'t, ${list[2]}<'t>>` : `${name}<'t>`;
  }
  const inner = hasWrapper(field.type) ? `${field.type}<'t>` : "Node<'t>";
  return field.optional ? `Option<${inner}>` : inner;
}

function accessorBody(field: Field, slot: string): string {
  if (field.type === "SyntaxToken") return `self.0.token_at(${slot})`;
  if (field.type === "SyntaxList<SyntaxToken>")
    return `self.0.token_list_at(${slot})`;
  if (field.type === "SyntaxNodeOrTokenList") return `self.0.list_at(${slot})`;
  if (/^SyntaxList</.test(field.type)) return `self.0.list_at(${slot}).typed()`;
  if (/^SeparatedSyntaxList</.test(field.type))
    return `self.0.separated_at(${slot}).typed()`;
  const wrap = hasWrapper(field.type) ? `.map(${field.type}::wrap)` : "";
  const node = `self.0.node_at(${slot})${wrap}`;
  return field.optional ? node : `${node}.expect("${field.name}")`;
}

// ───────────────────────────── kind.rs ─────────────────────────────

{
  const sorted = [...kinds].sort((a, b) =>
    a.name < b.name ? -1 : a.name > b.name ? 1 : 0,
  );
  let out = `//! Roslyn's \`SyntaxKind\`, generated by \`tests/oracle/csharp/generate.ts\` from Roslyn 5.12.0. Do not edit.

#![allow(dead_code, reason = "all of Roslyn's kinds, of which the parser builds some")]

/// The kind of a node, token or trivia, with Roslyn's names and values.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum SyntaxKind {
`;
  for (const kind of kinds) {
    out += `${kind.name === "None" ? "  #[default]\n" : ""}  ${kind.name} = ${kind.value},\n`;
  }
  out += `}

/// Each kind, sorted by name, for [\`SyntaxKind::from_name\`].
const BY_NAME: &[(&str, SyntaxKind)] = &[
${sorted.map((it) => `  ("${it.name}", SyntaxKind::${it.name}),`).join("\n")}
];

impl SyntaxKind {
  /// Roslyn's name of the kind.
  pub fn name(self) -> &'static str {
    match self {
${kinds.map((it) => `      SyntaxKind::${it.name} => "${it.name}",`).join("\n")}
    }
  }

  /// The kind with Roslyn's name \`name\`.
  pub fn from_name(name: &str) -> Option<SyntaxKind> {
    BY_NAME.binary_search_by(|it| it.0.cmp(name)).ok().map(|at| BY_NAME[at].1)
  }

  /// The text of a punctuation or keyword token, Roslyn's \`SyntaxFacts.GetText\`, or \`""\`.
  pub fn text(self) -> &'static str {
    match self {
${kinds
  .filter((it) => it.text)
  .map((it) => `      SyntaxKind::${it.name} => ${JSON.stringify(it.text)},`)
  .join("\n")}
      _ => "",
    }
  }
}
`;
  writeFileSync(join(syntax, "kind.rs"), out);
}

// ───────────────────────────── nodes.rs ─────────────────────────────

{
  let out = `//! Typed views of Roslyn's syntax nodes, generated by \`tests/oracle/csharp/generate.ts\` from Roslyn 5.12.0's
//! Syntax.xml. Do not edit.
//!
//! Each view has the fields of its Roslyn type, in Roslyn's order, as methods. A view of an abstract type, such as
//! \`BaseTypeDeclarationSyntax\`, has the fields that all of its concrete types share. A type without fields, such as
//! \`ExpressionSyntax\`, is just a [\`Node\`], and \`is_expression\` tells if a node is one.

#![allow(dead_code, clippy::all)]

use super::SyntaxKind;
use super::tree::{Node, SeparatedList, SyntaxList, Token, TokenList, Typed};

/// The number of fields of a node of each kind: its slots.
pub fn slot_count(kind: SyntaxKind) -> Option<usize> {
  match kind {
`;
  const byCount = new Map<number, string[]>();
  for (const type of types.values()) {
    if (type.abstract) continue;
    for (const kind of type.kinds) {
      const list = byCount.get(type.fields.length) ?? [];
      list.push(kind);
      byCount.set(type.fields.length, list);
    }
  }
  for (const [count, list] of [...byCount].sort((a, b) => a[0] - b[0])) {
    out += `    ${list.map((it) => `SyntaxKind::${it}`).join("\n    | ")} => Some(${count}),\n`;
  }
  out += `    _ => None,
  }
}

/// The names of the fields of a node of each kind.
pub fn slot_names(kind: SyntaxKind) -> &'static [&'static str] {
  match kind {
`;
  for (const type of types.values()) {
    if (type.abstract || type.kinds.length === 0) continue;
    out += `    ${type.kinds.map((it) => `SyntaxKind::${it}`).join(" | ")} => &[${type.fields
      .map((it) => JSON.stringify(it.name))
      .join(", ")}],\n`;
  }
  out += `    _ => &[],
  }
}
`;

  for (const type of [...types.values()].sort((a, b) =>
    a.name < b.name ? -1 : 1,
  )) {
    if (["CSharpSyntaxNode", "SyntaxToken"].includes(type.name)) continue;
    const concrete = concreteOf(type.name);
    const allKinds = concrete.flatMap((it) => it.kinds);
    if (allKinds.length === 0) continue;
    const predicate = `is_${snake(type.name.replace(/Syntax$/, ""))}`.replace(
      /_$/,
      "",
    );
    out += `
/// True if a node of \`kind\` is a \`${type.name}\`.
pub fn ${predicate}(kind: SyntaxKind) -> bool {
  matches!(kind, ${allKinds.map((it) => `SyntaxKind::${it}`).join(" | ")})
}
`;
    if (!hasWrapper(type.name)) continue;
    out += `
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ${type.name}<'t>(pub Node<'t>);

impl<'t> ${type.name}<'t> {
  pub fn cast(node: Node<'t>) -> Option<Self> {
    ${predicate}(node.kind()).then_some(Self(node))
  }

  pub(crate) fn wrap(node: Node<'t>) -> Self {
    debug_assert!(${predicate}(node.kind()), "{:?} is not a ${type.name}", node.kind());
    Self(node)
  }
`;
    if (!type.abstract) {
      type.fields.forEach((field, slot) => {
        out += `
  pub fn ${snake(field.name)}(self) -> ${accessorType(field)} {
    ${accessorBody(field, String(slot))}
  }
`;
      });
    } else {
      for (const name of sharedFields(type.name)) {
        const field = concrete
          .flatMap((it) => it.fields)
          .find((it) => it.name === name)!;
        const slots = new Map<number, string[]>();
        let optional = false;
        for (const it of concrete) {
          const slot = it.fields.findIndex((f) => f.name === name);
          optional ||= slot < 0 || it.fields[slot].optional;
          const list = slots.get(slot) ?? [];
          list.push(...it.kinds);
          slots.set(slot, list);
        }
        const shared = { ...field, optional };
        if (slots.size === 1) {
          out += `
  pub fn ${snake(name)}(self) -> ${accessorType(shared)} {
    ${accessorBody(shared, String([...slots.keys()][0]))}
  }
`;
        } else {
          // A kind without the field has no slot for it.
          const entries = [...slots].sort((a, b) => b[1].length - a[1].length);
          const arms = entries.map(([at, list], index) =>
            index === entries.length - 1
              ? `      _ => ${at < 0 ? "usize::MAX" : at},`
              : `      ${list.map((it) => `SyntaxKind::${it}`).join(" | ")} => ${at < 0 ? "usize::MAX" : at},`,
          );
          out += `
  pub fn ${snake(name)}(self) -> ${accessorType(shared)} {
    let slot = match self.0.kind() {
${arms.join("\n")}
    };
    ${accessorBody(shared, "slot")}
  }
`;
        }
      }
    }
    out += `}

impl<'t> std::ops::Deref for ${type.name}<'t> {
  type Target = Node<'t>;
  fn deref(&self) -> &Node<'t> {
    &self.0
  }
}

impl<'t> Typed<'t> for ${type.name}<'t> {
  fn from_node(node: Node<'t>) -> Self {
    Self::wrap(node)
  }
}

impl<'t> From<${type.name}<'t>> for Node<'t> {
  fn from(it: ${type.name}<'t>) -> Self {
    it.0
  }
}
`;
    for (let base = types.get(type.base); base; base = types.get(base.base)) {
      if (!hasWrapper(base.name)) continue;
      out += `
impl<'t> From<${type.name}<'t>> for ${base.name}<'t> {
  fn from(it: ${type.name}<'t>) -> Self {
    Self(it.0)
  }
}
`;
    }
  }
  writeFileSync(join(syntax, "nodes.rs"), out);
}

execFileSync("rustfmt", [
  "--edition",
  "2024",
  join(syntax, "kind.rs"),
  join(syntax, "nodes.rs"),
]);
console.log(`${kinds.length} kinds, ${types.size} types`);

// ───────────────────────────── the oracle's fields ─────────────────────────────

// The Roslyn oracle in tests/oracle/csharp/roslyn dumps each node's fields in this order.
{
  const oracle = process.argv[3] ?? join(here, "roslyn");
  let out = `// The fields of each kind of node, in Roslyn's order, generated by tests/oracle/csharp/generate.ts. Do not
// edit.

using Microsoft.CodeAnalysis.CSharp;

static class Fields
{
    public static readonly Dictionary<SyntaxKind, string[]> ByKind = new()
    {
`;
  for (const type of types.values()) {
    if (type.abstract) continue;
    for (const kind of type.kinds) {
      out += `        [SyntaxKind.${kind}] = [${type.fields.map((it) => JSON.stringify(it.name)).join(", ")}],\n`;
    }
  }
  out += `    };
}
`;
  writeFileSync(join(oracle, "Fields.g.cs"), out);
}
