//! Where each file's options come from, and how one text is formatted.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tidy::config::{Config, Resolver};
use tidy::embed::Verbatim;
use tidy::{Error, Formatter, Language, Options};

use crate::print;

/// Where the options of each file come from: Prettier's, then the config files around it, then the flags.
pub(crate) struct Sources {
  /// It reads no files with `--no-config`.
  pub(crate) resolver: Resolver,
  pub(crate) flags: Config,
  /// The language `--lang` forces, instead of the one of each name.
  pub(crate) language: Option<Language>,
  pub(crate) skip_unknown: bool,
}

#[derive(Default)]
pub(crate) struct Worker {
  formatter: Formatter,
  folder: Option<PathBuf>,
  options: Options,
}

impl Sources {
  fn options(&self, path: Option<&Path>) -> Result<(Options, bool), String> {
    let (mut options, uniform) = match path {
      Some(path) => self.resolver.resolve(path)?,
      None => (self.resolver.without_path(), false),
    };
    self.flags.apply(&mut options);
    Ok((options, uniform))
  }

  /// The language of the text at `path`, or of text with no path. `None` when tidy can't tell
  /// and `--skip-unknown` says to leave the text as it is.
  fn language(&self, path: Option<&str>) -> Result<Option<Language>, String> {
    match self.language.or_else(|| path.and_then(Language::file)) {
      Some(language) => Ok(Some(language)),
      None if self.skip_unknown => Ok(None),
      None => Err(match path {
        Some(name) => format!("{name}: can't tell the language of this file, pass --lang"),
        None => "can't tell the language of stdin, pass --lang or --stdin=<path>".into(),
      }),
    }
  }

  /// Formats the file at `path`, in the language `--lang` forces or the one of its name.
  /// `None` when `--skip-unknown` leaves it as it is.
  pub(crate) fn format<'f>(
    &self,
    worker: &'f mut Worker,
    source: &str,
    path: &Path,
  ) -> Result<Option<&'f str>, String> {
    let name = path.to_string_lossy();
    let Some(language) = self.language(Some(&name))? else {
      return Ok(None);
    };
    let folder = path.parent();
    if worker.folder.is_none() || worker.folder.as_deref() != folder {
      let (options, uniform) = self.options(Some(path))?;
      worker.options = options;
      worker.folder = if uniform { folder.map(Path::to_owned) } else { None };
    }
    worker
      .formatter
      .format(source, language, &worker.options, Some(&name), &mut Verbatim)
      .map(Some)
      .map_err(|error| describe(&error, source, &name))
  }

  /// Formats stdin as if it were the file at `path`, and prints it, or with `check` only tells
  /// whether it is formatted.
  pub(crate) fn stdin(&self, path: Option<&Path>, check: bool) -> Result<ExitCode, String> {
    let mut source = String::new();
    std::io::stdin().read_to_string(&mut source).map_err(|error| format!("stdin: {error}"))?;
    let name = path.map(Path::to_string_lossy);
    let mut formatter = Formatter::default();
    let output = match self.language(name.as_deref())? {
      None => source.as_str(),
      Some(language) => {
        let (options, _) = self.options(path)?;
        let output = formatter
          .format(&source, language, &options, name.as_deref(), &mut Verbatim)
          .map_err(|error| describe(&error, &source, name.as_deref().unwrap_or("stdin")));
        for note in self.resolver.notes() {
          eprintln!("tidy: {note}");
        }
        output?
      }
    };
    match check {
      true if output == source => Ok(ExitCode::SUCCESS),
      true => Ok(ExitCode::FAILURE),
      false => print(output.as_bytes()).map(|()| ExitCode::SUCCESS),
    }
  }
}

/// An error, with the line and column of a syntax error.
fn describe(error: &Error, source: &str, name: &str) -> String {
  match error {
    Error::Syntax { message, at } => {
      let before = &source[..(*at).min(source.len())];
      let line = before.matches('\n').count() + 1;
      let last = before.rsplit('\n').next().unwrap_or_default();
      let column = last.strip_prefix('\u{FEFF}').unwrap_or(last).chars().count() + 1;
      format!("{name}:{line}:{column}: {message}")
    }
    _ => format!("{name}: {error}"),
  }
}
