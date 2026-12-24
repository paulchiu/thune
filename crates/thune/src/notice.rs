//! Explains in the menu why Thune is silent.

use crate::listener::Deaf;

#[derive(Debug, Clone, Default)]
pub struct Situation {
    pub on: bool,
    /// Why no keys can be heard at all, if they can't.
    pub deaf: Option<Deaf>,
    pub secure_input: bool,
    pub on_call: bool,
    /// The name of the app in front, if it is a muted one.
    pub muted_app: Option<String>,
    /// The last change could not be written to disk.
    pub unsaved: bool,
}

/// The one thing most worth knowing. Being off needs no explaining.
pub fn notice(now: &Situation) -> Option<String> {
    let silence = match now {
        Situation { on: false, .. } => None,
        Situation {
            deaf: Some(Deaf::NotAllowed),
            ..
        } => Some("Input Monitoring is off".into()),
        Situation {
            deaf: Some(Deaf::Refused),
            ..
        } => Some("macOS refused to share key presses: try reopening Thune".into()),
        Situation {
            secure_input: true, ..
        } => Some("Paused: secure input is on".into()),
        Situation { on_call: true, .. } => Some("Muted: the microphone is in use".into()),
        Situation { muted_app, .. } => muted_app.as_ref().map(|name| format!("Muted in {name}")),
    };
    silence.or_else(|| now.unsaved.then(|| "Settings could not be saved".into()))
}
