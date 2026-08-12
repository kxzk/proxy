use std::io;

use super::{ActionExecutor, CHROME_BUNDLE_IDENTIFIER, FOCUS_DEADLINE};

/// Runs safe action and state primitives without posting keyboard or scroll events.
pub struct SafePrimitiveBench {
    action_executor: ActionExecutor,
}

impl SafePrimitiveBench {
    /// Opens the same local state and platform boundaries used by the daemon.
    ///
    /// # Errors
    ///
    /// Returns an error when Codex state discovery or platform setup fails.
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            action_executor: ActionExecutor::new()?,
        })
    }

    /// Activates Codex through the production focus-check path.
    ///
    /// # Errors
    ///
    /// Returns an error when a deferred open failed or Codex cannot become frontmost.
    pub fn activate_codex(&mut self) -> io::Result<()> {
        self.reap_completed_opens()?;
        self.action_executor.activate_codex()
    }

    /// Activates Chrome and waits until it becomes the frontmost application.
    ///
    /// # Errors
    ///
    /// Returns an error when Chrome cannot be opened or cannot become frontmost.
    pub fn activate_chrome(&mut self) -> io::Result<()> {
        self.reap_completed_opens()?;
        if self
            .action_executor
            .macos_events
            .frontmost_bundle_id()
            .as_deref()
            == Some(CHROME_BUNDLE_IDENTIFIER)
        {
            return Ok(());
        }

        self.action_executor
            .macos_events
            .open_bundle(CHROME_BUNDLE_IDENTIFIER)?;
        self.action_executor
            .macos_events
            .wait_for_frontmost(CHROME_BUNDLE_IDENTIFIER, FOCUS_DEADLINE)
    }

    /// Reads and validates all visible task records, returning the record count.
    ///
    /// # Errors
    ///
    /// Returns an error when the state database cannot be discovered, read, or validated.
    pub fn read_visible_tasks(&mut self) -> io::Result<usize> {
        Ok(self
            .action_executor
            .codex_state
            .visible_tasks_by_recency()?
            .len())
    }

    /// Reads and validates global state, returning a stable measure of its contents.
    ///
    /// # Errors
    ///
    /// Returns an error when the global state file cannot be read or validated.
    pub fn read_global_state(&mut self) -> io::Result<usize> {
        let state = self.action_executor.codex_state.global_state()?;
        Ok(state.pinned_task_ids.len()
            + state.ordered_project_ids.len()
            + state.task_project_ids.len()
            + usize::from(state.selected_project_id.is_some()))
    }

    fn reap_completed_opens(&mut self) -> io::Result<()> {
        self.action_executor
            .reap_background_processes()
            .into_iter()
            .next()
            .map_or(Ok(()), Err)
    }
}
