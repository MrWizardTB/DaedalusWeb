//! Project model: the file tree shown in the Project tool window.

use std::io;
use std::path::{Path, PathBuf};

/// Index of a node inside [`ProjectTree::nodes`].
pub type NodeId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Root,
    Dir,
    File,
    /// Synthetic grouping such as "External Libraries".
    Group,
}

/// Version-control status badge shown after a file name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VcsBadge {
    Modified,
    Added,
    Untracked,
}

impl VcsBadge {
    pub fn letter(self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Untracked => "U",
        }
    }
}

#[derive(Clone, Debug)]
pub struct TreeNode {
    pub name: String,
    pub kind: NodeKind,
    pub path: Option<PathBuf>,
    /// Dim text after the name (the root shows its location).
    pub detail: Option<String>,
    pub vcs: Option<VcsBadge>,
    pub children: Vec<NodeId>,
    pub expanded: bool,
    /// Directory children have been read from disk.
    pub loaded: bool,
}

/// Directory names never shown in the tree.
pub const SKIPPED_DIRS: &[&str] = &[
    ".git",
    ".idea",
    ".gradle",
    ".venv",
    "__pycache__",
    "node_modules",
    "target",
    "build",
];

/// `/home/me/dev/x` → `~/dev/x`.
/// `~/x` → `$HOME/x`; other paths unchanged.
pub fn expand_tilde(path: &str) -> PathBuf {
    let path = path.trim();
    match (
        path.strip_prefix('~'),
        std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")),
    ) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            PathBuf::from(home).join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(path),
    }
}

pub fn tilde(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
        && let Ok(rest) = path.strip_prefix(&home)
    {
        return if rest.as_os_str().is_empty() {
            "~".into()
        } else {
            format!("~/{}", rest.display())
        };
    }
    path.display().to_string()
}

#[derive(Clone, Debug, Default)]
pub struct ProjectTree {
    pub nodes: Vec<TreeNode>,
    pub roots: Vec<NodeId>,
}

/// A row of the flattened, currently-visible tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisibleRow {
    pub id: NodeId,
    pub depth: usize,
}

/// Files that mark a project root.
const ROOT_MARKERS: &[&str] = &[
    "Cargo.toml",
    "settings.gradle.kts",
    "settings.gradle",
    "build.gradle.kts",
    "build.gradle",
    "pom.xml",
    "package.json",
    "pyproject.toml",
    "go.mod",
];

/// Project root for a file: the nearest ancestor holding `.git`, else the
/// outermost ancestor holding a build file (a Cargo workspace beats its member
/// crates), else the file's own directory.
pub fn find_root(file: &Path) -> PathBuf {
    let start = if file.is_dir() {
        file
    } else {
        file.parent().unwrap_or(file)
    };
    let mut marked = None;
    for dir in start.ancestors() {
        if dir.join(".git").exists() {
            return dir.to_path_buf();
        }
        if ROOT_MARKERS.iter().any(|m| dir.join(m).is_file()) {
            marked = Some(dir);
        }
    }
    marked.unwrap_or(start).to_path_buf()
}

