//! Opérations d'édition (avec historique), tâches et ancres.

use crate::{scan_headings, split, Block, BlockKind, Document};

/// Une tâche `- [ ]` / `- [x]` (ou autre état : `[/]`, `[-]`… voir `live::tasks`) dans un bloc `Text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRef {
    pub block_id: u64,
    /// offset en octets du `[` dans `Block::source`
    pub offset: usize,
    /// faite ou annulée
    pub checked: bool,
    /// caractère d'état entre les crochets
    pub status: char,
}

fn merge_text(blocks: &mut Vec<Block>) {
    let mut i = 0;
    while i + 1 < blocks.len() {
        if blocks[i].kind == BlockKind::Text && blocks[i + 1].kind == BlockKind::Text {
            let next = blocks.remove(i + 1);
            blocks[i].source.push_str(&next.source);
            blocks[i].headings = scan_headings(&blocks[i].source);
        } else {
            i += 1;
        }
    }
}

impl Document {
    // ---------- historique ----------

    /// Sauvegarde l'état courant avant une modification. Avec `group`, les modifications
    /// consécutives du même groupe (ex. frappe dans un même bloc) forment un seul pas d'annulation.
    fn checkpoint(&mut self, group: Option<u64>) {
        if group.is_some() && self.last_group == group {
            return;
        }
        self.undo.push(self.blocks.clone());
        self.redo.clear();
        self.last_group = group;
    }

