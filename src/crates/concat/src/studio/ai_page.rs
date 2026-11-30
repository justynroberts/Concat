// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah
//! The AI page's side of the window: the project let go while Claude has
//! it, and opened again after. The running of Claude is `crate::ai`'s.

use crate::ai::{self, Polled};
use crate::i18n::{t, tf};

use super::*;

impl Studio {
    /// How Claude is reached, as the page's sidebar chose.
    pub fn ai_choose(&mut self, provider: i32) {
        self.ai.provider = provider.clamp(0, 2);
    }

    /// Keeps an Anthropic API key in the Keychain.
    pub fn ai_save_key(&mut self, key: &str) {
        match ai::store_key(key.trim()) {
            Ok(()) => self.notify(&t("ai.keyStored"), false),
            Err(error) => self.notify(&error, true),
        }
    }

    /// Hands the open project to Claude with `ask`.
    pub fn ai_send(&mut self, ask: &str) {
        if self.ai.run.is_some() || self.ai.in_terminal {
            return;
        }
        let Some(claude) = ai::claude() else {
            self.notify(&t("ai.notFound"), true);
            return;
        };
        let Some(project) = self.session.as_ref().map(|session| session.path().to_owned()) else {
            return;
        };
        let key = if self.ai.provider == 1 {
            match ai::key() {
                Some(key) => Some(key),
                None => {
                    self.notify(&t("ai.aboutApi"), true);
                    return;
                }
            }
        } else {
            None
        };
        // Saved and let go: Claude works on the folder as it is on disk.
        if self.close_project().is_err() {
            return;
        }
        if let Err(error) = ai::back_up(&project) {
            log::warn!("ai: {error}");
        } else {
            self.ai.undo_for = Some(project.clone());
        }
        self.ai.log.clear();
        self.ai.status = t("ai.statusStarting");
        if self.ai.provider == 2 {
            match ai::open_terminal(&claude, &project, ask) {
                Ok(()) => {
                    self.ai.in_terminal = true;
                    self.ai.project = Some(project);
                    self.ai.status = t("ai.statusTerminal");
                }
                Err(error) => {
                    self.notify(&tf("ai.statusFailed", &[&error]), true);
                    let _ = self.open_project_at(&project);
                }
            }
            return;
        }
        if !ask.trim().is_empty() {
            self.ai.log = format!("› {}\n", ask.trim());
        }
        match ai::start(&claude, &project, ask, key) {
            Ok(run) => {
                log::info!("ai: Claude started on {project}");
                self.ai.run = Some(run);
                self.ai.project = Some(project);
            }
            Err(error) => {
                self.notify(&tf("ai.statusFailed", &[&error]), true);
                let _ = self.open_project_at(&project);
            }
        }
    }

    /// Reads what Claude has done since the last look, and opens the
    /// project again when it is finished.
    pub fn ai_poll(&mut self) {
        let Some(run) = self.ai.run.as_mut() else {
            return;
        };
        let (lines, tool, state) = run.poll();
        for line in lines {
            self.ai.log.push_str(&line);
            self.ai.log.push('\n');
        }
        if let Some(tool) = tool {
            self.ai.status = tf("ai.statusTool", &[&tool]);
        }
        if let Polled::Finished(result) = state {
            self.ai.run = None;
            match &result {
                Ok(()) => self.ai.status = t("ai.statusDone"),
                Err(error) => {
                    log::warn!("ai: Claude stopped: {error}");
                    self.ai.status = tf("ai.statusFailed", &[error]);
                    self.ai.log.push_str(&self.ai.status.clone());
                    self.ai.log.push('\n');
                }
            }
            self.ai_reopen();
            match result {
                Ok(()) => self.notify(&t("ai.statusDone"), false),
                Err(error) => self.notify(&tf("ai.statusFailed", &[&error]), true),
            }
        }
    }

    /// Stops Claude and opens the project again as it now is.
    pub fn ai_cancel(&mut self) {
        if let Some(mut run) = self.ai.run.take() {
            run.cancel();
            self.ai.status = t("ai.statusCancelled");
        }
        self.ai_reopen();
    }

    /// Opens again the project Claude had.
    pub fn ai_reopen(&mut self) {
        self.ai.in_terminal = false;
        if let Some(project) = self.ai.project.take() {
            if let Err(error) = self.open_project_at(&project) {
                self.notify(&error, true);
            }
        }
    }

    /// Puts the project back as it was before Claude's last run.
    pub fn ai_undo(&mut self) {
        let Some(project) = self.ai.undo_for.clone() else {
            return;
        };
        let open = self.session.as_ref().map(|session| session.path().to_owned());
        if open.as_deref() == Some(project.as_str()) && self.close_project().is_err() {
            return;
        }
        match ai::restore(&project) {
            Ok(()) => {
                self.ai.undo_for = None;
                self.notify(&t("ai.undone"), false);
            }
            Err(error) => self.notify(&error, true),
        }
        if let Err(error) = self.open_project_at(&project) {
            self.notify(&error, true);
        }
    }

    /// The page's state, onto the window.
    pub(super) fn publish_ai(&self, app: &App) {
        let page = app.global::<crate::ui::Ai>();
        page.set_provider(self.ai.provider);
        page.set_running(self.ai.run.is_some());
        page.set_in_terminal(self.ai.in_terminal);
        page.set_log(self.ai.log.as_str().into());
        page.set_status(self.ai.status.as_str().into());
        let open = self.session.as_ref().map(|session| session.path());
        page.set_can_undo(self.ai.undo_for.is_some() && self.ai.undo_for.as_deref() == open);
    }
}
