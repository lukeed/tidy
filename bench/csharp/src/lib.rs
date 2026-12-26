use std::path::Path;

/// Reads the `.cs` files under `path`, in a stable order.
pub fn read(path: &Path, texts: &mut Vec<String>) {
  if path.is_file() {
    if path.extension().is_some_and(|it| it == "cs")
      && let Ok(text) = std::fs::read_to_string(path)
    {
      texts.push(text);
    }
    return;
  }
  let Ok(entries) = std::fs::read_dir(path) else { return };
  let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
  paths.sort();
  for path in paths {
    read(&path, texts);
  }
}
