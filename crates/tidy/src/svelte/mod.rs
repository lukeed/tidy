//! Svelte components, formatted as prettier-plugin-svelte 4.2.0 formats them: a port of bun's Svelte formatter,
//! `src/format/svelte` at f7607a3d (MIT), which ports plugin 4.1.1 and the parser of Svelte 5.57, updated to the
//! plugin's 4.2.0 and Svelte's 5.60. Scripts, style sheets and the markup's expressions go to the embed hook and to
//! tidy's other formatters.
//!
//! `writer.rs` and `embed.rs` are the parts of bun's `html/writer.rs` and `html/js.rs` that the printer writes through.
//! `js.rs` answers the parser's questions about JavaScript with oxc's parser.

mod ast;
mod code;
mod doc;
mod embed;
mod js;
mod parser;
mod pattern;
mod print;
mod svg;
#[cfg(feature = "tailwind")]
mod tailwind;
mod writer;

use crate::embed::Embed;
use crate::js::FormatOptions;
use crate::js::context::JsFormatContext;
use crate::stack::Stack;
use crate::syntax::{Message, SyntaxError};
use crate::{Error, Whitespace};

/// A part of a component, as `svelteSortOrder` orders them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
  /// `<svelte:options>`
  Options,
  /// The `<script>` elements.
  Scripts,
  /// Everything else.
  Markup,
  /// The `<style>` element.
  Styles,
}

/// The plugin's own options, as the printer reads them.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) struct SvelteOptions {
  /// `svelteSortOrder`. `None` is `"none"`.
  pub(crate) sort_order: Option<[Part; 4]>,
  /// `svelteAllowShorthand`
  pub(crate) allows_shorthand: bool,
}

/// How to format a Svelte component, prettier-plugin-svelte's style by default.
#[derive(Clone, Debug)]
pub struct Options {
  /// Sorts Tailwind CSS classes, as prettier-plugin-tailwindcss does.
  #[cfg(feature = "tailwind")]
  pub tailwind: Option<crate::tailwind::Sort>,
  pub width: usize,
  pub tab_width: usize,
  pub tabs: bool,
  pub eol: crate::doc::Eol,
  /// Prefer single quotes in the scripts and expressions.
  pub single_quote: bool,
  /// Prettier's `htmlWhitespaceSensitivity`.
  pub whitespace: Whitespace,
  pub bracket_same_line: bool,
  pub single_attribute_per_line: bool,
  /// The ignore directive: `<!-- prettier-ignore -->` keeps the next node as it is written.
  pub ignore: String,
  /// Prettier's `embeddedLanguageFormatting`. Off, only a component whose code is all names formats.
  pub format_embedded: bool,
  /// `svelteSortOrder`: the parts in their order, or `None` to keep them where they are written.
  pub sort_order: Option<[Part; 4]>,
  /// `svelteAllowShorthand`: writes `name={name}` as `{name}`. Off, it writes `{name}` as `name={name}`.
  pub allow_shorthand: bool,
  /// `svelteIndentScriptAndStyle`: indents the content of `<script>` and `<style>`.
  pub indent_blocks: bool,
  /// How the scripts and the markup's expressions are formatted, in the width and indent above.
  pub js: crate::js::Options,
  /// The style sheets of `<style>`, in the component's width and indent.
  pub css: crate::css::Options,
  /// The Sass of `<style lang="sass">`, which prints at the margin.
  pub sass: crate::css::Options,
}

impl Default for Options {
  fn default() -> Self {
    Self {
      #[cfg(feature = "tailwind")]
      tailwind: None,
      width: 80,
      tab_width: 2,
      tabs: false,
      eol: crate::doc::Eol::Lf,
      single_quote: false,
      whitespace: Whitespace::Auto,
      bracket_same_line: false,
      single_attribute_per_line: false,
      ignore: "prettier-ignore".into(),
      format_embedded: true,
      sort_order: Some([Part::Options, Part::Scripts, Part::Markup, Part::Styles]),
      allow_shorthand: true,
      indent_blocks: true,
      js: crate::js::Options::default(),
      css: crate::css::Options::default(),
      sass: crate::css::Options { dialect: crate::css::Dialect::Sass, ..Default::default() },
    }
  }
}

impl Options {
  /// The options of the code: the scripts', with the width, indent and quotes of the component.
  fn scripts(&self) -> crate::js::Options {
    crate::js::Options {
      width: self.width,
      tab_width: self.tab_width,
      tabs: self.tabs,
      eol: crate::doc::Eol::Lf,
      single_quote: self.single_quote,
      bracket_same_line: self.bracket_same_line,
      single_attribute_per_line: self.single_attribute_per_line,
      ignore: self.ignore.clone(),
      format_embedded: self.format_embedded,
      whitespace: self.whitespace,
      sort_imports: None,
      ..self.js.clone()
    }
  }
}

/// Formats `text`, handing the code of scripts and style sheets to `embed` first.
pub fn format(text: &str, options: &Options, embed: &mut dyn Embed) -> Result<String, Error> {
  Formatter::default().format(text, options, embed).map(str::to_owned)
}

