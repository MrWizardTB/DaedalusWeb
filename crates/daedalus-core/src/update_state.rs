//! The update window: the startup / manual check, Update, Skip, Later and
//! Restart. The app layer reads the feed and installs (effects
//! `FetchUpdate`, `InstallUpdate`, `RestartApp`).

use crate::command::Command;
use crate::config::unix_now;
use crate::state::AppState;
use crate::updates::UpdateInfo;

/// Automatic checks at most this often.
const CHECK_EVERY_SECS: u64 = 20 * 60 * 60;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdatePhase {
    #[default]
    Idle,
    /// Downloading / installing; the text is the latest progress line.
    Installing(String),
    /// Installed: what to do next ("Restart to use it").
    Installed(String),
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateUi {
    /// The newer version on offer (kept after the window closes, for Help ›
    /// Check for Updates… to show it again without a download).
    pub info: Option<UpdateInfo>,
    pub open: bool,
    pub phase: UpdatePhase,
    /// A manual check is running.
    pub checking: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateAction {
    Install,
    /// Do not offer this version again automatically.
    Skip,
    /// Close; offer it again at the next check.
    Later,
    Restart,
    OpenPage,
}

impl AppState {
    pub(crate) fn check_for_updates(&mut self, manual: bool) -> Option<Command> {
        if manual {
            if self.update.checking {
                return None;
            }
            self.update.checking = true;
            self.report("Checking for updates…", false);
        } else {
            let u = &mut self.config.updates;
            let now = unix_now();
            if !u.check_on_start || now.saturating_sub(u.last_check) < CHECK_EVERY_SECS {
                return None;
            }
            u.last_check = now;
            self.effects.push(Command::SaveConfig);
        }
        Some(Command::FetchUpdate { manual })
    }

    pub(crate) fn update_checked(
        &mut self,
        manual: bool,
        result: Result<Option<UpdateInfo>, String>,
    ) {
        if manual {
            self.update.checking = false;
        }
        match result {
            Ok(Some(info)) => {
                if !manual && self.config.updates.skipped == info.version {
                    return;
                }
                if manual {
                    self.report(
                        format!("{} {} is available", info.name, info.version),
                        false,
                    );
                }
                self.update.info = Some(info);
                self.update.open = true;
                self.update.phase = UpdatePhase::Idle;
            }
            Ok(None) if manual => {
                let (_, version) = crate::updates::this_product();
                self.report(
                    format!("{} {version} is up to date", crate::edition::PRODUCT_NAME),
                    false,
                );
            }
            Ok(None) => {}
            // Offline at startup is not worth a message; a manual check is.
            Err(e) if manual => self.report(e, true),
            Err(_) => {}
        }
    }

    pub(crate) fn update_action(&mut self, a: UpdateAction) -> Option<Command> {
        let installing = matches!(self.update.phase, UpdatePhase::Installing(_));
        match a {
            UpdateAction::Install => {
                let info = self.update.info.clone()?;
                if installing {
                    return None;
                }
                self.update.phase = UpdatePhase::Installing("Starting…".into());
                return Some(Command::InstallUpdate(Box::new(info)));
            }
            UpdateAction::Skip => {
                if let Some(info) = &self.update.info {
                    self.config.updates.skipped = info.version.clone();
                    self.effects.push(Command::SaveConfig);
                }
                if !installing {
                    self.update.open = false;
                }
            }
            UpdateAction::Later => {
                if !installing {
                    self.update.open = false;
                }
            }
            UpdateAction::Restart => {
                if self.has_unsaved() {
                    self.report("Save your files, then restart to finish the update", true);
                    return None;
                }
                return Some(Command::RestartApp);
            }
            UpdateAction::OpenPage => {
                let page = self.update.info.as_ref()?.page.clone();
                if page.starts_with("https://") {
                    return Some(Command::OpenExternally(page.into()));
                }
            }
        }
        None
    }

    pub(crate) fn update_finished(&mut self, result: Result<String, String>) {
        self.update.phase = match result {
            Ok(msg) => UpdatePhase::Installed(msg),
            Err(e) => UpdatePhase::Failed(e),
        };
        self.update.open = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::UpdateInfo;

    fn info(v: &str) -> UpdateInfo {
        UpdateInfo {
            slug: "rust".into(),
            name: "Daedalus Rust".into(),
            current: "4.0.0".into(),
            version: v.into(),
            releases: vec![],
            page: "https://example.org/ides/rust/".into(),
            sums: String::new(),
            asset: None,
        }
    }

    #[test]
    fn startup_check_runs_once_a_day_and_respects_the_setting() {
        let mut s = AppState::default();
        assert!(matches!(
            s.apply(Command::CheckForUpdates { manual: false })
                .as_slice(),
            [.., Command::FetchUpdate { manual: false }]
        ));
        assert!(
            !s.apply(Command::CheckForUpdates { manual: false })
                .iter()
                .any(|c| matches!(c, Command::FetchUpdate { .. }))
        );
        let mut off = AppState::default();
        off.config.updates.check_on_start = false;
        assert!(
            off.apply(Command::CheckForUpdates { manual: false })
                .is_empty()
        );
        // A manual check always runs.
        assert!(
            off.apply(Command::CheckForUpdates { manual: true })
                .contains(&Command::FetchUpdate { manual: true })
        );
    }

    #[test]
    fn skip_hides_that_version_from_automatic_checks() {
        let mut s = AppState::default();
        s.apply(Command::UpdateChecked {
            manual: false,
            result: Box::new(Ok(Some(info("4.1.0")))),
        });
        assert!(s.update.open);
        s.apply(Command::Update(UpdateAction::Skip));
        assert!(!s.update.open);
        assert_eq!(s.config.updates.skipped, "4.1.0");
        s.apply(Command::UpdateChecked {
            manual: false,
            result: Box::new(Ok(Some(info("4.1.0")))),
        });
        assert!(!s.update.open);
        // A newer one is offered again, and a manual check shows the skipped one.
        s.apply(Command::UpdateChecked {
            manual: true,
            result: Box::new(Ok(Some(info("4.1.0")))),
        });
        assert!(s.update.open);
    }

    #[test]
    fn install_then_restart() {
        let mut s = AppState::default();
        s.apply(Command::UpdateChecked {
            manual: true,
            result: Box::new(Ok(Some(info("4.1.0")))),
        });
        let fx = s.apply(Command::Update(UpdateAction::Install));
        assert!(matches!(fx.as_slice(), [Command::InstallUpdate(i)] if i.version == "4.1.0"));
        assert!(matches!(s.update.phase, UpdatePhase::Installing(_)));
        // Later does not close the window while installing.
        s.apply(Command::Update(UpdateAction::Later));
        assert!(s.update.open);
        s.apply(Command::UpdateInstalled(Ok("done".into())));
        assert_eq!(s.update.phase, UpdatePhase::Installed("done".into()));
        assert_eq!(
            s.apply(Command::Update(UpdateAction::Restart)),
            vec![Command::RestartApp]
        );
    }
}
