//! Git work that runs off the UI thread: the git CLI for network
//! operations, the pre-commit hook, and commit-then-push.

use std::path::Path;
use std::process::Stdio;

use daedalus_core::vcs::{self, CommitRequest, GitCli};

/// Run `git <args>` and collect its output. Never prompts: without a
/// credential helper or SSH agent, authentication fails with a message.
pub fn run_git(cli: &GitCli) -> (bool, String) {
    let out = daedalus_core::lsp::tool_command("git")
        .args(&cli.args)
        .current_dir(&cli.cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_SSH_COMMAND", ssh_command())
        .stdin(Stdio::null())
        .output();
    match out {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&o.stderr));
            (o.status.success(), progress_to_lines(&text))
        }
        Err(e) => (false, format!("Cannot run git: {e}")),
    }
}

/// ssh in batch mode (no password prompt on a terminal we do not have),
/// unless the user configured their own command.
fn ssh_command() -> String {
    std::env::var("GIT_SSH_COMMAND").unwrap_or_else(|_| "ssh -o BatchMode=yes".into())
}

/// git progress output rewrites lines with `\r`; keep each final state.
fn progress_to_lines(text: &str) -> String {
    text.split('\n')
        .map(|l| l.rsplit('\r').next().unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Run `.git/hooks/pre-commit` when it exists. Err carries its output.
fn run_pre_commit(workdir: &Path) -> Result<(), String> {
    let hook = workdir.join(".git/hooks/pre-commit");
    if !hook.is_file() {
        return Ok(());
    }
    let out = daedalus_core::lsp::tool_command(&hook)
        .current_dir(workdir)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Cannot run the pre-commit hook: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        let last = text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        Err(format!("Pre-commit checks failed: {last}"))
    }
}

/// The Commit / Commit & Push job: hooks, commit, then push.
pub fn commit(
    root: &Path,
    request: &CommitRequest,
    hooks: bool,
    push: Option<&GitCli>,
) -> Result<String, String> {
    if hooks {
        let workdir = vcs::open(root)
            .and_then(|r| r.workdir().map(Path::to_path_buf))
            .ok_or("Not a Git repository")?;
        run_pre_commit(&workdir)?;
    }
    let id = vcs::commit(root, request)?;
    let files = request.paths.len();
    let mut summary = format!(
        "{} {id}: {} file{}",
        if request.amend {
            "Amended"
        } else {
            "Committed"
        },
        files,
        if files == 1 { "" } else { "s" }
    );
    if let Some(cli) = push {
        let (ok, out) = run_git(cli);
        if !ok {
            let last = out
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            return Err(format!("{summary}, but push failed: {last}"));
        }
        summary.push_str(", pushed");
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines_keep_the_final_state() {
        assert_eq!(
            progress_to_lines("Counting: 10%\rCounting: 100%\ndone\n"),
            "Counting: 100%\ndone\n"
        );
    }

    #[test]
    fn git_cli_reports_failure_without_prompting() {
        let dir = std::env::temp_dir().join(format!("daedalus-gitjob-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (ok, out) = run_git(&GitCli {
            title: "Fetch",
            cwd: dir.clone(),
            args: vec!["fetch".into()],
        });
        assert!(!ok && out.contains("not a git repository"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