impl ProjectTree {
    pub fn add(&mut self, parent: Option<NodeId>, node: TreeNode) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(node);
        match parent {
            Some(p) => self.nodes[p].children.push(id),
            None => self.roots.push(id),
        }
        id
    }

    pub fn node(&self, id: NodeId) -> &TreeNode {
        &self.nodes[id]
    }

    pub fn toggle(&mut self, id: NodeId) {
        if id >= self.nodes.len() {
            return;
        }
        if !self.nodes[id].expanded {
            // An unreadable directory just shows up empty.
            let _ = self.load_children(id);
        }
        self.nodes[id].expanded = !self.nodes[id].expanded;
    }

    /// Scan a project directory: the root and its direct children; deeper
    /// directories load lazily on expand.
    pub fn scan(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "not a directory",
            ));
        }
        let mut t = Self::default();
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        let id = t.add(
            None,
            TreeNode {
                name,
                kind: NodeKind::Root,
                detail: Some(tilde(&root)),
                path: Some(root),
                vcs: None,
                children: Vec::new(),
                expanded: true,
                loaded: false,
            },
        );
        t.load_children(id)?;
        Ok(t)
    }

    /// Read a directory node's children (once). Directories first, then
    /// files, each sorted case-insensitively.
    pub fn load_children(&mut self, id: NodeId) -> io::Result<()> {
        let node = &self.nodes[id];
        if node.loaded || node.kind == NodeKind::File {
            return Ok(());
        }
        let Some(dir) = node.path.clone() else {
            return Ok(());
        };
        let mut entries: Vec<(bool, String, PathBuf)> = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir && SKIPPED_DIRS.contains(&name.as_str()) {
                continue;
            }
            entries.push((is_dir, name, entry.path()));
        }
        entries.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });
        self.nodes[id].loaded = true;
        for (is_dir, name, path) in entries {
            self.add(
                Some(id),
                TreeNode {
                    name,
                    kind: if is_dir {
                        NodeKind::Dir
                    } else {
                        NodeKind::File
                    },
                    path: Some(path),
                    detail: None,
                    vcs: None,
                    children: Vec::new(),
                    expanded: false,
                    loaded: !is_dir,
                },
            );
        }
        Ok(())
    }

    /// Expand every ancestor of `path` (loading as needed) and return its node.
    pub fn reveal(&mut self, path: &Path) -> Option<NodeId> {
        let mut current = *self.roots.first()?;
        let root = self.nodes[current].path.clone()?;
        let rel = path.strip_prefix(&root).ok()?;
        for part in rel.components() {
            let _ = self.load_children(current);
            self.nodes[current].expanded = true;
            current = *self.nodes[current]
                .children
                .iter()
                .find(|&&c| self.nodes[c].name == part.as_os_str().to_string_lossy())?;
        }
        Some(current)
    }

    pub fn is_expandable(&self, id: NodeId) -> bool {
        let n = &self.nodes[id];
        n.kind != NodeKind::File || !n.children.is_empty()
    }

    /// Depth-first list of rows whose ancestors are all expanded.
    pub fn visible_rows(&self) -> Vec<VisibleRow> {
        let mut out = Vec::new();
        let mut stack: Vec<VisibleRow> = self
            .roots
            .iter()
            .rev()
            .map(|&id| VisibleRow { id, depth: 0 })
            .collect();
        while let Some(row) = stack.pop() {
            out.push(row);
            let node = &self.nodes[row.id];
            if node.expanded {
                stack.extend(node.children.iter().rev().map(|&id| VisibleRow {
                    id,
                    depth: row.depth + 1,
                }));
            }
        }
        out
    }

    /// Re-read the tree from disk, keeping expanded folders expanded. Node
    /// ids change; look nodes up again by path afterwards.
    pub fn rescan(&self) -> io::Result<Self> {
        let Some(root) = self.roots.first().and_then(|&r| self.nodes[r].path.clone()) else {
            return Ok(self.clone());
        };
        let mut expanded: Vec<&Path> = self
            .nodes
            .iter()
            .filter(|n| n.expanded && n.kind == NodeKind::Dir)
            .filter_map(|n| n.path.as_deref())
            .collect();
        // Parents before children.
        expanded.sort_by_key(|p| p.components().count());
        let mut fresh = Self::scan(&root)?;
        let root_id = fresh.roots[0];
        fresh.nodes[root_id].expanded = self.nodes[self.roots[0]].expanded;
        for path in expanded {
            if let Some(id) = fresh.find_path(path)
                && fresh.nodes[id].kind == NodeKind::Dir
            {
                let _ = fresh.load_children(id);
                fresh.nodes[id].expanded = true;
            }
        }
        Ok(fresh)
    }

    /// Directories whose listing the tree shows (root and loaded folders):
    /// the ones to watch for added or removed entries.
    pub fn loaded_dirs(&self) -> Vec<PathBuf> {
        self.nodes
            .iter()
            .filter(|n| n.loaded && matches!(n.kind, NodeKind::Root | NodeKind::Dir))
            .filter_map(|n| n.path.clone())
            .collect()
    }

    pub fn find_path(&self, path: &Path) -> Option<NodeId> {
        self.nodes
            .iter()
            .position(|n| n.path.as_deref() == Some(path))
    }

    /// A small tree with no files on disk (tests).
    #[cfg(test)]
    pub fn sample() -> Self {
        let mut t = Self::default();
        let node = |name: &str, kind: NodeKind, expanded: bool| TreeNode {
            name: name.into(),
            kind,
            path: None,
            detail: None,
            vcs: None,
            children: Vec::new(),
            expanded,
            loaded: true,
        };
        let root = t.add(
            None,
            TreeNode {
                detail: Some("~/dev/labyrinth-core".into()),
                ..node("labyrinth-core", NodeKind::Root, true)
            },
        );
        let src = t.add(Some(root), node("src", NodeKind::Dir, true));
        let pkg = t.add(Some(src), node("dev.daedalus.maze", NodeKind::Dir, true));
        t.add(Some(pkg), node("model", NodeKind::Dir, false));
        t.add(
            Some(pkg),
            TreeNode {
                vcs: Some(VcsBadge::Modified),
                ..node("ThreadSolver.kt", NodeKind::File, false)
            },
        );
        t.add(Some(pkg), node("MazeRenderer.kt", NodeKind::File, false));
        t.add(Some(pkg), node("Main.kt", NodeKind::File, false));
        t.add(Some(root), node("test", NodeKind::Dir, false));
        t.add(Some(root), node("resources", NodeKind::Dir, false));
        t.add(Some(root), node("build.gradle.kts", NodeKind::File, false));
        t.add(
            Some(root),
            node("External Libraries", NodeKind::Group, false),
        );
        t
    }
}

/// Visible sub-folders of `dir`, sorted case-insensitively (the folder
/// browser). Hidden folders (`.git`) are left out.
pub fn subfolders(dir: &Path) -> Result<Vec<String>, String> {
    let mut dirs: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    dirs.sort_by_key(|n| n.to_lowercase());
    Ok(dirs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_project_root_from_a_nested_file() {
        let base = std::env::temp_dir().join(format!("daedalus-root-{}", std::process::id()));
        let file = base.join("ws/crates/a/src/lib.rs");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "").unwrap();
        std::fs::write(base.join("ws/crates/a/Cargo.toml"), "").unwrap();
        std::fs::write(base.join("ws/Cargo.toml"), "").unwrap();
        // Outermost build file wins when there is no VCS root.
        assert_eq!(find_root(&file), base.join("ws"));
        std::fs::create_dir_all(base.join("ws/crates/a/.git")).unwrap();
        assert_eq!(find_root(&file), base.join("ws/crates/a"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn visible_rows_respect_expansion() {
        let mut t = ProjectTree::sample();
        let rows = t.visible_rows();
        assert_eq!(t.node(rows[0].id).name, "labyrinth-core");
        assert_eq!(rows.len(), 11);
        assert_eq!(rows[4].depth, 3);
        // Collapse "src": its 5 descendants disappear.
        let src = rows[1].id;
        t.toggle(src);
        assert_eq!(t.visible_rows().len(), 6);
    }
}
