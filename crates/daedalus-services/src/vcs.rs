//! Git through libgit2 (`git2`): status, log, branches, commit and file
//! contents at HEAD. Network operations (fetch, pull, push, clone) run the
//! `git` CLI instead, so the user's credential helpers and SSH agent apply.

use std::path::{Path, PathBuf};

use git2::{BranchType, Repository, Sort, Status, StatusOptions};

/// What happened to a file, relative to HEAD (staged and unstaged merged).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChangeKind {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Conflicted,
}

impl ChangeKind {
    pub fn letter(self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Untracked => "U",
            Self::Conflicted => "C",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    /// Relative to the repository work tree, with `/` separators.
    pub path: String,
    pub kind: ChangeKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitInfo {
    pub id: String,
    pub short: String,
    pub summary: String,
    pub message: String,
    pub author: String,
    /// Seconds since the Unix epoch.
    pub time: i64,
    /// Branch names pointing at this commit.
    pub refs: Vec<String>,
    pub parents: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoSnapshot {
    pub workdir: PathBuf,
    /// Current branch, or a short commit id when detached.
    pub branch: String,
    pub detached: bool,
    pub branches: Vec<String>,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub changes: Vec<FileChange>,
    pub log: Vec<CommitInfo>,
    /// `user.name <user.email>` from git config, if set.
    pub identity: Option<String>,
    /// `git stash list`, newest first (`stash@{0}`).
    pub stashes: Vec<StashEntry>,
    pub remotes: Vec<RemoteInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StashEntry {
    /// Position in the stash list (`stash@{index}`).
    pub index: usize,
    /// "WIP on main: 1a2b3c4 summary" or the message given.
    pub message: String,
    pub short: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
    /// Only when it differs from `url`.
    pub push_url: Option<String>,
}

fn err(e: git2::Error) -> String {
    e.message().to_owned()
}

/// Open the repository containing `path`, if any.
pub fn open(path: &Path) -> Option<Repository> {
    Repository::discover(path).ok().filter(|r| !r.is_bare())
}

fn kind_of(s: Status) -> Option<ChangeKind> {
    Some(if s.is_conflicted() {
        ChangeKind::Conflicted
    } else if s.intersects(Status::INDEX_RENAMED | Status::WT_RENAMED) {
        ChangeKind::Renamed
    } else if s.contains(Status::INDEX_NEW) {
        ChangeKind::Added
    } else if s.intersects(Status::INDEX_DELETED | Status::WT_DELETED) {
        ChangeKind::Deleted
    } else if s.intersects(
        Status::INDEX_MODIFIED
            | Status::WT_MODIFIED
            | Status::INDEX_TYPECHANGE
            | Status::WT_TYPECHANGE,
    ) {
        ChangeKind::Modified
    } else if s.contains(Status::WT_NEW) {
        ChangeKind::Untracked
    } else {
        return None;
    })
}

pub fn changes(repo: &Repository) -> Result<Vec<FileChange>, String> {
    let mut opts = StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .renames_head_to_index(true);
    let statuses = repo.statuses(Some(&mut opts)).map_err(err)?;
    let mut out: Vec<FileChange> = statuses
        .iter()
        .filter_map(|e| {
            let kind = kind_of(e.status())?;
            let path = e
                .head_to_index()
                .and_then(|d| d.new_file().path().map(Path::to_path_buf))
                .or_else(|| e.path().map(PathBuf::from))?;
            Some(FileChange {
                path: path.to_string_lossy().replace('\\', "/"),
                kind,
            })
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    Ok(out)
}

/// Commits reachable from every local branch (and HEAD), newest first.
pub fn log(repo: &Repository, limit: usize) -> Result<Vec<CommitInfo>, String> {
    let mut walk = repo.revwalk().map_err(err)?;
    walk.set_sorting(Sort::TIME | Sort::TOPOLOGICAL)
        .map_err(err)?;
    if walk.push_head().is_err() {
        return Ok(Vec::new()); // unborn branch: no commits yet
    }
    let _ = walk.push_glob("refs/heads/*");
    let mut refs: std::collections::HashMap<git2::Oid, Vec<String>> = Default::default();
    if let Ok(branches) = repo.branches(Some(BranchType::Local)) {
        for (b, _) in branches.flatten() {
            if let (Ok(Some(name)), Some(oid)) = (b.name(), b.get().target()) {
                refs.entry(oid).or_default().push(name.to_owned());
            }
        }
    }
    let mut out = Vec::new();
    for oid in walk.take(limit) {
        let oid = oid.map_err(err)?;
        let c = repo.find_commit(oid).map_err(err)?;
        let id = oid.to_string();
        out.push(CommitInfo {
            short: id[..7.min(id.len())].to_owned(),
            id,
            summary: c.summary().unwrap_or("").to_owned(),
            message: c.message().unwrap_or("").trim_end().to_owned(),
            author: c.author().name().unwrap_or("").to_owned(),
            time: c.time().seconds(),
            refs: refs.remove(&oid).unwrap_or_default(),
            parents: c.parent_count(),
        });
    }
    Ok(out)
}

/// Everything the Git tool window shows.
pub fn snapshot(path: &Path, log_limit: usize) -> Result<RepoSnapshot, String> {
    let mut repo = open(path).ok_or("Not a Git repository")?;
    let workdir = repo.workdir().ok_or("Bare repository")?.to_path_buf();
    let mut s = RepoSnapshot {
        workdir,
        ..Default::default()
    };
    match repo.head() {
        Ok(head) if head.is_branch() => s.branch = head.shorthand().unwrap_or("").to_owned(),
        Ok(head) => {
            s.detached = true;
            s.branch = head
                .target()
                .map(|o| o.to_string()[..7].to_owned())
                .unwrap_or_default();
        }
        // Unborn: HEAD names a branch with no commits yet.
        Err(_) => {
            s.branch = repo
                .find_reference("HEAD")
                .ok()
                .and_then(|r| r.symbolic_target().map(str::to_owned))
                .map(|t| t.trim_start_matches("refs/heads/").to_owned())
                .unwrap_or_else(|| "main".into());
        }
    }
    if let Ok(branches) = repo.branches(Some(BranchType::Local)) {
        s.branches = branches
            .flatten()
            .filter_map(|(b, _)| b.name().ok().flatten().map(str::to_owned))
            .collect();
        s.branches.sort();
    }
    if !s.detached
        && let Ok(local) = repo.find_branch(&s.branch, BranchType::Local)
        && let Ok(up) = local.upstream()
    {
        s.upstream = up.name().ok().flatten().map(str::to_owned);
        if let (Some(a), Some(b)) = (local.get().target(), up.get().target())
            && let Ok((ahead, behind)) = repo.graph_ahead_behind(a, b)
        {
            s.ahead = ahead;
            s.behind = behind;
        }
    }
    s.changes = changes(&repo)?;
    s.log = log(&repo, log_limit)?;
    if let Ok(cfg) = repo.config() {
        let name = cfg.get_string("user.name").ok();
        let email = cfg.get_string("user.email").ok();
        s.identity = match (name, email) {
            (Some(n), Some(e)) => Some(format!("{n} <{e}>")),
            (Some(n), None) => Some(n),
            _ => None,
        };
    }
    s.remotes = remotes(&repo);
    s.stashes = stashes(&mut repo);
    Ok(s)
}

fn remotes(repo: &Repository) -> Vec<RemoteInfo> {
    let Ok(names) = repo.remotes() else {
        return Vec::new();
    };
    let mut out: Vec<RemoteInfo> = names
        .iter()
        .flatten()
        .filter_map(|n| {
            let r = repo.find_remote(n).ok()?;
            let url = r.url().unwrap_or("").to_owned();
            let push_url = r.pushurl().map(str::to_owned).filter(|p| *p != url);
            Some(RemoteInfo {
                name: n.to_owned(),
                url,
                push_url,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn stashes(repo: &mut Repository) -> Vec<StashEntry> {
    let mut out = Vec::new();
    let _ = repo.stash_foreach(|index, message, oid| {
        out.push(StashEntry {
            index,
            message: message.to_owned(),
            short: oid.to_string()[..7].to_owned(),
        });
        true
    });
    out
}

/// `git stash push [-u] [-m message]`. Returns the stash's summary.
pub fn stash_save(path: &Path, message: &str, include_untracked: bool) -> Result<String, String> {
    let mut repo = open(path).ok_or("Not a Git repository")?;
    let sig = repo.signature().map_err(|_| {
        "Set your Git identity first: git config --global user.name \"Your Name\" and user.email"
            .to_owned()
    })?;
    let mut flags = git2::StashFlags::DEFAULT;
    if include_untracked {
        flags |= git2::StashFlags::INCLUDE_UNTRACKED;
    }
    let msg = message.trim();
    repo.stash_save(&sig, if msg.is_empty() { "" } else { msg }, Some(flags))
        .map_err(|e| {
            if e.code() == git2::ErrorCode::NotFound {
                "No local changes to stash".to_owned()
            } else {
                err(e)
            }
        })?;
    Ok(stashes(&mut repo)
        .first()
        .map(|s| s.message.clone())
        .unwrap_or_default())
}

/// Apply `stash@{index}` to the work tree; `pop` also drops it.
/// Refuses (keeping the stash) when it would overwrite local changes.
pub fn stash_apply(path: &Path, index: usize, pop: bool) -> Result<(), String> {
    let mut repo = open(path).ok_or("Not a Git repository")?;
    let mut opts = git2::StashApplyOptions::new();
    opts.reinstantiate_index();
    let r = if pop {
        repo.stash_pop(index, Some(&mut opts))
    } else {
        repo.stash_apply(index, Some(&mut opts))
    };
    r.map_err(|e| match e.code() {
        git2::ErrorCode::Conflict => {
            "Local changes would be overwritten: commit or stash them first".to_owned()
        }
        _ => err(e),
    })
}

/// `git stash drop stash@{index}`.
pub fn stash_drop(path: &Path, index: usize) -> Result<(), String> {
    let mut repo = open(path).ok_or("Not a Git repository")?;
    repo.stash_drop(index).map_err(err)
}

/// Is `name` usable as a remote name?
pub fn valid_remote_name(name: &str) -> bool {
    !name.is_empty() && git2::Remote::is_valid_name(name)
}

/// `git remote add <name> <url>`.
pub fn remote_add(path: &Path, name: &str, url: &str) -> Result<(), String> {
    let repo = open(path).ok_or("Not a Git repository")?;
    if !valid_remote_name(name) {
        return Err(format!("'{name}' is not a valid remote name"));
    }
    if url.trim().is_empty() {
        return Err("Enter the remote's URL".into());
    }
    repo.remote(name, url.trim()).map(|_| ()).map_err(err)
}

/// `git remote set-url <name> <url>`.
pub fn remote_set_url(path: &Path, name: &str, url: &str) -> Result<(), String> {
    let repo = open(path).ok_or("Not a Git repository")?;
    if url.trim().is_empty() {
        return Err("Enter the remote's URL".into());
    }
    repo.remote_set_url(name, url.trim()).map_err(err)
}

/// `git remote remove <name>` (also deletes its remote-tracking branches).
pub fn remote_remove(path: &Path, name: &str) -> Result<(), String> {
    let repo = open(path).ok_or("Not a Git repository")?;
    repo.remote_delete(name).map_err(err)
}

/// File contents at HEAD (`None`: new file, or no commits yet).
pub fn head_text(repo_root: &Path, rel: &str) -> Option<String> {
    let repo = open(repo_root)?;
    let tree = repo.head().ok()?.peel_to_tree().ok()?;
    let entry = tree.get_path(Path::new(rel)).ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    if blob.is_binary() {
        return None;
    }
    Some(String::from_utf8_lossy(blob.content()).into_owned())
}

/// Options of the Commit button.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitRequest {
    pub message: String,
    /// Work-tree-relative paths to include; everything else stays as it is.
    pub paths: Vec<String>,
    pub amend: bool,
    pub sign_off: bool,
}

/// Stage `paths` and commit them. Returns the new commit's short id.
pub fn commit(path: &Path, req: &CommitRequest) -> Result<String, String> {
    let repo = open(path).ok_or("Not a Git repository")?;
    let workdir = repo.workdir().ok_or("Bare repository")?.to_path_buf();
    let mut message = req.message.trim().to_owned();
    if message.is_empty() {
        return Err("Enter a commit message".into());
    }
    if req.paths.is_empty() && !req.amend {
        return Err("Select at least one file to commit".into());
    }
    let sig = repo
        .signature()
        .map_err(|_| "Set your Git identity first: git config --global user.name \"Your Name\" and user.email".to_owned())?;
    if req.sign_off {
        let line = format!(
            "Signed-off-by: {} <{}>",
            sig.name().unwrap_or(""),
            sig.email().unwrap_or("")
        );
        if !message.contains(&line) {
            message.push_str("\n\n");
            message.push_str(&line);
        }
    }
    let mut index = repo.index().map_err(err)?;
    for p in &req.paths {
        if workdir.join(p).exists() {
            index.add_path(Path::new(p)).map_err(err)?;
        } else {
            index.remove_path(Path::new(p)).map_err(err)?;
        }
    }
    index.write().map_err(err)?;
    let tree = repo
        .find_tree(index.write_tree().map_err(err)?)
        .map_err(err)?;
    let head = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
    let oid = if req.amend {
        let head = head.ok_or("Nothing to amend: no commits yet")?;
        head.amend(
            Some("HEAD"),
            None,
            Some(&sig),
            None,
            Some(&message),
            Some(&tree),
        )
        .map_err(err)?
    } else {
        let parents: Vec<&git2::Commit> = head.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, &message, &tree, &parents)
            .map_err(err)?
    };
    Ok(oid.to_string()[..7].to_owned())
}

/// Switch to a local branch (refuses when it would overwrite changes).
pub fn checkout(path: &Path, branch: &str) -> Result<(), String> {
    let repo = open(path).ok_or("Not a Git repository")?;
    let refname = format!("refs/heads/{branch}");
    let obj = repo.revparse_single(&refname).map_err(err)?;
    repo.checkout_tree(&obj, Some(git2::build::CheckoutBuilder::new().safe()))
        .map_err(|e| format!("Cannot switch to {branch}: {}", e.message()))?;
    repo.set_head(&refname).map_err(err)
}

/// Create a branch at HEAD and switch to it.
pub fn create_branch(path: &Path, name: &str) -> Result<(), String> {
    let repo = open(path).ok_or("Not a Git repository")?;
    let head = repo
        .head()
        .and_then(|h| h.peel_to_commit())
        .map_err(|_| "Commit something before creating a branch".to_owned())?;
    repo.branch(name, &head, false).map_err(err)?;
    checkout(path, name)
}

/// Throw away work-tree changes to `rel` (restore it from HEAD; untracked
/// files are deleted).
pub fn rollback(path: &Path, rel: &str) -> Result<(), String> {
    let repo = open(path).ok_or("Not a Git repository")?;
    let workdir = repo.workdir().ok_or("Bare repository")?.to_path_buf();
    let head = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
    let tracked = head
        .as_ref()
        .and_then(|c| c.tree().ok())
        .is_some_and(|t| t.get_path(Path::new(rel)).is_ok());
    if let Some(head) = head.as_ref().filter(|_| tracked) {
        // Unstage, then restore the work-tree file from HEAD.
        repo.reset_default(Some(head.as_object()), [rel])
            .map_err(err)?;
        let mut cb = git2::build::CheckoutBuilder::new();
        cb.force().update_index(true).path(rel);
        repo.checkout_head(Some(&mut cb)).map_err(err)
    } else {
        let mut index = repo.index().map_err(err)?;
        let _ = index.remove_path(Path::new(rel));
        index.write().map_err(err)?;
        let p = workdir.join(rel);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// `git init` in `dir`.
pub fn init(dir: &Path) -> Result<(), String> {
    Repository::init(dir).map(|_| ()).map_err(err)
}

/// A git CLI invocation for network operations (run by the app layer).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitCli {
    pub title: &'static str,
    pub cwd: PathBuf,
    pub args: Vec<String>,
}

pub fn fetch_cmd(root: &Path) -> GitCli {
    GitCli {
        title: "Fetch",
        cwd: root.to_path_buf(),
        args: vec!["fetch".into(), "--all".into(), "--prune".into()],
    }
}

/// `git fetch <remote> --prune`.
pub fn fetch_remote_cmd(root: &Path, remote: &str) -> GitCli {
    GitCli {
        title: "Fetch",
        cwd: root.to_path_buf(),
        args: vec!["fetch".into(), remote.into(), "--prune".into()],
    }
}

pub fn pull_cmd(root: &Path) -> GitCli {
    GitCli {
        title: "Pull",
        cwd: root.to_path_buf(),
        args: vec!["pull".into(), "--ff-only".into()],
    }
}

/// Push the current branch; sets the upstream when it has none.
pub fn push_cmd(root: &Path, branch: &str, has_upstream: bool) -> GitCli {
    let mut args = vec!["push".to_owned()];
    if !has_upstream {
        args.extend(["--set-upstream".into(), "origin".into(), branch.to_owned()]);
    }
    GitCli {
        title: "Push",
        cwd: root.to_path_buf(),
        args,
    }
}

pub fn clone_cmd(url: &str, dest: &Path) -> GitCli {
    GitCli {
        title: "Clone",
        cwd: dest.parent().unwrap_or(dest).to_path_buf(),
        // `--` ends the options: a pasted "URL" such as
        // `--upload-pack=<command>` is then a repository name, not a command.
        args: vec![
            "clone".into(),
            "--progress".into(),
            "--".into(),
            url.trim().to_owned(),
            dest.to_string_lossy().into_owned(),
        ],
    }
}

/// Folder name a clone of `url` gets: `…/maze.git` → `maze`.
pub fn repo_name(url: &str) -> String {
    url.trim()
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("")
        .trim_end_matches(".git")
        .to_owned()
}

/// Current branch from `.git/HEAD`: an instant answer for the status bar
/// and Welcome list before the libgit2 snapshot arrives.
pub fn read_git_branch(root: &Path) -> Option<String> {
    let head = std::fs::read_to_string(root.join(".git/HEAD")).ok()?;
    Some(match head.trim().strip_prefix("ref: refs/heads/") {
        Some(branch) => branch.to_owned(),
        None => head.trim().chars().take(7).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("daedalus-vcs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn repo_with_identity(name: &str) -> PathBuf {
        let d = tmp(name);
        let repo = Repository::init(&d).unwrap();
        let mut cfg = repo.config().unwrap();
        cfg.set_str("user.name", "Test User").unwrap();
        cfg.set_str("user.email", "test@example.invalid").unwrap();
        d
    }

    #[test]
    fn status_commit_log_and_head_text() {
        let d = repo_with_identity("flow");
        std::fs::write(d.join("a.txt"), "one\n").unwrap();
        let s = snapshot(&d, 50).unwrap();
        assert!(s.log.is_empty(), "unborn branch has no log");
        assert_eq!(
            s.changes,
            [FileChange {
                path: "a.txt".into(),
                kind: ChangeKind::Untracked
            }]
        );
        assert!(s.identity.as_deref().unwrap().starts_with("Test User"));

        let req = CommitRequest {
            message: "Initial maze generator".into(),
            paths: vec!["a.txt".into()],
            ..Default::default()
        };
        commit(&d, &req).unwrap();
        std::fs::write(d.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/b.rs"), "fn b() {}\n").unwrap();
        let s = snapshot(&d, 50).unwrap();
        assert_eq!(s.log.len(), 1);
        assert_eq!(s.log[0].summary, "Initial maze generator");
        assert_eq!(s.log[0].refs, std::slice::from_ref(&s.branch));
        let kinds: Vec<(&str, ChangeKind)> = s
            .changes
            .iter()
            .map(|c| (c.path.as_str(), c.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("a.txt", ChangeKind::Modified),
                ("src/b.rs", ChangeKind::Untracked)
            ]
        );
        assert_eq!(head_text(&d, "a.txt").as_deref(), Some("one\n"));
        assert_eq!(head_text(&d, "src/b.rs"), None);

        // Commit only one of the two changes, with sign-off.
        let req = CommitRequest {
            message: "Add b".into(),
            paths: vec!["src/b.rs".into()],
            sign_off: true,
            ..Default::default()
        };
        commit(&d, &req).unwrap();
        let s = snapshot(&d, 50).unwrap();
        assert_eq!(s.changes.len(), 1, "a.txt stays modified");
        assert!(
            s.log[0]
                .message
                .ends_with("Signed-off-by: Test User <test@example.invalid>")
        );

        // Amend rewrites the last commit's message.
        let req = CommitRequest {
            message: "Add b.rs".into(),
            amend: true,
            ..Default::default()
        };
        commit(&d, &req).unwrap();
        let s = snapshot(&d, 50).unwrap();
        assert_eq!(s.log.len(), 2);
        assert_eq!(s.log[0].summary, "Add b.rs");

        // Rollback restores from HEAD.
        rollback(&d, "a.txt").unwrap();
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "one\n");
        assert!(snapshot(&d, 5).unwrap().changes.is_empty());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn branches_and_errors() {
        let d = repo_with_identity("branches");
        assert!(create_branch(&d, "feature").is_err(), "no commits yet");
        std::fs::write(d.join("x"), "1").unwrap();
        commit(
            &d,
            &CommitRequest {
                message: "x".into(),
                paths: vec!["x".into()],
                ..Default::default()
            },
        )
        .unwrap();
        let main = snapshot(&d, 5).unwrap().branch;
        create_branch(&d, "feature/spool").unwrap();
        let s = snapshot(&d, 5).unwrap();
        assert_eq!(s.branch, "feature/spool");
        assert!(s.branches.contains(&main));
        checkout(&d, &main).unwrap();
        assert_eq!(snapshot(&d, 5).unwrap().branch, main);
        assert!(
            commit(
                &d,
                &CommitRequest {
                    message: " ".into(),
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert!(snapshot(&tmp("plain"), 5).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cli_commands() {
        assert_eq!(repo_name("git@github.com:me/maze.git"), "maze");
        assert_eq!(repo_name("https://example.com/a/ariadne/"), "ariadne");
        let p = push_cmd(Path::new("/r"), "main", false);
        assert_eq!(p.args, ["push", "--set-upstream", "origin", "main"]);
        assert_eq!(push_cmd(Path::new("/r"), "main", true).args, ["push"]);
        let c = clone_cmd("https://x/y.git", Path::new("/dev/y"));
        assert_eq!(c.cwd, Path::new("/dev"));
        // A URL is never read as an option (`--upload-pack=…` runs a command).
        let c = clone_cmd("--upload-pack=touch /tmp/x", Path::new("/dev/y"));
        assert_eq!(c.args[..3], ["clone", "--progress", "--"]);
    }

    #[test]
    fn stash_save_apply_pop_drop() {
        let d = repo_with_identity("stash");
        std::fs::write(d.join("a.txt"), "one\n").unwrap();
        commit(
            &d,
            &CommitRequest {
                message: "first".into(),
                paths: vec!["a.txt".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            stash_save(&d, "", false).unwrap_err(),
            "No local changes to stash"
        );
        // A different length than "one\n": same-size rewrites in the same second
        // can look unchanged to git ("racy git") and made this test flaky on CI.
        std::fs::write(d.join("a.txt"), "two two\n").unwrap();
        std::fs::write(d.join("new.txt"), "n\n").unwrap();
        let summary = stash_save(&d, "half-done walls", false).unwrap();
        assert!(summary.contains("half-done walls"), "{summary}");
        // Tracked change stashed, untracked file left alone.
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "one\n");
        assert!(d.join("new.txt").exists());
        stash_save(&d, "", true).unwrap();
        assert!(!d.join("new.txt").exists(), "-u stashes untracked files");
        let s = snapshot(&d, 5).unwrap();
        assert_eq!(s.stashes.len(), 2);
        assert_eq!(s.stashes[0].index, 0);
        assert!(s.stashes[1].message.contains("half-done walls"));
        // Apply keeps, pop removes.
        stash_apply(&d, 0, false).unwrap();
        assert!(d.join("new.txt").exists());
        assert_eq!(snapshot(&d, 5).unwrap().stashes.len(), 2);
        std::fs::remove_file(d.join("new.txt")).unwrap();
        stash_apply(&d, 1, true).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.join("a.txt")).unwrap(),
            "two two\n"
        );
        assert_eq!(snapshot(&d, 5).unwrap().stashes.len(), 1);
        stash_drop(&d, 0).unwrap();
        assert!(snapshot(&d, 5).unwrap().stashes.is_empty());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn remotes_add_edit_remove() {
        let d = repo_with_identity("remotes");
        assert!(snapshot(&d, 5).unwrap().remotes.is_empty());
        assert!(remote_add(&d, "bad name", "x").is_err());
        assert!(remote_add(&d, "origin", " ").is_err());
        remote_add(&d, "origin", "https://example.invalid/maze.git").unwrap();
        remote_add(&d, "backup", "/srv/git/maze.git").unwrap();
        assert!(remote_add(&d, "origin", "y").is_err(), "already exists");
        remote_set_url(&d, "origin", "git@example.invalid:me/maze.git").unwrap();
        let r = snapshot(&d, 5).unwrap().remotes;
        assert_eq!(
            r.iter()
                .map(|r| (r.name.as_str(), r.url.as_str()))
                .collect::<Vec<_>>(),
            [
                ("backup", "/srv/git/maze.git"),
                ("origin", "git@example.invalid:me/maze.git")
            ]
        );
        remote_remove(&d, "backup").unwrap();
        assert_eq!(snapshot(&d, 5).unwrap().remotes.len(), 1);
        assert_eq!(
            fetch_remote_cmd(&d, "origin").args,
            ["fetch", "origin", "--prune"]
        );
        let _ = std::fs::remove_dir_all(d);
    }
}
