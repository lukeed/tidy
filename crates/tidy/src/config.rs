//! Options from files: the nearest `tidy.json`, `tidy.jsonc` or `tidy.toml`, and `.editorconfig`.
//!
//! A config sets shared choices at the top, and each language's own in its section, where the shared ones can be set
//! again for that language only:
//!
//! ```toml
//! width = 100
//! ignore = "tidy-ignore"
//!
//! [xml]
//! whitespace = "ignore"
//! sortAttributes = true
//! ```
//!
//! `.editorconfig` sets `indent_style`, `indent_size`, `tab_width`, `max_line_length` and `end_of_line`, as Prettier
//! reads them. A tidy config overrides it.

use crate::options::{Options, Shared};
use crate::{Whitespace, css, doc, handlebars, json, markdown, toml, xml};
use rustc_hash::FxHashMap;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// The names of a config file, in the order they are looked for.
pub const NAMES: [&str; 3] = ["tidy.json", "tidy.jsonc", "tidy.toml"];

/// The options of a config file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
  pub shared: Shared,
  pub html: Shared,
  pub vue: Vue,
  pub handlebars: Handlebars,
  /// For CSS, SCSS, Less and Sass.
  pub css: Shared,
  pub sass: Sass,
  pub json: Json,
  pub toml: Toml,
  pub xml: Xml,
  pub yaml: Yaml,
  pub markdown: Markdown,
  pub dockerfile: Dockerfile,
  pub ini: Ini,
  pub graphql: Shared,
  #[cfg(feature = "js")]
  pub js: Js,
  #[cfg(feature = "astro")]
  pub astro: Astro,
  #[cfg(feature = "svelte")]
  pub svelte: Svelte,
}

/// prettier-plugin-astro's options.
#[cfg(feature = "astro")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Astro {
  pub shared: Shared,
  /// `shorthand`: the plugin's `astroAllowShorthand`.
  pub shorthand: Option<bool>,
  /// `frontMatter`: false is the plugin's `astroSkipFrontmatter`.
  pub front_matter: Option<bool>,
  /// `compress`: the plugin's `astroCompressHTML`.
  pub compress: Option<crate::astro::Compress>,
  /// `indentBlocks`: whether the content of a top-level `<script>` and `<style>` is indented, as in Vue.
  pub indent_blocks: Option<bool>,
}

/// prettier-plugin-svelte's options.
#[cfg(feature = "svelte")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Svelte {
  pub shared: Shared,
  /// `sortOrder`: the plugin's `svelteSortOrder`, with `Some(None)` for `"none"`.
  pub sort_order: Option<Option<[crate::svelte::Part; 4]>>,
  /// `allowShorthand`: the plugin's `svelteAllowShorthand`.
  pub allow_shorthand: Option<bool>,
  /// `indentBlocks`: the plugin's `svelteIndentScriptAndStyle`.
  pub indent_blocks: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vue {
  pub shared: Shared,
  /// `indentBlocks`: Prettier's `vueIndentScriptAndStyle`.
  pub indent_blocks: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sass {
  pub shared: Shared,
  /// `dialect`: the compilers that Sass must work with.
  pub dialect: Option<css::SassDialect>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Handlebars {
  pub shared: Shared,
  pub dialect: Option<handlebars::Dialect>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Json {
  pub shared: Shared,
  /// `quoteProps`, which only JSON5 follows.
  pub quote_props: Option<json::QuoteProps>,
  /// `objectWrap`
  pub object_wrap: Option<json::ObjectWrap>,
}

/// taplo's options, by their names in camel case. The shared `width` is its `column_width`, and `trailingComma` its
/// `array_trailing_comma`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Toml {
  pub shared: Shared,
  pub align_entries: Option<bool>,
  pub align_comments: Option<bool>,
  pub align_single_comments: Option<bool>,
  pub array_auto_expand: Option<bool>,
  pub array_auto_collapse: Option<bool>,
  pub inline_table_expand: Option<bool>,
  pub compact_arrays: Option<bool>,
  pub compact_inline_tables: Option<bool>,
  pub compact_entries: Option<bool>,
  pub indent_tables: Option<bool>,
  pub indent_entries: Option<bool>,
  pub trailing_newline: Option<bool>,
  pub reorder_keys: Option<bool>,
  pub reorder_arrays: Option<bool>,
  pub reorder_inline_tables: Option<bool>,
  pub allowed_blank_lines: Option<usize>,
}

/// dprint-plugin-dockerfile's options, by their names. The shared `width` is its `lineWidth`, and `indent` its
/// `indentWidth`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dockerfile {
  pub shared: Shared,
  pub indent_stages: Option<bool>,
  pub healthcheck_cmd_new_line: Option<bool>,
}

/// prettier-plugin-ini's options. The shared `indent` is the indent of the values of a key over lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ini {
  pub shared: Shared,
  /// `spaceAroundEquals`: the plugin's `iniSpaceAroundEquals`.
  pub space_around_equals: Option<bool>,
}

