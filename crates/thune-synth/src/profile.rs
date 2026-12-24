//! The sound profiles.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Profile {
    Click,
    ThockyDeep,
    ThockyFull,
    ThockyCrisp,
    Creamy,
    Marbly,
}

impl Profile {
    pub const ALL: [Profile; 6] = [
        Profile::Click,
        Profile::ThockyDeep,
        Profile::ThockyFull,
        Profile::ThockyCrisp,
        Profile::Creamy,
        Profile::Marbly,
    ];

    /// Lower case, unique, and stable enough to save in a settings file.
    pub fn name(self) -> &'static str {
        match self {
            Profile::Click => "click",
            Profile::ThockyDeep => "thocky deep",
            Profile::ThockyFull => "thocky full",
            Profile::ThockyCrisp => "thocky crisp",
            Profile::Creamy => "creamy",
            Profile::Marbly => "marbly",
        }
    }

    pub fn named(name: &str) -> Option<Profile> {
        Profile::ALL.into_iter().find(|p| p.name() == name)
    }

    pub(crate) fn tuning(self) -> &'static Tuning {
        match self {
            Profile::Click => &CLICK,
            Profile::ThockyDeep => &THOCKY_DEEP,
            Profile::ThockyFull => &THOCKY_FULL,
            Profile::ThockyCrisp => &THOCKY_CRISP,
            Profile::Creamy => &CREAMY,
            Profile::Marbly => &MARBLY,
        }
    }
}

/// A faint, slower ring that follows the main one.
pub(crate) struct AfterRing {
    pub db: f64,
    pub decay_ms: f64,
}

/// A later, smaller landing that only some presses have.
pub(crate) struct SecondContact {
    pub chance: f64,
    pub db: f64,
    pub from_ms: f64,
    pub to_ms: f64,
}

pub(crate) struct Room {
    pub db: f64,
    pub decay_ms: f64,
}

pub(crate) struct KeyUp {
    pub db: f64,
    pub pitch: f64,
}

/// The numbers that make one profile sound like itself.
pub(crate) struct Tuning {
    /// Resonance level in dB at third-octave steps from 315 Hz to 10 kHz.
    pub voicing: [f64; 16],
    /// Scales every ring time.
    pub damp: f64,
    /// How long a contact chatters.
    pub spread_ms: f64,
    pub after_ring: AfterRing,
    pub second: SecondContact,
    pub room: Room,
    pub up: KeyUp,
    /// How far big keys drop in pitch.
    pub wide: f64,
    pub gain: f64,
}

const CLICK: Tuning = Tuning {
    voicing: [
        -28.0, -29.0, -14.0, -16.0, -6.0, -1.0, -2.0, 0.0, -6.0, -21.0, -29.0, -52.0, -71.0, -71.0,
        -71.0, -71.0,
    ],
    damp: 0.85,
    spread_ms: 0.55,
    after_ring: AfterRing {
        db: -34.0,
        decay_ms: 4.0,
    },
    second: SecondContact {
        chance: 0.0,
        db: -24.0,
        from_ms: 4.0,
        to_ms: 8.0,
    },
    room: Room {
        db: -26.0,
        decay_ms: 30.0,
    },
    up: KeyUp {
        db: -9.0,
        pitch: 1.1,
    },
    wide: 0.2,
    gain: 0.141,
};

const THOCKY_DEEP: Tuning = Tuning {
    voicing: [
        -12.0, -15.0, -5.0, -4.0, -4.0, 0.0, -2.0, -2.0, -9.0, -13.0, -28.0, -55.0, -71.0, -71.0,
        -62.0, -49.0,
    ],
    damp: 1.25,
    spread_ms: 0.65,
    after_ring: AfterRing {
        db: -22.0,
        decay_ms: 6.0,
    },
    second: SecondContact {
        chance: 0.7,
        db: -17.0,
        from_ms: 4.0,
        to_ms: 12.0,
    },
    room: Room {
        db: -22.0,
        decay_ms: 45.0,
    },
    up: KeyUp {
        db: -12.0,
        pitch: 1.06,
    },
    wide: 0.16,
    gain: 0.096,
};

const THOCKY_FULL: Tuning = Tuning {
    voicing: [
        -14.0, -8.0, -7.0, -9.0, -9.0, -8.0, -9.0, -10.0, 0.0, -3.0, -8.0, -30.0, -47.0, -57.0,
        -47.0, -42.0,
    ],
    damp: 1.3,
    spread_ms: 0.700_000_000_000_000_1,
    after_ring: AfterRing {
        db: -19.0,
        decay_ms: 6.5,
    },
    second: SecondContact {
        chance: 0.85,
        db: -12.5,
        from_ms: 3.5,
        to_ms: 8.0,
    },
    room: Room {
        db: -22.0,
        decay_ms: 45.0,
    },
    up: KeyUp {
        db: -10.0,
        pitch: 1.06,
    },
    wide: 0.16,
    gain: 0.074,
};

const THOCKY_CRISP: Tuning = Tuning {
    voicing: [
        -18.0, -18.0, -4.0, -9.0, -4.0, -7.0, -4.0, -2.0, 0.0, -6.0, -13.0, -38.0, -61.0, -69.0,
        -70.0, -70.0,
    ],
    damp: 1.15,
    spread_ms: 0.62,
    after_ring: AfterRing {
        db: -21.0,
        decay_ms: 6.5,
    },
    second: SecondContact {
        chance: 0.6,
        db: -20.0,
        from_ms: 8.0,
        to_ms: 16.0,
    },
    room: Room {
        db: -24.0,
        decay_ms: 45.0,
    },
    up: KeyUp {
        db: -12.0,
        pitch: 1.08,
    },
    wide: 0.14,
    gain: 0.081,
};

const CREAMY: Tuning = Tuning {
    voicing: [
        -14.0, -18.0, -11.0, -7.0, -12.0, -7.0, -14.0, -7.0, 0.0, -10.0, -17.0, -46.0, -68.0,
        -69.0, -49.0, -58.0,
    ],
    damp: 1.1,
    spread_ms: 0.8,
    after_ring: AfterRing {
        db: -21.0,
        decay_ms: 6.0,
    },
    second: SecondContact {
        chance: 0.6,
        db: -20.0,
        from_ms: 8.0,
        to_ms: 16.0,
    },
    room: Room {
        db: -22.0,
        decay_ms: 45.0,
    },
    up: KeyUp {
        db: -14.0,
        pitch: 1.05,
    },
    wide: 0.14,
    gain: 0.095,
};

const MARBLY: Tuning = Tuning {
    voicing: [
        -16.0, -14.0, -20.0, -10.0, -18.0, -7.0, -2.0, -8.0, 0.0, 0.0, -23.0, -38.0, -57.0, -58.0,
        -53.0, -41.0,
    ],
    damp: 1.0,
    spread_ms: 0.6,
    after_ring: AfterRing {
        db: -22.0,
        decay_ms: 6.0,
    },
    second: SecondContact {
        chance: 0.5,
        db: -23.0,
        from_ms: 9.0,
        to_ms: 17.0,
    },
    room: Room {
        db: -24.0,
        decay_ms: 45.0,
    },
    up: KeyUp {
        db: -13.0,
        pitch: 1.08,
    },
    wide: 0.14,
    gain: 0.084,
};
