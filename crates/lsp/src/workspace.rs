//! Only initialized local workspace folders participate in project snapshots.
use super::{Document, V};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};
use url::Url;

pub fn path(uri: &str) -> Option<PathBuf> {
    let url = Url::parse(uri).ok()?;
    if url.host_str().is_some_and(|h| h != "localhost") {
        return None;
    }
    url.to_file_path().ok()
}
pub fn roots(p: &V) -> Vec<PathBuf> {
    let mut roots: Vec<_> = p["workspaceFolders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|folder| path(folder["uri"].as_str()?))
        .collect();
    if roots.is_empty()
        && let Some(root) = p["rootUri"].as_str().and_then(path)
    {
        roots.push(root)
    }
    roots.sort_by_key(|r| std::cmp::Reverse(r.components().count()));
    roots
}
fn key(root: &Path, file: &Path) -> Option<String> {
    let relative = file.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
    (dc_lang_core::resolve_module("", &relative).ok()? == relative).then_some(relative)
}
fn scan(root: &Path, dir: &Path, files: &mut HashMap<String, String>, budget: &mut usize) {
    let Ok(entries) = dir.read_dir() else { return };
    for entry in entries.flatten() {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let file = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            if !matches!(
                entry.file_name().to_str(),
                Some(".git" | "node_modules" | "target" | ".idea" | ".gradle")
            ) {
                scan(root, &file, files, budget);
            }
        } else if let Some(k) = key(root, &file)
            && let Ok(text) = dc_lang_core::read_module(root, &k)
        {
            files.insert(k, text);
        }
    }
}
#[derive(Default)]
pub struct Workspace {
    pub roots: Vec<PathBuf>,
    disk: HashMap<PathBuf, HashMap<String, String>>,
}
impl Workspace {
    pub fn refresh(&mut self) {
        self.disk.clear();
        for root in &self.roots {
            let files = self.disk.entry(root.clone()).or_default();
            scan(root, root, files, &mut 100_000);
        }
    }
    fn locate(&self, uri: &str) -> Option<(&PathBuf, String)> {
        let file = path(uri)?;
        self.roots.iter().find_map(|r| {
            let k = key(r, &file)?;
            // Unsaved new files need not exist. Check the nearest on-disk ancestor.
            let existing = file.ancestors().find(|p| p.symlink_metadata().is_ok())?;
            if !existing
                .canonicalize()
                .ok()?
                .starts_with(r.canonicalize().ok()?)
            {
                return None;
            }
            Some((r, k))
        })
    }
    pub fn link(&self, docs: &mut HashMap<String, Document>) {
        let mut files = self.disk.clone();
        for (uri, doc) in docs.iter() {
            if let Some((root, k)) = self.locate(uri) {
                files
                    .entry(root.clone())
                    .or_default()
                    .insert(k, doc.text.clone());
            }
        }
        let snapshots: HashMap<_, _> = files.into_iter().map(|(r, f)| (r, Arc::new(f))).collect();
        for (uri, doc) in docs {
            if let Some((root, k)) = self.locate(uri) {
                doc.project(k, snapshots[root].clone())
            }
        }
    }
    pub fn definition(&self, uri: &str, location: &mut V) {
        if let Some((root, _)) = self.locate(uri)
            && let Some(k) = location["uri"].as_str()
            && !k.contains(':')
            && let Ok(target) = Url::from_file_path(root.join(k))
        {
            location["uri"] = V::String(target.to_string())
        }
    }
}