/// Prettier's options for JavaScript and TypeScript, in files and embedded in other languages. `trailingComma` is
/// `"all"`, `"es5"` or `"none"` here, or the shared true or false.
#[cfg(feature = "js")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Js {
  pub shared: Shared,
  pub semi: Option<bool>,
  /// `jsxSingleQuote`
  pub jsx_single_quote: Option<bool>,
  /// `quoteProps`
  pub quote_props: Option<json::QuoteProps>,
  /// `trailingComma`, as a string.
  pub trailing_comma: Option<crate::js::TrailingComma>,
  /// `arrowParens`
  pub arrow_parens: Option<crate::js::ArrowParens>,
  /// `objectWrap`
  pub object_wrap: Option<json::ObjectWrap>,
  /// `preserveBreaks`
  pub preserve_breaks: Option<bool>,
  /// `experimentalTernaries`
  pub experimental_ternaries: Option<bool>,
  /// `experimentalOperatorPosition`
  pub experimental_operator_position: Option<crate::js::OperatorPosition>,
  /// Format JSDoc comments as prettier-plugin-jsdoc does.
  pub jsdoc: Option<bool>,
  /// How to sort imports: from `sortImports`, and the options of the sorter it picks. See
  /// [`crate::js::SortSettings`].
  pub sort_imports: Option<Option<Arc<crate::js::SortImports>>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Yaml {
  pub shared: Shared,
  /// `wrap`: Prettier's `proseWrap`, for flow scalars and folded block scalars.
  pub wrap: Option<crate::Wrap>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Markdown {
  pub shared: Shared,
  /// Sets every style option first; the others override it.
  pub preset: Option<markdown::Preset>,
  pub wrap: Option<crate::Wrap>,
  pub bullet: Option<markdown::Bullet>,
  pub emphasis: Option<markdown::Emphasis>,
  pub strong: Option<markdown::Strong>,
  pub numbering: Option<markdown::Numbering>,
  pub rule: Option<markdown::Rule>,
  pub fence: Option<markdown::Fence>,
  pub heading: Option<markdown::Heading>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Xml {
  pub shared: Shared,
  /// `selfClosingSpace`
  pub self_closing_space: Option<bool>,
  /// `sortAttributes`
  pub sort_attributes: Option<bool>,
  /// `attributeQuotes`
  pub quotes: Option<xml::Quotes>,
}

impl Config {
  /// Reads the config file at `path`, TOML if its name ends with `.toml`, and JSON otherwise.
  pub fn read(path: &Path) -> Result<Config, String> {
    Config::read_as(path, path)
  }

  /// Reads the config file at `path`, which its errors call `name`.
  fn read_as(path: &Path, name: &Path) -> Result<Config, String> {
    let text =
      std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", name.display()))?;
    let toml = path.extension().is_some_and(|extension| extension == "toml");
    let value = value(&text, toml).map_err(|error| {
      let separator = if matches!(error, crate::Error::Syntax { .. }) { ":" } else { ": " };
      format!("{}{separator}{}", name.display(), describe(&text, error))
    })?;
    let mut config =
      Config::from_value(&value).map_err(|error| format!("{}: {error}", name.display()))?;
    config.resolve_stylesheets(path.parent().unwrap_or(Path::new("")));
    Ok(config)
  }

  /// The Tailwind CSS settings of each language: the shared ones, with the section's own.
  #[cfg(feature = "tailwind")]
  pub fn tailwind_of(&self, language: crate::Language) -> crate::TailwindConfig {
    use crate::Language;
    let section = match language {
      Language::Html | Language::Mjml => Some(&self.html),
      Language::Vue => Some(&self.vue.shared),
      Language::Handlebars => Some(&self.handlebars.shared),
      Language::Css(crate::css::Dialect::Sass) => Some(&self.sass.shared),
      Language::Css(_) => Some(&self.css),
      #[cfg(feature = "js")]
      Language::Js(_) => Some(&self.js.shared),
      #[cfg(feature = "astro")]
      Language::Astro => Some(&self.astro.shared),
      #[cfg(feature = "svelte")]
      Language::Svelte => Some(&self.svelte.shared),
      _ => None,
    };
    let shared = &self.shared.tailwind;
    match (section, language) {
      (Some(section), Language::Css(crate::css::Dialect::Sass)) => {
        shared.and(&self.css.tailwind).and(&section.tailwind)
      }
      (Some(section), _) => shared.and(&section.tailwind),
      (None, _) => {
        crate::TailwindConfig { enabled: Some(false), ..crate::TailwindConfig::default() }
      }
    }
  }

  fn has_tailwind(&self) -> bool {
    [
      &self.shared,
      &self.html,
      &self.vue.shared,
      &self.handlebars.shared,
      &self.css,
      &self.sass.shared,
      #[cfg(feature = "js")]
      &self.js.shared,
      #[cfg(feature = "astro")]
      &self.astro.shared,
      #[cfg(feature = "svelte")]
      &self.svelte.shared,
    ]
    .iter()
    .any(|section| section.tailwind.is_enabled())
  }

  /// Makes each relative `tailwind.stylesheet` relative to `dir`, the config's folder.
  fn resolve_stylesheets(&mut self, dir: &Path) {
    for shared in [
      &mut self.shared,
      &mut self.html,
      &mut self.vue.shared,
      &mut self.handlebars.shared,
      &mut self.css,
      &mut self.sass.shared,
      #[cfg(feature = "js")]
      &mut self.js.shared,
      #[cfg(feature = "astro")]
      &mut self.astro.shared,
      #[cfg(feature = "svelte")]
      &mut self.svelte.shared,
    ] {
      if let Some(stylesheet) = &mut shared.tailwind.stylesheet
        && stylesheet.is_relative()
      {
        *stylesheet = dir.join(&*stylesheet);
      }
    }
  }

  /// Reads a config from the text of a JSON file, which may have comments and trailing commas.
  pub fn json(text: &str) -> Result<Config, String> {
    Config::from_value(&value(text, false).map_err(|error| describe(text, error))?)
  }

  /// Reads a config from the text of a TOML file.
  pub fn toml(text: &str) -> Result<Config, String> {
    Config::from_value(&value(text, true).map_err(|error| describe(text, error))?)
  }

  /// Reads a config from a JSON value, as the Node binding receives its options.
  pub fn from_value(value: &Value) -> Result<Config, String> {
    let Some(map) = value.as_object() else { return Err("the config must be an object".into()) };
    let mut config = Config::default();
    for (key, value) in map {
      let section =
        |name: &str| value.as_object().ok_or_else(|| format!("`{name}` must be an object"));
      match key.as_str() {
        "html" => config.html = shared_only(section("html")?, "html")?,
        "vue" => config.vue = vue(section("vue")?)?,
        "handlebars" => config.handlebars = handlebars(section("handlebars")?)?,
        "css" => config.css = shared_only(section("css")?, "css")?,
        "sass" => config.sass = sass(section("sass")?)?,
        "json" => config.json = json(section("json")?)?,
        "toml" => config.toml = toml(section("toml")?)?,
        "dockerfile" => config.dockerfile = dockerfile(section("dockerfile")?)?,
        "ini" => config.ini = ini(section("ini")?)?,
        "graphql" => config.graphql = shared_only(section("graphql")?, "graphql")?,
        #[cfg(feature = "js")]
        "js" => config.js = js(section("js")?)?,
        #[cfg(feature = "astro")]
        "astro" => config.astro = astro(section("astro")?)?,
        #[cfg(feature = "svelte")]
        "svelte" => config.svelte = svelte(section("svelte")?)?,
        "yaml" => config.yaml = yaml(section("yaml")?)?,
        "xml" => config.xml = xml(section("xml")?)?,
        "markdown" => config.markdown = markdown(section("markdown")?)?,
        // Editors find the JSON Schema of the file here; tidy has nothing to do with it.
        "$schema" if value.is_string() => {}
        "$schema" => return Err("`$schema` must be a string".into()),
        _ if shared(&mut config.shared, key, value, "")? => {}
        _ => return Err(format!("unknown option `{key}`")),
      }
    }
    Ok(config)
  }

  /// Applies the config to `options`: the shared choices to every language, and then each language's own.
  pub fn apply(&self, options: &mut Options) {
    if let Some(preset) = self.markdown.preset {
      let width = options.markdown.width;
      let format_embedded = options.markdown.format_embedded;
      options.markdown =
        markdown::Options { width, format_embedded, ..markdown::Options::from(preset) };
    }
    options.share(&self.shared);
    self.html.html(&mut options.html);
    self.vue.shared.html(&mut options.vue);
    set(&mut options.vue.vue_indent_script_and_style, self.vue.indent_blocks);
    self.handlebars.shared.handlebars(&mut options.handlebars);
    set(&mut options.handlebars.dialect, self.handlebars.dialect);
    self.css.css(&mut options.css);
    self.css.css(&mut options.sass);
    self.sass.shared.css(&mut options.sass);
    set(&mut options.sass.sass, self.sass.dialect);
    self.json.shared.json(&mut options.json);
    set(&mut options.json.quote_props, self.json.quote_props);
    set(&mut options.json.object_wrap, self.json.object_wrap);
    self.toml.apply(&mut options.toml);
    self.dockerfile.shared.dockerfile(&mut options.dockerfile);
    set(&mut options.dockerfile.indent_stages, self.dockerfile.indent_stages);
    set(&mut options.dockerfile.healthcheck_cmd_new_line, self.dockerfile.healthcheck_cmd_new_line);
    self.ini.shared.ini(&mut options.ini);
    set(&mut options.ini.spaces, self.ini.space_around_equals);
    self.graphql.graphql(&mut options.graphql);
    #[cfg(feature = "js")]
    self.js.apply(&mut options.js);
    #[cfg(feature = "astro")]
    {
      self.astro.shared.astro(&mut options.astro);
      options.astro.shorthand = self.astro.shorthand.or(options.astro.shorthand);
      set(&mut options.astro.front_matter, self.astro.front_matter);
      set(&mut options.astro.compress, self.astro.compress);
      set(&mut options.astro.indent_blocks, self.astro.indent_blocks);
    }
    #[cfg(feature = "svelte")]
    {
      self.svelte.shared.svelte(&mut options.svelte);
      set(&mut options.svelte.sort_order, self.svelte.sort_order);
      set(&mut options.svelte.allow_shorthand, self.svelte.allow_shorthand);
      set(&mut options.svelte.indent_blocks, self.svelte.indent_blocks);
    }
    self.yaml.shared.yaml(&mut options.yaml);
    set(&mut options.yaml.wrap, self.yaml.wrap);
    self.xml.shared.xml(&mut options.xml);
    set(&mut options.xml.self_closing_space, self.xml.self_closing_space);
    set(&mut options.xml.sort_attributes, self.xml.sort_attributes);
    set(&mut options.xml.quotes, self.xml.quotes);
    let markdown = &self.markdown;
    markdown.shared.markdown(&mut options.markdown);
    let style = &mut options.markdown;
    set(&mut style.wrap, markdown.wrap);
    set(&mut style.bullet, markdown.bullet);
    set(&mut style.emphasis, markdown.emphasis);
    set(&mut style.strong, markdown.strong);
    set(&mut style.numbering, markdown.numbering);
    set(&mut style.rule, markdown.rule);
    set(&mut style.fence, markdown.fence);
    set(&mut style.heading, markdown.heading);
  }
}

/// Reads a shared option into `shared`. Returns false if `key` isn't one.
fn shared(shared: &mut Shared, key: &str, value: &Value, section: &str) -> Result<bool, String> {
  let name = match section {
    "" => key.to_owned(),
    section => format!("{section}.{key}"),
  };
  match key {
    "width" => shared.width = Some(number(value, &name)?),
    "indent" => shared.indent = Some(number(value, &name)?),
    "tabs" => shared.tabs = Some(flag(value, &name)?),
    "eol" => {
      shared.eol = Some(match text(value, &name)? {
        "lf" => doc::Eol::Lf,
        "crlf" => doc::Eol::Crlf,
        "cr" => doc::Eol::Cr,
        _ => return Err(format!("`{name}` must be \"lf\", \"crlf\" or \"cr\"")),
      })
    }
    "whitespace" => {
      shared.whitespace = Some(match text(value, &name)? {
        "strict" => Whitespace::Strict,
        "auto" => Whitespace::Auto,
        "ignore" => Whitespace::Ignore,
        _ => return Err(format!("`{name}` must be \"strict\", \"auto\" or \"ignore\"")),
      })
    }
    "quote" => {
      shared.single_quote = Some(match text(value, &name)? {
        "double" => false,
        "single" => true,
        _ => return Err(format!("`{name}` must be \"double\" or \"single\"")),
      })
    }
    "trailingComma" => shared.trailing_comma = Some(flag(value, &name)?),
    "bracketSpacing" => shared.bracket_spacing = Some(flag(value, &name)?),
    "bracketSameLine" => shared.bracket_same_line = Some(flag(value, &name)?),
    "singleAttributePerLine" => shared.single_attribute_per_line = Some(flag(value, &name)?),
    "embedded" => shared.format_embedded = Some(flag(value, &name)?),
    "tailwind" => shared.tailwind = tailwind(value, &name)?,
    "ignore" => match text(value, &name)? {
      "" => return Err(format!("`{name}` must not be empty")),
      ignore => shared.ignore = Some(ignore.to_owned()),
    },
    _ => return Ok(false),
  }
  Ok(true)
}

/// `tailwind`: `true`, `false`, or its settings.
fn tailwind(value: &Value, name: &str) -> Result<crate::TailwindConfig, String> {
  let mut options = crate::TailwindConfig::default();
  if let Some(enabled) = value.as_bool() {
    options.enabled = Some(enabled);
    return Ok(options);
  }
  let Some(map) = value.as_object() else {
    return Err(format!("`{name}` must be true, false or an object"));
  };
  options.enabled = Some(true);
  let list = |value: &Value, name: &str| {
    let items = value.as_array().ok_or_else(|| format!("`{name}` must be a list of strings"))?;
    (items.iter())
      .map(|it| {
        it.as_str().map(str::to_owned).ok_or_else(|| format!("`{name}` must be a list of strings"))
      })
      .collect::<Result<Vec<_>, _>>()
  };
  for (key, value) in map {
    let field = format!("{name}.{key}");
    match key.as_str() {
      "stylesheet" => options.stylesheet = Some(PathBuf::from(text(value, &field)?)),
      "attributes" => options.attributes = Some(list(value, &field)?),
      "functions" => options.functions = Some(list(value, &field)?),
      "preserve" => match value {
        Value::Bool(it) => {
          options.preserve_whitespace = Some(*it);
          options.preserve_duplicates = Some(*it);
        }
        Value::Object(preserve) => {
          for (key, value) in preserve {
            let field = format!("{field}.{key}");
            match key.as_str() {
              "whitespace" => options.preserve_whitespace = Some(flag(value, &field)?),
              "duplicates" => options.preserve_duplicates = Some(flag(value, &field)?),
              _ => return Err(format!("unknown option `{field}`")),
            }
          }
        }
        _ => return Err(format!("`{field}` must be true, false or an object")),
      },
      _ => return Err(format!("unknown option `{field}`")),
    }
  }
  Ok(options)
}

fn shared_only(map: &Map<String, Value>, section: &str) -> Result<Shared, String> {
  let mut options = Shared::default();
  for (key, value) in map {
    if !shared(&mut options, key, value, section)? {
      return Err(format!("unknown option `{section}.{key}`"));
    }
  }
  Ok(options)
}

fn vue(map: &Map<String, Value>) -> Result<Vue, String> {
  let mut vue = Vue::default();
  for (key, value) in map {
    match key.as_str() {
      "indentBlocks" => vue.indent_blocks = Some(flag(value, "vue.indentBlocks")?),
      _ if shared(&mut vue.shared, key, value, "vue")? => {}
      _ => return Err(format!("unknown option `vue.{key}`")),
    }
  }
  Ok(vue)
}

fn sass(map: &Map<String, Value>) -> Result<Sass, String> {
  let mut options = Sass::default();
  for (key, value) in map {
    match key.as_str() {
      "dialect" => {
        options.dialect = Some(match text(value, "sass.dialect")? {
          "modern" => css::SassDialect::Modern,
          "legacy" => css::SassDialect::Legacy,
          _ => return Err("`sass.dialect` must be \"modern\" or \"legacy\"".into()),
        })
      }
      _ if shared(&mut options.shared, key, value, "sass")? => {}
      _ => return Err(format!("unknown option `sass.{key}`")),
    }
  }
  Ok(options)
}

fn handlebars(map: &Map<String, Value>) -> Result<Handlebars, String> {
  let mut options = Handlebars::default();
  for (key, value) in map {
    match key.as_str() {
      "dialect" => {
        options.dialect = Some(match text(value, "handlebars.dialect")? {
          "auto" => handlebars::Dialect::Auto,
          "handlebars" => handlebars::Dialect::Handlebars,
          "tempura" => handlebars::Dialect::Tempura,
          _ => {
            return Err(
              "`handlebars.dialect` must be \"auto\", \"handlebars\" or \"tempura\"".into(),
            );
          }
        })
      }
      _ if shared(&mut options.shared, key, value, "handlebars")? => {}
      _ => return Err(format!("unknown option `handlebars.{key}`")),
    }
  }
  Ok(options)
}

fn json(map: &Map<String, Value>) -> Result<Json, String> {
  let mut options = Json::default();
  for (key, value) in map {
    match key.as_str() {
      "quoteProps" => options.quote_props = Some(quote_props(value, "json.quoteProps")?),
      "objectWrap" => options.object_wrap = Some(object_wrap(value, "json.objectWrap")?),
      _ if shared(&mut options.shared, key, value, "json")? => {}
      _ => return Err(format!("unknown option `json.{key}`")),
    }
  }
  Ok(options)
}

fn quote_props(value: &Value, name: &str) -> Result<json::QuoteProps, String> {
  Ok(match text(value, name)? {
    "as-needed" => json::QuoteProps::AsNeeded,
    "consistent" => json::QuoteProps::Consistent,
    "preserve" => json::QuoteProps::Preserve,
    _ => return Err(format!("`{name}` must be \"as-needed\", \"consistent\" or \"preserve\"")),
  })
}

fn object_wrap(value: &Value, name: &str) -> Result<json::ObjectWrap, String> {
  Ok(match text(value, name)? {
    "preserve" => json::ObjectWrap::Preserve,
    "collapse" => json::ObjectWrap::Collapse,
    _ => return Err(format!("`{name}` must be \"preserve\" or \"collapse\"")),
  })
}

#[cfg(feature = "astro")]
fn astro(map: &Map<String, Value>) -> Result<Astro, String> {
  use crate::astro::Compress;
  let mut astro = Astro::default();
  for (key, value) in map {
    let name = format!("astro.{key}");
    match key.as_str() {
      "shorthand" if value.is_null() => astro.shorthand = None,
      "shorthand" => astro.shorthand = Some(flag(value, &name)?),
      "frontMatter" => astro.front_matter = Some(flag(value, &name)?),
      "indentBlocks" => astro.indent_blocks = Some(flag(value, &name)?),
      "compress" => {
        astro.compress = Some(match text(value, &name)? {
          "jsx" => Compress::Jsx,
          "html" => Compress::Html,
          "none" => Compress::None,
          _ => return Err(format!("`{name}` must be \"jsx\", \"html\" or \"none\"")),
        })
      }
      _ if shared(&mut astro.shared, key, value, "astro")? => {}
      _ => return Err(format!("unknown option `{name}`")),
    }
  }
  Ok(astro)
}

#[cfg(feature = "svelte")]
fn svelte(map: &Map<String, Value>) -> Result<Svelte, String> {
  let mut svelte = Svelte::default();
  for (key, value) in map {
    let name = format!("svelte.{key}");
    match key.as_str() {
      "sortOrder" => svelte.sort_order = Some(sort_order(text(value, &name)?, &name)?),
      "allowShorthand" => svelte.allow_shorthand = Some(flag(value, &name)?),
      "indentBlocks" => svelte.indent_blocks = Some(flag(value, &name)?),
      _ if shared(&mut svelte.shared, key, value, "svelte")? => {}
      _ => return Err(format!("unknown option `{name}`")),
    }
  }
  Ok(svelte)
}

/// `"none"`, or the four parts of a component in their order: `"options-scripts-markup-styles"` and the like.
#[cfg(feature = "svelte")]
fn sort_order(value: &str, name: &str) -> Result<Option<[crate::svelte::Part; 4]>, String> {
  use crate::svelte::Part;
  if value == "none" {
    return Ok(None);
  }
  let error = || {
    format!(
      "`{name}` must be \"none\" or options, scripts, markup and styles in some order, joined by \"-\""
    )
  };
  let mut order = Vec::with_capacity(4);
  for word in value.split('-') {
    let part = match word {
      "options" => Part::Options,
      "scripts" => Part::Scripts,
      "markup" => Part::Markup,
      "styles" => Part::Styles,
      _ => return Err(error()),
    };
    if order.contains(&part) {
      return Err(error());
    }
    order.push(part);
  }
  <[Part; 4]>::try_from(order).map(Some).map_err(|_| error())
}

#[cfg(feature = "js")]
fn js(map: &Map<String, Value>) -> Result<Js, String> {
  use crate::js::{ArrowParens, OperatorPosition, SortSettings, TrailingComma};
  let mut options = Js::default();
  let (mut sort, mut sorts) = (SortSettings::default(), false);
  for (key, value) in map {
    let name = format!("js.{key}");
    match key.as_str() {
      _ if !key.starts_with("tsconfig.") && sort.set(key, value.clone()) => sorts = true,
      "semi" => options.semi = Some(flag(value, &name)?),
      "jsxSingleQuote" => options.jsx_single_quote = Some(flag(value, &name)?),
      "quoteProps" => options.quote_props = Some(quote_props(value, &name)?),
      "trailingComma" if value.is_string() => {
        options.trailing_comma = Some(match text(value, &name)? {
          "all" => TrailingComma::All,
          "es5" => TrailingComma::Es5,
          "none" => TrailingComma::None,
          _ => return Err(format!("`{name}` must be \"all\", \"es5\", \"none\", true or false")),
        })
      }
      "arrowParens" => {
        options.arrow_parens = Some(match text(value, &name)? {
          "always" => ArrowParens::Always,
          "avoid" => ArrowParens::Avoid,
          _ => return Err(format!("`{name}` must be \"always\" or \"avoid\"")),
        })
      }
      "objectWrap" => options.object_wrap = Some(object_wrap(value, &name)?),
      "experimentalTernaries" => options.experimental_ternaries = Some(flag(value, &name)?),
      "jsdoc" => options.jsdoc = Some(flag(value, &name)?),
      "preserveBreaks" => options.preserve_breaks = Some(flag(value, &name)?),
      "experimentalOperatorPosition" => {
        options.experimental_operator_position = Some(match text(value, &name)? {
          "start" => OperatorPosition::Start,
          "end" => OperatorPosition::End,
          _ => return Err(format!("`{name}` must be \"start\" or \"end\"")),
        })
      }
      _ if shared(&mut options.shared, key, value, "js")? => {}
      _ => return Err(format!("unknown option `{name}`")),
    }
  }
  if sorts {
    options.sort_imports = Some(sort.compile().map_err(|error| format!("`js`: {error}"))?);
  }
  Ok(options)
}

#[cfg(feature = "js")]
impl Js {
  fn apply(&self, options: &mut crate::js::Options) {
    self.shared.js(options);
    set(&mut options.semi, self.semi);
    set(&mut options.jsx_single_quote, self.jsx_single_quote);
    set(&mut options.quote_props, self.quote_props);
    set(&mut options.trailing_comma, self.trailing_comma);
    set(&mut options.arrow_parens, self.arrow_parens);
    set(&mut options.object_wrap, self.object_wrap);
    set(&mut options.experimental_ternaries, self.experimental_ternaries);
    set(&mut options.experimental_operator_position, self.experimental_operator_position);
    set(&mut options.jsdoc, self.jsdoc);
    set(&mut options.preserve_breaks, self.preserve_breaks);
    set(&mut options.sort_imports, self.sort_imports.clone());
  }
}

impl Toml {
  fn apply(&self, options: &mut toml::Options) {
    self.shared.toml(options);
    set(&mut options.align_entries, self.align_entries);
    set(&mut options.align_comments, self.align_comments);
    set(&mut options.align_single_comments, self.align_single_comments);
    set(&mut options.array_auto_expand, self.array_auto_expand);
    set(&mut options.array_auto_collapse, self.array_auto_collapse);
    set(&mut options.inline_table_expand, self.inline_table_expand);
    set(&mut options.compact_arrays, self.compact_arrays);
    set(&mut options.compact_inline_tables, self.compact_inline_tables);
    set(&mut options.compact_entries, self.compact_entries);
    set(&mut options.indent_tables, self.indent_tables);
    set(&mut options.indent_entries, self.indent_entries);
    set(&mut options.trailing_newline, self.trailing_newline);
    set(&mut options.reorder_keys, self.reorder_keys);
    set(&mut options.reorder_arrays, self.reorder_arrays);
    set(&mut options.reorder_inline_tables, self.reorder_inline_tables);
    set(&mut options.allowed_blank_lines, self.allowed_blank_lines);
  }
}

fn dockerfile(map: &Map<String, Value>) -> Result<Dockerfile, String> {
  let mut options = Dockerfile::default();
  for (key, value) in map {
    let name = format!("dockerfile.{key}");
    let field = match key.as_str() {
      "indentStages" => &mut options.indent_stages,
      "healthcheckCmdNewLine" => &mut options.healthcheck_cmd_new_line,
      _ if shared(&mut options.shared, key, value, "dockerfile")? => continue,
      _ => return Err(format!("unknown option `{name}`")),
    };
    *field = Some(flag(value, &name)?);
  }
  Ok(options)
}

fn ini(map: &Map<String, Value>) -> Result<Ini, String> {
  let mut options = Ini::default();
  for (key, value) in map {
    let name = format!("ini.{key}");
    match key.as_str() {
      "spaceAroundEquals" => options.space_around_equals = Some(flag(value, &name)?),
      _ if shared(&mut options.shared, key, value, "ini")? => {}
      _ => return Err(format!("unknown option `{name}`")),
    }
  }
  Ok(options)
}

fn toml(map: &Map<String, Value>) -> Result<Toml, String> {
  let mut options = Toml::default();
  for (key, value) in map {
    let name = format!("toml.{key}");
    let field = match key.as_str() {
      "alignEntries" => &mut options.align_entries,
      "alignComments" => &mut options.align_comments,
      "alignSingleComments" => &mut options.align_single_comments,
      "arrayAutoExpand" => &mut options.array_auto_expand,
      "arrayAutoCollapse" => &mut options.array_auto_collapse,
      "inlineTableExpand" => &mut options.inline_table_expand,
      "compactArrays" => &mut options.compact_arrays,
      "compactInlineTables" => &mut options.compact_inline_tables,
      "compactEntries" => &mut options.compact_entries,
      "indentTables" => &mut options.indent_tables,
      "indentEntries" => &mut options.indent_entries,
      "trailingNewline" => &mut options.trailing_newline,
      "reorderKeys" => &mut options.reorder_keys,
      "reorderArrays" => &mut options.reorder_arrays,
      "reorderInlineTables" => &mut options.reorder_inline_tables,
      "allowedBlankLines" => {
        options.allowed_blank_lines = Some(number(value, &name)?);
        continue;
      }
      _ if shared(&mut options.shared, key, value, "toml")? => continue,
      _ => return Err(format!("unknown option `{name}`")),
    };
    *field = Some(flag(value, &name)?);
  }
  Ok(options)
}

fn yaml(map: &Map<String, Value>) -> Result<Yaml, String> {
  let mut options = Yaml::default();
  for (key, value) in map {
    match key.as_str() {
      "wrap" => {
        let wrap = text(value, "yaml.wrap")?
          .parse()
          .map_err(|error: String| format!("`yaml.wrap`: {error}"))?;
        options.wrap = Some(wrap);
      }
      _ if shared(&mut options.shared, key, value, "yaml")? => {}
      _ => return Err(format!("unknown option `yaml.{key}`")),
    }
  }
  Ok(options)
}

fn markdown(map: &Map<String, Value>) -> Result<Markdown, String> {
  fn choice<T: std::str::FromStr<Err = String>>(
    value: &Value,
    key: &str,
  ) -> Result<Option<T>, String> {
    let name = format!("markdown.{key}");
    text(value, &name)?.parse().map(Some).map_err(|error: String| format!("`{name}`: {error}"))
  }
  let mut options = Markdown::default();
  for (key, value) in map {
    match key.as_str() {
      "preset" => options.preset = choice(value, key)?,
      "wrap" => options.wrap = choice(value, key)?,
      "bullet" => options.bullet = choice(value, key)?,
      "emphasis" => options.emphasis = choice(value, key)?,
      "strong" => options.strong = choice(value, key)?,
      "numbering" => options.numbering = choice(value, key)?,
      "rule" => options.rule = choice(value, key)?,
      "fence" => options.fence = choice(value, key)?,
      "heading" => options.heading = choice(value, key)?,
      _ if shared(&mut options.shared, key, value, "markdown")? => {}
      _ => return Err(format!("unknown option `markdown.{key}`")),
    }
  }
  Ok(options)
}

fn xml(map: &Map<String, Value>) -> Result<Xml, String> {
  let mut options = Xml::default();
  for (key, value) in map {
    match key.as_str() {
      "selfClosingSpace" => options.self_closing_space = Some(flag(value, "xml.selfClosingSpace")?),
      "sortAttributes" => options.sort_attributes = Some(flag(value, "xml.sortAttributes")?),
      "attributeQuotes" => {
        options.quotes = Some(match text(value, "xml.attributeQuotes")? {
          "preserve" => xml::Quotes::Preserve,
          "single" => xml::Quotes::Single,
          "double" => xml::Quotes::Double,
          _ => {
            return Err(
              "`xml.attributeQuotes` must be \"preserve\", \"single\" or \"double\"".into(),
            );
          }
        })
      }
      _ if shared(&mut options.shared, key, value, "xml")? => {}
      _ => return Err(format!("unknown option `xml.{key}`")),
    }
  }
  Ok(options)
}

fn set<T>(field: &mut T, value: Option<T>) {
  if let Some(value) = value {
    *field = value;
  }
}

fn value(text: &str, toml: bool) -> Result<Value, crate::Error> {
  match toml {
    true => toml::value(text),
    false => json::value(text),
  }
}

/// An error of a config file's text, with `line:column: ` before a syntax error.
fn describe(text: &str, error: crate::Error) -> String {
  match error {
    crate::Error::Syntax { message, at } => {
      let before = crate::without_bom(&text[..at.min(text.len())]).1;
      let line = before.matches('\n').count() + 1;
      let column = before.rsplit('\n').next().unwrap_or_default().chars().count() + 1;
      format!("{line}:{column}: {message}")
    }
    crate::Error::TooDeep => error.to_string(),
  }
}

fn number(value: &Value, name: &str) -> Result<usize, String> {
  value
    .as_u64()
    .map(|number| number as usize)
    .ok_or_else(|| format!("`{name}` must be a whole number"))
}

fn flag(value: &Value, name: &str) -> Result<bool, String> {
  value.as_bool().ok_or_else(|| format!("`{name}` must be true or false"))
}

fn text<'v>(value: &'v Value, name: &str) -> Result<&'v str, String> {
  value.as_str().ok_or_else(|| format!("`{name}` must be a string"))
}

