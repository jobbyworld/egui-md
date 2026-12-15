//! Les notes voisines du document : un lien wiki `[[nom]]` et une inclusion `![[nom]]` sont cherchés dans le dossier
//! du fichier ouvert et ses sous-dossiers. Repris de la démo d'egui-md.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use egui_md::MarkdownEditor;

pub struct Vault {
    pub root: RefCell<PathBuf>,
    cache: RefCell<HashMap<String, Option<PathBuf>>>,
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        if p.is_dir() {
            if depth > 0 {
                walk(&p, depth - 1, out);
            }
        } else if matches!(p.extension().and_then(|x| x.to_str()), Some("md" | "markdown")) {
            out.push(p);
        }
    }
}

impl Vault {
    pub fn new(root: PathBuf) -> Rc<Self> {
        Rc::new(Self { root: RefCell::new(root), cache: RefCell::new(HashMap::new()) })
    }

    pub fn set_root(&self, root: PathBuf) {
        *self.root.borrow_mut() = root;
        self.cache.borrow_mut().clear();
    }

    /// La note d'une cible de lien wiki (`nom`, `dossier/nom`, avec ou sans `.md`, sans `#section`).
    pub fn find(&self, target: &str) -> Option<PathBuf> {
        let name = target.split(['#', '|']).next().unwrap_or("").trim().to_string();
        if name.is_empty() {
            return None;
        }
        if let Some(hit) = self.cache.borrow().get(&name) {
            return hit.clone();
        }
        let root = self.root.borrow().clone();
        let with_ext = if name.to_lowercase().ends_with(".md") { name.clone() } else { format!("{name}.md") };
        let mut found = [root.join(&with_ext), root.join(&name)].into_iter().find(|p| p.is_file());
        if found.is_none() {
            let (want, want_ext) = (name.to_lowercase(), with_ext.to_lowercase());
            let mut all = vec![];
            walk(&root, 6, &mut all);
            found = all.into_iter().find(|p| {
                let rel = p.strip_prefix(&root).unwrap_or(p).to_string_lossy().to_lowercase();
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                rel == want_ext || rel.ends_with(&format!("/{want_ext}")) || stem == want
            });
        }
        self.cache.borrow_mut().insert(name, found.clone());
        found
    }
}

struct Wiki(Rc<Vault>);

impl egui_md::WikiHost for Wiki {
    fn exists(&self, target: &str) -> Option<bool> {
        let name = target.split('#').next().unwrap_or("");
        Some(name.is_empty() || self.0.find(name).is_some())
    }
    fn suggest(&self, query: &str) -> Vec<String> {
        let q = query.to_lowercase();
        let mut all = vec![];
        walk(&self.0.root.borrow(), 6, &mut all);
        let mut names: Vec<String> = all
            .iter()
            .filter_map(|p| p.file_stem()?.to_str().map(str::to_string))
            .filter(|n| n.to_lowercase().contains(&q))
            .collect();
        names.sort();
        names.dedup();
        names.truncate(30);
        names
    }
}

/// Branche l'éditeur sur les notes du dossier : chemin du document, liens wiki, inclusions.
pub fn attach(editor: &mut MarkdownEditor, path: Option<&Path>, vault: &Rc<Vault>) {
    if let Some(p) = path {
        editor.set_document_path(p);
        if let Some(d) = p.parent() {
            editor.set_base_dir(d);
        }
    }
    let inc = vault.clone();
    editor.set_include_resolver(move |name| {
        let name = name.split('#').next().unwrap_or("");
        inc.find(name).and_then(|p| std::fs::read_to_string(p).ok())
    });
    editor.set_wikilink_host(Wiki(vault.clone()));
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
