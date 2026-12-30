//! What the user chose for the whole app, and the models there are to choose from. Each is a small
//! file in the data folder.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use overworld_core::engine::Event;
use overworld_core::model::{Model, Settings};
use serde_json::Value;

use crate::core::{Core, lock};

const SETTINGS_FILE: &str = "settings.json";
const MODELS_FILE: &str = "models.json";

pub(crate) struct Preferences {
    settings: Settings,
    /// Offered the last time, to show before a session opens.
    models: Vec<Model>,
}

impl Preferences {
    /// What is missing or cannot be read counts as never chosen.
    pub fn read(data_dir: &Path) -> Self {
        let read = |file| {
            let content = fs::read(data_dir.join(file)).ok()?;
            serde_json::from_slice::<Value>(&content).ok()
        };
        let settings = read(SETTINGS_FILE).and_then(|value| serde_json::from_value(value).ok());
        let models = read(MODELS_FILE).and_then(|value| serde_json::from_value(value).ok());
        Self {
            settings: settings.unwrap_or_default(),
            models: models.unwrap_or_default(),
        }
    }

    fn tell(&self, core: &Core) {
        core.emit(Event::Settings {
            settings: self.settings.clone(),
            models: self.models.clone(),
        });
    }
}

/// Never leaves half of a file in place of the old one.
fn replace(path: PathBuf, content: &[u8]) -> Result<()> {
    let new = path.with_extension("new");
    let write = || {
        let mut file = File::create(&new)?;
        file.write_all(content)?;
        file.sync_all()?;
        fs::rename(&new, &path)
    };
    write().with_context(|| format!("Could not save {}", path.display()))
}

// Events leave while the preferences are locked, so they arrive in order.
impl Core {
    pub fn tell_settings(&self) {
        lock(&self.preferences).tell(self);
    }

    pub fn change_settings(&self, settings: Settings) -> Result<()> {
        let mut preferences = lock(&self.preferences);
        replace(self.data_dir.join(SETTINGS_FILE), &serde_json::to_vec(&settings)?)?;
        preferences.settings = settings;
        preferences.tell(self);
        Ok(())
    }

    pub fn default_model(&self) -> Option<String> {
        lock(&self.preferences).settings.default_model.clone()
    }

    pub fn models(&self) -> Vec<Model> {
        lock(&self.preferences).models.clone()
    }

    /// What the agent calls the model, for the user to read.
    pub fn model_name(&self, id: &str) -> String {
        let models = self.models();
        models.into_iter().find(|model| model.id == id).map_or_else(|| id.to_owned(), |model| model.name)
    }

    pub fn set_models(&self, available: &[Model]) {
        let mut preferences = lock(&self.preferences);
        if preferences.models != available {
            available.clone_into(&mut preferences.models);
            // Only spares an empty list the next time.
            if let Ok(content) = serde_json::to_vec(available) {
                let _ = fs::write(self.data_dir.join(MODELS_FILE), content);
            }
            preferences.tell(self);
        }
    }
}