// ───────────────────────────── files ─────────────────────────────

/// Finds the options of each file from the config files around it. It looks at each folder once, so one resolver
/// can serve a whole walk, from several threads.
pub struct Resolver {
  /// The config of every file, instead of the nearest one.
  fixed: Option<Arc<Config>>,
  /// Choices made on top of every config, like the command line's flags. Only `tailwind` needs the resolver.
  flags: Option<Arc<Config>>,
  /// False to read no config and no `.editorconfig`.
  reads_files: bool,
  /// The folder that relative paths are in.
  cwd: PathBuf,
  folders: Mutex<FxHashMap<OsString, Load<Folder>>>,
  /// The config files that a walk found in each folder, so that the resolver doesn't look for them again.
  listings: Mutex<FxHashMap<OsString, Listing>>,
  /// The Tailwind CSS design systems, by their style sheet: the one a config names, or the `theme.css` of the
  /// `tailwindcss` package, or nothing for the bundled one.
  #[cfg(feature = "tailwind")]
  tailwinds: Mutex<FxHashMap<PathBuf, Load<crate::tailwind::Tailwind>>>,
  /// The `theme.css` of the `tailwindcss` package that each folder uses, or nothing for the bundled one.
  #[cfg(feature = "tailwind")]
  themes: Mutex<FxHashMap<PathBuf, PathBuf>>,
  /// How each settings sorts, with the style sheet of its design system.
  #[cfg(feature = "tailwind")]
  sorts: Mutex<FxHashMap<(crate::TailwindConfig, PathBuf), crate::tailwind::Sort>>,
  /// What the run should say once: the scripts of Tailwind CSS style sheets that tidy doesn't run.
  notes: Mutex<Vec<String>>,
}

