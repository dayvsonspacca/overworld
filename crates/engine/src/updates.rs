//! Looking for a newer version of Overworld and installing it when the user asks.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use overworld_core::engine::{Event, UpdateStatus};
use overworld_update::Release;

use crate::core::{Core, blocking, lock};

/// How often the site is asked for a new release.
const LOOK_EVERY: Duration = Duration::from_secs(60 * 60);

/// What the engine knows about the newest version.
#[derive(Default)]
pub(crate) struct Updates {
    /// The newest release found, newer than this program.
    release: Option<Release>,
    status: Option<UpdateStatus>,
}

impl Core {
    /// Looks for a release now and then, while the IDE runs. Failures are quiet: the network comes
    /// and goes, and the next look tries again.
    pub fn follow_updates(self: &Arc<Self>) {
        if overworld_update::current().is_none() {
            return;
        }
        let core = self.clone();
        tokio::spawn(async move {
            loop {
                if core.is_quitting() {
                    return;
                }
                if let Ok(Some(release)) = blocking(overworld_update::latest).await {
                    core.found(release);
                }
                tokio::time::sleep(LOOK_EVERY).await;
            }
        });
    }

    fn found(&self, release: Release) {
        let status = {
            let mut updates = lock(&self.updates);
            let busy = matches!(updates.status, Some(UpdateStatus::Installing { .. } | UpdateStatus::Installed { .. }));
            if busy || updates.release.as_ref().is_some_and(|known| known.version >= release.version) {
                return;
            }
            let status = UpdateStatus::Available { version: release.version.to_string() };
            updates.release = Some(release);
            updates.status = Some(status.clone());
            status
        };
        self.emit(Event::Update(status));
    }

    /// Says again what is known, for an interface that just started.
    pub fn repeat_update_status(&self) {
        let status = lock(&self.updates).status.clone();
        if let Some(status) = status {
            self.emit(Event::Update(status));
        }
    }

    fn set_update_status(&self, status: UpdateStatus) {
        lock(&self.updates).status = Some(status.clone());
        self.emit(Event::Update(status));
    }

    pub async fn install_update(self: &Arc<Self>) -> Result<()> {
        let release = {
            let updates = lock(&self.updates);
            match (&updates.release, &updates.status) {
                (Some(release), Some(UpdateStatus::Available { .. })) => release.clone(),
                _ => return self.no_update(),
            }
        };
        let version = release.version.to_string();
        self.set_update_status(UpdateStatus::Installing { version: version.clone() });
        let exe = self.exe.clone();
        match blocking(move || overworld_update::install(&release, &exe)).await {
            Ok(()) => {
                self.set_update_status(UpdateStatus::Installed { version });
                Ok(())
            }
            Err(error) => {
                self.set_update_status(UpdateStatus::Available { version });
                Err(error)
            }
        }
    }

    fn no_update(&self) -> Result<()> {
        self.repeat_update_status();
        None.context("There is no new version to install.")
    }
}
