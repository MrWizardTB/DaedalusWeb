//! Website tool window: edit the release notes of a Daedalus site project
//! (the `website-next` template) and run its build / publish commands.

use crate::command::Command;
use crate::state::AppState;
use crate::website::{Note, Site, SiteTask};

#[derive(Debug, Default)]
pub struct WebsiteUi {
    /// The site of the open project, once loaded.
    pub site: Option<Site>,
    /// Why there is no site (not a site project, unreadable JSON).
    pub problem: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebsiteAction {
    Reload,
    SetTitle(String),
    SetSummary(String),
    AddNote(Note),
    RemoveNote(usize),
    MoveNote {
        index: usize,
        up: bool,
    },
    /// Mark the release being written as released, under this version.
    Release(String),
    /// Run a command in a new Terminal tab in the site folder.
    Run(SiteTask),
}

impl AppState {
    pub(crate) fn refresh_website(&mut self) {
        let root = self.project.root.clone();
        self.website = WebsiteUi::default();
        let Some(root) = root else {
            self.website.problem = Some("Open a website project first".into());
            return;
        };
        match crate::website::detect(&root) {
            None => {
                self.website.problem = Some(
                    "This project is not a Daedalus website: it has no src/content/site.json and updates.json (nor a website-next folder with them)."
                        .into(),
                )
            }
            Some(dir) => match Site::load(&dir) {
                Ok(site) => self.website.site = Some(site),
                Err(e) => self.website.problem = Some(e),
            },
        }
    }

    pub(crate) fn website_action(&mut self, action: WebsiteAction) {
        if action == WebsiteAction::Reload {
            return self.refresh_website();
        }
        let Some(site) = self.website.site.as_mut() else {
            return;
        };
        // What changed, and the message to show once it is saved.
        let result: Result<Option<String>, String> = match action {
            WebsiteAction::Reload => Ok(None),
            WebsiteAction::SetTitle(t) => {
                site.set_title(&t);
                Ok(None)
            }
            WebsiteAction::SetSummary(t) => {
                site.set_summary(&t);
                Ok(None)
            }
            WebsiteAction::AddNote(n) => site.add_note(&n).map(|()| None),
            WebsiteAction::RemoveNote(i) => {
                site.remove_note(i);
                Ok(None)
            }
            WebsiteAction::MoveNote { index, up } => {
                site.move_note(index, up);
                Ok(None)
            }
            WebsiteAction::Release(v) => site.release(&v, &crate::website::today()).map(|()| {
                Some(format!(
                    "Released {}: publish the site so the IDEs offer it",
                    site.version()
                ))
            }),
            WebsiteAction::Run(task) => {
                let dir = site.dir.clone();
                self.new_terminal_pub(Some(dir));
                if let Some(id) = self.terminals.sessions.last().map(|s| s.id) {
                    let mut bytes = task.command().as_bytes().to_vec();
                    bytes.push(b'\r');
                    self.effects.push(Command::TerminalInput { id, bytes });
                }
                self.report(format!("{}: {}", task.label(), task.command()), false);
                return;
            }
        };
        match result.and_then(|msg| site.save().map(|()| msg)) {
            Ok(Some(msg)) => self.report(msg, false),
            Ok(None) => {}
            Err(e) => {
                self.report(e, true);
                // The file and the window must agree: re-read what is on disk.
                if let Some(Ok(fresh)) = self.website.site.as_ref().map(|s| Site::load(&s.dir)) {
                    self.website.site = Some(fresh);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WebsiteAction;
    use crate::AppState;

    #[test]
    fn no_project_no_site() {
        let mut s = AppState::default();
        s.website_action(WebsiteAction::Reload);
        assert!(s.website.site.is_none());
        assert!(s.website.problem.is_some());
    }
}
