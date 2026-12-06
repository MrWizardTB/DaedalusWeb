//! State behind the Git tool window and the Diff window: the repository
//! snapshot, the commit draft, network operations and the open diff.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::command::{Command, DiffAction, VcsAction, WindowId};
use crate::diff::{self, SideBySide};
use crate::project::{NodeKind, VcsBadge};
use crate::state::AppState;
use crate::vcs::{self, ChangeKind, CommitRequest, GitCli, RepoSnapshot};

/// How many commits the Log shows.
pub const LOG_LIMIT: usize = 500;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VcsState {
    /// `None` until loaded; `Some(Err)` when the project is not a repository.
    pub repo: Option<Result<RepoSnapshot, String>>,
    pub loading: bool,
    /// Index into the log of the commit whose details are shown.
    pub selected_commit: Option<usize>,
    /// Changed paths ticked for the next commit.
    pub included: BTreeSet<String>,
    /// Paths seen in the last snapshot (new changes start ticked).
    known: BTreeSet<String>,
    pub message: String,
    pub amend: bool,
    pub sign_off: bool,
    pub run_hooks: bool,
    /// A commit or network operation in flight ("Pushing…").
    pub busy: Option<String>,
    /// Output of the last network operation, for its tooltip.
    pub last_output: String,
    /// File waiting for the "Rollback …?" confirmation.
    pub pending_rollback: Option<String>,
    pub tab: VcsTab,
    /// Message for the next stash (empty: git's "WIP on …").
    pub stash_message: String,
    pub stash_untracked: bool,
    /// Stash waiting for the "Drop …?" confirmation.
    pub pending_stash_drop: Option<usize>,
    /// Add / edit remote form.
    pub remote_name: String,
    pub remote_url: String,
}

/// The tabs of the Git tool window's left side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VcsTab {
    /// Changed files and the commit form.
    #[default]
    Changes,
    Log,
    Stash,
    Remotes,
}

impl VcsState {
    pub fn snapshot(&self) -> Option<&RepoSnapshot> {
        self.repo.as_ref()?.as_ref().ok()
    }
}

/// The Clone from VCS dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CloneDialog {
    pub url: String,
    /// Folder the clone goes into (`~` allowed).
    pub parent: String,
    /// Set while `git clone` runs: where it is cloning to.
    pub running: Option<PathBuf>,
    pub error: Option<String>,
}

impl CloneDialog {
    /// Folder the repository will land in.
    pub fn dest(&self) -> Option<PathBuf> {
        let name = vcs::repo_name(&self.url);
        (!name.is_empty() && !self.parent.trim().is_empty())
            .then(|| crate::project::expand_tilde(&self.parent).join(name))
    }

    /// Why Clone is not possible yet.
    pub fn problem(&self) -> Option<String> {
        let url = self.url.trim();
        if url.is_empty() {
            return Some("Enter a repository URL".into());
        }
        let looks_ok = url.contains("://") || url.contains('@') || Path::new(url).is_dir();
        if !looks_ok {
            return Some("Use an https://, ssh:// or git@host:owner/repo URL".into());
        }
        let dest = self.dest()?;
        if dest.exists() {
            return Some(format!("{} already exists", crate::project::tilde(&dest)));
        }
        None
    }
}

/// The side-by-side diff of one file: HEAD against the editor or disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffView {
    pub path: PathBuf,
    /// Path relative to the repository, as the title shows it.
    pub rel: String,
    pub old: String,
    pub new: String,
    pub sbs: SideBySide,
    pub hunk: usize,
    /// Whether `old` came from HEAD (false: the file is new).
    pub tracked: bool,
}

impl DiffView {
    pub fn build(path: PathBuf, rel: String, old: Option<String>, new: String) -> Self {
        let tracked = old.is_some();
        let old = old.unwrap_or_default();
        let sbs = diff::side_by_side(&diff::split_keep(&old), &diff::split_keep(&new));
        Self {
            path,
            rel,
            old,
            new,
            sbs,
            hunk: 0,
            tracked,
        }
    }

    pub fn old_lines(&self) -> Vec<&str> {
        diff::split_keep(&self.old)
    }

