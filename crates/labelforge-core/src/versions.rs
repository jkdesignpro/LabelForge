//! Earlier versions of the labels in the labels folder, and their approval.
//!
//! Each save of `Parts/tag.lfl` leaves a copy in
//! `<labels folder>/.versions/Parts/tag/`: `1.lfl`, `2.lfl`, ... and
//! `index.json` with who saved and approved them. These are plain files: they
//! record what happened, they do not stop someone who can change the folder.

use crate::Label;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Version {
    pub n: u32,
    /// When it was saved, `2026-12-24 09:30:00`.
    pub at: String,
    /// Who saved it (empty when LabelForge has no users).
    pub by: String,
    pub note: String,
    /// Empty = not approved.
    pub approved_at: String,
    pub approved_by: String,
}

impl Version {
    pub fn approved(&self) -> bool {
        !self.approved_at.is_empty()
    }
}

/// Versions kept for one label, apart from the approved ones.
const KEEP: usize = 50;

/// Where the versions of `file` are, if it is in the labels folder.
fn store(dir: &Path, file: &Path) -> Option<PathBuf> {
    let d = dir.canonicalize().ok()?;
    // The file may not exist yet; its folder does.
    let f = file.parent()?.canonicalize().ok()?.join(file.file_name()?);
    let rel = f.strip_prefix(&d).ok()?.with_extension("");
    if rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
        return None;
    }
    Some(d.join(".versions").join(rel))
}

/// Is `file` a label in the labels folder?
pub fn kept(dir: &Path, file: &Path) -> bool {
    store(dir, file).is_some()
}