type Load<T> = Arc<OnceLock<Result<Arc<T>, String>>>;

/// What a resolver knows about a folder.
#[derive(Default)]
struct Folder {
  /// The `.editorconfig` files that apply to the files in it, and the folder of each, nearest last.
  editors: Vec<(PathBuf, Arc<Editor>)>,
  /// Its nearest config.
  config: Option<Arc<Config>>,
}

/// The config files in a folder.
#[derive(Clone, Copy, Default)]
struct Listing {
  editorconfig: bool,
  /// A bit for each of [`NAMES`].
  configs: u8,
}

/// An `.editorconfig` file.
struct Editor {
  is_root: bool,
  sections: Vec<ec4rs::Section>,
}

impl Default for Resolver {
  fn default() -> Self {
    Resolver {
      fixed: None,
      flags: None,
      reads_files: true,
      cwd: std::env::current_dir().unwrap_or_default(),
      folders: Mutex::default(),
      listings: Mutex::default(),
      #[cfg(feature = "tailwind")]
      tailwinds: Mutex::default(),
      #[cfg(feature = "tailwind")]
      themes: Mutex::default(),
      #[cfg(feature = "tailwind")]
      sorts: Mutex::default(),
      notes: Mutex::default(),
    }
  }
}

impl Resolver {
  /// A resolver that gives every file the options of `config`, and of its `.editorconfig` files.
  pub fn fixed(config: Config) -> Resolver {
    Resolver { fixed: Some(Arc::new(config)), ..Resolver::default() }
  }