    /// Nombre d'états d'annulation (sert à fabriquer un identifiant de groupe unique).
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(&mut self.blocks, prev));
                self.last_group = None;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.blocks, next));
                self.last_group = None;
                true
            }
            None => false,
        }
    }

    // ---------- édition ----------

    /// Remplace le texte du bloc désigné par `path` (indices successifs dans `blocks` puis `children`).
    /// Même nature → l'id est conservé ; sinon re-découpage local et refusion des `Text` adjacents.
    /// Retourne l'index (dans son parent) du premier bloc résultant.
    pub fn set_source(&mut self, path: &[usize], new_source: &str, group: Option<u64>) -> usize {
        self.checkpoint(group);
        let mut blocks = std::mem::take(&mut self.blocks);
        let r = self.edit_in(&mut blocks, path, new_source);
        self.blocks = blocks;
        self.reindex();
        r
    }

    /// Remplace le texte du bloc `path` **en le gardant `Text`**, sans re-découpage.
    /// Pour un état transitoire de saisie (ex. ```` ``` ```` tapé, pas encore fermé) : l'id et le focus
    /// sont conservés ; le re-découpage aura lieu à la prochaine édition normale.
    pub fn set_source_as_text(&mut self, path: &[usize], new_source: &str, group: Option<u64>) {
        self.checkpoint(group);
        let new = new_source.to_string();
        self.mutate_path(path, &mut |b| {
            b.kind = BlockKind::Text;
            b.source = new.clone();
            b.children.clear();
            b.headings = scan_headings(&b.source);
        });
    }

    /// Remplace la 1re ligne d'un callout (`> [!type]- titre\n`) et recompose son source.
    pub fn set_header(&mut self, path: &[usize], header: &str, group: Option<u64>) {
        self.checkpoint(group);
        let h = header.to_string();
        self.mutate_path(path, &mut |b| {
            b.header = h.clone();
            b.rebuild_source();
        });
    }

    /// Applique `f` au bloc `path`, puis recompose le source de chaque ancêtre.
    fn mutate_path(&mut self, path: &[usize], f: &mut dyn FnMut(&mut Block)) {
        fn go(blocks: &mut [Block], path: &[usize], f: &mut dyn FnMut(&mut Block)) {
            let Some(b) = blocks.get_mut(path[0]) else { return };
            if path.len() == 1 {
                f(b);
            } else {
                go(&mut b.children, &path[1..], f);
                b.rebuild_source();
            }
        }
        if !path.is_empty() {
            go(&mut self.blocks, path, f);
            self.reindex();
        }
    }

    /// Variante sans historique de groupe, pour un bloc de premier niveau.
    pub fn set_block_source(&mut self, idx: usize, new_source: &str) -> usize {
        self.set_source(&[idx], new_source, None)
    }

    fn edit_in(&mut self, blocks: &mut Vec<Block>, path: &[usize], new: &str) -> usize {
        let idx = path[0];
        if path.len() > 1 {
            let mut kids = std::mem::take(&mut blocks[idx].children);
            self.edit_in(&mut kids, &path[1..], new);
            blocks[idx].children = kids;
            blocks[idx].rebuild_source();
            return idx;
        }
        let parts = split(new);
        // même *famille* de bloc (ex. Code{rust} -> Code{gherkin}) : on garde l'id, donc le focus et l'état UI
        let same_family = parts.len() == 1 && std::mem::discriminant(&parts[0].0) == std::mem::discriminant(&blocks[idx].kind);
        let repl: Vec<Block> = if same_family {
            let mut b = blocks[idx].clone();
            b.kind = parts[0].0.clone();
            b.source = new.to_string();
            b.children.clear();
            if matches!(b.kind, BlockKind::Text) {
                b.headings = scan_headings(&b.source);
            }
            self.build_children(&mut b);
            vec![b]
        } else {
            parts.into_iter().map(|(k, s)| self.make_block(k, s)).collect()
        };
        blocks.splice(idx..=idx, repl);
        merge_text(blocks);
        idx.min(blocks.len().saturating_sub(1))
    }

    /// Insère du Markdown avant `at` (blocs de premier niveau). Retourne le nombre de blocs insérés.
    pub fn insert_markdown(&mut self, at: usize, md: &str, group: Option<u64>) -> usize {
        self.checkpoint(group);
        let new: Vec<Block> = split(md).into_iter().map(|(k, s)| self.make_block(k, s)).collect();
        let n = new.len();
        let at = at.min(self.blocks.len());
        self.blocks.splice(at..at, new);
        merge_text(&mut self.blocks);
        self.reindex();
        n
    }

    /// Remplace tout le document (édition en mode source) ; annulable d'un seul pas.
    pub fn replace_all(&mut self, md: &str) {
        if md == self.to_markdown() {
            return;
        }
        self.checkpoint(None);
        self.blocks = split(md).into_iter().map(|(k, s)| self.make_block(k, s)).collect();
        merge_text(&mut self.blocks);
        self.reindex();
    }

    /// Supprime les blocs de premier niveau `range`. Retourne leur Markdown (pour couper/coller).
    pub fn delete_blocks(&mut self, range: std::ops::Range<usize>) -> String {
        self.checkpoint(None);
        let end = range.end.min(self.blocks.len());
        let removed: String = self.blocks.drain(range.start..end).map(|b| b.source).collect();
        merge_text(&mut self.blocks);
        self.reindex();
        removed
    }

    /// Déplace `range` pour qu'il commence à `to` (indice exprimé dans le document *avant* déplacement).
    pub fn move_blocks(&mut self, range: std::ops::Range<usize>, to: usize) {
        if range.is_empty() || (range.start..=range.end).contains(&to) {
            return;
        }
        self.checkpoint(None);
        let moved: Vec<Block> = self.blocks.drain(range.clone()).collect();
        let dest = if to > range.end { to - moved.len() } else { to };
        self.blocks.splice(dest..dest, moved);
        merge_text(&mut self.blocks);
        self.reindex();
    }

    /// Markdown de blocs de premier niveau (copie).
    pub fn blocks_markdown(&self, range: std::ops::Range<usize>) -> String {
        self.blocks[range.start..range.end.min(self.blocks.len())].iter().map(|b| b.source.as_str()).collect()
    }

    // ---------- tâches ----------

    pub fn tasks(&self) -> Vec<TaskRef> {
        let mut out = vec![];
        for b in &self.blocks {
            collect_tasks(b, &mut out);
        }
        out
    }

    /// Bascule la tâche `[ ]` ↔ `[x]` dont le `[` est à `offset` dans le bloc `block_id` (récursif).
    pub fn toggle_task(&mut self, block_id: u64, offset: usize) -> bool {
        let Some(path) = self.path_of(block_id) else { return false };
        let Some(b) = self.block_at(&path) else { return false };
        let src = &b.source;
        let b = src.as_bytes();
        let ok = b.get(offset) == Some(&b'[') && b.get(offset + 2) == Some(&b']') && b.get(offset + 1).is_some_and(|&c| crate::live::tasks::is_status_char(c));
        if !ok {
            return false;
        }
        let mut new = src.clone();
        let c = crate::live::tasks::next_on_click(b[offset + 1] as char);
        new.replace_range(offset + 1..offset + 2, &c.to_string());
        self.set_source(&path, &new, None);
        true
    }

    pub fn path_of(&self, id: u64) -> Option<Vec<usize>> {
        fn go(blocks: &[Block], id: u64, path: &mut Vec<usize>) -> bool {
            for (i, b) in blocks.iter().enumerate() {
                path.push(i);
                if b.id == id || go(&b.children, id, path) {
                    return true;
                }
                path.pop();
            }
            false
        }
        let mut p = vec![];
        go(&self.blocks, id, &mut p).then_some(p)
    }

    pub fn block_at(&self, path: &[usize]) -> Option<&Block> {
        let mut blocks = &self.blocks;
        let mut cur = None;
        for &i in path {
            let b = blocks.get(i)?;
            blocks = &b.children;
            cur = Some(b);
        }
        cur
    }

    // ---------- ancres ----------

    /// Ancres de titres (slug façon GitHub, doublons suffixés `-1`, `-2`…) → index du bloc de premier niveau.
    pub fn anchors(&self) -> Vec<(String, usize)> {
        let mut seen = std::collections::HashMap::<String, usize>::new();
        let mut out = vec![];
        for (i, h) in self.outline() {
            let base = slug(&h.text);
            let n = seen.entry(base.clone()).or_insert(0);
            let s = if *n == 0 { base } else { format!("{base}-{n}") };
            *n += 1;
            out.push((s, i));
        }
        out
    }

    pub fn find_anchor(&self, slug_: &str) -> Option<usize> {
        self.anchors().into_iter().find(|(s, _)| s == slug_).map(|(_, i)| i)
    }
}

fn collect_tasks(b: &Block, out: &mut Vec<TaskRef>) {
    if b.kind == BlockKind::Text {
        let mut off = 0;
        for line in b.source.split_inclusive('\n') {
            let t = line.trim_start_matches(' ');
            let ind = line.len() - t.len();
            if let Some(r) = t.strip_prefix(['-', '*', '+']).and_then(|r| r.strip_prefix(' ')) {
                let pos = off + ind + 2;
                let rb = r.as_bytes();
                if rb.len() >= 3 && rb[0] == b'[' && rb[2] == b']' && crate::live::tasks::is_status_char(rb[1]) && rb.get(3).is_none_or(|c| c.is_ascii_whitespace()) {
                    let status = rb[1] as char;
                    let checked = matches!(crate::live::tasks::status_kind(status), crate::live::tasks::StatusKind::Done | crate::live::tasks::StatusKind::Cancelled);
                    out.push(TaskRef { block_id: b.id, offset: pos, checked, status });
                }
            }
            off += line.len();
        }
    }
    for c in &b.children {
        collect_tasks(c, out);
    }
}

pub fn slug(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            ' ' => Some('-'),
            _ => None,
        })
        .collect()
}