    pub fn new_lines(&self) -> Vec<&str> {
        diff::split_keep(&self.new)
    }
}

impl AppState {
    /// Ask the app layer for a fresh repository snapshot.
    pub(crate) fn refresh_vcs(&mut self) {
        if let Some(root) = self.project.root.clone() {
            self.vcs.loading = true;
            self.effects.push(Command::VcsRefresh(root));
        }
    }

    fn vcs_root(&self) -> Option<PathBuf> {
        self.vcs
            .snapshot()
            .map(|s| s.workdir.clone())
            .or_else(|| self.project.root.clone())
    }

    pub(crate) fn vcs_loaded(&mut self, result: Result<RepoSnapshot, String>) {
        self.vcs.loading = false;
        if let Ok(snap) = &result {
            // Newly changed files start ticked; files no longer changed drop out.
            let now: BTreeSet<String> = snap.changes.iter().map(|c| c.path.clone()).collect();
            for p in now.difference(&self.vcs.known) {
                self.vcs.included.insert(p.clone());
            }
            self.vcs.included.retain(|p| now.contains(p));
            self.vcs.known = now;
            self.status.branch = snap.branch.clone();
            if self
                .vcs
                .selected_commit
                .is_some_and(|i| i >= snap.log.len())
            {
                self.vcs.selected_commit = None;
            }
        }
        self.vcs.repo = Some(result);
        self.apply_vcs_badges();
    }

    /// M / A / U letters after file names in the Project tree.
    pub(crate) fn apply_vcs_badges(&mut self) {
        let snap = self.vcs.snapshot().cloned();
        for node in &mut self.tree.nodes {
            node.vcs = None;
        }
        let Some(snap) = snap else { return };
        for c in &snap.changes {
            let badge = match c.kind {
                ChangeKind::Modified | ChangeKind::Conflicted => VcsBadge::Modified,
                ChangeKind::Added | ChangeKind::Renamed => VcsBadge::Added,
                ChangeKind::Untracked => VcsBadge::Untracked,
                ChangeKind::Deleted => continue,
            };
            let path = snap.workdir.join(&c.path);
            if let Some(id) = self.tree.find_path(&path)
                && self.tree.nodes[id].kind == NodeKind::File
            {
                self.tree.nodes[id].vcs = Some(badge);
            }
        }
    }