  /// A resolver that reads no config and no `.editorconfig`.
  pub fn without_files() -> Resolver {
    Resolver { reads_files: false, ..Resolver::default() }
  }

  /// Applies `flags` on top of each file's config, where only the resolver can: `tailwind` builds a design system from
  /// files.
  pub fn with_flags(self, flags: Config) -> Resolver {
    Resolver { flags: Some(Arc::new(flags)), ..self }
  }

  /// Notes the names of the files in `dir`, as a walk lists them, so that the resolver doesn't look for config files
  /// there again.
  pub fn listing<'n>(&self, dir: &Path, names: impl IntoIterator<Item = &'n OsStr>) {
    let mut listing = Listing::default();
    for name in names {
      if name == ".editorconfig" {
        listing.editorconfig = true;
      } else if let Some(index) = NAMES.iter().position(|it| name == *it) {
        listing.configs |= 1 << index;
      }
    }
    let key = self.absolute(dir).into_os_string();
    self.listings.lock().unwrap_or_else(PoisonError::into_inner).insert(key, listing);
  }

  /// The options of the file at `path`: Prettier's, then `.editorconfig`, then the nearest tidy config.
  pub fn options(&self, path: &Path) -> Result<Options, String> {
    self.resolve(path).map(|(options, _)| options)
  }

  /// Also tells the CLI whether these options apply to every file in the folder.
  #[doc(hidden)]
  pub fn resolve(&self, path: &Path) -> Result<(Options, bool), String> {
    let path = self.absolute(path);
    let folder = match path.parent() {
      Some(dir) if self.reads_files => self.folder(dir)?,
      _ => Arc::default(),
    };
    let mut options = Options::default();
    if !folder.editors.is_empty() {
      options.share(&editor_settings(&properties(&folder.editors, &path)));
    }
    let config = self.fixed.as_deref().or(folder.config.as_deref());
    if let Some(config) = config {
      config.apply(&mut options);
    }
    let tailwind = cfg!(feature = "tailwind") && self.has_tailwind(config);
    #[cfg(feature = "tailwind")]
    if tailwind && has_classes(&path) {
      self.sort_classes(&mut options, config, path.parent().unwrap_or(Path::new("")))?;
    }
    Ok((options, !tailwind && folder.editors.is_empty()))
  }

  fn has_tailwind(&self, config: Option<&Config>) -> bool {
    config.is_some_and(Config::has_tailwind)
      || self.flags.as_deref().is_some_and(Config::has_tailwind)
  }

  /// Sets the Tailwind CSS sorting of each language that the config turns it on for.
  #[cfg(feature = "tailwind")]
  fn sort_classes(
    &self,
    options: &mut Options,
    config: Option<&Config>,
    dir: &Path,
  ) -> Result<(), String> {
    use crate::Language;
    use crate::css::Dialect;
    let targets = [
      (Language::Html, &mut options.html.tailwind),
      (Language::Vue, &mut options.vue.tailwind),
      (Language::Handlebars, &mut options.handlebars.tailwind),
      (Language::Css(Dialect::Css), &mut options.css.tailwind),
      (Language::Css(Dialect::Sass), &mut options.sass.tailwind),
      #[cfg(feature = "js")]
      (Language::Js(crate::js::Dialect::Js), &mut options.js.tailwind),
      #[cfg(feature = "astro")]
      (Language::Astro, &mut options.astro.tailwind),
      #[cfg(feature = "svelte")]
      (Language::Svelte, &mut options.svelte.tailwind),
    ];
    let mut theme = None;
    let mut wanted = Vec::with_capacity(targets.len());
    for (language, target) in targets {
      let of =
        |config: Option<&Config>| config.map(|it| it.tailwind_of(language)).unwrap_or_default();
      let settings = of(config).and(&of(self.flags.as_deref()));
      if !settings.is_enabled() {
        continue;
      }
      let stylesheet = match settings.stylesheet.as_deref() {
        Some(path) => self.absolute(path),
        None => theme.get_or_insert_with(|| self.theme(dir)).clone(),
      };
      wanted.push((target, (settings, stylesheet)));
    }
    if wanted.is_empty() {
      return Ok(());
    }
    let mut missing = Vec::new();
    let sorts = self.sorts.lock().unwrap_or_else(PoisonError::into_inner);
    for (target, key) in wanted {
      match sorts.get(&key) {
        Some(found) => *target = Some(found.clone()),
        None => missing.push((target, key)),
      }
    }
    drop(sorts);
    for (target, key) in missing {
      *target = Some(self.sort(key)?);
    }
    Ok(())
  }

  /// Sets the Tailwind CSS sorting of `config`, for text from the folder that relative paths are in.
  #[cfg(feature = "tailwind")]
  pub(crate) fn sort_for(&self, options: &mut Options, config: &Config) -> Result<(), String> {
    if self.has_tailwind(Some(config)) {
      self.sort_classes(options, Some(config), &self.cwd)?;
    }
    Ok(())
  }

  /// How the settings of `key` sort, with the design system of its style sheet.
  #[cfg(feature = "tailwind")]
  fn sort(&self, key: (crate::TailwindConfig, PathBuf)) -> Result<crate::tailwind::Sort, String> {
    let (settings, stylesheet) = &key;
    let names =
      |list: &Option<Vec<String>>| crate::tailwind::Names::new(list.as_deref().unwrap_or_default());
    let sort = crate::tailwind::Sort {
      tailwind: self.tailwind(stylesheet)?,
      attributes: names(&settings.attributes),
      functions: names(&settings.functions),
      preserve_whitespace: settings.preserve_whitespace.unwrap_or(false),
      preserve_duplicates: settings.preserve_duplicates.unwrap_or(false),
    };
    let mut sorts = self.sorts.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(sorts.entry(key).or_insert(sort).clone())
  }

  /// The design system of the style sheet at `key`, or the bundled one for nothing. Each is built once.
  #[cfg(feature = "tailwind")]
  fn tailwind(&self, key: &Path) -> Result<Arc<crate::tailwind::Tailwind>, String> {
    let cell = (self.tailwinds.lock().unwrap_or_else(PoisonError::into_inner))
      .entry(key.to_owned())
      .or_default()
      .clone();
    cell.get_or_init(|| self.build_tailwind(key)).clone()
  }

  #[cfg(feature = "tailwind")]
  fn build_tailwind(&self, key: &Path) -> Result<Arc<crate::tailwind::Tailwind>, String> {
    use crate::tailwind::Tailwind;
    if key.as_os_str().is_empty() {
      return Ok(Arc::new(Tailwind::default()));
    }
    let shown = self.shown(key);
    let css =
      std::fs::read_to_string(key).map_err(|error| format!("{}: {error}", shown.display()))?;
    let base = key.parent().unwrap_or(Path::new("")).to_string_lossy();
    let tailwind = Tailwind::from_css(&css, &base, &mut crate::tailwind::load)
      .map_err(|error| format!("{}: {error}", shown.display()))?;
    let mut notes = self.notes.lock().unwrap_or_else(PoisonError::into_inner);
    for script in tailwind.scripts() {
      notes.push(format!(
        "{}: `{script}`: tidy runs no JavaScript, so the classes it adds sort first",
        shown.display()
      ));
    }
    Ok(Arc::new(tailwind))
  }

  /// The `theme.css` of the `tailwindcss` package in the `node_modules` nearest `dir`, or nothing.
  #[cfg(feature = "tailwind")]
  fn theme(&self, dir: &Path) -> PathBuf {
    if let Some(found) = self.themes.lock().unwrap_or_else(PoisonError::into_inner).get(dir) {
      return found.clone();
    }
    let own = dir.join("node_modules/tailwindcss/theme.css");
    let theme = match own.is_file() {
      true => own,
      false => dir.parent().map(|parent| self.theme(parent)).unwrap_or_default(),
    };
    self
      .themes
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .insert(dir.to_owned(), theme.clone());
    theme
  }

  /// What the run should say once, such as the `@plugin`s that tidy doesn't run. Each note is returned once.
  pub fn notes(&self) -> Vec<String> {
    std::mem::take(&mut *self.notes.lock().unwrap_or_else(PoisonError::into_inner))
  }

  /// The options of text with no path, such as stdin: Prettier's, then the fixed config, if there is one.
  pub fn without_path(&self) -> Options {
    let mut options = Options::default();
    if let Some(config) = &self.fixed {
      config.apply(&mut options);
    }
    #[cfg(feature = "tailwind")]
    if self.has_tailwind(self.fixed.as_deref())
      && let Err(error) = self.sort_classes(&mut options, self.fixed.as_deref(), &self.cwd)
    {
      self.notes.lock().unwrap_or_else(PoisonError::into_inner).push(error);
    }
    options
  }

  /// `path` from the folder that relative paths are in, as errors name it.
  fn shown(&self, path: &Path) -> PathBuf {
    path.strip_prefix(&self.cwd).map_or_else(|_| path.to_owned(), Path::to_owned)
  }

  /// `path` from the root, without `.` and `..`, as Node's `path.resolve` gives it.
  fn absolute(&self, path: &Path) -> PathBuf {
    let mut absolute = PathBuf::new();
    for component in self.cwd.join(path).components() {
      match component {
        Component::ParentDir => {
          absolute.pop();
        }
        Component::CurDir => {}
        component => absolute.push(component),
      }
    }
    absolute
  }

  fn folder(&self, dir: &Path) -> Result<Arc<Folder>, String> {
    // Publish the pending read before any worker can start rewriting the config.
    let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
    let slot = match folders.get(dir.as_os_str()) {
      Some(slot) if !matches!(slot.get(), Some(Err(_))) => slot.clone(),
      _ => {
        let slot = Load::default();
        folders.insert(dir.as_os_str().to_owned(), slot.clone());
        slot
      }
    };
    drop(folders);
    slot.get_or_init(|| self.read_folder(dir)).clone()
  }

  fn read_folder(&self, dir: &Path) -> Result<Arc<Folder>, String> {
    let parent = match dir.parent() {
      Some(parent) => self.folder(parent)?,
      None => Arc::default(),
    };
    let listing =
      self.listings.lock().unwrap_or_else(PoisonError::into_inner).get(dir.as_os_str()).copied();
    let listing = listing.unwrap_or_else(|| look(dir));
    let mut folder = Folder { editors: Vec::new(), config: parent.config.clone() };
    let editor = match listing.editorconfig {
      true => editor(&dir.join(".editorconfig"), &self.shown(&dir.join(".editorconfig")))?,
      false => None,
    };
    match editor {
      Some(editor) if editor.is_root => folder.editors.push((dir.to_owned(), editor)),
      Some(editor) => {
        folder.editors = parent.editors.clone();
        folder.editors.push((dir.to_owned(), editor));
      }
      None => folder.editors = parent.editors.clone(),
    }
    let mut names = NAMES.iter().enumerate().filter(|(index, _)| listing.configs & 1 << index != 0);
    if let Some((_, name)) = names.next() {
      if let Some((_, other)) = names.next() {
        return Err(format!(
          "{}: more than one config in this folder, with {other}",
          self.shown(&dir.join(name)).display()
        ));
      }
      let path = dir.join(name);
      folder.config = Some(Arc::new(Config::read_as(&path, &self.shown(&path))?));
    }
    Ok(Arc::new(folder))
  }
}

