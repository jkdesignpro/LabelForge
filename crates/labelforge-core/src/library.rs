//! Folders of the user's own symbols, templates and labels.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A file found in a library folder.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Item {
    /// File name without its extension.
    pub name: String,
    /// Sub-folder the file is in, e.g. `Customer logos` (empty = top level).
    pub group: String,
    pub path: String,
}

/// Picture files that can be used as symbols.
pub const PICTURES: &[&str] = &["svg", "png", "jpg", "jpeg"];

const MAX_ITEMS: usize = 5000;
const MAX_DEPTH: usize = 4;

/// Files under `dir` with one of these extensions, sorted by sub-folder and
/// name. A folder that does not exist is an empty library.
pub fn list(dir: &Path, extensions: &[&str]) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    if dir.exists() {
        walk(dir, dir, extensions, 0, &mut out)?;
    }
    out.sort_by_key(|i| (i.group.to_lowercase(), i.name.to_lowercase()));
    Ok(out)
}

fn walk(root: &Path, dir: &Path, extensions: &[&str], depth: usize, out: &mut Vec<Item>) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("Cannot read folder {}: {e}", dir.display()))?;
    for e in rd.flatten() {
        let p = e.path();
        let file = e.file_name().to_string_lossy().to_string();
        if file.starts_with('.') || out.len() >= MAX_ITEMS {
            continue;
        }
        if p.is_dir() {
            if depth < MAX_DEPTH {
                // One unreadable sub-folder must not hide the rest.
                let _ = walk(root, &p, extensions, depth + 1, out);
            }
            continue;
        }
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        if extensions.contains(&ext.as_str()) {
            let group = p.parent().and_then(|d| d.strip_prefix(root).ok()).map(|d| d.display().to_string().replace('\\', "/")).unwrap_or_default();
            out.push(Item { name: p.file_stem().unwrap_or_default().to_string_lossy().to_string(), group, path: p.display().to_string() });
        }
    }
    Ok(())
}

/// Symbols in the library's `symbols` folder.
pub fn symbols(library: &Path) -> Result<Vec<Item>, String> {
    list(&library.join("symbols"), PICTURES)
}

/// Label templates in the library's `templates` folder.
pub fn templates(library: &Path) -> Result<Vec<Item>, String> {
    list(&library.join("templates"), &["lfl"])
}

/// Label files in a folder (for the print station).
pub fn labels(dir: &Path) -> Result<Vec<Item>, String> {
    list(dir, &["lfl"])
}

/// A file name that is safe on every system.
pub fn file_name(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect();
    let s = s.trim_matches(['.', ' ']).to_string();
    if s.is_empty() { "label".into() } else { s }
}

/// Copy a picture into the symbol library; returns its new path.
pub fn add_symbol(library: &Path, source: &Path) -> Result<PathBuf, String> {
    let ext = source.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
    if !PICTURES.contains(&ext.as_str()) {
        return Err(format!("{}: use an SVG, PNG or JPEG file", source.display()));
    }
    let dir = library.join("symbols");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let stem = file_name(&source.file_stem().unwrap_or_default().to_string_lossy());
    let mut to = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while to.exists() {
        to = dir.join(format!("{stem} {n}.{ext}"));
        n += 1;
    }
    std::fs::copy(source, &to).map_err(|e| format!("Cannot copy {}: {e}", source.display()))?;
    Ok(to)
}

/// Save a label as a template (replaces one with the same name).
pub fn save_template(library: &Path, name: &str, label: &crate::Label) -> Result<PathBuf, String> {
    let dir = library.join("templates");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let to = dir.join(format!("{}.lfl", file_name(name)));
    std::fs::write(&to, label.to_json()).map_err(|e| format!("Cannot write {}: {e}", to.display()))?;
    Ok(to)
}

/// Read a label file.
pub fn read_label(path: &Path) -> Result<crate::Label, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    crate::Label::from_json(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_templates() {
        let lib = std::env::temp_dir().join(format!("lf-lib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lib);
        assert!(symbols(&lib).unwrap().is_empty());
        std::fs::create_dir_all(lib.join("symbols/Customer logos")).unwrap();
        for f in ["symbols/zeta.svg", "symbols/Alpha.PNG", "symbols/Customer logos/acme.svg", "symbols/notes.txt", "symbols/.hidden.svg"] {
            std::fs::write(lib.join(f), "x").unwrap();
        }
        let got: Vec<_> = symbols(&lib).unwrap().into_iter().map(|i| (i.group, i.name)).collect();
        let want = [("", "Alpha"), ("", "zeta"), ("Customer logos", "acme")];
        assert_eq!(got, want.map(|(a, b)| (a.to_string(), b.to_string())));
        let a = add_symbol(&lib, &lib.join("symbols/zeta.svg")).unwrap();
        assert!(a.ends_with("zeta 2.svg"));
        assert!(add_symbol(&lib, &lib.join("symbols/notes.txt")).is_err());
        let l = crate::Label { name: "Bin 1/2".into(), ..Default::default() };
        let p = save_template(&lib, &l.name, &l).unwrap();
        assert!(p.ends_with("Bin 1-2.lfl"));
        assert_eq!(read_label(&p).unwrap(), l);
        assert_eq!(templates(&lib).unwrap().len(), 1);
        assert_eq!(file_name("../.."), "-");
        let _ = std::fs::remove_dir_all(&lib);
    }
}
