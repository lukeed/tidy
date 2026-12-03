//! Sorts Tailwind CSS classes as `prettier-plugin-tailwindcss` 0.8.1 does with Tailwind CSS 4.3.5: into the order in
//! which Tailwind emits their rules. The order comes from a port of the parts of Tailwind that decide it, with no
//! JavaScript: its candidate parser, its variants and utilities, and its theme, read from the project's style sheet.

mod ast;
mod candidate;
mod css_parser;
mod design;
mod functions;
mod infer;
mod order;
mod theme;
mod utilities;
mod value;
mod variants;