/// True if the file at `path` can have classes to sort, itself or in the code it embeds.
#[cfg(feature = "tailwind")]
fn has_classes(path: &Path) -> bool {
  use crate::Language;
  let language = Language::file(&path.to_string_lossy());
  !matches!(
    language,
    Some(
      Language::Json(_)
        | Language::Toml
        | Language::Yaml
        | Language::Xml
        | Language::Ini(_)
        | Language::Graphql
        | Language::Dockerfile
    )
  )
}

/// The config files in `dir`, from the file system.
fn look(dir: &Path) -> Listing {
  let mut listing = Listing { editorconfig: dir.join(".editorconfig").is_file(), configs: 0 };
  for (index, name) in NAMES.iter().enumerate() {
    if dir.join(name).is_file() {
      listing.configs |= 1 << index;
    }
  }
  listing
}

fn editor(path: &Path, name: &Path) -> Result<Option<Arc<Editor>>, String> {
  match ec4rs::ConfigFile::open(path) {
    Err(ec4rs::ParseError::Io(_)) => Ok(None),
    Err(error) => Err(format!("{}: {error}", name.display())),
    Ok(mut file) => {
      let is_root = file.reader.is_root;
      let sections = file
        .by_ref()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("{}: {error}", name.display()))?;
      Ok(Some(Arc::new(Editor { is_root, sections })))
    }
  }
}

