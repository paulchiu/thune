//! What someone has chosen, kept in one small file. It holds nothing about typing.

use std::{fs, io, path::Path};

use serde_json::{Value, json};
use thune_engine::Tone;
use thune_synth::Profile;

/// An app on this Mac, for staying silent in.
#[derive(Debug, Clone, PartialEq)]
pub struct AppName {
    /// Bundle identifier.
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub on: bool,
    pub profile: Profile,
    /// 0 to 1.
    pub volume: f64,
    /// 0 to 1.
    pub variation: f64,
    pub reverb: bool,
    pub mute_on_calls: bool,
    /// Apps to stay silent in.
    pub muted_apps: Vec<AppName>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on: true,
            profile: Profile::ThockyDeep,
            volume: 0.7,
            variation: 1.0,
            reverb: false,
            mute_on_calls: true,
            muted_apps: vec![],
        }
    }
}

impl Settings {
    pub fn tone(&self) -> Tone {
        Tone {
            profile: self.profile,
            variation: self.variation,
            reverb: self.reverb,
        }
    }

    /// Anything missing or damaged falls back to its default, one choice at a time.
    pub fn load(path: &Path) -> Self {
        let saved: Value = fs::read(path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        let fallback = Self::default();
        let share = |name: &str, fallback| {
            saved[name]
                .as_f64()
                .map_or(fallback, |value| value.clamp(0.0, 1.0))
        };
        let muted_app = |app: &Value| {
            let text = |name: &str| app[name].as_str().map(String::from);
            Some(AppName {
                id: text("id")?,
                name: text("name")?,
            })
        };
        Self {
            on: saved["on"].as_bool().unwrap_or(fallback.on),
            profile: saved["profile"]
                .as_str()
                .and_then(Profile::named)
                .unwrap_or(fallback.profile),
            volume: share("volume", fallback.volume),
            variation: share("variation", fallback.variation),
            reverb: saved["reverb"].as_bool().unwrap_or(fallback.reverb),
            mute_on_calls: saved["mute_on_calls"]
                .as_bool()
                .unwrap_or(fallback.mute_on_calls),
            muted_apps: saved["muted_apps"]
                .as_array()
                .map_or(fallback.muted_apps, |apps| {
                    apps.iter().filter_map(muted_app).collect()
                }),
        }
    }

    /// Replaces the file in one step, so a crash can't leave half of one.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let muted_apps: Vec<Value> = self
            .muted_apps
            .iter()
            .map(|app| json!({ "id": app.id, "name": app.name }))
            .collect();
        let text = json!({
            "on": self.on,
            "profile": self.profile.name(),
            "volume": self.volume,
            "variation": self.variation,
            "reverb": self.reverb,
            "mute_on_calls": self.mute_on_calls,
            "muted_apps": muted_apps,
        });
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let unfinished = path.with_extension("tmp");
        fs::write(&unfinished, format!("{text:#}\n"))?;
        fs::rename(&unfinished, path)
    }
}