    pub(crate) fn vcs_action(&mut self, action: VcsAction) {
        // Cloning needs no open project.
        match action {
            VcsAction::CloneOpen => {
                let parent = crate::project::tilde(&self.default_project_parent());
                self.clone_dialog = Some(CloneDialog {
                    parent,
                    ..Default::default()
                });
                return;
            }
            VcsAction::CloneUrl(u) => {
                if let Some(c) = &mut self.clone_dialog {
                    c.url = u;
                    c.error = None;
                }
                return;
            }
            VcsAction::CloneParent(p) => {
                if let Some(c) = &mut self.clone_dialog {
                    c.parent = p;
                    c.error = None;
                }
                return;
            }
            VcsAction::CloneCancel => {
                if self
                    .clone_dialog
                    .as_ref()
                    .is_some_and(|c| c.running.is_none())
                {
                    self.clone_dialog = None;
                }
                return;
            }
            VcsAction::CloneStart => {
                let Some(c) = &mut self.clone_dialog else {
                    return;
                };
                if c.running.is_some() || c.problem().is_some() {
                    return;
                }
                let Some(dest) = c.dest() else { return };
                if let Some(parent) = dest.parent()
                    && let Err(e) = std::fs::create_dir_all(parent)
                {
                    c.error = Some(format!("Cannot create {}: {e}", parent.display()));
                    return;
                }
                c.running = Some(dest.clone());
                let cmd = vcs::clone_cmd(&c.url, &dest);
                self.vcs.busy = Some("Cloning…".into());
                self.effects.push(Command::RunGit(cmd));
                return;
            }
            _ => {}
        }
        let Some(root) = self.vcs_root() else {
            return;
        };
        match action {
            VcsAction::Refresh => self.refresh_vcs(),
            VcsAction::SelectCommit(i) => self.vcs.selected_commit = Some(i),
            VcsAction::ToggleInclude(p) => {
                if !self.vcs.included.remove(&p) {
                    self.vcs.included.insert(p);
                }
            }
            VcsAction::IncludeAll(on) => {
                self.vcs.included = if on {
                    self.vcs.known.clone()
                } else {
                    BTreeSet::new()
                };
            }
            VcsAction::SetMessage(m) => self.vcs.message = m,
            VcsAction::ToggleAmend => {
                self.vcs.amend = !self.vcs.amend;
                // Amend starts from the last commit's message.
                if self.vcs.amend
                    && self.vcs.message.trim().is_empty()
                    && let Some(c) = self.vcs.snapshot().and_then(|s| s.log.first())
                {
                    self.vcs.message = c.message.clone();
                }
            }
            VcsAction::ToggleSignOff => self.vcs.sign_off = !self.vcs.sign_off,
            VcsAction::ToggleHooks => self.vcs.run_hooks = !self.vcs.run_hooks,
            VcsAction::Commit | VcsAction::CommitAndPush => {
                let push = action == VcsAction::CommitAndPush;
                self.start_commit(root, push);
            }
            VcsAction::Checkout(branch) => {
                if !self.save_before_git() {
                    return;
                }
                match vcs::checkout(&root, &branch) {
                    Ok(()) => {
                        self.report(format!("Switched to {branch}"), false);
                        self.reload_open_tabs_from_disk();
                        self.after_repo_change();
                    }
                    Err(e) => self.report(e, true),
                }
            }
            VcsAction::NewBranch(name) => {
                let name = name.trim().to_owned();
                if name.is_empty() || name.contains(char::is_whitespace) {
                    self.report("Branch names cannot be empty or contain spaces", true);
                    return;
                }
                match vcs::create_branch(&root, &name) {
                    Ok(()) => {
                        self.report(format!("Created and switched to {name}"), false);
                        self.after_repo_change();
                    }
                    Err(e) => self.report(e, true),
                }
            }
            VcsAction::Fetch => self.run_git(vcs::fetch_cmd(&root)),
            VcsAction::Pull => {
                if !self.save_before_git() {
                    return;
                }
                self.run_git(vcs::pull_cmd(&root));
            }
            VcsAction::Push => {
                let Some(s) = self.vcs.snapshot() else { return };
                let cmd = vcs::push_cmd(&root, &s.branch, s.upstream.is_some());
                self.run_git(cmd);
            }
            VcsAction::Rollback(rel) => self.vcs.pending_rollback = Some(rel),
            VcsAction::ConfirmRollback(false) => self.vcs.pending_rollback = None,
            VcsAction::ConfirmRollback(true) => {
                let Some(rel) = self.vcs.pending_rollback.take() else {
                    return;
                };
                self.rollback(&root, rel);
            }
            VcsAction::ShowDiff(rel) => {
                let path = root.join(&rel);
                self.open_diff(path, rel, &root);
            }
            VcsAction::OpenChange(rel) => {
                let path = root.join(&rel);
                if path.is_file() {
                    self.open_file(&path);
                }
            }
            VcsAction::CloneOpen
            | VcsAction::CloneUrl(_)
            | VcsAction::CloneParent(_)
            | VcsAction::CloneStart
            | VcsAction::CloneCancel => unreachable!("handled above"),
            VcsAction::Tab(t) => self.vcs.tab = t,
            VcsAction::StashMessage(m) => self.vcs.stash_message = m,
            VcsAction::ToggleStashUntracked => {
                self.vcs.stash_untracked = !self.vcs.stash_untracked;
            }
            VcsAction::StashSave => {
                if !self.save_before_git() {
                    return;
                }
                match vcs::stash_save(&root, &self.vcs.stash_message, self.vcs.stash_untracked) {
                    Ok(summary) => {
                        self.vcs.stash_message.clear();
                        self.report(format!("Stashed: {summary}"), false);
                        self.reload_open_tabs_from_disk();
                        self.after_repo_change();
                    }
                    Err(e) => self.report(e, true),
                }
            }
            VcsAction::StashApply(i) | VcsAction::StashPop(i) => {
                let pop = matches!(action, VcsAction::StashPop(_));
                if !self.save_before_git() {
                    return;
                }
                match vcs::stash_apply(&root, i, pop) {
                    Ok(()) => {
                        let verb = if pop { "Popped" } else { "Applied" };
                        self.report(format!("{verb} stash@{{{i}}}"), false);
                        self.reload_open_tabs_from_disk();
                        self.after_repo_change();
                    }
                    Err(e) => self.report(format!("Cannot apply stash@{{{i}}}: {e}"), true),
                }
            }
            VcsAction::StashDrop(i) => self.vcs.pending_stash_drop = Some(i),
            VcsAction::ConfirmStashDrop(false) => self.vcs.pending_stash_drop = None,
            VcsAction::ConfirmStashDrop(true) => {
                let Some(i) = self.vcs.pending_stash_drop.take() else {
                    return;
                };
                match vcs::stash_drop(&root, i) {
                    Ok(()) => {
                        self.report(format!("Dropped stash@{{{i}}}"), false);
                        self.refresh_vcs();
                    }
                    Err(e) => self.report(e, true),
                }
            }
            VcsAction::RemoteName(n) => self.vcs.remote_name = n,
            VcsAction::RemoteUrl(u) => self.vcs.remote_url = u,
            VcsAction::RemoteEdit(name) => {
                if let Some(r) = self
                    .vcs
                    .snapshot()
                    .and_then(|s| s.remotes.iter().find(|r| r.name == name))
                {
                    self.vcs.remote_url = r.url.clone();
                    self.vcs.remote_name = name;
                }
            }
            VcsAction::RemoteSave => {
                let name = self.vcs.remote_name.trim().to_owned();
                let url = self.vcs.remote_url.trim().to_owned();
                let exists = self
                    .vcs
                    .snapshot()
                    .is_some_and(|s| s.remotes.iter().any(|r| r.name == name));
                let r = if exists {
                    vcs::remote_set_url(&root, &name, &url)
                } else {
                    vcs::remote_add(&root, &name, &url)
                };
                match r {
                    Ok(()) => {
                        let verb = if exists { "Updated" } else { "Added" };
                        self.report(format!("{verb} remote {name}"), false);
                        self.vcs.remote_name.clear();
                        self.vcs.remote_url.clear();
                        self.refresh_vcs();
                    }
                    Err(e) => self.report(e, true),
                }
            }
            VcsAction::RemoteRemove(name) => match vcs::remote_remove(&root, &name) {
                Ok(()) => {
                    self.report(format!("Removed remote {name}"), false);
                    self.refresh_vcs();
                }
                Err(e) => self.report(e, true),
            },
            VcsAction::FetchRemote(name) => self.run_git(vcs::fetch_remote_cmd(&root, &name)),
        }
    }