/// The properties that the `.editorconfig` files set for the file at `path`, as lower case.
fn properties<'k>(editors: &[(PathBuf, Arc<Editor>)], path: &Path) -> HashMap<&'k str, String> {
  let mut properties = HashMap::new();
  for (dir, editor) in editors {
    let relative = path.strip_prefix(dir).unwrap_or(path);
    for section in editor.sections.iter().filter(|section| section.applies_to(relative)) {
      for key in ["indent_style", "indent_size", "tab_width", "max_line_length", "end_of_line"] {
        let value = section.props().get_raw_for_key(key).into_str();
        if !value.is_empty() {
          properties.insert(key, value.to_ascii_lowercase());
        }
      }
    }
  }
  properties
}

/// Prettier's `editorconfig-to-prettier`.
fn editor_settings(properties: &HashMap<&str, String>) -> Shared {
  let get = |key: &str| properties.get(key).map(String::as_str);
  let number = |key: &str| get(key).and_then(|value| value.parse::<usize>().ok());
  let mut shared = Shared::default();
  if let Some(style) = get("indent_style") {
    shared.tabs = Some(style == "tab");
  }
  if get("indent_size") == Some("tab") {
    shared.tabs = Some(true);
  }
  shared.indent = match shared.tabs {
    Some(true) => number("tab_width").or(number("indent_size")),
    _ => number("indent_size").or(number("tab_width")),
  };
  shared.width = match get("max_line_length") {
    Some("off") => Some(usize::MAX),
    _ => number("max_line_length"),
  };
  shared.eol = match get("end_of_line") {
    Some("lf") => Some(doc::Eol::Lf),
    Some("crlf") => Some(doc::Eol::Crlf),
    Some("cr") => Some(doc::Eol::Cr),
    _ => None,
  };
  shared
}