/// Formats one component after another, reusing its buffers.
#[derive(Default)]
pub struct Formatter {
  scratch: crate::js::Scratch,
  allocator: oxc_allocator::Allocator,
  /// Holds the tree and the docs of one component.
  bump: bumpalo::Bump,
  /// Holds the expressions that the parser of the component leaves to the printer.
  trees: oxc_allocator::Allocator,
  output: String,
}

impl Formatter {
  pub fn format(
    &mut self,
    text: &str,
    options: &Options,
    embed: &mut dyn Embed,
  ) -> Result<&str, Error> {
    self.component(text, options, embed).map_err(|error| crate::located(error, text, true))?;
    Ok(&self.output)
  }

  fn component(
    &mut self,
    text: &str,
    options: &Options,
    embed: &mut dyn Embed,
  ) -> Result<(), Error> {
    let (bom, without_bom) = crate::without_bom(text);
    let normalized = crate::strings::lf(without_bom.as_bytes());
    let normalized = std::str::from_utf8(&normalized)
      .map_err(|_| Error::Syntax { message: "the text isn't UTF-8".into(), at: 0 })?;
    if u32::try_from(normalized.len()).is_err() {
      return Err(Error::Syntax { message: "the text is longer than 4 GiB".into(), at: 0 });
    }
    let before = normalized.len() - trimmed_start(normalized).len();
    let text = trimmed(normalized);
    let in_file = |SyntaxError(message, at): SyntaxError| Error::Syntax {
      message: message.text().to_owned(),
      at: before + at as usize,
    };
    self.bump.reset();
    self.trees.reset();
    let mut js = js::FromParser::new(text, &self.trees);
    let tree = parser::parse(text.as_bytes(), &mut js, &self.bump).map_err(in_file)?;
    let parsed = js.parsed;
    #[cfg(feature = "tailwind")]
    let mut tree = tree;
    #[cfg(feature = "tailwind")]
    let sorted = options.tailwind.as_ref().and_then(|sort| tailwind::sort(&mut tree, text, sort));
    #[cfg(feature = "tailwind")]
    let text = sorted.as_deref().unwrap_or(text);
    let scripts = options.scripts();
    let host = FormatOptions {
      filepath: Some(b".svelte".as_slice().into()),
      ..FormatOptions::from(&scripts)
    };
    let svelte =
      SvelteOptions { sort_order: options.sort_order, allows_shorthand: options.allow_shorthand };
    let is_typescript = tree.uses_typescript;
    let text = text.as_bytes();
    let stack = Stack::new();
    let mut expand = |it: &[u8]| pattern::expand(it, is_typescript, &stack);
    let printer = print::Printer::new(tree, text, (&host, svelte), &mut expand, &stack);
    let mut document = printer.print_root();
    if stack.ran_out() {
      return Err(Error::TooDeep);
    }
    // Without `embed`, the only JavaScript the plugin can print is an identifier, and it throws for a script or a
    // style sheet.
    if !options.format_embedded && !document.replace_identifier_code_with_text() {
      return Err(in_file(SyntaxError(Message::NeedsEmbeddedFormatting, 0)));
    }
    let stack = Stack::new();
    let settings = code::CodeSettings {
      options,
      scripts: &scripts,
      is_typescript,
      stack: &stack,
      parsed: &parsed,
      trees: &self.trees,
    };
    let context = JsFormatContext::without_file(host.clone(), &crate::js::comments::NO_COMMENTS);
    let allocator = &mut self.allocator;
    let root = crate::js::ir::run::write_with(context, text, &mut self.scratch, |f| {
      let mut writer = writer::Writer::new(f, Some(0), true);
      let mut write = doc::Write {
        code: &mut |code, out| {
          code::write_code(code, out, &settings, (&mut *embed, &mut *allocator))
        },
        stack: &stack,
      };
      doc::write(&document, &mut writer, &mut write);
      writer.finish();
    });
    let root = root.map_err(failed)?;
    if stack.ran_out() {
      return Err(Error::TooDeep);
    }
    let mut out = Vec::with_capacity(text.len() + 64);
    crate::js::ir::run::print(root, text, &host, &mut self.scratch, &mut out).map_err(failed)?;
    self.output = String::from_utf8(out).map_err(|_| Error::Syntax {
      message: "the component printed invalid UTF-8".into(),
      at: 0,
    })?;
    if options.eol != crate::doc::Eol::Lf {
      self.output = self.output.replace('\n', options.eol.text());
    }
    crate::with_bom(bom, &mut self.output);
    Ok(())
  }
}

fn failed(error: crate::js::FormatError) -> Error {
  match error {
    crate::js::FormatError::NestedTooDeeply => Error::TooDeep,
    error => Error::Syntax { message: format!("{error:?}"), at: 0 },
  }
}

/// Strips leading HTML whitespace. The plugin strips everything that JavaScript counts as whitespace, including a
/// no-break space, which Svelte treats as text.
fn trimmed_start(text: &str) -> &str {
  text.trim_start_matches(|it: char| it.is_ascii_whitespace())
}

/// Also strips the end. Svelte calls `trimEnd()`, so it drops a trailing no-break space. That space would be text if
/// it ended up before a `<style>`.
fn trimmed(text: &str) -> &str {
  let start = trimmed_start(text);
  let end = crate::strings::trim_js_whitespace_end(start.as_bytes()).len();
  &start[..end]
}