    fn rollback(&mut self, root: &Path, rel: String) {
        match vcs::rollback(root, &rel) {
            Ok(()) => {
                self.report(format!("Rolled back {rel}"), false);
                let path = root.join(&rel);
                self.reload_tabs_matching(&path);
                self.after_repo_change();
            }
            Err(e) => self.report(format!("Cannot roll back {rel}: {e}"), true),
        }
    }

    fn start_commit(&mut self, root: PathBuf, push: bool) {
        if self.vcs.busy.is_some() {
            return;
        }
        let Some(snap) = self.vcs.snapshot() else {
            self.report("Not a Git repository", true);
            return;
        };
        let request = CommitRequest {
            message: self.vcs.message.clone(),
            paths: self.vcs.included.iter().cloned().collect(),
            amend: self.vcs.amend,
            sign_off: self.vcs.sign_off,
        };
        if request.message.trim().is_empty() {
            self.report("Enter a commit message", true);
            return;
        }
        if request.paths.is_empty() && !request.amend {
            self.report("Select at least one file to commit", true);
            return;
        }
        let push = push.then(|| vcs::push_cmd(&root, &snap.branch, snap.upstream.is_some()));
        // Commit what the editors show, as IntelliJ does.
        if !self.save_before_git() {
            return;
        }
        self.vcs.busy = Some(if push.is_some() {
            "Committing and pushing…".into()
        } else {
            "Committing…".into()
        });
        self.effects.push(Command::VcsCommit {
            root,
            request,
            hooks: self.vcs.run_hooks,
            push,
        });
    }

