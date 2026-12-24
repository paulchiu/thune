//! Explains in the menu why Thune is silent.

#[derive(Debug, Clone, Default)]
pub struct Situation {
    pub on: bool,
    pub listening: bool,
    pub secure_input: bool,
    pub on_call: bool,
    /// The name of the app in front, if it is a muted one.
    pub muted_app: Option<String>,
}

/// The one reason most worth knowing, or nothing if keys can be heard or Thune is off.
pub fn notice(now: &Situation) -> Option<String> {
    if !now.on {
        return None;
    }
    if !now.listening {
        return Some("Input Monitoring is off".into());
    }
    if now.secure_input {
        return Some("Paused: secure input is on".into());
    }
    if now.on_call {
        return Some("Muted: the microphone is in use".into());
    }
    now.muted_app
        .as_ref()
        .map(|name| format!("Muted in {name}"))
}
