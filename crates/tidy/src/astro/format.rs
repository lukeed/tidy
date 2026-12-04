//! The formatter: the front matter as TypeScript, and the template through the JSX printer with the template's facts.

use super::facts::Facts;
use super::{fence, parse_template};
use crate::embed::{Embed, Hole, Request};
use crate::{Error, Whitespace};

/// Which whitespace Astro's compiler collapses: its `compressHTML`, prettier-plugin-astro's `astroCompressHTML`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Compress {
  /// Astro's default since 7.0.0: a run of whitespace with a line break goes, and a space on one line stays.
  #[default]
  Jsx,
  /// Browser HTML's rules: `compressHTML: true`.
  Html,
  /// Nothing collapses: `compressHTML: false`.
  None,
}

/// How to format an Astro component, prettier-plugin-astro's style by default.
#[derive(Clone, Debug)]
pub struct Options {
  /// Sorts Tailwind CSS classes, as prettier-plugin-tailwindcss does.
  #[cfg(feature = "tailwind")]
  pub tailwind: Option<crate::tailwind::Sort>,
  pub width: usize,
  pub tab_width: usize,
  pub tabs: bool,
  pub eol: crate::doc::Eol,
  /// Prettier's `htmlWhitespaceSensitivity`, which decides with `compress` where whitespace may change.
  pub whitespace: Whitespace,
  pub bracket_same_line: bool,
  pub single_attribute_per_line: bool,
  /// The ignore directive: `<!-- prettier-ignore -->` keeps the next node as it is written.
  pub ignore: String,
  /// Prettier's `embeddedLanguageFormatting`. Off, scripts and style sheets stay as they are written.
  pub format_embedded: bool,
  /// `astroAllowShorthand`: `Some(true)` writes `name={name}` as `{name}`, `Some(false)` writes `{name}` as
  /// `name={name}`, and `None` keeps the form that is written.
  pub shorthand: Option<bool>,
  /// Formats the front matter. Off is the plugin's `astroSkipFrontmatter`.
  pub front_matter: bool,
  /// Indents the content of a top-level `<script>` and `<style>`, as the plugin does. Off, it starts at the margin,
  /// as Vue's `indentBlocks` leaves it.
  pub indent_blocks: bool,
  pub compress: Compress,
  /// The style sheets of `<style>`, which print in the component's width and indent.
  pub css: crate::css::Options,
  /// The Sass of `<style lang="sass">`, which prints in the component's width and indent.
  pub sass: crate::css::Options,
  /// How the front matter, scripts and the template's expressions are formatted, in the width and indent above.
  pub js: crate::js::Options,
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
      whitespace: Whitespace::Auto,
      bracket_same_line: false,
      single_attribute_per_line: false,
      ignore: "prettier-ignore".into(),
      format_embedded: true,
      shorthand: None,
      front_matter: true,
      indent_blocks: true,
      compress: Compress::Jsx,
      css: crate::css::Options::default(),
      sass: crate::css::Options { dialect: crate::css::Dialect::Sass, ..Default::default() },
      js: crate::js::Options::default(),
    }
  }
}