    pub(crate) fn vcs_committed(&mut self, result: Result<String, String>) {
        self.vcs.busy = None;
        match result {
            Ok(summary) => {
                self.vcs.message.clear();
                self.vcs.amend = false;
                self.report(summary, false);
            }
            Err(e) => self.report(e, true),
        }
        self.after_repo_change();
    }

    fn run_git(&mut self, cmd: GitCli) {
        if self.vcs.busy.is_some() {
            return;
        }
        self.vcs.busy = Some(format!("{}…", cmd.title));
        self.effects.push(Command::RunGit(cmd));
    }

    pub(crate) fn git_finished(&mut self, title: String, ok: bool, output: String) {
        self.vcs.busy = None;
        if title == "Clone" {
            let last = output
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            let Some(c) = &mut self.clone_dialog else {
                return;
            };
            let dest = c.running.take();
            match (ok, dest) {
                (true, Some(dest)) => {
                    self.clone_dialog = None;
                    if let Some(e) = self.apply_inner(Command::OpenProject(dest)) {
                        self.effects.push(e);
                    }
                }
                _ => c.error = Some(format!("Clone failed: {last}")),
            }
            return;
        }
        self.vcs.last_output = output.clone();
        let last = output
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        if ok {
            self.report(format!("{title} finished"), false);
        } else {
            self.report(format!("{title} failed: {last}"), true);
        }
        if ok && title == "Pull" {
            self.reload_open_tabs_from_disk();
        }
        self.after_repo_change();
    }

    fn after_repo_change(&mut self) {
        self.reload_tree_pub();
        self.refresh_vcs();
    }

    /// Save every modified editor (tidied as a normal save is) before a Git
    /// operation reads or rewrites the files. `false` when one could not be
    /// saved (already reported): the operation must not run, or a checkout
    /// would keep stale text that a later save writes over the new branch.
    fn save_before_git(&mut self) -> bool {
        self.save_all_pub()
    }

    /// Re-read clean tabs whose files a checkout or pull changed.
    fn reload_open_tabs_from_disk(&mut self) {
        let paths: Vec<PathBuf> = self.editors.iter().filter_map(|t| t.path.clone()).collect();
        for p in paths {
            self.reload_tabs_matching(&p);
        }
    }

    fn reload_tabs_matching(&mut self, path: &Path) {
        if let Some(i) = self
            .editors
            .iter()
            .position(|t| t.path.as_deref() == Some(path) && !t.buffer.is_dirty())
        {
            match std::fs::read_to_string(path) {
                Ok(text) if *self.editors[i].buffer.rope() != text.as_str() => {
                    let tab = &mut self.editors[i];
                    tab.buffer.replace_all(&text);
                    tab.buffer.mark_saved();
                    tab.sync_syntax();
                }
                Ok(_) => {}
                // Deleted by the checkout: close it.
                Err(_) => self.close_tab_pub(i),
            }
        }
    }

    /// Open the Diff window for `path` (HEAD vs the editor or disk).
    pub(crate) fn open_diff(&mut self, path: PathBuf, rel: String, repo_root: &Path) {
        let new = self
            .editors
            .iter()
            .find(|t| t.path.as_deref() == Some(path.as_path()))
            .map(|t| t.buffer.rope().to_string())
            .or_else(|| std::fs::read_to_string(&path).ok())
            .unwrap_or_default();
        let old = vcs::head_text(repo_root, &rel);
        self.diff = Some(DiffView::build(path, rel, old, new));
        self.dialog = Some(WindowId::Diff);
    }