#[cfg(test)]
mod tests {
  use super::*;

  #[cfg(feature = "tailwind")]
  #[test]
  fn sorting_can_start_in_a_language_section_or_a_flag() {
    for section in [
      "html",
      "vue",
      "handlebars",
      "css",
      "sass",
      #[cfg(feature = "js")]
      "js",
      #[cfg(feature = "astro")]
      "astro",
      #[cfg(feature = "svelte")]
      "svelte",
    ] {
      let config =
        Config::toml(&format!("tailwind = false\n[{section}]\ntailwind = true")).unwrap();
      assert!(config.has_tailwind(), "{section}");
    }
    let flags = Config::json(r#"{ "tailwind": true }"#).unwrap();
    let resolver = Resolver::without_files().with_flags(flags);
    assert!(resolver.options(Path::new("page.html")).unwrap().html.tailwind.is_some());
    assert!(resolver.options(Path::new("data.json")).unwrap().html.tailwind.is_none());
  }

  #[test]
  fn workers_share_the_first_read_of_a_folder() {
    let resolver = Resolver::default();
    let start = std::sync::Barrier::new(8);
    let dir = std::env::temp_dir().join("tidy/worker/src");
    std::thread::scope(|scope| {
      let workers = (0..8)
        .map(|_| {
          scope.spawn(|| {
            start.wait();
            resolver.folder(&dir).unwrap()
          })
        })
        .collect::<Vec<_>>();
      let mut folders = workers.into_iter().map(|worker| worker.join().unwrap());
      let first = folders.next().unwrap();
      assert!(folders.all(|folder| Arc::ptr_eq(&first, &folder)));
    });
  }
}
