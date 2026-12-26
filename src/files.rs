use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Lists files in order, except for hidden ones and build products of Cargo.
///
/// # Errors
///
/// Fails if a directory cannot be read.
pub fn list(root: &Path, filter: impl Fn(&Path) -> bool) -> io::Result<Vec<PathBuf>> {
    let mut found = vec![];
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let is_target = name == "target" && dir.join("Cargo.toml").exists();
            if name.starts_with('.') || is_target {
                continue;
            }
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                pending.push(path);
            } else if path.is_file() && filter(&path) {
                found.push(path.strip_prefix(root).unwrap_or(&path).to_owned());
            }
        }
    }
    found.sort();
    Ok(found)
}