    /// Ctrl+D / VCS › Compare with HEAD on the active editor.
    pub(crate) fn diff_active_tab(&mut self) -> bool {
        let Some(path) = self.active_tab().and_then(|t| t.path.clone()) else {
            self.report("Open a file to compare it with HEAD", true);
            return false;
        };
        let Some(repo) = vcs::open(&path) else {
            self.report("This file is not in a Git repository", true);
            return false;
        };
        let Some(workdir) = repo.workdir().map(Path::to_path_buf) else {
            return false;
        };
        let rel = path
            .strip_prefix(&workdir)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        self.open_diff(path, rel, &workdir);
        true
    }

    pub(crate) fn diff_action(&mut self, action: DiffAction) {
        let Some(d) = &mut self.diff else { return };
        let n = d.sbs.hunks.len();
        match action {
            DiffAction::Next if n > 0 => d.hunk = (d.hunk + 1) % n,
            DiffAction::Prev if n > 0 => d.hunk = (d.hunk + n - 1) % n,
            DiffAction::Next | DiffAction::Prev => {}
            DiffAction::RevertHunk(i) => {
                let Some(h) = d.sbs.hunks.get(i).cloned() else {
                    return;
                };
                let text = diff::revert_hunk(&d.old_lines(), &d.new_lines(), &h);
                let path = d.path.clone();
                self.write_reverted(&path, text);
            }
            DiffAction::RevertAll => {
                if !d.tracked {
                    self.report(
                        "New file: use Rollback in the Git window to remove it",
                        true,
                    );
                    return;
                }
                let (path, text) = (d.path.clone(), d.old.clone());
                self.write_reverted(&path, text);
            }
            DiffAction::Close => {
                self.diff = None;
                if self.dialog == Some(WindowId::Diff) {
                    self.dialog = None;
                }
            }
        }
    }