fn read_index(store: &Path) -> Vec<Version> {
    std::fs::read_to_string(store.join("index.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn write_index(store: &Path, list: &[Version]) -> Result<(), String> {
    let err = |e: std::io::Error| format!("Cannot write the versions in {}: {e}", store.display());
    let tmp = store.join("index.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?).map_err(err)?;
    std::fs::rename(&tmp, store.join("index.json")).map_err(err)
}

/// The versions of a label, oldest first.
pub fn list(dir: &Path, file: &Path) -> Vec<Version> {
    store(dir, file).map(|s| read_index(&s)).unwrap_or_default()
}

fn text_of(store: &Path, n: u32) -> Option<String> {
    std::fs::read_to_string(store.join(format!("{n}.lfl"))).ok()
}

/// Keep `text`, the label file as it was just written, as a new version.
/// The same text as the newest version is not a new version. `None` when the
/// file is not in the labels folder.
pub fn record(dir: &Path, file: &Path, text: &str, by: &str, note: &str) -> Result<Option<Version>, String> {
    let Some(store) = store(dir, file) else { return Ok(None) };
    let mut all = read_index(&store);
    if let Some(last) = all.last() {
        if text_of(&store, last.n).as_deref() == Some(text) {
            return Ok(Some(last.clone()));
        }
    }
    let err = |e: std::io::Error| format!("Cannot keep a version in {}: {e}", store.display());
    std::fs::create_dir_all(&store).map_err(err)?;
    let v = Version { n: all.last().map_or(1, |l| l.n + 1), at: crate::api::time_now(), by: by.into(), note: note.into(), ..Default::default() };
    std::fs::write(store.join(format!("{}.lfl", v.n)), text).map_err(err)?;
    all.push(v.clone());
    // Old drafts go; what was approved stays.
    while all.len() > KEEP {
        let Some(i) = all[..all.len() - 1].iter().position(|x| !x.approved()) else { break };
        let _ = std::fs::remove_file(store.join(format!("{}.lfl", all[i].n)));
        all.remove(i);
    }
    write_index(&store, &all)?;
    Ok(Some(v))
}

/// The versions, after taking in a file that was changed or put there
/// without LabelForge.
pub fn sync(dir: &Path, file: &Path, by: &str) -> Result<Vec<Version>, String> {
    if let Ok(text) = std::fs::read_to_string(file) {
        record(dir, file, &text, by, "")?;
    }
    Ok(list(dir, file))
}

fn find(dir: &Path, file: &Path, n: u32) -> Result<(PathBuf, Vec<Version>, usize), String> {
    let store = store(dir, file).ok_or("This label is not in the labels folder")?;
    let all = read_index(&store);
    let i = all.iter().position(|v| v.n == n).ok_or(format!("There is no version {n} of this label"))?;
    Ok((store, all, i))
}

/// One version of a label.
pub fn read(dir: &Path, file: &Path, n: u32) -> Result<Label, String> {
    let (store, ..) = find(dir, file, n)?;
    Label::from_json(&text_of(&store, n).ok_or(format!("Version {n} is missing in {}", store.display()))?)
}

/// Approve a version, or take the approval back.
pub fn approve(dir: &Path, file: &Path, n: u32, by: &str, on: bool) -> Result<Vec<Version>, String> {
    let (store, mut all, i) = find(dir, file, n)?;
    if on && text_of(&store, n).is_none() {
        return Err(format!("Version {n} is missing in {}", store.display()));
    }
    all[i].approved_at = if on { crate::api::time_now() } else { String::new() };
    all[i].approved_by = if on { by.into() } else { String::new() };
    write_index(&store, &all)?;
    Ok(all)
}

/// Change the note of a version.
pub fn note(dir: &Path, file: &Path, n: u32, text: &str) -> Result<Vec<Version>, String> {
    let (store, mut all, i) = find(dir, file, n)?;
    all[i].note = text.trim().into();
    write_index(&store, &all)?;
    Ok(all)
}

/// The newest approved version.
pub fn approved(dir: &Path, file: &Path) -> Option<Version> {
    list(dir, file).into_iter().rev().find(|v| v.approved())
}

/// The label to print, and its version as text for the history (`3`, or
/// empty when unknown). With `required`, only the newest approved version
/// prints, whatever is in the file now.
pub fn for_print(dir: Option<&Path>, file: &Path, required: bool) -> Result<(Label, String), String> {
    let name = file.file_stem().unwrap_or_default().to_string_lossy().to_string();
    if required {
        let v = dir.and_then(|d| approved(d, file)).ok_or(format!("'{name}' is not approved, so it cannot be printed here. Approve it in the designer under Versions."))?;
        return Ok((read(dir.unwrap_or(Path::new("")), file, v.n)?, v.n.to_string()));
    }
    let text = std::fs::read_to_string(file).map_err(|e| format!("Cannot read {}: {e}", file.display()))?;
    let version = dir.and_then(|d| Some((store(d, file)?, list(d, file).pop()?))).filter(|(s, v)| text_of(s, v.n).as_deref() == Some(text.as_str())).map(|(_, v)| v.n.to_string());
    Ok((Label::from_json(&text)?, version.unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_and_approval() {
        let dir = std::env::temp_dir().join(format!("lf-versions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Parts")).unwrap();
        let file = dir.join("Parts/tag.lfl");
        let save = |name: &str, by: &str| {
            let text = Label { name: name.into(), ..Default::default() }.to_json();
            std::fs::write(&file, &text).unwrap();
            record(&dir, &file, &text, by, "").unwrap().unwrap()
        };
        assert_eq!(for_print(Some(&dir), &file, false).unwrap_err().contains("Cannot read"), true);
        assert_eq!((save("one", "Ann").n, save("one", "Bob").n, save("two", "Bob").n), (1, 1, 2), "the same text is no new version");
        assert_eq!(list(&dir, &file).iter().map(|v| v.by.as_str()).collect::<Vec<_>>(), ["Ann", "Bob"]);
        assert!(!crate::library::labels(&dir).unwrap().iter().any(|i| i.path.contains(".versions")), "versions are not labels");

        // Not approved: prints as it is, or not at all.
        assert_eq!(for_print(Some(&dir), &file, false).map(|(l, v)| (l.name, v)).unwrap(), ("two".into(), "2".into()));
        assert!(for_print(Some(&dir), &file, true).unwrap_err().contains("'tag' is not approved"));
        // Approved: that version prints, also after later changes.
        approve(&dir, &file, 1, "Cid", true).unwrap();
        save("three", "Ann");
        assert_eq!(for_print(Some(&dir), &file, true).map(|(l, v)| (l.name, v)).unwrap(), ("one".into(), "1".into()));
        assert_eq!(approved(&dir, &file).map(|v| (v.n, v.approved_by)), Some((1, "Cid".into())));
        approve(&dir, &file, 3, "Cid", true).unwrap();
        assert_eq!(for_print(Some(&dir), &file, true).unwrap().0.name, "three");
        approve(&dir, &file, 3, "Cid", false).unwrap();
        assert_eq!(for_print(Some(&dir), &file, true).unwrap().0.name, "one");
        assert!(approve(&dir, &file, 9, "Cid", true).is_err());
        assert_eq!(note(&dir, &file, 2, " bigger text ").unwrap()[1].note, "bigger text");

        // A file changed by hand is taken in, and is unknown until then.
        std::fs::write(&file, Label { name: "by hand".into(), ..Default::default() }.to_json()).unwrap();
        assert_eq!(for_print(Some(&dir), &file, false).unwrap().1, "");
        assert_eq!(sync(&dir, &file, "Dee").unwrap().last().map(|v| (v.n, v.by.clone())), Some((4, "Dee".into())));

        // Old drafts go, approved versions stay.
        for i in 0..KEEP + 5 {
            save(&format!("draft {i}"), "Ann");
        }
        let all = list(&dir, &file);
        assert_eq!((all.len(), all[0].n, all[0].approved()), (KEEP, 1, true));
        assert!(read(&dir, &file, 2).is_err() && read(&dir, &file, 1).is_ok());

        // Outside the labels folder nothing is kept.
        let other = std::env::temp_dir().join(format!("lf-versions-other-{}.lfl", std::process::id()));
        assert_eq!(record(&dir, &other, "x", "Ann", "").unwrap(), None);
        assert!(!kept(&dir, &other) && kept(&dir, &file) && !kept(&dir, &dir.join(".versions/Parts/tag/1.lfl")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