impl Options {
  /// The options of the code: the scripts', with the width and indent of the component.
  pub(crate) fn scripts(&self) -> crate::js::Options {
    crate::js::Options {
      dialect: crate::js::Dialect::Ts,
      width: self.width,
      tab_width: self.tab_width,
      tabs: self.tabs,
      eol: crate::doc::Eol::Lf,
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

/// Formats `text`, handing the code of other languages to `embed` first.
pub fn format(text: &str, options: &Options, embed: &mut dyn Embed) -> Result<String, Error> {
  Formatter::default().format(text, options, embed).map(str::to_owned)
}

/// Formats one component after another, reusing its buffers.
#[derive(Default)]
pub struct Formatter {
  allocator: oxc_allocator::Allocator,
  scratch: crate::js::Scratch,
  output: String,
}

impl Formatter {
  pub fn format(
    &mut self,
    text: &str,
    options: &Options,
    embed: &mut dyn Embed,
  ) -> Result<&str, Error> {
    let given = text;
    self.components(text, options, embed).map_err(|error| crate::located(error, given, true))
  }

  fn components(
    &mut self,
    text: &str,
    options: &Options,
    embed: &mut dyn Embed,
  ) -> Result<&str, Error> {
    let (bom, text) = crate::without_bom(text);
    let text = crate::strings::lf(text.as_bytes());
    let text = std::str::from_utf8(&text)
      .map_err(|_| Error::Syntax { message: "the text isn't UTF-8".into(), at: 0 })?;
    if u32::try_from(text.len()).is_err() {
      return Err(Error::Syntax { message: "the text is longer than 4 GiB".into(), at: 0 });
    }
    self.output.clear();
    // Prettier's core prints nothing for a text of white space only.
    if crate::strings::trim_js_whitespace(text.as_bytes()).is_empty() {
      return Ok(crate::with_bom(bom, &mut self.output));
    }
    let fences = fence::find(text);
    if let Some(fences) = &fences {
      self.output.push_str(&front_matter(text, fences, options, embed)?);
    }
    let body = fences.as_ref().map_or(0, |it| it.body);
    let template = self.template(text, body, options, embed, true)?;
    if let Some(template) = template {
      if fences.is_some() {
        self.output.push_str("\n\n");
      }
      self.output.push_str(&template);
    }
    self.output.push('\n');
    if options.eol != crate::doc::Eol::Lf {
      self.output = self.output.replace('\n', options.eol.text());
    }
    Ok(crate::with_bom(bom, &mut self.output))
  }

  /// The template, formatted. With `sorts_classes`, if the classes of an expression change, the text with them sorted
  /// is parsed again.
  fn template(
    &mut self,
    text: &str,
    body: usize,
    options: &Options,
    embed: &mut dyn Embed,
    sorts_classes: bool,
  ) -> Result<Option<String>, Error> {
    self.allocator.reset();
    let allocator = &self.allocator;
    let mut template = parse_template(allocator, text, body)?;
    #[cfg(feature = "tailwind")]
    if let Some(sort) = (options.tailwind.as_ref()).filter(|sort| {
      sorts_classes
        && (["class:list", "className"].iter().any(|it| text.contains(it))
          || !sort.attributes.is_empty())
    }) && let Some(sorted) =
      super::tailwind::with_sorted_expressions(&template, text, sort, &options.ignore)
    {
      return self.template(&sorted, body, options, embed, false);
    }
    #[cfg(not(feature = "tailwind"))]
    let _ = sorts_classes;
    let scripts = options.scripts();
    let facts = match Facts::build(&mut template, options, &scripts, allocator, embed) {
      Ok(facts) => facts,
      Err(Error::Syntax { message, at }) => {
        return Err(Error::Syntax { message, at: template.map.start(at as u32) as usize });
      }
      Err(error) => return Err(error),
    };
    if !facts.has_template {
      return Ok(None);
    }
    let program = allocator.alloc(template.program);
    let source_type = oxc_span::SourceType::tsx();
    let mut file =
      crate::js::ast::File::new(template.print, b"\0.astro", source_type, program, allocator);
    file.astro = Some(&facts);
    let format_options = crate::js::FormatOptions::from(&scripts);
    let mut out = Vec::with_capacity(text.len() + 64);
    let written = crate::js::ir::run::format(
      &file,
      &format_options,
      &mut self.scratch,
      &mut out,
      crate::js::print::jsx::write_astro_template,
    );
    match written {
      Ok(()) => {}
      Err(crate::js::FormatError::NestedTooDeeply) => return Err(Error::TooDeep),
      Err(error) => return Err(Error::Syntax { message: format!("{error:?}"), at: 0 }),
    }
    let out = String::from_utf8(out)
      .map_err(|_| Error::Syntax { message: "the template printed invalid UTF-8".into(), at: 0 })?;
    Ok(Some(out.trim_end().to_owned()))
  }
}

/// The front matter between its fences, formatted as `babel-ts` unless the options skip it.
fn front_matter(
  text: &str,
  fences: &fence::Fences,
  options: &Options,
  embed: &mut dyn Embed,
) -> Result<String, Error> {
  let code = &text[fences.code.clone()];
  if !options.front_matter {
    let start = text[..fences.code.start].rfind("---").unwrap_or(0);
    return Ok(text[start..fences.code.end + 3].to_owned());
  }
  if crate::strings::trim_js_whitespace(code.as_bytes()).is_empty() {
    return Ok("---\n---".into());
  }
  let request = Request {
    width: options.width,
    lang: "ts",
    host: Some("astro"),
    ..Request::new(code, "typescript", Hole::FrontMatter)
  };
  let formatted = options
    .format_embedded
    .then(|| embed.format(request))
    .flatten()
    .or_else(|| {
      crate::embed::builtin(&request, options.tab_width, options.tabs, &options.scripts())
    })
    .ok_or_else(|| front_matter_error(code, fences.code.start))?;
  Ok(format!("---\n{formatted}\n---"))
}

/// The syntax error of front matter that doesn't format.
fn front_matter_error(code: &str, start: usize) -> Error {
  let allocator = oxc_allocator::Allocator::default();
  let source_type = oxc_span::SourceType::ts();
  let parsed =
    oxc_parser::Parser::new(&allocator, code, source_type).with_options(super::options()).parse();
  match super::rejected(&parsed, |it| it + start as u32) {
    Some(error) => error,
    None => Error::Syntax { message: "the front matter doesn't format".into(), at: start },
  }
}