    /// Put reverted text in the open editor (undoable) or on disk.
    fn write_reverted(&mut self, path: &Path, text: String) {
        if let Some(tab) = self
            .editors
            .iter_mut()
            .find(|t| t.path.as_deref() == Some(path))
        {
            tab.buffer.replace_all(&text);
            tab.sync_syntax();
        } else if let Err(e) = std::fs::write(path, &text) {
            self.report(format!("Cannot write {}: {e}", path.display()), true);
            return;
        }
        if let Some(d) = &mut self.diff {
            let hunk = d.hunk;
            let old = std::mem::take(&mut d.old);
            *d = DiffView::build(
                d.path.clone(),
                d.rel.clone(),
                d.tracked.then_some(old),
                text,
            );
            d.hunk = hunk.min(d.sbs.hunks.len().saturating_sub(1));
        }
        self.report("Reverted change", false);
        self.refresh_vcs();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::FileAction;

    /// Run the effects the app layer would (snapshot and commit) inline.
    fn pump(s: &mut AppState, fx: Vec<Command>) {
        for c in fx {
            let next = match c {
                Command::VcsRefresh(root) => s.apply(Command::VcsLoaded(Box::new(vcs::snapshot(
                    &root, LOG_LIMIT,
                )))),
                Command::VcsCommit { root, request, .. } => {
                    s.apply(Command::VcsCommitted(vcs::commit(&root, &request)))
                }
                Command::RunGit(cli) => {
                    let out = crate::lsp::tool_command("git")
                        .args(&cli.args)
                        .current_dir(&cli.cwd)
                        .env("GIT_TERMINAL_PROMPT", "0")
                        .output()
                        .unwrap();
                    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                    text.push_str(&String::from_utf8_lossy(&out.stderr));
                    s.apply(Command::GitFinished {
                        title: cli.title.to_owned(),
                        ok: out.status.success(),
                        output: text,
                    })
                }
                _ => Vec::new(),
            };
            pump(s, next);
        }
    }

    fn apply(s: &mut AppState, c: Command) {
        let fx = s.apply(c);
        pump(s, fx);
    }

    #[test]
    fn a_failed_save_cancels_a_checkout() {
        let dir = std::env::temp_dir().join(format!("daedalus-gitsave-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let repo = git2::Repository::init(&dir).unwrap();
        let mut cfg = repo.config().unwrap();
        cfg.set_str("user.name", "Test User").unwrap();
        cfg.set_str("user.email", "test@example.invalid").unwrap();
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        let mut s = AppState::default();
        apply(&mut s, Command::OpenProject(dir.clone()));
        apply(
            &mut s,
            Command::Vcs(VcsAction::SetMessage("Initial".into())),
        );
        apply(&mut s, Command::Vcs(VcsAction::Commit));
        let head = |r: &git2::Repository| r.head().unwrap().shorthand().unwrap().to_owned();
        let start = head(&repo);
        let commit = repo.head().unwrap().peel_to_commit().unwrap();
        repo.branch("other", &commit, false).unwrap();

        // An editor whose folder is gone cannot be saved.
        let gone = dir.join("gone/b.txt");
        let mut tab =
            crate::state::EditorTab::new("b.txt", Some(gone), crate::TextBuffer::from_text("x"));
        tab.buffer.insert(0, "y");
        s.editors.push(tab);
        apply(&mut s, Command::Vcs(VcsAction::Checkout("other".into())));
        assert!(s.status.error, "{}", s.status.activity);
        assert_eq!(head(&repo), start, "the checkout must not run");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn badges_commit_diff_and_revert_through_commands() {
        let dir = std::env::temp_dir().join(format!("daedalus-gitui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let repo = git2::Repository::init(&dir).unwrap();
        let mut cfg = repo.config().unwrap();
        cfg.set_str("user.name", "Test User").unwrap();
        cfg.set_str("user.email", "test@example.invalid").unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"m\"\n").unwrap();
        let main = "fn carve() {\n    recurse();\n}\n\nfn main() {}\n";
        std::fs::write(dir.join("src/main.rs"), main).unwrap();

        let mut s = AppState::default();
        apply(&mut s, Command::OpenProject(dir.clone()));
        let root = s.project.root.clone().unwrap();
        let snap = s.vcs.snapshot().expect("snapshot loaded");
        assert_eq!(snap.changes.len(), 2, "both files untracked");
        assert_eq!(s.vcs.included.len(), 2, "new changes start ticked");
        let cargo = s.tree.find_path(&root.join("Cargo.toml")).unwrap();
        assert_eq!(s.tree.nodes[cargo].vcs, Some(VcsBadge::Untracked));

        // Commit everything.
        apply(
            &mut s,
            Command::Vcs(VcsAction::SetMessage("Initial maze generator".into())),
        );
        apply(&mut s, Command::Vcs(VcsAction::Commit));
        assert!(!s.status.error, "{}", s.status.activity);
        let snap = s.vcs.snapshot().unwrap();
        assert!(snap.changes.is_empty() && snap.log.len() == 1);
        assert!(s.vcs.message.is_empty(), "message clears after commit");
        assert_eq!(
            s.tree.nodes[s.tree.find_path(&root.join("Cargo.toml")).unwrap()].vcs,
            None
        );

        // Edit in the editor (unsaved) and compare with HEAD.
        let path = root.join("src/main.rs");
        apply(&mut s, Command::OpenFile(path.clone()));
        let edited =
            "fn carve() {\n    let rng = 1;\n    stack(rng);\n}\n\nfn main() { carve(); }\n";
        s.editors[s.active_editor.unwrap()]
            .buffer
            .replace_all(edited);
        apply(&mut s, Command::CompareWithHead);
        assert_eq!(s.dialog, Some(WindowId::Diff));
        let d = s.diff.as_ref().unwrap();
        assert_eq!(d.rel, "src/main.rs");
        assert_eq!(d.sbs.hunks.len(), 2);
        assert_eq!((d.sbs.added, d.sbs.removed), (3, 2));

        // Revert the second hunk only: the first edit survives in the buffer.
        apply(&mut s, Command::Diff(DiffAction::Next));
        apply(&mut s, Command::Diff(DiffAction::RevertHunk(1)));
        let text = s.active_tab().unwrap().buffer.rope().to_string();
        assert_eq!(
            text,
            "fn carve() {\n    let rng = 1;\n    stack(rng);\n}\n\nfn main() {}\n"
        );
        assert_eq!(s.diff.as_ref().unwrap().sbs.hunks.len(), 1);
        // Undo brings the reverted edit back (revert is one undo step).
        apply(&mut s, Command::Edit(crate::command::EditorAction::Undo));
        assert_eq!(s.active_tab().unwrap().buffer.rope().to_string(), edited);
        apply(&mut s, Command::Diff(DiffAction::Close));
        assert!(s.diff.is_none() && s.dialog.is_none());

        // Save → modified badge; rollback asks, then restores from HEAD.
        apply(&mut s, Command::Save);
        let n = s.tree.find_path(&path).unwrap();
        assert_eq!(s.tree.nodes[n].vcs, Some(VcsBadge::Modified));
        apply(
            &mut s,
            Command::Vcs(VcsAction::Rollback("src/main.rs".into())),
        );
        assert_eq!(s.vcs.pending_rollback.as_deref(), Some("src/main.rs"));
        apply(&mut s, Command::Vcs(VcsAction::ConfirmRollback(true)));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), main);
        assert_eq!(
            s.active_tab().unwrap().buffer.rope().to_string(),
            main,
            "tab reloads"
        );

        // A new file made from the tree shows up as untracked.
        s.selected_node = s.tree.find_path(&root.join("src"));
        apply(&mut s, Command::Files(FileAction::NewFile));
        apply(&mut s, Command::FilePromptInput("grid.rs".into()));
        apply(&mut s, Command::FilePromptConfirm);
        apply(&mut s, Command::Save);
        let snap = s.vcs.snapshot().unwrap();
        assert_eq!(snap.changes[0].path, "src/grid.rs");
        assert_eq!(snap.changes[0].kind, vcs::ChangeKind::Untracked);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn clone_from_a_local_repository_opens_it() {
        let base = std::env::temp_dir().join(format!("daedalus-clone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("upstream/maze");
        std::fs::create_dir_all(&src).unwrap();
        let repo = git2::Repository::init(&src).unwrap();
        let mut cfg = repo.config().unwrap();
        cfg.set_str("user.name", "Test User").unwrap();
        cfg.set_str("user.email", "test@example.invalid").unwrap();
        std::fs::write(src.join("Cargo.toml"), "[package]\nname = \"maze\"\n").unwrap();
        vcs::commit(
            &src,
            &CommitRequest {
                message: "Initial".into(),
                paths: vec!["Cargo.toml".into()],
                ..Default::default()
            },
        )
        .unwrap();

        let mut s = AppState::default();
        apply(&mut s, Command::Vcs(VcsAction::CloneOpen));
        assert!(s.clone_dialog.is_some());
        apply(
            &mut s,
            Command::Vcs(VcsAction::CloneUrl("not a url".into())),
        );
        assert!(s.clone_dialog.as_ref().unwrap().problem().is_some());
        apply(
            &mut s,
            Command::Vcs(VcsAction::CloneUrl(src.display().to_string())),
        );
        apply(
            &mut s,
            Command::Vcs(VcsAction::CloneParent(
                base.join("work").display().to_string(),
            )),
        );
        let dest = s.clone_dialog.as_ref().unwrap().dest().unwrap();
        assert_eq!(dest, base.join("work/maze"));
        assert_eq!(s.clone_dialog.as_ref().unwrap().problem(), None);
        apply(&mut s, Command::Vcs(VcsAction::CloneStart));
        assert!(
            s.clone_dialog.is_none(),
            "closes when done: {:?}",
            s.clone_dialog
        );
        assert!(dest.join("Cargo.toml").is_file());
        assert_eq!(s.project.name, "maze");
        assert_eq!(s.vcs.snapshot().unwrap().log[0].summary, "Initial");

        // Cloning again into the same place is refused before running git.
        apply(&mut s, Command::Vcs(VcsAction::CloneOpen));
        apply(
            &mut s,
            Command::Vcs(VcsAction::CloneUrl(src.display().to_string())),
        );
        apply(
            &mut s,
            Command::Vcs(VcsAction::CloneParent(
                base.join("work").display().to_string(),
            )),
        );
        assert!(
            s.clone_dialog
                .as_ref()
                .unwrap()
                .problem()
                .unwrap()
                .contains("already exists")
        );
        let _ = std::fs::remove_dir_all(base);
    }
}
